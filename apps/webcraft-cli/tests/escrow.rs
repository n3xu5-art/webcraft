//! `webcraft-cli escrow` (WC-40f): three people's folders and Monero's own programs on a private chain. The tests that need those programs are
//! run by hand: `cargo test -p webcraft-cli --test escrow -- --ignored`, with `monerod` and `monero-wallet-rpc` on the path.
#![cfg(unix)]

#[path = "../../../crates/serve/tests/common/monero.rs"]
#[allow(dead_code)]
mod monero;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use monero::{Chain, XMR};
use serde_json::json;

fn cli(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_webcraft-cli")).arg("escrow").args(args).output().expect("runs")
}

fn said(output: &Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr))
}

/// Three people with a folder each, and the chain they are on.
struct Three {
    chain: Chain,
    home: PathBuf,
}

impl Three {
    fn begin(name: &str) -> Three {
        Three::begin_with(name, &[])
    }

    fn begin_with(name: &str, more: &[&str]) -> Three {
        let chain = Chain::new(&format!("cli-{name}"));
        let home = chain.folder();
        let three = Three { chain, home };
        for who in ["buyer", "seller", "mediator"] {
            let node = format!("127.0.0.1:{}", three.chain.port);
            let folder = three.folder(who);
            let begun = said(&cli(&[&["start", &folder, "--network", "private", "--node", &node], more].concat()));
            assert_eq!(begun.contains("Step 1 of 4") && begun.contains("MultisigxV"), !more.is_empty(), "{begun}");
            assert_eq!(begun.contains("Leave your key") && three.left(who).starts_with("WebcraftKey"), more.is_empty(), "{begun}");
        }
        three
    }

    fn folder(&self, who: &str) -> String {
        self.home.join(who).display().to_string()
    }

    /// What `who` was told to leave last.
    fn left(&self, who: &str) -> String {
        fs::read_to_string(self.home.join(who).join("to-leave.txt")).expect("something to leave")
    }

    /// The order's page as a person would copy it: these texts, and words around them.
    fn page(&self, texts: &[String]) -> String {
        let file = self.home.join("page.txt");
        let cards: Vec<String> = texts.iter().map(|t| format!("By someone\n{t}\nLeave it\n")).collect();
        fs::write(&file, format!("Oak spoon\nReady to pay\n{}", cards.join("\n"))).expect("written");
        file.display().to_string()
    }

    fn everyones(&self) -> String {
        self.page(&["buyer", "seller", "mediator"].map(|w| self.left(w)))
    }

    fn ask(&self, who: &str, what: &str, more: &[&str]) -> Result<String, String> {
        let folder = self.folder(who);
        let args: Vec<&str> = [what, &folder].into_iter().chain(more.iter().copied()).collect();
        let output = cli(&args);
        if output.status.success() { Ok(said(&output)) } else { Err(said(&output)) }
    }

    /// The next step of all three, from what all three left.
    fn go_on(&self) {
        let page = self.everyones();
        for who in ["buyer", "seller", "mediator"] {
            self.ask(who, "next", &[&page]).expect("the next step");
        }
    }

    /// The keys, all four steps, and the address that all three have.
    fn shared(name: &str) -> (Three, String) {
        let three = Three::begin(name);
        for _ in 0..4 {
            three.go_on();
        }
        let address = three.address("buyer");
        assert!(three.address("seller") == address && three.address("mediator") == address);
        (three, address)
    }

    fn address(&self, who: &str) -> String {
        fs::read_to_string(self.home.join(who).join("keep/address.txt")).expect("finished")
    }

    /// The two who sign leave what their wallets export, and the first makes the payment.
    fn proposed(&self, one: &str, other: &str, to: &[&str]) -> String {
        for who in [one, other] {
            self.ask(who, "export", &[]).expect("an export");
        }
        let exports = [self.left(one), self.left(other)];
        let to: Vec<&str> = to.iter().flat_map(|t| ["--to", *t]).collect();
        let made = self.ask(one, "pay", &[&[self.page(&exports).as_str()], &to[..]].concat()).expect("a payment");
        assert!(made.contains("nothing is paid yet"), "{made}");
        self.page(&[exports[0].clone(), exports[1].clone(), self.left(one)])
    }
}

#[test]
fn without_moneros_program_it_says_so_and_leaves_nothing_behind() {
    let folder = std::env::temp_dir().join(format!("webcraft-escrow-none-{}", std::process::id()));
    let run = |args: &[&str]| Command::new(env!("CARGO_BIN_EXE_webcraft-cli")).env("PATH", "").arg("escrow").args(args).output().expect("runs");
    let place = folder.display().to_string();
    let output = run(&["start", &place]);
    assert!(!output.status.success() && said(&output).contains("could not start gpg") && !folder.exists(), "{}", said(&output));
    let output = run(&["start", &place, "--by-hand"]);
    assert!(!output.status.success() && said(&output).contains("monero-wallet-rpc, which comes with Monero's own"), "{}", said(&output));
    assert!(!folder.exists());
    // The real network has no name here, and a private chain is one that a node on this machine says is private.
    assert!(!run(&["start", &place, "--network", "mainnet"]).status.success());
    let far = run(&["start", &place, "--by-hand", "--network", "private", "--node", "192.0.2.1:18081"]);
    assert!(said(&far).contains("isn't a private test chain on this machine") && !folder.exists(), "{}", said(&far));
    assert!(said(&run(&["show", &place])).contains("isn't an order's folder"));
}

#[test]
#[ignore = "needs monerod and monero-wallet-rpc"]
fn an_order_goes_from_three_folders_to_the_seller_and_no_step_can_be_spoiled() {
    let three = Three::begin("order");
    // The keys first. Nothing of the first message is in what the marketplace carries, and all of it fits what its page takes.
    let keys = [three.left("buyer"), three.left("seller"), three.left("mediator")];
    let why = three.ask("buyer", "next", &[&three.page(&keys[..2])]).expect_err("one is missing");
    assert!(why.contains("the key of each of the other two"), "{why}");
    three.go_on();
    for who in ["buyer", "seller", "mediator"] {
        let (key, sealed) = (&keys[0], three.left(who));
        assert!(sealed.starts_with("WebcraftSealed") && [key.len(), sealed.len()].iter().all(|n| (100..=4000).contains(n)), "{}", sealed.len());
        assert!(sealed.chars().chain(key.chars()).all(|c| c.is_ascii_alphanumeric() || "+/=".contains(c)));
        assert!(fs::read_to_string(three.home.join(who).join("step-1/message.txt")).expect("its own").starts_with("MultisigxV"));
    }
    let begun = [three.left("buyer"), three.left("seller"), three.left("mediator")];
    // Too few messages, or a broken one: the step before is still there, and the right ones do.
    let middle = begun[2].len() / 2;
    let broken = format!("{}QUJD{}", &begun[2][..middle], &begun[2][middle + 4..]);
    for texts in [&begun[..2], &[begun[0].clone(), begun[1].clone(), broken]] {
        let why = three.ask("buyer", "next", &[&three.page(texts)]).expect_err("not that");
        assert!(why.contains("step 1 needs one message") || why.contains("can't be opened"), "{why}");
    }
    fs::create_dir_all(three.home.join("buyer/making")).expect("left by a machine that stopped");
    for step in 2..=4 {
        if step == 3 {
            let old = ["seller", "mediator"].map(|w| fs::read_to_string(three.home.join(w).join("step-1/message.txt")).expect("theirs"));
            let why = three.ask("buyer", "next", &[&three.page(&old)]).expect_err("those of the step before");
            assert!(why.contains("Nothing was changed"), "{why}");
        }
        let page = three.everyones();
        for who in ["buyer", "seller", "mediator"] {
            let on = three.ask(who, "next", &[&page]).expect("the next step");
            let address = on.contains("The order's address:");
            assert_eq!(address, step == 4, "no address before the wallet is finished: {on}");
            assert!(three.ask(who, "export", &[]).is_err());
        }
    }
    let address = three.address("buyer");
    assert!(three.address("seller") == address && three.address("mediator") == address && !address.contains("1111111111"));

    // The buyer looks at the mediator's signature first, and one on another address isn't good.
    let (usual, other) = (three.chain.wallet(), three.chain.wallet());
    let signed = |who: &str| fs::read_to_string(three.home.join(who).join("to-sign.txt")).expect("something to sign");
    assert!(signed("mediator") == signed("buyer") && signed("buyer").starts_with(&address));
    let signature = usual.text("sign", json!({"data": signed("mediator")}), "signature");
    let good = three.ask("buyer", "check", &["--signer", &usual.address(), "--signature", &signature]).expect("good");
    assert!(good.contains("signed this order's address"), "{good}");
    let wrong = usual.text("sign", json!({"data": address}), "signature");
    for (signer, signature) in [(usual.address(), wrong), (other.address(), signature)] {
        let why = three.ask("buyer", "check", &["--signer", &signer, "--signature", &signature]).expect_err("not good");
        assert!(why.contains("Don't pay"), "{why}");
    }

    three.chain.pay(&address, XMR, 0);
    assert!(three.ask("seller", "show", &[]).expect("shown").contains("All 1 of it can be paid out"));
    let seller = three.chain.wallet();
    let page = three.proposed("buyer", "seller", &[&seller.address()]);

    // The seller sees where it goes before signing, and a word that isn't what they said stops it.
    let looked = three.ask("seller", "sign", &[&page]).expect("told");
    assert!(looked.contains(&seller.address()) && looked.contains("Nothing was signed"), "{looked}");
    let why = three.ask("seller", "sign", &[&page, "--to", &other.address()]).expect_err("someone else's");
    assert!(why.contains("not signed: it pays 0 to"), "{why}");
    let paid = three.ask("seller", "sign", &[&page, "--to", &seller.address()]).expect("signed");
    assert!(paid.contains("Signed and sent"), "{paid}");
    three.chain.mine(10);
    assert!(seller.holds() > XMR / 100 * 99);

    // Nobody can be brought to sign twice, and the folder says that it is done.
    let twice = three.ask("seller", "sign", &[&page, "--to", &seller.address()]).expect_err("once is enough");
    assert!(twice.contains("signed this order's payment already"), "{twice}");
    assert!(three.ask("seller", "export", &["--again"]).is_err());
    assert!(three.ask("seller", "show", &[]).expect("shown").contains("You signed its payment and sent it"));
}

#[test]
#[ignore = "needs monerod and monero-wallet-rpc"]
fn a_folder_on_another_computer_and_a_mediator_give_a_buyer_their_money_back() {
    let (three, address) = Three::shared("back");
    three.chain.pay(&address, 2 * XMR, 0);
    // The buyer's machine is gone, and the copy they put elsewhere is all there is. The seller is never heard from.
    let copied = Command::new("cp").args(["-r", &three.folder("buyer"), &three.folder("copy")]).status().expect("copied");
    assert!(copied.success());
    fs::remove_dir_all(three.home.join("buyer")).expect("gone");
    fs::remove_dir_all(three.home.join("seller")).expect("gone");
    let buyer = three.chain.wallet();
    let page = three.proposed("mediator", "copy", &[&buyer.address()]);

    // The mediator's wallet writes a new export, so the payment made with the old one is stale. Both begin again, and it goes through.
    three.ask("copy", "export", &["--again"]).expect("a new one");
    let stale = three.ask("copy", "sign", &[&page, "--to", &buyer.address()]).expect_err("stale");
    assert!(stale.contains("Monero's wallet says"), "{stale}");
    for who in ["mediator", "copy"] {
        three.ask(who, "export", &["--again"]).expect("a new one");
    }
    let page = three.proposed("mediator", "copy", &[&buyer.address()]);
    three.ask("copy", "sign", &[&page, "--to", &buyer.address()]).expect("signed");
    three.chain.mine(10);
    assert!(buyer.holds() > 2 * XMR / 100 * 99);
}

#[test]
#[ignore = "needs monerod and monero-wallet-rpc"]
fn locked_money_is_not_in_and_a_mediator_can_share_it_out_when_it_is() {
    // One of these could be typing into the command-line wallet, so nothing is sealed, and only the address is signed.
    let three = Three::begin_with("share", &["--by-hand"]);
    for _ in 1..4 {
        three.go_on();
    }
    let address = three.address("seller");
    assert_eq!(fs::read_to_string(three.home.join("seller/to-sign.txt")).expect("something to sign"), address);
    assert!(three.ask("seller", "export", &[]).expect_err("nothing yet").contains("There is no money in it yet"));
    let height = monero::call(three.chain.port, "get_info", json!({})).expect("a height")["height"].as_u64().expect("a number");
    three.chain.pay(&address, XMR, height + 30);
    let shown = three.ask("seller", "show", &[]).expect("shown");
    assert!(shown.contains("Don't say that it is in"), "{shown}");
    assert!(three.ask("seller", "export", &[]).is_err());
    three.chain.mine(40);
    let (buyer, seller) = (three.chain.wallet(), three.chain.wallet());
    let shares = [format!("{}=60", buyer.address()), format!("{}=40", seller.address())];
    let page = three.proposed("mediator", "seller", &[&shares[0], &shares[1]]);
    let other = [format!("{}=40", buyer.address()), format!("{}=60", seller.address())];
    assert!(three.ask("seller", "sign", &[&page, "--to", &other[0], "--to", &other[1]]).is_err());
    three.ask("seller", "sign", &[&page, "--to", &shares[0], "--to", &shares[1]]).expect("signed");
    three.chain.mine(10);
    let (sixty, forty) = (buyer.holds(), seller.holds());
    assert!(sixty > XMR / 100 * 59 && sixty <= XMR / 100 * 60 && forty > XMR / 100 * 39 && forty <= XMR / 100 * 40);
}

/// A marketplace that puts a key of its own in the seller's place can read the buyer's first message, and pass it on sealed anew. The wallet
/// is made as if nothing happened. The seller's signature gives it away before anything is paid.
#[test]
#[ignore = "needs monerod and monero-wallet-rpc"]
fn a_marketplace_that_swaps_a_key_is_shown_by_the_signature() {
    use base64::Engine as _;
    let base64 = base64::engine::general_purpose::STANDARD;
    let text = |word: &str, kind: &str| String::from_utf8(base64.decode(word.strip_prefix(kind).expect("its kind")).expect("base64")).expect("text");
    let three = Three::begin("swap");
    let (pass, now) = ("a marketplace's own words", chrono::Utc::now().timestamp());
    let own = webcraft_offline::make_key("market", pass).expect("a key");
    let [buyer, seller, mediator] = ["buyer", "seller", "mediator"].map(|w| three.left(w));
    let shown = three.page(&[buyer.clone(), format!("WebcraftKey{}", base64.encode(&own.public)), mediator.clone()]);
    three.ask("buyer", "next", &[&shown]).expect("sealed to the wrong one");
    let page = three.page(&[buyer.clone(), seller.clone(), mediator.clone()]);
    for who in ["seller", "mediator"] {
        three.ask(who, "next", &[&page]).expect("sealed");
    }
    let secret = webcraft_offline::read_secret(&own.secret, pass).expect("its key");
    let read = webcraft_offline::open(&secret, pass, text(&three.left("buyer"), "WebcraftSealed").as_bytes()).expect("the marketplace reads it");
    assert!(read.starts_with("MultisigxV"));
    let right = format!("{}\n{}", text(&seller, "WebcraftKey"), text(&mediator, "WebcraftKey"));
    let anew = webcraft_seal::Recipients::parse(right.as_bytes()).expect("keys").seal(&read, now).expect("sealed");
    let sealed = ["buyer", "seller", "mediator"].map(|w| three.left(w));
    let as_left = three.page(&sealed);
    three.ask("buyer", "next", &[&as_left]).expect("the first step");
    let passed_on = three.page(&[format!("WebcraftSealed{}", base64.encode(anew)), sealed[1].clone(), sealed[2].clone()]);
    for who in ["seller", "mediator"] {
        three.ask(who, "next", &[&passed_on]).expect("the first step");
    }
    three.go_on();
    three.go_on();
    assert_eq!(three.address("buyer"), three.address("seller"), "nobody could tell by the address");
    let usual = three.chain.wallet();
    let sign = |who: &str| {
        let text = fs::read_to_string(three.home.join(who).join("to-sign.txt")).expect("something to sign");
        usual.text("sign", json!({"data": text}), "signature")
    };
    let check = |signature: &str| three.ask("buyer", "check", &["--signer", &usual.address(), "--signature", signature]);
    assert!(check(&sign("seller")).expect_err("another key").contains("or a key on the way"));
    assert!(check(&sign("mediator")).is_err() && check(&sign("buyer")).is_ok());
}

/// The folder holds nothing that another person of the same machine can read.
#[test]
#[ignore = "needs monerod and monero-wallet-rpc"]
fn an_orders_folder_is_its_owners_alone() {
    use std::os::unix::fs::PermissionsExt;
    let three = Three::begin("mode");
    let mode = |path: &Path| fs::metadata(path).expect("there").permissions().mode() & 0o077;
    let folder = three.home.join("buyer");
    assert_eq!((mode(&folder), mode(&folder.join("order.json")), mode(&folder.join("step-1"))), (0, 0, 0));
    assert!(!folder.join("work/settings").exists());
}
