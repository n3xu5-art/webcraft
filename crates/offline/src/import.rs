//! A key brought in instead of made (WC-37b, `docs/design.md` §28.4: "`makeKeys` can import a secret key from a GnuPG export instead of
//! making one"): read and unlocked whole by [`read_secret`](crate::read_secret), then held as a key made here is.

use pgp::composed::{ArmorOptions, SignedPublicKey};
use pgp::types::KeyDetails as _;

use crate::{Made, OfflineError, Secret, guard, hex, read_secret};

/// Reads an exported secret key that `passphrase` unlocks all of, and gives it as a [`Made`]: its secret part as it will be kept (armoured
/// again from what was read, so nothing that came with it but the key is kept), its public part and its fingerprint.
pub fn import_key(armoured: &str, passphrase: &str) -> Result<Made, OfflineError> {
    let secret = read_secret(armoured, passphrase)?;
    made_from(&secret).ok_or_else(|| OfflineError("That key couldn't be read whole.".to_owned()))
}

/// The armoured public part of a key held here.
pub fn public_of(secret: &Secret) -> Option<String> {
    guard(|| SignedPublicKey::from(secret.key.clone()).to_armored_string(ArmorOptions::default()).ok()).flatten()
}

fn made_from(secret: &Secret) -> Option<Made> {
    let armoured = guard(|| secret.key.to_armored_string(ArmorOptions::default()).ok()).flatten()?;
    let public = public_of(secret)?;
    let fingerprint = guard(|| hex(SignedPublicKey::from(secret.key.clone()).fingerprint().as_bytes()))?;
    Some(Made { secret: armoured, public, fingerprint })
}
