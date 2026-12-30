//! The words of the part about the operator's signed canary (WC-36e, `docs/design.md` §48.5), as [`Block`]s for [`crate::served`] to write. The
//! server that a reader may doubt is the one that says them, so they say that too, and how to look without it.

use crate::served::Block;

/// What `serve` found of the signed statement.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Canary {
    /// There is no file that can be served.
    Missing,
    /// It is there, and the site has no key that it could check it with.
    NoKey,
    /// It is there, and the operator's key didn't sign it as it stands, or can't have.
    Unconfirmed,
    /// The operator's key signed it.
    Signed {
        /// The day, in the site's language.
        day: String,
        /// Whole days since then.
        ago: i64,
        /// After how many days it is too old (`Site::canary_days`).
        most: u16,
        old: bool,
    },
}

fn days(n: i64) -> String {
    match n {
        1 => "1 day".to_owned(),
        n => format!("{n} days"),
    }
}

/// What such a statement is for, since the word "canary" says nothing to most readers.
const WHY: &str = "Some operators sign a statement again and again, to say that nothing has happened that they may not tell you. If it is late or gone, that can be a \
                   warning.";

/// What the page says of `canary`, whose file is at the path `file`.
pub fn canary(canary: &Canary, file: &str) -> Vec<Block> {
    let mut checked = "This same site checked the signature";
    let words = match canary {
        Canary::Missing => {
            let words = "The operator of this site has no signed statement here now. If there was one before, ask the operator why, some other way than \
                         through this site.";
            return vec![Block::Say(WHY.to_owned()), Block::Say(words.to_owned())];
        }
        Canary::NoKey => {
            checked = "This site did not check the signature";
            "There is a statement here, but this site doesn't have the operator's key, so it can't say who signed it. Don't rely on it.".to_owned()
        }
        Canary::Unconfirmed => {
            "There is a statement here, but its signature doesn't show that the operator signed it as it stands. Don't rely on it.".to_owned()
        }
        Canary::Signed { day, ago, most, old } => {
            let when = if *ago == 0 { "less than a day ago".to_owned() } else { format!("{} ago", days(*ago)) };
            let signed = format!("The operator's key signed the statement on {day}, {when}.");
            if *old {
                format!("{signed} That is too old: a new one was due after {}. Don't rely on it.", days(i64::from(*most)))
            } else {
                format!("{signed} A new one is due when it is {} old.", days(i64::from(*most)))
            }
        }
    };
    vec![
        Block::Say(WHY.to_owned()),
        Block::Say(words),
        Block::Links(vec![(file.to_owned(), "Read the statement".to_owned())]),
        Block::Say(format!(
            "This page doesn't know what the statement says, so read it. {checked}, and someone who controls the site could write these words too. To be \
             sure, save the statement and check its signature on your own computer, with the operator's key from another place."
        )),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(of: &Canary) -> String {
        crate::served::lines(&canary(of, "/canary.txt")).join("\n").replace("&#39;", "'")
    }

    #[test]
    fn only_a_recent_statement_of_the_operator_s_is_said_with_no_warning() {
        let signed = |ago, old| Canary::Signed { day: "May 1, 2027".into(), ago, most: 30, old };
        let recent = words(&signed(1, false));
        assert!(recent.contains("on May 1, 2027, 1 day ago. A new one is due when it is 30 days old."), "{recent}");
        assert!(words(&signed(0, false)).contains("less than a day ago"));
        assert!(!recent.contains("Don't rely") && recent.contains("href=\"/canary.txt\""), "{recent}");
        for doubt in [signed(31, true), Canary::Unconfirmed, Canary::NoKey] {
            assert!(words(&doubt).contains("Don't rely on it."), "{doubt:?}");
        }
    }

    #[test]
    fn every_state_with_a_statement_says_that_this_site_judged_it_and_a_missing_one_has_no_link() {
        for said in [Canary::Unconfirmed, Canary::Signed { day: "May 1, 2027".into(), ago: 3, most: 30, old: false }] {
            assert!(words(&said).contains("This same site checked"), "{said:?}");
        }
        assert!(words(&Canary::NoKey).contains("did not check"), "it can't have");
        let missing = words(&Canary::Missing);
        assert!(missing.contains("ask the operator why") && !missing.contains("href"), "{missing}");
    }
}
