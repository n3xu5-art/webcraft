//! How old the operator's signed canary may get before status calls it stale (WC-25c, `docs/design.md` §21.1): one number on the
//! site, [`Site::canary_days`]. `webcraft-cli serve` reads the files; the model only keeps the number and judges it.

use std::fmt;

use crate::Site;

/// What [`Site::canary_days`] is unless set, and then left out of the file.
pub const DEFAULT_CANARY_DAYS: u16 = 14;
/// The fewest days a canary may be allowed to age.
pub const MIN_CANARY_DAYS: u16 = 1;
/// The most days a canary may be allowed to age: as many as the number holds. It was 365, a ceiling of taste; how long the operator
/// lets their canary go unsigned is theirs to choose (Nova, 2026-12-23).
pub const MAX_CANARY_DAYS: u16 = u16::MAX;

/// Why a number of days can't be used; holds the sentence.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CanaryError(pub String);

impl fmt::Display for CanaryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for CanaryError {}

/// `days` when it is a number of days a canary may age: at least 1.
pub fn canary_days_ok(days: u16) -> Result<(), CanaryError> {
    if days >= MIN_CANARY_DAYS {
        Ok(())
    } else {
        Err(CanaryError(format!("the canary can be called stale after at least {MIN_CANARY_DAYS} day, not {days}")))
    }
}

/// Checks the site's [`Site::canary_days`]. `file` applies this to every site it reads and `edit` to every command.
pub fn site_canary_ok(site: &Site) -> Result<(), CanaryError> {
    canary_days_ok(site.canary_days)
}

/// Whether `days` is [`DEFAULT_CANARY_DAYS`] (serde leaves it out of the file).
pub(crate) fn is_default_days(days: &u16) -> bool {
    *days == DEFAULT_CANARY_DAYS
}

/// [`DEFAULT_CANARY_DAYS`], for serde.
pub(crate) fn default_days() -> u16 {
    DEFAULT_CANARY_DAYS
}
