//! Grouping a repeat's rows by month (#206e, `docs/design.md` §36.4): which month a stored date falls in, in the site's time zone, and
//! the heading each group gets, in the site's language.
//!
//! - **The zone** is the site's `timeZone`, an IANA name looked up in chrono-tz's database once, at start: a name it doesn't have
//!   refuses the start, so a site never shows its events in a zone it didn't ask for. Left out, it is UTC.
//! - **A date and time** (RFC 3339, stored with whatever offset it was given) falls in the month it is in, in that zone. **A date**
//!   (`YYYY-MM-DD`) has no zone: it is the month it names.
//! - **The heading** is the month and year as a calendar's title writes them in the site's language ("December 2026", "décembre
//!   2026"), from craft-i18n's CLDR data. A language with no month names of its own there is written in English, and `serve` says so
//!   once at start.
//! - **A new group starts** wherever a row's month differs from the row before it. The rows come in the order the store gives
//!   them (the grouped field's order), so each month is one group; should two rows ever come out of order, the month's heading is
//!   written again rather than a row put under the wrong month.

use chrono::{DateTime, Datelike, NaiveDate};
use chrono_tz::Tz;
use craft_i18n::{DateFormat, NameLength};
use webcraft_model::{FieldKind, Site};

use crate::value::Value;

/// The language month headings fall back to.
const FALLBACK_LANG: &str = "en";

/// How a site's dates are put into months and named.
pub struct Months {
    zone: Tz,
    format: DateFormat,
    /// Whether the site's language had no month names of its own, so English is used.
    pub fell_back: bool,
}

impl Months {
    /// The months of `site`: its time zone and language. `Err` names a time zone the database doesn't have.
    pub fn new(site: &Site) -> Result<Self, String> {
        let zone = match &site.time_zone {
            None => Tz::UTC,
            Some(name) => name.parse::<Tz>().map_err(|_| format!("the site's time zone {name:?} isn't in the time-zone database"))?,
        };
        let format = DateFormat::from_tag(&site.lang);
        if has_month_names(&format) {
            return Ok(Self { zone, format, fell_back: false });
        }
        Ok(Self { zone, format: DateFormat::from_tag(FALLBACK_LANG), fell_back: true })
    }

    /// The year and month a stored value of `kind` falls in, or `None` when it isn't a date of that kind.
    pub fn month_of(&self, kind: &FieldKind, value: &Value) -> Option<(i64, u8)> {
        let Value::Text(text) = value else { return None };
        let (year, month) = match kind {
            FieldKind::Date => {
                let d = NaiveDate::parse_from_str(text, "%Y-%m-%d").ok()?;
                (d.year(), d.month())
            }
            FieldKind::DateTime => {
                let local = DateTime::parse_from_rfc3339(text).ok()?.with_timezone(&self.zone);
                (local.year(), local.month())
            }
            _ => return None,
        };
        Some((i64::from(year), u8::try_from(month).ok()?))
    }

    /// The heading of a month: its name and year in the site's language.
    pub fn heading(&self, (year, month): (i64, u8)) -> String {
        self.format.year_month(year, month)
    }

    /// The headings of rows whose `field` (of `kind`) holds each row's date, in order: for each row that starts a group, its index
    /// and the heading. A row whose value isn't a date of that kind (the model makes the field required, so only a value stored
    /// before the field was) starts no group and stays under the one before it.
    pub fn heads<'a>(&self, kind: &FieldKind, values: impl IntoIterator<Item = Option<&'a Value>>) -> Vec<(usize, String)> {
        let mut out = Vec::new();
        let mut last = None;
        for (i, value) in values.into_iter().enumerate() {
            let Some(month) = value.and_then(|v| self.month_of(kind, v)) else { continue };
            if last != Some(month) {
                out.push((i, self.heading(month)));
                last = Some(month);
            }
        }
        out
    }
}

/// Whether CLDR gave the format month names of its own: a language it has no data for gets the root locale's `M01` to `M12`.
fn has_month_names(format: &DateFormat) -> bool {
    let january = format.month_name(1, NameLength::Wide);
    !(january == "M01" || january == "1")
}

#[cfg(test)]
mod tests {
    use webcraft_model::file::from_json;

    use super::*;

    fn site(lang: &str, zone: Option<&str>) -> Site {
        let mut site = from_json(include_str!("../../../docs/examples/wc28a/blog.webcraft")).expect("the example opens");
        site.lang = lang.to_owned();
        site.time_zone = zone.map(str::to_owned);
        site
    }

    fn text(t: &str) -> Value {
        Value::Text(t.to_owned())
    }

    #[test]
    fn a_moment_falls_in_the_month_it_is_in_the_site_zone() {
        let utc = Months::new(&site("en", None)).expect("UTC");
        let ny = Months::new(&site("en", Some("America/New_York"))).expect("a zone");
        let midnight = text("2026-12-01T03:00:00Z");
        assert_eq!(utc.month_of(&FieldKind::DateTime, &midnight), Some((2026, 12)));
        assert_eq!(ny.month_of(&FieldKind::DateTime, &midnight), Some((2026, 11)), "10 pm on 30 November in New York");
        // The offset it was stored with changes nothing: it is the same moment.
        assert_eq!(ny.month_of(&FieldKind::DateTime, &text("2026-12-01T05:00:00+02:00")), Some((2026, 11)));
        // A date has no zone.
        assert_eq!(ny.month_of(&FieldKind::Date, &text("2026-12-01")), Some((2026, 12)));
        assert_eq!(ny.month_of(&FieldKind::Date, &text("2026-12-01T00:00:00Z")), None);
        assert_eq!(ny.month_of(&FieldKind::Text { max: 10 }, &text("2026-12-01")), None);
    }

    #[test]
    fn a_zone_the_database_lacks_refuses_the_start() {
        let err = Months::new(&site("en", Some("Mars/Olympus_Mons"))).err().expect("refused");
        assert!(err.contains("Mars/Olympus_Mons"), "{err}");
    }

    #[test]
    fn headings_are_in_the_site_language_and_fall_back_to_english() {
        let en = Months::new(&site("en", None)).expect("en");
        assert!(!en.fell_back);
        assert_eq!(en.heading((2026, 12)), "December 2026");
        let fr = Months::new(&site("fr", None)).expect("fr");
        assert_eq!(fr.heading((2026, 12)), "décembre 2026");
        let unknown = Months::new(&site("qaa", None)).expect("a private-use language");
        assert!(unknown.fell_back);
        assert_eq!(unknown.heading((2026, 12)), "December 2026");
    }

    #[test]
    fn a_group_starts_where_the_month_changes() {
        let m = Months::new(&site("en", None)).expect("UTC");
        let rows = [text("2026-11-30"), text("2026-12-01"), text("2026-12-24"), text("2027-01-02"), text("not a date"), text("2027-01-09")];
        let heads = m.heads(&FieldKind::Date, rows.iter().map(Some));
        assert_eq!(heads, [(0, "November 2026".to_owned()), (1, "December 2026".to_owned()), (3, "January 2027".to_owned())]);
        // Out of order, the month's heading comes again rather than a row under the wrong month.
        let back = [text("2026-12-01"), text("2026-11-01"), text("2026-12-02")];
        assert_eq!(m.heads(&FieldKind::Date, back.iter().map(Some)).len(), 3);
        assert!(m.heads(&FieldKind::Date, [None, None]).is_empty());
    }
}
