//! The sidecar's core (WC-37a, `docs/design.md` §28): what is done with a parcel on the offline machine. The window is WC-37b; this is all
//! it does, so that it can be tested without one.
//!
//! - **Keys** ([`make_key`]): version 4, Ed25519 to certify and sign, with a Curve25519 subkey to encrypt to, each part protected with its own
//!   passphrase (AES-256 with an iterated and salted SHA-256, which GnuPG 2.4 reads; §28.4). Not post-quantum (§27.5).
//! - **Opening** ([`open`]): what `serve` sealed, and what GnuPG wrote, which it compresses.
//! - **Writing `out/`** ([`send_back`]): only a file the parcel's table names for a need it holds, and never one that holds a secret key.
//! - **Tips** ([`open_tips`], WC-37c): opened here and shown; saved, when the person chooses, as plain files outside the parcel only
//!   ([`save_tip`]); and at most the ids of those marked read go back ([`send_read`]).
//!
//! **There is no network code here, and none may come:** CI checks this crate's dependencies. Every call into rPGP is guarded, so a panic
//! there is an error here.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

use std::io::BufReader;
use std::path::Path;

use pgp::composed::{
    ArmorOptions, Deserializable, EncryptionCaps, KeyType, Message, SecretKeyParamsBuilder, SignedPublicKey, SignedSecretKey, SubkeyParamsBuilder,
};
use pgp::crypto::ecc_curve::ECCCurve;
use pgp::crypto::hash::HashAlgorithm;
use pgp::crypto::sym::SymmetricKeyAlgorithm;
use pgp::types::CompressionAlgorithm;
use pgp::types::{KeyDetails, KeyVersion, Password};
use rand08::rngs::OsRng;
mod import;
pub use import::{import_key, public_of};

use webcraft_parcel::{
    MAX_FILE, Manifest, NOT_OPENED, Need, OPENED, Returned, answer_ok, read_ids, real_folder, returns, test_file, test_value, tip_file, write_new,
};

/// The fewest characters of a passphrase.
pub const MIN_PASSPHRASE: usize = 12;
/// The most bytes of a message opened, and of what it says once opened: a message can say far more than it is long, when it is compressed.
const MAX_MESSAGE: usize = 8 * 1024 * 1024;
const MAX_OPENED: u64 = 16 * 1024 * 1024;
/// The most bytes of one opened tip. A form takes far less (`serve` bounds what it reads); a tip that opens to more was made to fill memory.
const MAX_TIP_OPENED: u64 = 1024 * 1024;

fn guard<T>(f: impl FnOnce() -> T) -> Option<T> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).ok()
}

/// A key made here: its secret part, armoured and passphrase-protected, its public part, and its fingerprint.
pub struct Made {
    pub secret: String,
    pub public: String,
    pub fingerprint: String,
}

impl std::fmt::Debug for Made {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Made").field("fingerprint", &self.fingerprint).finish_non_exhaustive()
    }
}

/// Why something couldn't be done, in words that follow nothing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OfflineError(pub String);

impl std::fmt::Display for OfflineError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for OfflineError {}

fn fail<T>(why: impl Into<String>) -> Result<T, OfflineError> {
    Err(OfflineError(why.into()))
}

/// Makes a key named `label` (what the person calls it: no address is asked for), protected with `passphrase`.
pub fn make_key(label: &str, passphrase: &str) -> Result<Made, OfflineError> {
    if passphrase.chars().count() < MIN_PASSPHRASE {
        return fail(format!("A passphrase needs at least {MIN_PASSPHRASE} characters. Several words you'll remember are best."));
    }
    let label: String = label.chars().filter(|c| !c.is_control()).take(100).collect();
    if label.trim().is_empty() {
        return fail("The key needs a name, like \"Tips 2027\".");
    }
    let made = guard(|| {
        let mut sub = SubkeyParamsBuilder::default();
        sub.version(KeyVersion::V4).key_type(KeyType::ECDH(ECCCurve::Curve25519Legacy)).can_sign(false).can_encrypt(EncryptionCaps::All);
        let mut params = SecretKeyParamsBuilder::default();
        params.version(KeyVersion::V4).key_type(KeyType::Ed25519Legacy).can_certify(true).can_sign(true).primary_user_id(label);
        // What a sender should use, which GnuPG warns of when it isn't said: AES first, SHA-2, and compression it reads.
        params
            .preferred_symmetric_algorithms([SymmetricKeyAlgorithm::AES256, SymmetricKeyAlgorithm::AES128].into_iter().collect())
            .preferred_hash_algorithms([HashAlgorithm::Sha512, HashAlgorithm::Sha256].into_iter().collect())
            .preferred_compression_algorithms([CompressionAlgorithm::ZLIB, CompressionAlgorithm::ZIP].into_iter().collect());
        params.subkeys(vec![sub.build().ok()?]);
        let mut key = params.build().ok()?.generate(OsRng).ok()?;
        let password = Password::from(passphrase);
        key.primary_key.set_password(OsRng, &password).ok()?;
        for s in &mut key.secret_subkeys {
            s.key.set_password(OsRng, &password).ok()?;
        }
        let public = SignedPublicKey::from(key.clone());
        Some(Made {
            secret: key.to_armored_string(ArmorOptions::default()).ok()?,
            public: public.to_armored_string(ArmorOptions::default()).ok()?,
            fingerprint: hex(public.fingerprint().as_bytes()),
        })
    })
    .flatten();
    made.ok_or_else(|| OfflineError("The key couldn't be made.".to_owned()))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02X}")).collect()
}

/// A secret key read back, as the sidecar holds it.
pub struct Secret {
    key: SignedSecretKey,
    pub fingerprint: String,
}

impl std::fmt::Debug for Secret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Secret").field("fingerprint", &self.fingerprint).finish_non_exhaustive()
    }
}

/// Reads an armoured secret key (one the sidecar made, or one GnuPG exported) and checks that `passphrase` unlocks **every** part of it, so
/// that a spare is known to work before it is put away. craft-openpgp reads it first: exactly one key, and every secret part protected by a
/// passphrase that isn't empty.
pub fn read_secret(armoured: &str, passphrase: &str) -> Result<Secret, OfflineError> {
    let info = guard(|| craft_openpgp::secret::read(armoured.as_bytes())).and_then(Result::ok);
    let Some(info) = info else { return fail("That isn't one secret key that can be read: a file of several, or of a public key, isn't.") };
    if !info.protected {
        return fail("That key isn't protected by a passphrase, all of it. Protect it first: gpg --edit-key, then passwd.");
    }
    let key = guard(|| SignedSecretKey::from_armor_single(BufReader::new(armoured.as_bytes())).ok().map(|(k, _)| k))
        .flatten()
        .ok_or_else(|| OfflineError("That isn't a secret key that can be read.".to_owned()))?;
    let password = Password::from(passphrase);
    let unlocks = guard(|| {
        key.primary_key.unlock(&password, |_, _| Ok(())).is_ok_and(|r| r.is_ok())
            && key.secret_subkeys.iter().all(|s| s.key.unlock(&password, |_, _| Ok(())).is_ok_and(|r| r.is_ok()))
    })
    .unwrap_or(false);
    if !unlocks {
        return fail("The passphrase doesn't unlock all of that key.");
    }
    let fingerprint = hex(key.fingerprint().as_bytes());
    Ok(Secret { key, fingerprint })
}

/// Opens a sealed message with `secret`, whichever of its parts it was sealed to, and gives what it says.
pub fn open(secret: &Secret, passphrase: &str, sealed: &[u8]) -> Result<String, OfflineError> {
    opened(&secret.key, &Password::from(passphrase), sealed, MAX_OPENED)
}

/// Opens `sealed` with `key`, to at most `most` bytes of text. What it reads goes into a buffer wiped when it is let go, made large enough
/// up front (to a mebibyte) that growing it rarely leaves a copy behind; rPGP's own buffers are not wiped, so wiping is best effort.
fn opened(key: &SignedSecretKey, password: &Password, sealed: &[u8], most: u64) -> Result<String, OfflineError> {
    if sealed.len() > MAX_MESSAGE {
        return fail("That message is too large to open here.");
    }
    let opened = guard(|| {
        let (message, _) = Message::from_armor(BufReader::new(sealed)).ok()?;
        let message = message.decrypt(password, key).ok()?;
        let message = if message.is_compressed() { message.decompress().ok()? } else { message };
        let room = usize::try_from(most.saturating_add(1).min(MAX_TIP_OPENED + 1)).unwrap_or(0);
        let mut bytes = zeroize::Zeroizing::new(Vec::with_capacity(room));
        std::io::Read::read_to_end(&mut std::io::Read::take(message, most + 1), &mut bytes).ok()?;
        if bytes.len() as u64 > most {
            return Some(Err(()));
        }
        Some(String::from_utf8(std::mem::take(&mut *bytes)).map_err(|e| zeroize::Zeroize::zeroize(&mut e.into_bytes())))
    })
    .flatten();
    match opened {
        Some(Ok(text)) => Ok(text),
        Some(Err(())) => fail("That message says more than can be shown here, or isn't text."),
        None => fail("This key can't open that message: it was sealed to other keys, or it was changed."),
    }
}

/// Writes `bytes` as the file `file` of `out/`, only when the parcel's table lets a need of this parcel send it back, and never one that holds
/// a secret key.
pub fn send_back(parcel: &Path, need: &Need, file: &str, bytes: &[u8]) -> Result<(), OfflineError> {
    let manifest = Manifest::read(parcel).map_err(|e| OfflineError(format!("The parcel {e}.")))?;
    if !manifest.needs.contains(need) {
        return fail("The parcel doesn't ask for that.");
    }
    let Some((_, kind)) = returns(need).returns.into_iter().find(|(name, _)| name == file) else {
        return fail(format!("{file} isn't something this need sends back."));
    };
    if bytes.len() as u64 > MAX_FILE || guard(|| craft_openpgp::secret::holds_secret(bytes)).unwrap_or(true) {
        return fail("That holds a secret key, or is too large: it can't go back.");
    }
    match kind {
        Returned::PublicKeys => {
            if let Err(why) = webcraft_seal::Recipients::parse(bytes) {
                return fail(format!("Those keys can't be used where they are going: the file {why}."));
            }
        }
        Returned::CheckLines => {
            if !answer_ok(bytes) {
                return fail("A check's answer is only a line for each key, of what it did.");
            }
        }
        Returned::ReadIds => {
            let Need::OpenTips { tips, .. } = need else { return fail("That isn't a need to open tips.") };
            if read_ids(bytes, tips).is_none() {
                return fail("What goes back is only the ids of tips this parcel carried, each once, in the parcel's order.");
            }
        }
    }
    // Into a folder of its own, by a new file renamed into place: a link put there by whoever made the stick is never followed.
    let out = parcel.join("out");
    if !real_folder(&out) {
        return fail("The parcel's out/ isn't a folder of its own.");
    }
    let part = out.join(format!(".{file}.part"));
    if std::fs::symlink_metadata(&part).is_ok() {
        std::fs::remove_file(&part).map_err(|e| OfflineError(format!("It couldn't be written: {e}.")))?;
    }
    write_new(&part, bytes).map_err(|e| OfflineError(format!("It {e}.")))?;
    std::fs::rename(&part, out.join(file)).map_err(|e| OfflineError(format!("It couldn't be written: {e}.")))
}

/// `makeKeys`: sends back the public parts of `made` (the key in use and its spare), as one file.
pub fn make_keys(parcel: &Path, need: &Need, made: &[&Made]) -> Result<(), OfflineError> {
    let Need::MakeKeys { list } = need else { return fail("That isn't a need to make keys.") };
    if made.len() < 2 {
        return fail("Make a spare too: with one key, losing it loses everything sealed to it.");
    }
    let file: String = made.iter().map(|m| m.public.as_str()).collect::<Vec<_>>().join("\n");
    send_back(parcel, need, &format!("{list}.pub.asc"), file.as_bytes())
}

/// `checkKeys`: opens each of `keys`' own test, and sends back one line for each. A key's line carries the value its test held only when what
/// it opened is that test word for word: anything else put in a test's place (a sealed tip, say) is answered [`NOT_OPENED`], and nothing of
/// it goes back.
pub fn check_keys(parcel: &Path, need: &Need, keys: &[(&Secret, &str)]) -> Result<Vec<(String, bool)>, OfflineError> {
    let Need::CheckKeys { list, keys: asked } = need else { return fail("That isn't a check.") };
    let inbox = parcel.join("in");
    if !real_folder(parcel) || !real_folder(&inbox) {
        return fail("The parcel's in/ isn't a folder of its own.");
    }
    let mut lines = String::new();
    let mut said = Vec::new();
    for (secret, passphrase) in keys {
        // A key given twice is answered once.
        if said.iter().any(|(f, _): &(String, bool)| *f == secret.fingerprint) {
            continue;
        }
        let value = if asked.contains(&secret.fingerprint) {
            let sealed = webcraft_parcel::read_file(&inbox.join(test_file(list, &secret.fingerprint)), MAX_FILE)
                .map_err(|e| OfflineError(format!("The test message {e}.")))?;
            sealed.and_then(|sealed| open(secret, passphrase, &sealed).ok()).and_then(|text| test_value(&text, list, &secret.fingerprint))
        } else {
            None
        };
        match &value {
            Some(value) => lines.push_str(&format!("{} {OPENED} {value}\n", secret.fingerprint)),
            None => lines.push_str(&format!("{} {NOT_OPENED}\n", secret.fingerprint)),
        }
        said.push((secret.fingerprint.clone(), value.is_some()));
    }
    send_back(parcel, need, &format!("{list}.check.txt"), lines.as_bytes())?;
    Ok(said)
}

/// One tip of an `openTips` need, as it was opened here.
pub struct Tip {
    /// The row's id, which the online side gave.
    pub id: String,
    /// What it says, or why it couldn't be opened. Wiped from memory when the tip is let go.
    pub text: Result<String, OfflineError>,
}

impl Drop for Tip {
    fn drop(&mut self) {
        if let Ok(text) = &mut self.text {
            zeroize::Zeroize::zeroize(text);
        }
    }
}

impl std::fmt::Debug for Tip {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Never what a tip says: a log or a panic message must not carry it.
        f.debug_struct("Tip").field("id", &self.id).field("opened", &self.text.is_ok()).finish_non_exhaustive()
    }
}

/// `openTips`: opens each tip the need carries with whichever of `keys` it was sealed to, in the need's order. A tip whose file is missing,
/// isn't a plain file, or that no key opens is said, with why; the rest are opened. Nothing is written anywhere.
pub fn open_tips(parcel: &Path, need: &Need, keys: &[(&Secret, &str)]) -> Result<Vec<Tip>, OfflineError> {
    let Need::OpenTips { list, tips } = need else { return fail("That isn't a need to open tips.") };
    let manifest = Manifest::read(parcel).map_err(|e| OfflineError(format!("The parcel {e}.")))?;
    if !manifest.needs.contains(need) {
        return fail("The parcel doesn't ask for that.");
    }
    if keys.is_empty() {
        return fail("Unlock a key of the list first: the key in use, or the spare.");
    }
    let inbox = parcel.join("in");
    if !real_folder(&inbox) {
        return fail("The parcel's in/ isn't a folder of its own.");
    }
    // Each key's passphrase is worked through once, not once a tip: a key tuned to take a tenth of a second would otherwise take most of a
    // minute over 256 tips. The unlocked copies are wiped when they are let go (rPGP zeroizes secret parameters on drop).
    let unlocked: Vec<SignedSecretKey> = keys.iter().filter_map(|(secret, pass)| unlocked(&secret.key, pass)).collect();
    if unlocked.is_empty() {
        return fail("The passphrase doesn't unlock all of that key.");
    }
    let none = Password::empty();
    Ok(tips
        .iter()
        .map(|id| {
            let text = match webcraft_parcel::read_file(&inbox.join(tip_file(list, id)), webcraft_model::SEALED_MAX_CHARS as u64) {
                Err(e) => Err(OfflineError(format!("The tip's file {e}."))),
                Ok(None) => Err(OfflineError("The tip's file isn't in the parcel.".to_owned())),
                // Only what the online side could have put there: a sealed message of the size a form's can be.
                Ok(Some(sealed))
                    if !std::str::from_utf8(&sealed).is_ok_and(|s| webcraft_model::sealed_ok(s) && webcraft_seal::is_sealed_message(s)) =>
                {
                    Err(OfflineError("This file isn't a sealed tip, so it wasn't opened: the parcel was changed on the way.".to_owned()))
                }
                Ok(Some(sealed)) => unlocked.iter().find_map(|key| opened(key, &none, &sealed, MAX_TIP_OPENED).ok()).ok_or_else(|| {
                    OfflineError("None of the keys unlocked here opens this tip: it was sealed to other keys, or changed.".to_owned())
                }),
            };
            Tip { id: id.clone(), text }
        })
        .collect())
}

/// A copy of `key` with its passphrase taken off every part, held only in memory; `None` unless the passphrase unlocks all of it.
fn unlocked(key: &SignedSecretKey, passphrase: &str) -> Option<SignedSecretKey> {
    guard(|| {
        let password = Password::from(passphrase);
        let mut key = key.clone();
        key.primary_key.remove_password(&password).ok()?;
        for sub in &mut key.secret_subkeys {
            sub.key.remove_password(&password).ok()?;
        }
        Some(key)
    })
    .flatten()
}

/// Saves what a tip says as a plain file, `<list>-<id>.txt`, in `folder` on this machine, and gives its path. `folder` must be a folder of
/// its own and not the parcel or inside it, which goes back to the online machine: what a tip says never travels. A file already there is
/// never written over; the next free name (`<list>-<id>-2.txt`, …) is taken.
pub fn save_tip(folder: &Path, parcel: &Path, list: &str, tip: &Tip) -> Result<std::path::PathBuf, OfflineError> {
    let Ok(text) = &tip.text else { return fail("That tip wasn't opened, so there is nothing to save.") };
    if !folder.is_absolute() {
        return fail("Give the whole folder, starting with /.");
    }
    if !real_folder(folder) {
        return fail("That folder isn't there, or is a link: a tip is saved only into a real folder.");
    }
    // Judged by where each really is, so a link or a `..` can't put the file in the parcel.
    let (Ok(at), Ok(parcel)) = (folder.canonicalize(), parcel.canonicalize()) else {
        return fail("Where that folder is can't be told, so nothing was saved.");
    };
    // By the folder itself, not how its path is spelt: on a stick formatted FAT, /media/x/TIPS.PARCEL is tips.parcel.
    if at.starts_with(&parcel) || at.ancestors().any(|a| same_folder(a, &parcel)) {
        return fail("A tip is never saved in the parcel, which goes back to the online machine. Choose a folder outside it.");
    }
    if !webcraft_parcel::tip_id_ok(&tip.id) || webcraft_model::name_ok("list of keys", list).is_err() {
        return fail("That tip's name can't be a file's.");
    }
    for n in 1..=100 {
        let name = if n == 1 { format!("{list}-{}.txt", tip.id) } else { format!("{list}-{}-{n}.txt", tip.id) };
        let path = at.join(name);
        if std::fs::symlink_metadata(&path).is_ok() {
            continue;
        }
        write_new(&path, text.as_bytes()).map_err(|e| OfflineError(format!("It {e}.")))?;
        return Ok(path);
    }
    fail("There are 100 copies of that tip in that folder already.")
}

/// Whether `a` and `b` are one folder, by the device and inode the system gives (on other systems, by the path with its case folded).
fn same_folder(a: &Path, b: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt as _;
        match (std::fs::metadata(a), std::fs::metadata(b)) {
            (Ok(a), Ok(b)) => a.dev() == b.dev() && a.ino() == b.ino(),
            _ => false,
        }
    }
    #[cfg(not(unix))]
    {
        a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase()
    }
}

/// `openTips`, done: writes `out/<list>.read.txt` with `read`, the ids the person marked read and chose to send back; none writes an empty
/// file, which says the tips were opened and nothing more.
pub fn send_read(parcel: &Path, need: &Need, read: &[String]) -> Result<(), OfflineError> {
    let Need::OpenTips { list, .. } = need else { return fail("That isn't a need to open tips.") };
    let lines: String = read.iter().map(|id| format!("{id}\n")).collect();
    send_back(parcel, need, &format!("{list}.read.txt"), lines.as_bytes())
}
