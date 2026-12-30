//! The words of the part that says what a form sends is sealed (WC-36d, `docs/design.md` §48.5), as [`Block`]s for [`crate::served`] to write. What
//! it promises is what `docs/design.md` §27.2 says sealing does, and no more.

use crate::served::Block;

/// A key that can be used now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Key {
    pub fingerprint: String,
    /// The last day on which it can be used, in the site's language. `None` for one with no end.
    pub ends: Option<String>,
}

/// A fingerprint as people compare it: in groups of four.
fn grouped(fingerprint: &str) -> String {
    let chars: Vec<char> = fingerprint.chars().collect();
    chars.chunks(4).map(|group| group.iter().collect::<String>()).collect::<Vec<_>>().join(" ")
}

/// What the page says of `keys`, the ones that can be used now, the one that ends last at the end; with `show`, each one's fingerprint. `None` when
/// another process does the sealing, so that this one can't know its keys: nothing is said of them then.
pub fn sealed(keys: Option<&[Key]>, show: bool) -> Vec<Block> {
    let known = keys.is_some();
    let keys = keys.unwrap_or_default();
    if known && keys.is_empty() {
        let words = "This form is closed at the moment. None of the keys that lock what it sends can be used, so what you send now is refused and not \
                     kept. Please come back another time.";
        return vec![Block::Say(words.to_owned())];
    }
    let who = match keys.len() {
        0 => "Only its keys open it.".to_owned(),
        1 => "One key opens it.".to_owned(),
        n => format!("There are {n} keys, and each of them opens it."),
    };
    let mut out = vec![
        Block::Say(format!("What you send here is locked before this site saves it. {who}")),
        Block::Say(
            "Without a key, and with the computers of today, someone who copies this site's disk or its backups can't read it. They can see that \
             something was sent, when, about how big it is and whether a picture came with it."
                .to_owned(),
        ),
        Block::Say(
            "This site can read what you send for a moment, while it locks it. Someone who controls the server at that moment could read it too, and see \
             the network address that it comes from."
                .to_owned(),
        ),
    ];
    if keys.iter().all(|k| k.ends.is_some())
        && let Some(day) = keys.last().and_then(|k| k.ends.as_ref())
    {
        let which = if keys.len() == 1 { "The key" } else { "The last of the keys" };
        out.push(Block::Say(format!("{which} can be used until {day}.")));
    }
    if show && !keys.is_empty() {
        let each = keys.iter().enumerate().map(|(n, key)| (format!("Key {}: {}", n + 1, grouped(&key.fingerprint)), None)).collect();
        out.push(Block::Each(each));
        out.push(Block::Say(
            "To be sure whose key it is, compare it with the one that its owner gave you some other way: this page comes from the same server as the form."
                .to_owned(),
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(fingerprint: &str, ends: Option<&str>) -> Key {
        Key { fingerprint: fingerprint.into(), ends: ends.map(str::to_owned) }
    }

    fn words(blocks: &[Block]) -> String {
        crate::served::lines(blocks).join("\n")
    }

    #[test]
    fn with_no_key_the_form_is_said_to_be_closed_and_nothing_is_promised() {
        for show in [false, true] {
            let out = words(&sealed(Some(&[]), show));
            assert!(out.contains("closed at the moment") && !out.contains("locked before"), "{out}");
        }
    }

    #[test]
    fn keys_that_another_process_holds_are_neither_counted_nor_called_missing() {
        let out = words(&sealed(None, true));
        assert!(out.contains("locked before this site saves it. Only its keys") && !out.contains("closed") && !out.contains("Key 1"), "{out}");
    }

    #[test]
    fn it_says_how_many_keys_until_when_and_their_fingerprints_only_when_asked() {
        let keys = [key("ABCDEF0123456789", Some("May 1, 2027")), key("0011223344556677", Some("June 1, 2027"))];
        let out = words(&sealed(Some(&keys), false));
        assert!(out.contains("There are 2 keys") && out.contains("until June 1, 2027"), "{out}");
        assert!(!out.contains("ABCD"), "{out}");
        assert!(words(&sealed(Some(&keys), true)).contains("Key 1: ABCD EF01 2345 6789"));
        let one = words(&sealed(Some(&[keys[0].clone(), key("99", None)]), false));
        assert!(!one.contains("until"), "a key with no end keeps the form open: {one}");
        assert!(words(&sealed(Some(&keys[..1]), false)).contains("One key opens it."));
    }
}
