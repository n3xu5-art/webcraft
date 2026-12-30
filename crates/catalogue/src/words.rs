//! The words of a rating (`docs/design.md` §15.5), in one place: the meaning of a code, the line Properties shows, the
//! line Problems shows for the site, and the rows of a widget's details. Insert, Properties, Problems, the agent tools and
//! `webcraft-cli rating` all say the same thing because they all call these. It is here, and not in the editor, because the
//! command line must say the same words without linking a window.
//!
//! Nothing here decides a rating: that is `webcraft-catalogue`, from the committed records and the live check. A rating
//! is never shown without its words, and never by colour alone.

use chrono::NaiveDate;
use webcraft_model::{ServedPart, Site, Tag, served_parts};

use crate::{Axis, Basis, Check, ElementRating, Entry, Item, Kind, Part, PartKind, Rating, Seen, Sees, SiteRating, Verdict, get};

/// Marks `english` as text a person reads and returns it unchanged: the same marking as the editor's `tr`, so that a
/// translation can map both in one place.
fn tr(english: &'static str) -> &'static str {
    english
}

/// After this many days a third-party record may be out of date: a provider changes its code without telling anyone
/// (`docs/design.md` §15.3).
pub const STALE_AFTER_DAYS: i64 = 90;

/// How many whole days before `today` the record dated `date` (`YYYY-MM-DD`) was made; `None` for a date that isn't one. A
/// record dated in the future is 0 days old.
pub fn days_old(date: &str, today: NaiveDate) -> Option<i64> {
    let then = NaiveDate::parse_from_str(date, "%Y-%m-%d").ok()?;
    Some(today.signed_duration_since(then).num_days().max(0))
}

/// "rated 12 days ago", and past [`STALE_AFTER_DAYS`] "rated 120 days ago; it may have changed since; re-rate it". Only a
/// third-party record ages: every other kind of entry has none of this, and gets `None`.
pub fn rated_ago(item: &Item, today: NaiveDate) -> Option<String> {
    if item.entry.kind != Kind::ThirdParty {
        return None;
    }
    let record = item.record.as_ref()?;
    let days = days_old(&record.date, today)?;
    let when = match days {
        0 => tr("rated today").to_owned(),
        1 => tr("rated 1 day ago").to_owned(),
        n => format!("{} {n} {}", tr("rated"), tr("days ago")),
    };
    Some(if days > STALE_AFTER_DAYS { format!("{when}; {}", tr("it may have changed since; re-rate it")) } else { when })
}

/// What the accessibility digit says, one clause for the level reached.
fn accessibility_clause(digit: Option<u8>) -> &'static str {
    match digit {
        None => tr("accessibility not rated"),
        Some(0) => tr("fails a basic accessibility check"),
        Some(1) => tr("structure checked"),
        Some(2) => tr("structure and colour contrast checked"),
        Some(3) => tr("works by keyboard"),
        Some(4) => tr("keyboard and screen reader names checked"),
        Some(_) => tr("keyboard and screen reader names checked, and the extra checks of WCAG 2.2"),
    }
}

/// What the security and privacy digit says.
fn security_clause(digit: Option<u8>) -> &'static str {
    match digit {
        None => tr("security not rated"),
        Some(0) => tr("fails a security check"),
        Some(1) => tr("everything it contacts is declared"),
        Some(2) => tr("contacts no one until the reader acts"),
        Some(3) => tr("nothing leaves the site"),
        Some(_) => tr("works with no script at all"),
    }
}

/// What a letter says: a fact about the widget, not a grade.
pub fn letter_clause(letter: char) -> &'static str {
    match letter {
        'J' => tr("needs JavaScript for some of what it does"),
        'T' => tr("contacts another origin at some point"),
        'D' => tr("stores something on the reader's device"),
        _ => tr("checked by a person with a screen reader"),
    }
}

/// A code in words: one clause for each digit and one for each letter, joined by semicolons: "keyboard and screen reader
/// names checked; nothing leaves the site; needs JavaScript; stores something on the reader's device".
pub fn meaning(rating: &Rating) -> String {
    let mut clauses = vec![accessibility_clause(rating.a), security_clause(rating.s)];
    clauses.extend(rating.letters.each().into_iter().map(letter_clause));
    clauses.join("; ")
}

/// "AS53-JD: keyboard and screen reader names checked; …": the code and its words, which is how a rating is always shown.
pub fn told(rating: &Rating) -> String {
    format!("{rating}: {}", meaning(rating))
}

/// Who gets to see a visitor's data, in a few words that go on from "Visitors' data:".
pub fn sees_words(sees: Sees) -> &'static str {
    match sees {
        Sees::Nobody => tr("nobody gets any"),
        Sees::Site => tr("only this site gets what they give"),
        Sees::Visit => tr("others see them visit"),
        Sees::Does => tr("others learn what they do"),
        Sees::Who => tr("others can learn who they are"),
        Sees::Unknown => tr("not known who gets it"),
    }
}

/// "Visitors' data: others can learn who they are.": the line for one answer.
pub fn sees_line(sees: Sees) -> String {
    format!("{} {}.", tr("Visitors' data:"), sees_words(sees))
}

/// The line for a site, with the part it is down to: "Visitors' data: others can learn who they are, because of the video “Tour” on About."
pub fn site_sees_line(site: &Site, seen: &Seen) -> String {
    match &seen.by {
        Some(by) => format!("{} {}, {} {}.", tr("Visitors' data:"), sees_words(seen.sees), tr("because of"), part_sentence(site, by)),
        None => sees_line(seen.sees),
    }
}

/// The line for a catalogue entry, which says too when another party is contacted only once the visitor does something.
fn item_sees_words(item: &Item) -> String {
    let sees = item.sees();
    let waits = if sees >= Sees::Visit && item.waits() { tr(", once they press something") } else { "" };
    format!("{}{waits}", sees_words(sees))
}

/// The name of an axis's level, as the details view lists it.
fn level_name(axis: Axis, level: u8) -> &'static str {
    match (axis, level) {
        (Axis::A, 0) => tr("Fails"),
        (Axis::A, 1) => tr("Structure"),
        (Axis::A, 2) => tr("Contrast"),
        (Axis::A, 3) => tr("Operable"),
        (Axis::A, 4) => tr("Exposed"),
        (Axis::A, _) => tr("2.2 extras"),
        (Axis::S, 0) => tr("Fails"),
        (Axis::S, 1) => tr("Declared"),
        (Axis::S, 2) => tr("Reader's choice"),
        (Axis::S, 3) => tr("Same origin"),
        (Axis::S, _) => tr("No script"),
    }
}

fn axis_name(axis: Axis) -> &'static str {
    match axis {
        Axis::A => tr("Accessibility"),
        Axis::S => tr("Security"),
    }
}

fn verdict_word(verdict: Verdict) -> &'static str {
    match verdict {
        Verdict::Pass => tr("passed"),
        Verdict::Fail => tr("failed"),
        Verdict::Undecided => tr("couldn't be decided"),
    }
}

/// One check of a record as a row of the details view: "Accessibility 3, Operable: passed. Sentence (AX-15)."
fn check_row(check: &Check) -> String {
    let rule = check.rule.as_deref().map(|r| format!(" ({r})")).unwrap_or_default();
    let counted = if check.counted { String::new() } else { format!(" {}", tr("Above the level reached, so it didn't count.")) };
    format!(
        "{} {}, {}: {}. {}{rule}.{counted}",
        axis_name(check.axis),
        check.level,
        level_name(check.axis, check.level),
        verdict_word(check.result),
        check.sentence
    )
}

/// What a widget's details view says above its checks: the code and its words, when it was rated, and each letter spelled
/// out. A line each, in order.
pub fn details_header(item: &Item) -> Vec<String> {
    let rating = item.rating();
    let maker = item.maker().unwrap_or(tr("WebCraft"));
    let mut lines = vec![widget_row(item), format!("{} {maker}.", tr("Made by"))];
    match &item.record {
        Some(record) => {
            lines.push(format!(
                "{} {}. {}",
                tr("Rated on"),
                record.date,
                tr("Measured in the Blueprint preset: on a site with other colours, the contrast check runs on those.")
            ));
        }
        None => lines.push(tr("It hasn't been rated yet.").to_owned()),
    }
    lines.extend(protection_lines(&item.entry));
    for letter in rating.letters.each() {
        lines.push(format!("{letter}: {}", letter_clause(letter)));
    }
    lines
}

/// The protection of each part of `site` that has one, its name first, once each.
pub fn site_protection(site: &Site) -> Vec<String> {
    let mut parts: Vec<ServedPart> = site.pages.iter().flat_map(served_parts).map(|(_, part)| part).collect();
    parts.sort();
    parts.dedup();
    let entries = parts.into_iter().filter_map(|part| get(part.id()));
    entries.flat_map(|item| protection_lines(&item.entry).into_iter().map(|line| format!("{}: {line}", item.entry.name))).collect()
}

/// What a part protects, what it doesn't and what stands behind that, a line each; none for an entry with nothing to protect.
pub fn protection_lines(entry: &Entry) -> Vec<String> {
    let Some(p) = &entry.protection else { return Vec::new() };
    vec![
        format!("{} {}", tr("Protects:"), p.protects),
        format!("{} {}", tr("Doesn't protect:"), p.does_not_protect),
        format!(
            "{} {}. {}",
            tr("What stands behind this: tests that run at every change, and a reading of the code by someone who hadn't written it, on"),
            p.evidence.reviewed,
            tr("No expert from outside has checked it.")
        ),
    ]
}

/// Every check of a widget's record, grouped by axis and level (the record's order), as rows.
pub fn details_rows(item: &Item) -> Vec<String> {
    item.record.as_ref().map(|r| r.checks.iter().map(check_row).collect()).unwrap_or_default()
}

/// The row a widget has in the Widget… list: its name, its code, the code's words, and who gets to see a visitor's data.
pub fn widget_row(item: &Item) -> String {
    format!("{} \u{2014} {}. {} {}", item.entry.name, told(&item.rating()), tr("Visitors' data:"), item_sees_words(item))
}

/// What an element is called in a sentence, as the editor's Insert and Tag box call it, in lower case.
pub fn kind_name(tag: &Tag) -> &'static str {
    match tag {
        Tag::Header => tr("header"),
        Tag::Nav => tr("navigation"),
        Tag::Main => tr("main content"),
        Tag::Section => tr("section"),
        Tag::Article => tr("article"),
        Tag::Aside => tr("aside"),
        Tag::Footer => tr("footer"),
        Tag::Div => tr("box"),
        Tag::Heading(_) => tr("heading"),
        Tag::P => tr("paragraph"),
        Tag::Ul => tr("bulleted list"),
        Tag::Ol => tr("numbered list"),
        Tag::Li => tr("list item"),
        Tag::A { .. } => tr("link"),
        Tag::Button => tr("button"),
        Tag::ModeSwitch { .. } => tr("light and dark switch"),
        Tag::Img { .. } => tr("image"),
        Tag::Figure => tr("figure"),
        Tag::Figcaption => tr("caption"),
        Tag::Blockquote => tr("quote"),
        Tag::Table => tr("table"),
        Tag::Caption => tr("table caption"),
        Tag::Thead => tr("table head"),
        Tag::Tbody => tr("table body"),
        Tag::Tr => tr("table row"),
        Tag::Th { .. } => tr("header cell"),
        Tag::Td => tr("cell"),
        Tag::Details => tr("disclosure"),
        Tag::Summary => tr("disclosure label"),
        Tag::Form { .. } => tr("form"),
        Tag::Label { .. } => tr("label"),
        Tag::Input { .. } => tr("field"),
        Tag::Textarea { .. } => tr("text area"),
        Tag::Select { .. } => tr("choice list"),
        Tag::SelectOption { .. } => tr("choice"),
        Tag::Submit => tr("submit button"),
        Tag::SignOut => tr("sign-out button"),
        Tag::Video { .. } => tr("video"),
        Tag::Markdown { .. } => tr("Markdown"),
        Tag::Media { kind: webcraft_model::MediaKind::Audio, .. } => tr("audio"),
        Tag::Media { kind: webcraft_model::MediaKind::Video, .. } => tr("video file"),
        Tag::Carousel => tr("carousel"),
        Tag::MonthGrid { .. } => tr("month grid"),
        Tag::Served { part: ServedPart::SignIn } => tr("sign-in part"),
        Tag::Served { part: ServedPart::SignUp } => tr("sign-up part"),
        Tag::Served { part: ServedPart::Recover } => tr("part to get an account back"),
        Tag::Served { part: ServedPart::Password } => tr("part to change a password"),
        Tag::Served { part: ServedPart::RecoveryCode } => tr("part for a new recovery code"),
        Tag::Served { part: ServedPart::Sessions } => tr("list of where a person is signed in"),
        Tag::Served { part: ServedPart::Sealed } => tr("part that says a form is sealed"),
        Tag::Served { part: ServedPart::SealedKeys } => tr("part that says a form is sealed, with its keys"),
        Tag::Served { part: ServedPart::Canary } => tr("part that says when the operator signed the canary"),
        Tag::Island { .. } => tr("code island"),
        Tag::Hole { .. } => tr("hole"),
        Tag::Total { .. } => tr("total"),
        Tag::Repeat { .. } => tr("repeat"),
    }
}

/// The element's kind in words, lower case, for a sentence: "the link", "the heading".
fn kind_phrase(part: &Part) -> String {
    match (&part.kind, &part.tag) {
        (PartKind::Widget { name, .. }, _) => format!("{} {name}", tr("the widget")),
        (PartKind::Island, _) => tr("the code").to_owned(),
        (PartKind::PageCode, _) => tr("the page's own code").to_owned(),
        (PartKind::StyleIsland, _) => tr("the stylesheet code").to_owned(),
        (PartKind::Component { .. }, _) => tr("the component").to_owned(),
        (PartKind::SignIn { .. }, _) => tr("the way to sign in").to_owned(),
        (PartKind::Element { .. }, Some(tag)) => {
            format!("{} {}", tr("the"), kind_name(tag))
        }
        (PartKind::Element { .. }, None) => tr("an element").to_owned(),
    }
}

/// "the link “Home” on About": the part and the page it is on, by the page's title.
fn part_sentence(site: &Site, part: &Part) -> String {
    let title = site.pages.iter().find(|p| p.slug == part.page).map(|p| if p.title.trim().is_empty() { p.slug.as_str() } else { p.title.as_str() });
    let named = if part.name.is_empty() || matches!(part.kind, PartKind::Widget { .. } | PartKind::PageCode) {
        kind_phrase(part)
    } else {
        format!("{} \u{201c}{}\u{201d}", kind_phrase(part), part.name)
    };
    match title {
        Some(title) => format!("{named} {} {title}", tr("on")),
        None => named,
    }
}

/// The line at the top of Problems: the site's code and the part that sets each digit, "This site rates AS24 because of the
/// link “Home” on About." Says which is which when two parts set the two digits.
pub fn site_line(site: &Site, rating: &SiteRating) -> String {
    let (Some(a), Some(s)) = (&rating.rated.a_by, &rating.rated.s_by) else { return tr("There is nothing on this site to rate yet.").to_owned() };
    let code = &rating.rated.rating;
    if a == s {
        format!("{} {code} {} {}.", tr("This site rates"), tr("because of"), part_sentence(site, a))
    } else {
        format!(
            "{} {code} {} {} ({}) {} {} ({}).",
            tr("This site rates"),
            tr("because of"),
            part_sentence(site, a),
            tr("accessibility"),
            tr("and"),
            part_sentence(site, s),
            tr("security")
        )
    }
}

/// Properties' line for an element: its rating and where that comes from.
pub fn element_line(rating: &ElementRating) -> String {
    match &rating.basis {
        Basis::Widget { id, name, .. } => {
            let date = get(id).and_then(|i| i.record.as_ref()).map(|r| format!(", {} {}", tr("rated on"), r.date)).unwrap_or_default();
            format!("{} {} ({} {name}{date})", tr("Rating:"), told(&rating.rating), tr("the widget"))
        }
        Basis::Changed { name, .. } => format!(
            "{} {}, {} ({} {name})",
            tr("Changed since it was rated: it now rates as plain elements,"),
            rating.rating,
            meaning(&rating.rating),
            tr("it was the widget")
        ),
        Basis::Plain => format!("{} {} ({})", tr("Rating:"), told(&rating.rating), tr("a plain element")),
        Basis::Island => format!("{} {} ({})", tr("Rating:"), told(&rating.rating), tr("code WebCraft can't check")),
    }
}
