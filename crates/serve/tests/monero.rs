//! How money gets stuck in a Monero wallet that three people share, and what gets out of it (`docs/design.md` §41.3): a node of
//! Monero's own on a private chain nobody else is on, and a wallet program of its own for each person. No real money, and nothing
//! leaves this computer. `cargo test -p webcraft-serve --test monero -- --ignored`, with `monerod`, `monero-wallet-rpc` and
//! `monero-wallet-cli` on the path (Ubuntu's package `monero` has them).
#![cfg(unix)]

use std::fs::{self, File};
use std::io::Write;
use std::net::TcpListener;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use serde_json::{Value, json};

const XMR: u64 = 1_000_000_000_000;
type Answer = Result<Value, String>;

fn free_port() -> u16 {
    TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port()
}

fn call(port: u16, method: &str, params: Value) -> Answer {
    let agent: ureq::Agent = ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(120))).proxy(None).build().into();
    let body = json!({"jsonrpc": "2.0", "id": "0", "method": method, "params": params}).to_string();
    let mut answer = agent.post(format!("http://127.0.0.1:{port}/json_rpc")).send(body).map_err(|e| e.to_string())?;
    let answer: Value = serde_json::from_str(&answer.body_mut().read_to_string().map_err(|e| e.to_string())?).unwrap();
    match answer.get("error") {
        Some(e) => Err(e["message"].as_str().unwrap_or_default().to_owned()),
        None => Ok(answer["result"].clone()),
    }
}

/// A program that is stopped when the test is done with it.
struct Running(Child);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn run(program: &str, log: PathBuf, port: u16, first: &str, args: &[String]) -> Running {
    let out = File::create(log).unwrap();
    let child = Command::new(program).args(args).stdin(Stdio::null()).stderr(out.try_clone().unwrap()).stdout(out).spawn();
    let running = Running(child.unwrap_or_else(|e| panic!("{program}: {e}")));
    for _ in 0..150 {
        if call(port, first, json!({})).is_ok() {
            return running;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    panic!("{program} didn't answer");
}

struct Chain {
    dir: PathBuf,
    port: u16,
    bank: Option<Wallet>,
    names: AtomicU32,
    _node: Running,
}

impl Drop for Chain {
    fn drop(&mut self) {
        self.bank = None;
        let _ = fs::remove_dir_all(&self.dir);
    }
}

impl Chain {
    fn new(tag: &str) -> Chain {
        let dir = std::env::temp_dir().join(format!("webcraft-monero-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let port = free_port();
        let args = format!(
            "--regtest --offline --fixed-difficulty 1 --no-zmq --non-interactive --disable-dns-checkpoints --log-level 0 \
             --rpc-bind-port {port} --p2p-bind-port {} --data-dir {}",
            free_port(),
            dir.join("node").display()
        );
        let node = run("monerod", dir.join("node.log"), port, "get_info", &words(&args));
        let mut chain = Chain { dir, port, bank: None, names: AtomicU32::new(0), _node: node };
        let bank = chain.wallet();
        call(port, "generateblocks", json!({"amount_of_blocks": 120, "wallet_address": bank.address()})).unwrap();
        chain.bank = Some(bank);
        chain
    }

    fn bank(&self) -> &Wallet {
        self.bank.as_ref().unwrap()
    }

    fn mine(&self, blocks: u32) {
        call(self.port, "generateblocks", json!({"amount_of_blocks": blocks, "wallet_address": self.bank().address()})).unwrap();
    }

    fn pay(&self, address: &str, amount: u64, lock: u64) {
        self.bank().ask("refresh", json!({})).unwrap();
        let to = json!({"destinations": [{"amount": amount, "address": address}], "unlock_time": lock});
        self.bank().ask("transfer", to).unwrap();
        self.mine(10);
    }

    fn folder(&self) -> PathBuf {
        let dir = self.dir.join(format!("w{}", self.names.fetch_add(1, Ordering::Relaxed)));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn open(&self, dir: PathBuf, how: &str) -> Wallet {
        let port = free_port();
        let args = format!(
            "--rpc-bind-port {port} --disable-rpc-login --daemon-address 127.0.0.1:{} --trusted-daemon --log-level 0 \
             --allow-mismatched-daemon-version --wallet-dir {dir} --shared-ringdb-dir {dir}/ring",
            self.port,
            dir = dir.display()
        );
        let program = run("monero-wallet-rpc", dir.join("log"), port, "get_version", &words(&args));
        let wallet = Wallet { port, dir, _program: program };
        wallet.ask(how, json!({"filename": "w", "password": "p", "language": "English"})).unwrap();
        wallet
    }

    fn wallet(&self) -> Wallet {
        self.open(self.folder(), "create_wallet")
    }

    /// Someone who kept only the one file that a person is told to keep, on another computer.
    fn copy_of(&self, of: &Wallet) -> Wallet {
        let dir = self.folder();
        fs::copy(of.dir.join("w.keys"), dir.join("w.keys")).unwrap();
        self.open(dir, "open_wallet")
    }

    /// Someone who kept only the long code that the finished wallet gives.
    fn restored(&self, code: &str) -> Wallet {
        let dir = self.folder();
        let args = format!(
            "--generate-new-wallet {dir}/w --restore-multisig-wallet --password p --daemon-address 127.0.0.1:{} --trusted-daemon \
             --allow-mismatched-daemon-version --restore-height 0 --mnemonic-language English --log-file {dir}/cli.log \
             --shared-ringdb-dir {dir}/ring",
            self.port,
            dir = dir.display()
        );
        let mut cli =
            Command::new("monero-wallet-cli").args(words(&args)).stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap();
        cli.stdin.take().unwrap().write_all(format!("Y\n{code}\n\nn\nn\nexit\n").as_bytes()).unwrap();
        cli.wait().unwrap();
        self.open(dir, "open_wallet")
    }
}

fn words(line: &str) -> Vec<String> {
    line.split_whitespace().map(str::to_owned).collect()
}

struct Wallet {
    port: u16,
    dir: PathBuf,
    _program: Running,
}

impl Wallet {
    fn ask(&self, method: &str, params: Value) -> Answer {
        call(self.port, method, params)
    }

    fn text(&self, method: &str, params: Value, field: &str) -> String {
        self.ask(method, params).unwrap()[field].as_str().unwrap().to_owned()
    }

    fn address(&self) -> String {
        self.text("get_address", json!({}), "address")
    }

    fn secret(&self) -> String {
        self.text("query_key", json!({"key_type": "mnemonic"}), "key")
    }

    fn ready(&self) -> bool {
        self.ask("is_multisig", json!({})).unwrap()["ready"] == true
    }

    fn holds(&self) -> u64 {
        self.ask("refresh", json!({})).unwrap();
        self.ask("get_balance", json!({})).unwrap()["balance"].as_u64().unwrap()
    }

    /// A payment of everything to `to`, with this wallet's signature and nobody else's yet.
    fn propose(&self, to: &str) -> Result<String, String> {
        self.ask("sweep_all", json!({"address": to})).map(|a| a["multisig_txset"].as_str().unwrap().to_owned())
    }

    fn sign(&self, payment: &str) -> Result<String, String> {
        self.ask("sign_multisig", json!({"tx_data_hex": payment})).map(|a| a["tx_data_hex"].as_str().unwrap().to_owned())
    }

    fn send(&self, payment: &str) -> Answer {
        self.ask("submit_multisig", json!({"tx_data_hex": payment}))
    }
}

/// What everybody but `me` wrote.
fn others(all: &[String], me: usize) -> Vec<&String> {
    all.iter().enumerate().filter(|(i, _)| *i != me).map(|(_, m)| m).collect()
}

/// The three rounds of messages, with `after` called after each.
fn rounds(three: &[&Wallet; 3], mut after: impl FnMut(usize)) {
    let mut said: Vec<String> =
        three.iter().map(|w| w.text("prepare_multisig", json!({"enable_multisig_experimental": true}), "multisig_info")).collect();
    for (round, method) in ["make_multisig", "exchange_multisig_keys", "exchange_multisig_keys"].into_iter().enumerate() {
        said = (0..3)
            .map(|i| three[i].text(method, json!({"multisig_info": others(&said, i), "threshold": 2, "password": "p"}), "multisig_info"))
            .collect();
        after(round);
    }
}

fn shared(three: &[&Wallet; 3]) -> String {
    rounds(three, |_| ());
    assert!(three.iter().all(|w| w.ready()));
    let address = three[0].address();
    assert!(three.iter().all(|w| w.address() == address));
    address
}

/// The exchange that comes before each payment, between the two who will sign it.
fn exchange(a: &Wallet, b: &Wallet) -> Result<(), String> {
    let said = [a, b].map(|w| {
        w.ask("refresh", json!({})).unwrap();
        w.text("export_multisig_info", json!({}), "info")
    });
    a.ask("import_multisig_info", json!({"info": [said[1]]}))?;
    b.ask("import_multisig_info", json!({"info": [said[0]]}))?;
    Ok(())
}

fn settle(chain: &Chain, a: &Wallet, b: &Wallet) -> Result<u64, String> {
    exchange(a, b)?;
    let payment = a.propose(&chain.bank().address())?;
    let said = b.ask("describe_transfer", json!({"multisig_txset": payment}))?;
    b.send(&b.sign(&payment)?)?;
    chain.mine(1);
    Ok(said["summary"]["amount_in"].as_u64().unwrap())
}

/// Row 1. After the first round every wallet shows an address, the same one, that looks like any other and isn't the order's. Money
/// sent there is gone. Worse, a wallet that saw it arrive can't pay out the order's own money afterwards: a little is enough, so
/// one of the three could do it on purpose. A copy opened once the wallet is finished never saw it, and pays.
#[test]
#[ignore = "needs Monero's own programs on this computer: see the file's header"]
fn the_address_before_the_wallet_is_finished_is_a_trap() {
    let chain = Chain::new("early");
    let (b, s, k) = (chain.wallet(), chain.wallet(), chain.wallet());
    let three = [&b, &s, &k];
    let mut early = String::new();
    rounds(&three, |round| {
        if round == 0 {
            early = b.address();
            assert!(early.len() == 95 && three.iter().all(|w| w.address() == early), "all three agree on it");
            chain.pay(&early, XMR / 1000, 0);
            assert!(three.iter().all(|w| w.holds() == XMR / 1000), "and say that the money came");
        }
        assert_eq!(three.map(Wallet::ready), [round == 2; 3], "only this tells it from the real one");
    });
    let address = b.address();
    assert_ne!(address, early);
    chain.pay(&address, 2 * XMR, 0);
    assert!(settle(&chain, &b, &s).unwrap_err().contains("rejected"));
    let (b, s) = (chain.copy_of(&b), chain.copy_of(&s));
    assert_eq!(b.holds(), 2 * XMR, "the early money is no one's");
    assert_eq!(settle(&chain, &b, &s), Ok(2 * XMR));
}

/// Row 1. With one message missing no wallet goes on, and nothing calls itself finished.
#[test]
#[ignore = "needs Monero's own programs on this computer: see the file's header"]
fn a_missing_message_stops_the_wallet_from_being_finished() {
    let chain = Chain::new("missing");
    let (b, s, k) = (chain.wallet(), chain.wallet(), chain.wallet());
    let mut said = [&b, &s, &k].map(|w| w.text("prepare_multisig", json!({"enable_multisig_experimental": true}), "multisig_info")).to_vec();
    for method in ["make_multisig", "exchange_multisig_keys"] {
        said = [&b, &s, &k]
            .iter()
            .enumerate()
            .map(|(i, w)| w.text(method, json!({"multisig_info": others(&said, i), "threshold": 2, "password": "p"}), "multisig_info"))
            .collect();
        let short = json!({"multisig_info": [said[1]], "password": "p"});
        assert!(b.ask("exchange_multisig_keys", short).unwrap_err().contains("more participants"));
        assert!(!b.ready());
    }
}

/// Row 2. The file and the long code bring the key back and sign. The 25 words that the wallet showed when it was new don't.
#[test]
#[ignore = "needs Monero's own programs on this computer: see the file's header"]
fn a_copy_brings_the_key_back_and_signs_with_it() {
    let chain = Chain::new("copy");
    let (b, s, k) = (chain.wallet(), chain.wallet(), chain.wallet());
    let new = b.secret();
    let address = shared(&[&b, &s, &k]);
    let code = b.secret();
    assert_eq!(new.split_whitespace().count(), 25);
    assert!(code != new && code.chars().all(|c| c.is_ascii_hexdigit()), "the finished wallet has another secret, and it isn't words");

    chain.pay(&address, XMR, 0);
    let copy = chain.copy_of(&b);
    drop(b);
    assert_eq!(copy.address(), address);
    assert_eq!(settle(&chain, &copy, &s), Ok(XMR));

    chain.pay(&address, XMR, 0);
    let again = chain.restored(&code);
    assert_eq!(again.address(), address);
    assert_eq!(settle(&chain, &again, &s), Ok(XMR));

    let words = chain.wallet();
    words.ask("close_wallet", json!({})).unwrap();
    words.ask("restore_deterministic_wallet", json!({"filename": "old", "password": "p", "seed": new, "restore_height": 0})).unwrap();
    assert_ne!(words.address(), address);
}

/// Row 3. Whoever is gone, the other two finish, and nobody has to have heard from the third.
#[test]
#[ignore = "needs Monero's own programs on this computer: see the file's header"]
fn any_two_finish_without_the_third() {
    let chain = Chain::new("two");
    let (b, s, k) = (chain.wallet(), chain.wallet(), chain.wallet());
    let address = shared(&[&b, &s, &k]);
    for (one, other, gone) in [(&b, &s, &k), (&s, &k, &b), (&b, &k, &s)] {
        // Each pair on copies of their own, as the wallets were before any payment.
        let (one, other, gone) = (chain.copy_of(one), chain.copy_of(other), chain.copy_of(gone));
        chain.pay(&address, XMR, 0);
        assert_eq!(settle(&chain, &one, &other), Ok(XMR));
        assert!(gone.holds() >= XMR, "the third wallet goes on showing money that has left");
    }
}

/// Row 4. A signature made before the last exchange is refused. A new exchange gets out of it.
#[test]
#[ignore = "needs Monero's own programs on this computer: see the file's header"]
fn a_stale_signature_is_refused_and_another_exchange_gets_out() {
    let chain = Chain::new("stale");
    let (b, s, k) = (chain.wallet(), chain.wallet(), chain.wallet());
    chain.pay(&shared(&[&b, &s, &k]), XMR, 0);
    exchange(&b, &s).unwrap();
    let payment = b.propose(&chain.bank().address()).unwrap();
    exchange(&b, &s).unwrap();
    assert!(s.sign(&payment).unwrap_err().contains("stale data"));
    assert_eq!(settle(&chain, &b, &s), Ok(XMR));
}

/// Row 5. Money can arrive with a lock on it: it is there, and nobody can spend it.
#[test]
#[ignore = "needs Monero's own programs on this computer: see the file's header"]
fn locked_money_shows_and_cannot_be_spent() {
    let chain = Chain::new("lock");
    let (b, s, k) = (chain.wallet(), chain.wallet(), chain.wallet());
    chain.pay(&shared(&[&b, &s, &k]), XMR, 1_000_000);
    assert_eq!(s.holds(), XMR);
    let shown = s.ask("get_transfers", json!({"in": true})).unwrap()["in"][0].clone();
    assert!(shown["unlock_time"] == 1_000_000 && shown["locked"] == true, "the wallet says so when it is asked: {shown}");
    assert!(settle(&chain, &b, &s).unwrap_err().contains("No unlocked balance"));
}

/// Row 6. With one payment in, a second signature pays nobody twice: both spend the same money, and the chain takes one of them.
/// With two in, it can.
#[test]
#[ignore = "needs Monero's own programs on this computer: see the file's header"]
fn one_payment_in_cannot_be_paid_out_twice() {
    let chain = Chain::new("twice");
    let (b, s, k) = (chain.wallet(), chain.wallet(), chain.wallet());
    let address = shared(&[&b, &s, &k]);
    let to = chain.bank().address();
    let signed_twice = || {
        [(), ()].map(|()| {
            exchange(&b, &s).unwrap();
            let part = json!({"destinations": [{"amount": XMR / 2, "address": to}]});
            let payment = b.text("transfer", part, "multisig_txset");
            s.sign(&payment).unwrap()
        })
    };
    chain.pay(&address, XMR, 0);
    let [first, second] = signed_twice();
    s.send(&first).unwrap();
    assert!(s.send(&second).is_err());
    chain.mine(10);
    assert_eq!(settle(&chain, &b, &s).map(|n| n < XMR), Ok(true), "what was left");
}

/// Row 8. One key alone pays nobody, and two copies of it are still one key: a mediator and their deputy.
#[test]
#[ignore = "needs Monero's own programs on this computer: see the file's header"]
fn one_key_alone_pays_nobody_and_a_copy_of_it_is_the_same_key() {
    let chain = Chain::new("alone");
    let (b, s, k) = (chain.wallet(), chain.wallet(), chain.wallet());
    chain.pay(&shared(&[&b, &s, &k]), XMR, 0);
    let deputy = chain.copy_of(&k);
    assert!(settle(&chain, &k, &deputy).is_err());
    exchange(&k, &s).unwrap();
    let payment = k.propose(&chain.bank().address()).unwrap();
    assert!(k.send(&payment).unwrap_err().contains("Not enough signers"));
    assert!(k.sign(&payment).unwrap_err().contains("already signed"));
    assert_eq!(settle(&chain, &deputy, &b), Ok(XMR), "the deputy with either of the other two");
}

/// §41.1. A site that puts its own messages in place of the others' gives the buyer another address, and the mediator's signature on the
/// true one, made with a key the buyer already knows, is what shows it.
#[test]
#[ignore = "needs Monero's own programs on this computer: see the file's header"]
fn a_site_that_swaps_the_messages_is_shown_by_the_mediators_signature() {
    let chain = Chain::new("swap");
    let (b, s, k) = (chain.wallet(), chain.wallet(), chain.wallet());
    let (site1, site2, site3) = (chain.wallet(), chain.wallet(), chain.wallet());
    let shown = shared(&[&b, &site1, &site2]);
    let real = shared(&[&site3, &s, &k]);
    assert_ne!(shown, real);
    let known = chain.wallet();
    let signature = known.text("sign", json!({"data": format!("order 7 {real}")}), "signature");
    let good = |address: &str| {
        let asked = json!({"data": format!("order 7 {address}"), "address": known.address(), "signature": signature});
        b.ask("verify", asked).unwrap()["good"] == true
    };
    assert!(good(&real) && !good(&shown));
}
