//! The Columns field of a grid: text like `1fr 1fr 200px auto`, read into tracks and written back.

use webcraft_model::Track;

/// A grid has at most this many columns.
pub const MAX_COLUMNS: usize = 12;

/// Why a text isn't a list of columns.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ColumnsError {
    /// There is nothing in it.
    Empty,
    /// This word isn't a column size.
    BadSize(String),
    /// There are more than [`MAX_COLUMNS`].
    TooMany,
}

/// Reads `1fr 2fr 200px auto`: `Nfr` is a share of the space, `Npx` a fixed width and `auto` as
/// wide as the content; each `N` a finite number of zero or more. Words are separated by
/// whitespace.
pub fn parse(text: &str) -> Result<Vec<Track>, ColumnsError> {
    let words: Vec<&str> = text.split_whitespace().collect();
    if words.is_empty() {
        return Err(ColumnsError::Empty);
    }
    if words.len() > MAX_COLUMNS {
        return Err(ColumnsError::TooMany);
    }
    words.into_iter().map(|word| track(word).ok_or_else(|| ColumnsError::BadSize(word.to_owned()))).collect()
}

fn track(word: &str) -> Option<Track> {
    if word == "auto" {
        return Some(Track::Auto);
    }
    let number = |digits: &str| digits.parse::<f64>().ok().filter(|n| n.is_finite() && *n >= 0.0).map(|n| n + 0.0);
    if let Some(digits) = word.strip_suffix("fr") {
        return number(digits).map(Track::Fr);
    }
    word.strip_suffix("px").and_then(number).map(Track::Px)
}

/// The tracks as the field shows them: `1fr 1fr 200px auto`.
pub fn format(tracks: &[Track]) -> String {
    let words: Vec<String> = tracks
        .iter()
        .map(|track| match track {
            Track::Fr(n) => format!("{n}fr"),
            Track::Px(n) => format!("{n}px"),
            Track::Auto => "auto".to_owned(),
        })
        .collect();
    words.join(" ")
}

#[cfg(test)]
mod tests;
