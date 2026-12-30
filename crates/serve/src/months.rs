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

use chrono::{DateTime, Datelike, NaiveDate, Timelike};
use chrono_tz::Tz;
use craft_i18n::{CalendarDate, DateFormat, DateLength, DateStyle, NameLength, TimePrecision, Weekday};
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

    /// The day a stored value of `kind` is on: a date as it is, a date and time in the site's zone. `None` when it isn't a date of that
    /// kind.
    pub fn day_of(&self, kind: &FieldKind, value: &Value) -> Option<NaiveDate> {
        let Value::Text(text) = value else { return None };
        match kind {
            FieldKind::Date => NaiveDate::parse_from_str(text, "%Y-%m-%d").ok(),
            FieldKind::DateTime => Some(DateTime::parse_from_rfc3339(text).ok()?.with_timezone(&self.zone).date_naive()),
            _ => None,
        }
    }

    /// A stored value of `kind` as an RFC 3339 instant, for a feed (#203g): a date and time as stored, a date at the start of its day in
    /// the site's zone. `None` when it isn't a date of that kind.
    pub fn instant_of(&self, kind: &FieldKind, value: &Value) -> Option<String> {
        let Value::Text(text) = value else { return None };
        let at = match kind {
            FieldKind::Date => {
                NaiveDate::parse_from_str(text, "%Y-%m-%d").ok()?.and_hms_opt(0, 0, 0)?.and_local_timezone(self.zone).earliest()?.fixed_offset()
            }
            FieldKind::DateTime => DateTime::parse_from_rfc3339(text).ok()?,
            _ => return None,
        };
        Some(at.to_rfc3339_opts(chrono::SecondsFormat::AutoSi, true))
    }

    /// A stored value of `kind` as people write it in the site's language, a date and time on the clock of the site's zone: "January 8, 2027",
    /// "January 8, 2027 at 9:30 PM". `None` when it isn't a date of that kind.
    pub fn in_words(&self, kind: &FieldKind, value: &Value) -> Option<String> {
        let day = self.day_of(kind, value)?;
        let mut at = craft_i18n::DateTime {
            date: CalendarDate::new(day.year().into(), u8::try_from(day.month()).ok()?, u8::try_from(day.day()).ok()?)?,
            hour: 0,
            minute: 0,
            second: 0,
        };
        let mut style = DateStyle { date: Some(DateLength::Long), time: None };
        if let (FieldKind::DateTime, Value::Text(text)) = (kind, value) {
            let clock = DateTime::parse_from_rfc3339(text).ok()?.with_timezone(&self.zone);
            (at.hour, at.minute) = (u8::try_from(clock.hour()).ok()?, u8::try_from(clock.minute()).ok()?);
            style.time = Some(TimePrecision::Minutes);
        }
        Some(self.format.format(at, style))
    }

    /// The day that is `unix` seconds in the site's zone, as people write it in the site's language: "January 8, 2027".
    pub fn day_in_words(&self, unix: i64) -> Option<String> {
        let day = self.today(unix)?;
        let date = CalendarDate::new(day.year().into(), u8::try_from(day.month()).ok()?, u8::try_from(day.day()).ok()?)?;
        let at = craft_i18n::DateTime { date, hour: 0, minute: 0, second: 0 };
        Some(self.format.format(at, DateStyle { date: Some(DateLength::Long), time: None }))
    }

    /// The year and month a stored value of `kind` falls in, or `None` when it isn't a date of that kind.
    pub fn month_of(&self, kind: &FieldKind, value: &Value) -> Option<(i64, u8)> {
        let d = self.day_of(kind, value)?;
        Some((i64::from(d.year()), u8::try_from(d.month()).ok()?))
    }

    /// Today in the site's zone, at `unix` seconds.
    pub fn today(&self, unix: i64) -> Option<NaiveDate> {
        Some(DateTime::from_timestamp(unix, 0)?.with_timezone(&self.zone).date_naive())
    }

    /// The weekdays in the order the site's language starts its week, as chrono's, with (short name, full name).
    pub fn weekdays(&self) -> Vec<(chrono::Weekday, String, String)> {
        let first = Weekday::ALL.iter().position(|d| *d == self.format.first_weekday()).unwrap_or(0);
        (0..7)
            .filter_map(|i| {
                let day = *Weekday::ALL.get((first + i) % 7)?;
                let ours = chrono::Weekday::try_from(u8::try_from((first + i) % 7).ok()?).ok()?;
                Some((ours, self.format.weekday_name(day, NameLength::Abbreviated), self.format.weekday_name(day, NameLength::Wide)))
            })
            .collect()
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
    fn the_week_starts_where_the_site_language_starts_it() {
        let en = Months::new(&site("en", None)).expect("en").weekdays();
        assert_eq!(en.first().map(|(d, s, f)| (*d, s.as_str(), f.as_str())), Some((chrono::Weekday::Sun, "Sun", "Sunday")));
        let fr = Months::new(&site("fr", None)).expect("fr").weekdays();
        assert_eq!(fr.first().map(|(d, _, f)| (*d, f.as_str())), Some((chrono::Weekday::Mon, "lundi")));
        assert_eq!(fr.len(), 7);
        assert_eq!(fr.last().map(|(d, _, _)| *d), Some(chrono::Weekday::Sun));
    }

    #[test]
    fn today_is_in_the_site_zone() {
        // 2026-12-10T03:00:00Z is still 9 December in New York.
        let ny = Months::new(&site("en", Some("America/New_York"))).expect("a zone");
        assert_eq!(ny.today(1_796_871_600), NaiveDate::from_ymd_opt(2026, 12, 9));
        assert_eq!(Months::new(&site("en", None)).expect("UTC").today(1_796_871_600), NaiveDate::from_ymd_opt(2026, 12, 10));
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
