//! Monero's own node on a private chain that nobody else is on, and a wallet program of its own for each person. No real money, and nothing
//! leaves this computer.

use std::fs::{self, File};
use std::io::Write;
use std::net::TcpListener;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use serde_json::{Value, json};

pub const XMR: u64 = 1_000_000_000_000;
pub type Answer = Result<Value, String>;

pub fn free_port() -> u16 {
    TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port()
}

pub fn call(port: u16, method: &str, params: Value) -> Answer {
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
pub struct Running(Child);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

pub fn run(program: &str, log: PathBuf, port: u16, first: &str, args: &[String]) -> Running {
    // It starts in the test's own folder, so what it writes without being told where can't land among the sources.
    let home = log.parent().unwrap().to_owned();
    let out = File::create(log).unwrap();
    let child = Command::new(program).current_dir(home).args(args).stdin(Stdio::null()).stderr(out.try_clone().unwrap()).stdout(out).spawn();
    let running = Running(child.unwrap_or_else(|e| panic!("{program}: {e}")));
    for _ in 0..150 {
        if call(port, first, json!({})).is_ok() {
            return running;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    panic!("{program} didn't answer");
}

pub struct Chain {
    dir: PathBuf,
    pub port: u16,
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
    pub fn new(tag: &str) -> Chain {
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

    pub fn bank(&self) -> &Wallet {
        self.bank.as_ref().unwrap()
    }

    pub fn mine(&self, blocks: u32) {
        call(self.port, "generateblocks", json!({"amount_of_blocks": blocks, "wallet_address": self.bank().address()})).unwrap();
    }

    pub fn pay(&self, address: &str, amount: u64, lock: u64) {
        self.bank().ask("refresh", json!({})).unwrap();
        let to = json!({"destinations": [{"amount": amount, "address": address}], "unlock_time": lock});
        self.bank().ask("transfer", to).unwrap();
        self.mine(10);
    }

    pub fn folder(&self) -> PathBuf {
        let dir = self.dir.join(format!("w{}", self.names.fetch_add(1, Ordering::Relaxed)));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    pub fn open(&self, dir: PathBuf, how: &str) -> Wallet {
        let port = free_port();
        let args = format!(
            "--rpc-bind-port {port} --disable-rpc-login --daemon-address 127.0.0.1:{} --trusted-daemon --log-level 0 \
             --allow-mismatched-daemon-version --wallet-dir {dir} --shared-ringdb-dir {dir}/ring --log-file {dir}/rpc.log",
            self.port,
            dir = dir.display()
        );
        let program = run("monero-wallet-rpc", dir.join("log"), port, "get_version", &words(&args));
        let wallet = Wallet { port, dir, _program: program };
        wallet.ask(how, json!({"filename": "w", "password": "p", "language": "English"})).unwrap();
        wallet
    }

    pub fn wallet(&self) -> Wallet {
        self.open(self.folder(), "create_wallet")
    }

    /// Someone who kept only the one file that a person is told to keep, on another computer.
    pub fn copy_of(&self, of: &Wallet) -> Wallet {
        let dir = self.folder();
        fs::copy(of.dir.join("w.keys"), dir.join("w.keys")).unwrap();
        self.open(dir, "open_wallet")
    }

    /// Someone who kept only the long code that the finished wallet gives.
    pub fn restored(&self, code: &str) -> Wallet {
        let dir = self.folder();
        let args = format!(
            "--generate-new-wallet {dir}/w --restore-multisig-wallet --password p --daemon-address 127.0.0.1:{} --trusted-daemon \
             --allow-mismatched-daemon-version --restore-height 0 --mnemonic-language English --log-file {dir}/cli.log \
             --shared-ringdb-dir {dir}/ring",
            self.port,
            dir = dir.display()
        );
        let mut cli = Command::new("monero-wallet-cli")
            .current_dir(&self.dir)
            .args(words(&args))
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        cli.stdin.take().unwrap().write_all(format!("Y\n{code}\n\nn\nn\nexit\n").as_bytes()).unwrap();
        cli.wait().unwrap();
        self.open(dir, "open_wallet")
    }
}

pub fn words(line: &str) -> Vec<String> {
    line.split_whitespace().map(str::to_owned).collect()
}

pub struct Wallet {
    port: u16,
    dir: PathBuf,
    _program: Running,
}

impl Wallet {
    pub fn ask(&self, method: &str, params: Value) -> Answer {
        call(self.port, method, params)
    }

    pub fn text(&self, method: &str, params: Value, field: &str) -> String {
        self.ask(method, params).unwrap()[field].as_str().unwrap().to_owned()
    }

    pub fn address(&self) -> String {
        self.text("get_address", json!({}), "address")
    }

    pub fn secret(&self) -> String {
        self.text("query_key", json!({"key_type": "mnemonic"}), "key")
    }

    pub fn ready(&self) -> bool {
        self.ask("is_multisig", json!({})).unwrap()["ready"] == true
    }

    pub fn holds(&self) -> u64 {
        self.ask("refresh", json!({})).unwrap();
        self.ask("get_balance", json!({})).unwrap()["balance"].as_u64().unwrap()
    }

    /// A payment of everything to `to`, with this wallet's signature and nobody else's yet.
    pub fn propose(&self, to: &str) -> Result<String, String> {
        self.ask("sweep_all", json!({"address": to})).map(|a| a["multisig_txset"].as_str().unwrap().to_owned())
    }

    pub fn sign(&self, payment: &str) -> Result<String, String> {
        self.ask("sign_multisig", json!({"tx_data_hex": payment})).map(|a| a["tx_data_hex"].as_str().unwrap().to_owned())
    }

    pub fn send(&self, payment: &str) -> Answer {
        self.ask("submit_multisig", json!({"tx_data_hex": payment}))
    }
}

/// What everybody but `me` wrote.
pub fn others(all: &[String], me: usize) -> Vec<&String> {
    all.iter().enumerate().filter(|(i, _)| *i != me).map(|(_, m)| m).collect()
}

/// The three rounds of messages, with `after` called after each.
pub fn rounds(three: &[&Wallet; 3], mut after: impl FnMut(usize)) {
    let mut said: Vec<String> =
        three.iter().map(|w| w.text("prepare_multisig", json!({"enable_multisig_experimental": true}), "multisig_info")).collect();
    for (round, method) in ["make_multisig", "exchange_multisig_keys", "exchange_multisig_keys"].into_iter().enumerate() {
        said = (0..3)
            .map(|i| three[i].text(method, json!({"multisig_info": others(&said, i), "threshold": 2, "password": "p"}), "multisig_info"))
            .collect();
        after(round);
    }
}

pub fn shared(three: &[&Wallet; 3]) -> String {
    rounds(three, |_| ());
    assert!(three.iter().all(|w| w.ready()));
    let address = three[0].address();
    assert!(three.iter().all(|w| w.address() == address));
    address
}

/// The exchange that comes before each payment, between the two who will sign it.
pub fn exchange(a: &Wallet, b: &Wallet) -> Result<(), String> {
    let said = [a, b].map(|w| {
        w.ask("refresh", json!({})).unwrap();
        w.text("export_multisig_info", json!({}), "info")
    });
    a.ask("import_multisig_info", json!({"info": [said[1]]}))?;
    b.ask("import_multisig_info", json!({"info": [said[0]]}))?;
    Ok(())
}

pub fn settle(chain: &Chain, a: &Wallet, b: &Wallet) -> Result<u64, String> {
    exchange(a, b)?;
    let payment = a.propose(&chain.bank().address())?;
    let said = b.ask("describe_transfer", json!({"multisig_txset": payment}))?;
    b.send(&b.sign(&payment)?)?;
    chain.mine(1);
    Ok(said["summary"]["amount_in"].as_u64().unwrap())
}
