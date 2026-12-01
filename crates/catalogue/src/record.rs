//! A rating record (`rating.json`) as the editor reads it, and the code (`AS53-JD`) it holds. The record is written only by
//! the rating run (`webcraft-rate`); nothing here writes one. The editor shows exactly what was committed because the
//! embedded text goes through this parser.

use serde::Deserialize;

/// The accessibility ladder's top level and the security ladder's.
pub const TOP_A: u8 = 5;
pub const TOP_S: u8 = 4;

/// Which ladder a check belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
pub enum Axis {
    A,
    S,
}

/// What a check found.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Verdict {
    Pass,
    Fail,
    Undecided,
}

/// One check of a record: its result and the sentence that says why.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Check {
    pub id: String,
    pub axis: Axis,
    pub level: u8,
    /// The rule of the Vault's accessibility standard this check decides, when it decides one.
    #[serde(default)]
    pub rule: Option<String>,
    pub result: Verdict,
    pub sentence: String,
    /// Whether the check counted: one above the level a ladder stopped at is shown and doesn't count.
    #[serde(default)]
    pub counted: bool,
}

/// Where each ladder stopped.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct StoppedBy {
    #[serde(default)]
    pub accessibility: Option<String>,
    #[serde(default)]
    pub security: Option<String>,
}

/// `rating.json`, the fields the editor reads.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Record {
    pub code: String,
    pub accessibility: u8,
    pub security: u8,
    /// The facts, in order: `J`, `T`, `D`, `M`.
    #[serde(default)]
    pub letters: String,
    #[serde(default)]
    pub stopped_by: StoppedBy,
    #[serde(default)]
    pub checks: Vec<Check>,
    /// The day it was rated, `YYYY-MM-DD`.
    pub date: String,
    #[serde(default)]
    pub commit: String,
    #[serde(default)]
    pub browser: String,
    /// What the rating is of: a hash of the fixture's exported files.
    #[serde(default)]
    pub hash: String,
    #[serde(default)]
    pub origins: Vec<String>,
    #[serde(default)]
    pub storage: Vec<String>,
}

/// Why a record can't be read. Holds the sentence.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecordError(pub String);

impl std::fmt::Display for RecordError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for RecordError {}

impl Record {
    /// Reads the text of a `rating.json`. The digits must be on their ladders and the code must say what the digits and the
    /// letters say: a record that disagrees with itself is not read.
    pub fn from_json(text: &str) -> Result<Record, RecordError> {
        let record: Record = serde_json::from_str(text).map_err(|e| RecordError(format!("rating.json: {e}")))?;
        if record.accessibility > TOP_A || record.security > TOP_S {
            return Err(RecordError("rating.json: a digit is off its ladder".to_owned()));
        }
        let rating = record.rating();
        if rating.to_string() != record.code {
            return Err(RecordError(format!("rating.json: the code {:?} isn't what its digits and letters say ({rating})", record.code)));
        }
        Ok(record)
    }

    /// The rating the record holds.
    pub fn rating(&self) -> Rating {
        Rating { a: Some(self.accessibility), s: Some(self.security), letters: Letters::from_text(&self.letters) }
    }
}

/// The facts of a rating, as four flags in the order they are written.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Letters {
    /// Needs JavaScript for some of what it does.
    pub j: bool,
    /// Contacts another origin at some point.
    pub t: bool,
    /// Stores something on the reader's device.
    pub d: bool,
    /// A person has checked it with a screen reader and by hand.
    pub m: bool,
}

impl Letters {
    /// The letters of a code's tail; one that isn't `J`, `T`, `D` or `M` is ignored.
    pub fn from_text(text: &str) -> Letters {
        Letters { j: text.contains('J'), t: text.contains('T'), d: text.contains('D'), m: text.contains('M') }
    }

    /// Every fact either has.
    pub fn join(self, other: Letters) -> Letters {
        Letters { j: self.j || other.j, t: self.t || other.t, d: self.d || other.d, m: self.m || other.m }
    }

    /// The letters that are set, in order, as the code writes them.
    pub fn text(self) -> String {
        [(self.j, 'J'), (self.t, 'T'), (self.d, 'D'), (self.m, 'M')].into_iter().filter(|(on, _)| *on).map(|(_, c)| c).collect()
    }

    /// The set letters, in order.
    pub fn each(self) -> Vec<char> {
        self.text().chars().collect()
    }
}

/// A rating: the accessibility digit, the security digit and the letters. `None` is `X`, not rated, which is below every
/// digit (`docs/design.md` §15.2).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rating {
    pub a: Option<u8>,
    pub s: Option<u8>,
    pub letters: Letters,
}

impl Rating {
    /// Not rated on either axis.
    pub fn unrated() -> Rating {
        Rating { a: None, s: None, letters: Letters::default() }
    }

    /// The best a rating can be: what the weakest of nothing is. Taking the weakest with it changes nothing.
    pub fn top() -> Rating {
        Rating { a: Some(TOP_A), s: Some(TOP_S), letters: Letters::default() }
    }

    /// Reads `AS53-JD`, `AS5X`, `ASX0-T`. The digits must be on their ladders, the letters in order and from `JTDM`.
    pub fn parse(code: &str) -> Option<Rating> {
        let rest = code.strip_prefix("AS")?;
        let (digits, letters) = match rest.split_once('-') {
            Some((d, l)) => (d, Some(l)),
            None => (rest, None),
        };
        let mut chars = digits.chars();
        let (a, s) = (chars.next()?, chars.next()?);
        if chars.next().is_some() {
            return None;
        }
        let digit = |c: char, top: u8| match c {
            'X' => Some(None),
            c => c.to_digit(10).and_then(|d| u8::try_from(d).ok()).filter(|d| *d <= top).map(Some),
        };
        let letters = match letters {
            None => Letters::default(),
            Some(text) => {
                let parsed = Letters::from_text(text);
                if text.is_empty() || parsed.text() != text {
                    return None;
                }
                parsed
            }
        };
        Some(Rating { a: digit(a, TOP_A)?, s: digit(s, TOP_S)?, letters })
    }

    /// Whether both digits are at least `min`'s; an `X` is below everything, so it is never at least a digit.
    pub fn at_least(&self, min: &Rating) -> bool {
        let ok = |have: Option<u8>, want: Option<u8>| match (have, want) {
            (_, None) => true,
            (Some(h), Some(w)) => h >= w,
            (None, Some(_)) => false,
        };
        ok(self.a, min.a) && ok(self.s, min.s)
    }
}

impl std::fmt::Display for Rating {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let digit = |d: Option<u8>| d.map_or_else(|| "X".to_owned(), |d| d.to_string());
        write!(f, "AS{}{}", digit(self.a), digit(self.s))?;
        let letters = self.letters.text();
        if letters.is_empty() { Ok(()) } else { write!(f, "-{letters}") }
    }
}

/// The weaker of two digits: `X` is below everything.
pub fn weaker(a: Option<u8>, b: Option<u8>) -> Option<u8> {
    match (a, b) {
        (Some(a), Some(b)) => Some(a.min(b)),
        _ => None,
    }
}
