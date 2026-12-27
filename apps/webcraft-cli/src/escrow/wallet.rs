//! Monero's own wallet program (`monero-wallet-rpc`), started for one command and stopped after it. Every key, signature and rule is its
//! own; this only asks. It listens on this machine alone, on a port nobody knows beforehand, and answers only to a name and password made up
//! for the occasion, since a page open in a browser can reach a port of this machine too.

use std::fs::File;
use std::net::{Ipv4Addr, TcpListener};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use md5::{Digest as _, Md5};
use serde_json::{Value, json};

use super::{Network, Order, write_private};

const PROGRAM: &str = "monero-wallet-rpc";
/// How long it may take to begin to answer, and then to answer: the first look through a chain is slow.
const START: Duration = Duration::from_secs(60);
const ANSWER: Duration = Duration::from_secs(60 * 60);
/// The one wallet in each folder.
pub const FILE: &str = "wallet";

pub struct Wallet {
    child: Child,
    port: u16,
    password: String,
    agent: ureq::Agent,
}

impl Drop for Wallet {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// 32 characters that nobody can guess.
pub fn random() -> Result<String, String> {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).map_err(|_| "this machine gave no random numbers".to_owned())?;
    Ok(hex(&bytes))
}

fn md5(text: &str) -> String {
    hex(&Md5::digest(text.as_bytes()))
}

/// The answer to an HTTP Digest challenge (RFC 7616), which is all that the program takes.
fn digest(challenge: &str, password: &str, cnonce: &str) -> Option<String> {
    let part = |name: &str| challenge.split_once(&format!("{name}=\""))?.1.split('"').next();
    let (realm, nonce) = (part("realm")?, part("nonce")?);
    let who = md5(&format!("webcraft:{realm}:{password}"));
    let response = md5(&format!("{who}:{nonce}:00000001:{cnonce}:auth:{}", md5("POST:/json_rpc")));
    Some(format!(
        "Digest username=\"webcraft\", realm=\"{realm}\", nonce=\"{nonce}\", uri=\"/json_rpc\", algorithm=MD5, qop=auth, nc=00000001, cnonce=\"{cnonce}\", response=\"{response}\""
    ))
}

/// What a Monero program's JSON answer holds, or its own words for why not.
fn result(text: &str) -> Result<Value, String> {
    let mut answer: Value = serde_json::from_str(text).map_err(|_| "Monero's program gave an answer that can't be read".to_owned())?;
    match answer.get("error") {
        Some(e) => Err(e.get("message").and_then(Value::as_str).unwrap_or("no reason given").to_owned()),
        None => Ok(answer.get_mut("result").map(Value::take).unwrap_or_default()),
    }
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder().timeout_global(Some(ANSWER)).proxy(None).http_status_as_error(false).build().into()
}

fn question(method: &str, params: &Value) -> String {
    json!({"jsonrpc": "2.0", "id": "0", "method": method, "params": params}).to_string()
}

/// A private chain writes its addresses as the real one does, so it is only taken when a node on this machine says that it is one.
fn is_private(node: &str) -> Result<(), String> {
    let here = node.parse::<std::net::SocketAddr>().is_ok_and(|a| a.ip().is_loopback());
    let asked = || -> Option<Value> {
        let mut answer = agent().post(format!("http://{node}/json_rpc")).send(question("get_info", &json!({}))).ok()?;
        result(&answer.body_mut().read_to_string().ok()?).ok()
    };
    if here && asked().is_some_and(|i| i.get("nettype").and_then(Value::as_str) == Some("fakechain")) {
        return Ok(());
    }
    Err(format!("{node} isn't a private test chain on this machine"))
}

impl Wallet {
    /// Starts the program on the wallet in `dir`: `open_wallet` for one that is there, `create_wallet` for a new one.
    pub fn start(order: &Order, dir: &Path, how: &str) -> Result<Wallet, String> {
        if order.network == Network::Private {
            is_private(&order.node)?;
        }
        let port = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).and_then(|l| l.local_addr()).map_err(|e| format!("no free port: {e}"))?.port();
        let password = random()?;
        // Its settings are in a file only this person can read, since anyone on the machine can read a program's command line.
        let work = order.folder.join("work");
        std::fs::create_dir_all(&work).map_err(|e| format!("could not write in {}: {e}", work.display()))?;
        let settings = work.join("settings");
        write_private(&settings, &format!("rpc-login=webcraft:{password}\n"))?;
        let mut command = Command::new(PROGRAM);
        match order.network {
            Network::Stagenet => _ = command.arg("--stagenet"),
            Network::Testnet => _ = command.arg("--testnet"),
            Network::Private => _ = command.arg("--allow-mismatched-daemon-version"),
        }
        let path = |flag: &str, value: PathBuf| [flag.into(), value.into_os_string()];
        let out = File::create(work.join("output.log")).map_err(|e| format!("could not write in {}: {e}", work.display()))?;
        let child = command
            .current_dir(&work)
            .args(["--rpc-bind-ip", "127.0.0.1", "--rpc-bind-port", &port.to_string(), "--daemon-address", &order.node, "--log-level", "0"])
            .args(path("--config-file", settings.clone()))
            .args(path("--wallet-dir", dir.to_owned()))
            .args(path("--shared-ringdb-dir", work.join("ring")))
            .args(path("--log-file", work.join("wallet.log")))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(out)
            .spawn()
            .map_err(|e| format!("could not start {PROGRAM}, which comes with Monero's own command-line wallet: {e}"))?;
        let mut wallet = Wallet { child, port, password, agent: agent() };
        let begun = Instant::now();
        while let Err(why) = wallet.ask("get_version", json!({})) {
            let stopped = !matches!(wallet.child.try_wait(), Ok(None));
            if stopped || begun.elapsed() > START {
                return Err(format!("{PROGRAM} didn't answer ({why}): see output.log and wallet.log in {}", work.display()));
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        let _ = std::fs::remove_file(settings);
        wallet.ask(how, json!({"filename": FILE, "password": order.password, "language": "English"})).map_err(|e| format!("the wallet: {e}"))?;
        Ok(wallet)
    }

    pub fn ask(&self, method: &str, params: Value) -> Result<Value, String> {
        let body = question(method, &params);
        let to = format!("http://127.0.0.1:{}/json_rpc", self.port);
        let failed = |e: ureq::Error| format!("no answer: {e}");
        let mut first = self.agent.post(&to).send(&body).map_err(failed)?;
        // A challenge counts only on the connection it came on, which is kept for the next request once this answer is read to its end.
        let _ = first.body_mut().read_to_string();
        let challenges = first.headers().get_all("www-authenticate").iter().filter_map(|v| v.to_str().ok()).find(|c| c.contains("algorithm=MD5,"));
        let login = challenges.and_then(|c| digest(c, &self.password, &random().ok()?)).ok_or("something else answered in the wallet's place")?;
        let mut answer = self.agent.post(&to).header("Authorization", login).send(&body).map_err(failed)?;
        let text = answer.body_mut().with_config().limit(64 * 1024 * 1024).read_to_string().map_err(failed)?;
        result(&text).map_err(|e| format!("Monero's wallet says: {e}"))
    }

    pub fn text(&self, method: &str, params: Value, field: &str) -> Result<String, String> {
        let answer = self.ask(method, params)?;
        answer.get(field).and_then(Value::as_str).map(str::to_owned).ok_or_else(|| format!("Monero's wallet gave no {field}"))
    }

    pub fn address(&self) -> Result<String, String> {
        self.text("get_address", json!({}), "address")
    }

    /// Writes the wallet to its files and stops.
    pub fn close(self) -> Result<(), String> {
        self.ask("close_wallet", json!({})).map(drop)
    }
}

#[cfg(test)]
mod tests {
    use super::digest;

    /// Worked out apart from this code, with Python's hashlib.
    #[test]
    fn a_challenge_is_answered_as_the_standard_says() {
        let said =
            digest("Digest qop=\"auth\",algorithm=MD5,realm=\"monero-rpc\",nonce=\"abc/==\",stale=false", "pw", "0a4f113b").expect("an answer");
        assert!(said.contains("nonce=\"abc/==\"") && said.contains("response=\"8b3c5df03efb10e4d3f3a364dfa28565\""), "{said}");
        assert!(digest("Basic realm=\"x\"", "pw", "0").is_none());
    }
}
