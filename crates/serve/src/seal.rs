//! Sealing: encrypting a text to OpenPGP public keys, so that nobody without one of their secret keys can read it (WC-35a,
//! `docs/design.md` §27).
//!
//! Nothing here knows about sites, files or the clock: the caller hands in the key file's bytes, the text and the time. It is written to
//! move to craft-libs beside `craft_openpgp`, which reads keys and checks signatures and doesn't encrypt. The split:
//!
//! - **craft-openpgp parses the keys** and checks every self-signature. What it hands back ([`PublicKey::to_bytes`]) holds only
//!   signatures that checked: for the key, each User ID and each subkey, the newest self-signature and the strongest revocation. It
//!   **doesn't judge** whether an encryption subkey is expired or revoked.
//! - **This module judges that** ([`Recipient::standing`]), and chooses the key to encrypt to as n3xu5's mail does: a primary key that is
//!   expired or revoked makes the whole key unusable; otherwise the newest encryption subkey that is valid now; otherwise the primary key,
//!   when it may encrypt.
//! - **rPGP encrypts** ([`Recipients::seal`]): one encrypted session key for each recipient, then integrity-protected data version 1 (RFC 9580
//!   §5.13.1) with AES-256, armoured. That is the form GnuPG and every RFC 9580 program open. It is not compressed, names no file, has no
//!   date and isn't signed. Random numbers come from the operating system.
//!
//! **Nothing decrypts**, outside the tests. **Every call into rPGP is guarded**: a panic there is an error here. No error holds a User ID or any
//! of the text.

use std::fmt;

use craft_openpgp::PublicKey;
use pgp::composed::{ArmorOptions, Deserializable, MessageBuilder, SignedPublicKey, SignedPublicSubKey};
use pgp::crypto::public_key::PublicKeyAlgorithm;
use pgp::crypto::sym::SymmetricKeyAlgorithm;
use pgp::packet::{Signature, SignatureType};
use pgp::ser::Serialize as _;
use pgp::types::{KeyDetails, PublicParams};
use rand08::rngs::OsRng;

/// The most keys a file may hold.
pub const MAX_KEYS: usize = 8;
/// The sizes a text is padded to before it is sealed, in bytes; the last is the largest that is sealed.
pub const STEPS: [usize; 7] = [1 << 10, 1 << 11, 1 << 12, 1 << 13, 1 << 14, 1 << 15, 1 << 16];
/// The fewest bits of an RSA key that is encrypted to (RFC 9580 §12.4).
const MIN_RSA_BITS: u16 = 2048;
const PUBLIC_BLOCK: &str = "-----BEGIN PGP PUBLIC KEY BLOCK-----";

/// Why a file of keys can't be used. The words follow the file's name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeysFault {
    /// It holds a secret key, which must never be on a server.
    Secret,
    /// It holds no armoured public key.
    NoKeys,
    /// It holds something that isn't a whole public key whose own signatures check.
    Unreadable,
    TooMany,
    /// The same key twice.
    Twice,
}

impl fmt::Display for KeysFault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            KeysFault::Secret => f.write_str(
                "holds a SECRET key, which must never be on a server. Remove it, make a new key on another machine, and put only its public part here",
            ),
            KeysFault::NoKeys => f.write_str("holds no armoured public key (gpg --armor --export writes one)"),
            KeysFault::Unreadable => f.write_str("holds a key that can't be read, or whose own signatures don't check"),
            KeysFault::TooMany => write!(f, "holds more than {MAX_KEYS} keys"),
            KeysFault::Twice => f.write_str("holds one key twice"),
        }
    }
}

/// Why a key can't be encrypted to now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unusable {
    Revoked,
    Expired,
    /// It, or the part of it that encrypts, was made after now.
    NotYet,
    /// No part of it may encrypt, or the parts that may are expired or revoked.
    NoEncryptionKey,
}

impl fmt::Display for Unusable {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Unusable::Revoked => "it was revoked",
            Unusable::Expired => "it has expired",
            Unusable::NotYet => "it was made in the future: check the clock",
            Unusable::NoEncryptionKey => "no part of it can be encrypted to now",
        })
    }
}

/// Why a text wasn't sealed. Nothing of the text is in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SealFault {
    /// No key can be encrypted to now.
    NoUsableKey,
    /// The encryption itself failed.
    Failed,
}

/// Runs `f`, giving `None` instead of letting a panic out of it, as craft-openpgp does: rPGP is a large library, and a panic in it must not
/// take a request down with no answer.
fn guard<T>(f: impl FnOnce() -> T) -> Option<T> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).ok()
}

/// One key of the file.
#[derive(Clone)]
pub struct Recipient {
    fingerprint: String,
    /// The primary key's own facts, as craft-openpgp judged them.
    created: i64,
    expires: Option<i64>,
    revoked: bool,
    /// Only what checked: see the module's words.
    key: SignedPublicKey,
}

impl fmt::Debug for Recipient {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Recipient").field("fingerprint", &self.fingerprint).finish_non_exhaustive()
    }
}

/// The part of a key that is encrypted to.
enum Part<'a> {
    Subkey(&'a SignedPublicSubKey),
    Primary,
}

/// A time of rPGP's in seconds since 1970.
fn created(sig: &Signature) -> i64 {
    sig.created().map_or(i64::MAX, |t| i64::from(t.as_secs()))
}

/// When a self-signature, and with it what it says, ends; and when the key made at `key_created` ends by it. The sooner; `None` for never.
fn ends(sig: &Signature, key_created: i64) -> Option<i64> {
    let after = |from: i64, d: Option<pgp::types::Duration>| d.map(|d| i64::from(d.as_secs())).filter(|s| *s > 0).map(|s| from.saturating_add(s));
    sooner(after(key_created, sig.key_expiration_time()), after(created(sig), sig.signature_expiration_time()))
}

fn sooner(a: Option<i64>, b: Option<i64>) -> Option<i64> {
    match (a, b) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (a, b) => a.or(b),
    }
}

/// Whether a self-signature says its key is for encrypting. One that says nothing doesn't.
fn for_encryption(sig: &Signature) -> bool {
    let flags = sig.key_flags();
    flags.encrypt_comms() || flags.encrypt_storage()
}

/// Whether the algorithm is one this encrypts with: RSA of enough bits, or a Diffie-Hellman over a curve. Never ElGamal.
fn strong(key: &impl KeyDetails) -> bool {
    match key.algorithm() {
        PublicKeyAlgorithm::ECDH | PublicKeyAlgorithm::X25519 | PublicKeyAlgorithm::X448 => true,
        PublicKeyAlgorithm::RSA | PublicKeyAlgorithm::RSAEncrypt => match key.public_params() {
            // An MPI starts with its length in bits (RFC 9580 §3.2), and n comes first.
            PublicParams::RSA(params) => {
                params.to_bytes().ok().and_then(|b| b.first_chunk::<2>().copied()).is_some_and(|n| u16::from_be_bytes(n) >= MIN_RSA_BITS)
            }
            _ => false,
        },
        _ => false,
    }
}

impl Recipient {
    fn of(key: &PublicKey) -> Option<Self> {
        let seconds = |t: u64| i64::try_from(t).unwrap_or(i64::MAX);
        let bytes = key.to_bytes();
        Some(Self {
            fingerprint: key.fingerprint().to_hex(),
            created: seconds(key.created()),
            expires: key.expires().map(seconds),
            revoked: key.revoked(),
            key: guard(|| SignedPublicKey::from_bytes(&bytes[..]).ok())??,
        })
    }

    /// The primary key's fingerprint, in hexadecimal.
    pub fn fingerprint(&self) -> &str {
        &self.fingerprint
    }

    /// The part to encrypt to at `now` and when that ends (`None`: never), or why there is none.
    fn part(&self, now: i64) -> Result<(Part<'_>, Option<i64>), Unusable> {
        if self.revoked {
            return Err(Unusable::Revoked);
        }
        if self.expires.is_some_and(|end| now >= end) {
            return Err(Unusable::Expired);
        }
        if self.created > now {
            return Err(Unusable::NotYet);
        }
        let mut best: Option<(&SignedPublicSubKey, i64, Option<i64>)> = None;
        for sub in &self.key.public_subkeys {
            // craft-openpgp keeps at most one binding and one revocation, both checked. Any revocation counts, whatever its reason.
            if sub.signatures.iter().any(|s| s.typ() == Some(SignatureType::SubkeyRevocation)) {
                continue;
            }
            let Some(binding) = sub.signatures.iter().find(|s| s.typ() == Some(SignatureType::SubkeyBinding)) else { continue };
            let made = i64::from(sub.key.created_at().as_secs());
            let end = ends(binding, made);
            if !for_encryption(binding) || !strong(&sub.key) || created(binding) > now || made > now || end.is_some_and(|e| now >= e) {
                continue;
            }
            if best.is_none_or(|(_, newest, _)| made > newest) {
                best = Some((sub, made, end));
            }
        }
        if let Some((sub, _, end)) = best {
            return Ok((Part::Subkey(sub), sooner(end, self.expires)));
        }
        // The primary key's flags are those of its newest self-signature, on itself or on a User ID.
        let certifications = self.key.details.users.iter().flat_map(|u| &u.signatures).filter(|s| s.typ() != Some(SignatureType::CertRevocation));
        let newest = self.key.details.direct_signatures.iter().chain(certifications).max_by_key(|s| created(s));
        match newest {
            Some(sig) if for_encryption(sig) && created(sig) <= now && strong(&self.key.primary_key) => Ok((Part::Primary, self.expires)),
            _ => Err(Unusable::NoEncryptionKey),
        }
    }

    /// Whether this key can be encrypted to at `now`: when that ends (`None`: never), or why it can't.
    pub fn standing(&self, now: i64) -> Result<Option<i64>, Unusable> {
        self.part(now).map(|(_, end)| end)
    }

    /// Encrypts a word to this key alone and throws it away: whether rPGP knows its kind of key, which only doing it says.
    pub fn trial(&self, now: i64) -> Result<(), SealFault> {
        Recipients(vec![self.clone()]).seal("trial", now).map(|_| ())
    }
}

/// The keys a text is sealed to.
#[derive(Clone, Debug)]
pub struct Recipients(Vec<Recipient>);

impl Recipients {
    /// Reads armoured public keys: 1 to [`MAX_KEYS`], in one block or several. **Every key in the file must read**, so a spare that was left
    /// out is said now and not when it is needed. Whether each can be encrypted to is [`Recipient::standing`].
    pub fn parse(bytes: &[u8]) -> Result<Self, KeysFault> {
        if guard(|| craft_openpgp::secret::holds_secret(bytes)).unwrap_or(true) {
            return Err(KeysFault::Secret);
        }
        let text = std::str::from_utf8(bytes).map_err(|_| KeysFault::NoKeys)?;
        // craft-openpgp leaves out a key it can't trust without saying so. Counting the keys of each block finds one that went missing.
        let mut there = 0usize;
        for (at, _) in text.match_indices(PUBLIC_BLOCK) {
            let block = text.get(at..).unwrap_or_default();
            let keys = guard(|| SignedPublicKey::from_armor_many(block.as_bytes()).map(|(keys, _)| keys.take(MAX_KEYS + 1).count()));
            match keys {
                Some(Ok(n)) if n > 0 => there = there.saturating_add(n),
                _ => return Err(KeysFault::Unreadable),
            }
        }
        if there == 0 {
            return Err(KeysFault::NoKeys);
        }
        if there > MAX_KEYS {
            return Err(KeysFault::TooMany);
        }
        let read = PublicKey::parse(bytes).map_err(|_| KeysFault::Unreadable)?;
        if read.len() != there {
            return Err(KeysFault::Unreadable);
        }
        let keys = read.iter().map(Recipient::of).collect::<Option<Vec<_>>>().ok_or(KeysFault::Unreadable)?;
        if keys.iter().enumerate().any(|(i, k)| keys.iter().take(i).any(|before| before.fingerprint == k.fingerprint)) {
            return Err(KeysFault::Twice);
        }
        Ok(Self(keys))
    }

    pub fn keys(&self) -> &[Recipient] {
        &self.0
    }

    /// Encrypts `text` to every key that can be encrypted to at `now`, as one armoured message any one of them opens. A key that can't is
    /// left out; when none can, nothing is made. If encrypting to a key that should work fails, the whole fails: a key is never dropped
    /// without a reason [`Recipient::standing`] gives.
    pub fn seal(&self, text: &str, now: i64) -> Result<String, SealFault> {
        let parts: Vec<(&Recipient, Part<'_>)> = self.0.iter().filter_map(|k| k.part(now).ok().map(|(part, _)| (k, part))).collect();
        if parts.is_empty() {
            return Err(SealFault::NoUsableKey);
        }
        guard(|| {
            let mut message = MessageBuilder::from_bytes("", text.as_bytes().to_vec()).seipd_v1(OsRng, SymmetricKeyAlgorithm::AES256);
            for (key, part) in &parts {
                match part {
                    Part::Subkey(sub) => message.encrypt_to_key(OsRng, sub).ok()?,
                    Part::Primary => message.encrypt_to_key(OsRng, &key.key.primary_key).ok()?,
                };
            }
            message.to_armored_string(OsRng, ArmorOptions::default()).ok()
        })
        .flatten()
        .ok_or(SealFault::Failed)
    }
}

/// Lays out named values as the text to seal, padded with spaces to the next of [`STEPS`]; `None` when it is over the last.
///
/// Each value is its name and a colon on a line of their own, then the value with every line indented four spaces, so nothing in a value
/// can pass for another name. Every character that ends a line in some program starts an indented line here, and every other control
/// character but a tab becomes `U+FFFD`: the text is read in a terminal, where an escape sequence could hide or forge what is shown.
/// A value that is `None` is its name alone.
pub fn layout<'a>(fields: impl IntoIterator<Item = (&'a str, Option<&'a str>)>) -> Option<String> {
    let mut text = String::new();
    for (name, value) in fields {
        text.push_str(name);
        text.push_str(":\n");
        let Some(value) = value else { continue };
        text.push_str("    ");
        let mut chars = value.chars().peekable();
        while let Some(c) = chars.next() {
            match c {
                '\r' if chars.peek() == Some(&'\n') => {}
                '\n' | '\r' | '\u{b}' | '\u{c}' | '\u{85}' | '\u{2028}' | '\u{2029}' => text.push_str("\n    "),
                '\t' => text.push('\t'),
                c if c.is_control() => text.push('\u{fffd}'),
                c => text.push(c),
            }
        }
        text.push('\n');
    }
    let size = STEPS.into_iter().find(|s| *s > text.len())?;
    let spaces = size.saturating_sub(text.len()).saturating_sub(1);
    text.extend(std::iter::repeat_n(' ', spaces));
    text.push('\n');
    Some(text)
}

#[cfg(test)]
#[path = "seal_tests.rs"]
mod tests;
