//! `robots.txt` (RFC 9309), read for the one product token WebCraft answers to, from hostile text: lines and the
//! text are capped, and matching is iterative over a bounded pattern.

use std::time::Duration;

/// The most lines of a `robots.txt` read; the rest is ignored.
const MAX_LINES: usize = 10_000;
/// The longest line read, in bytes; a longer one is cut.
const MAX_LINE: usize = 2048;
/// The longest `Crawl-delay` honoured, whatever the file asks for.
const MAX_DELAY: Duration = Duration::from_secs(10);

/// What a site's `robots.txt` lets WebCraft fetch.
#[derive(Clone, Debug, Default)]
pub struct Robots {
    /// `(allow, pattern)` in the order written; empty patterns are dropped.
    rules: Vec<(bool, String)>,
    /// Every path is refused (the file could not be had: RFC 9309 treats a server error as "refuse all").
    deny_all: bool,
    /// The `Crawl-delay` of the group that applies, capped.
    pub delay: Option<Duration>,
    /// The `Sitemap:` lines, wherever they stand.
    pub sitemaps: Vec<String>,
}

impl Robots {
    /// No file: everything may be fetched.
    pub fn allow_all() -> Robots {
        Robots::default()
    }

    /// Whether this is [`Robots::deny_all`]: the file could not be had.
    pub fn is_deny_all(&self) -> bool {
        self.deny_all
    }

    /// The file could not be read: nothing may be fetched.
    pub fn deny_all() -> Robots {
        Robots { deny_all: true, ..Robots::default() }
    }

    /// Reads `text`, keeping the group for the product token `agent` (case-insensitive), or else the `*` group.
    pub fn parse(text: &str, agent: &str) -> Robots {
        #[derive(Default)]
        struct Group {
            agents: Vec<String>,
            rules: Vec<(bool, String)>,
            delay: Option<Duration>,
            open: bool,
        }
        let agent = agent.to_ascii_lowercase();
        let mut groups: Vec<Group> = Vec::new();
        let mut sitemaps = Vec::new();
        for raw in text.lines().take(MAX_LINES) {
            let mut end = raw.len().min(MAX_LINE);
            while !raw.is_char_boundary(end) {
                end -= 1;
            }
            let line = raw.get(..end).unwrap_or("");
            let line = line.split('#').next().unwrap_or("").trim();
            let Some((key, value)) = line.split_once(':') else { continue };
            let (key, value) = (key.trim().to_ascii_lowercase(), value.trim());
            match key.as_str() {
                "user-agent" => {
                    if groups.last().is_none_or(|g| !g.open) {
                        groups.push(Group { open: true, ..Group::default() });
                    }
                    if let Some(g) = groups.last_mut() {
                        g.agents.push(value.to_ascii_lowercase());
                    }
                }
                "allow" | "disallow" => {
                    if let Some(g) = groups.last_mut() {
                        g.open = false;
                        if !value.is_empty() {
                            g.rules.push((key == "allow", value.to_owned()));
                        }
                    }
                }
                "crawl-delay" => {
                    if let Some(g) = groups.last_mut() {
                        g.open = false;
                        if let Ok(seconds) = value.parse::<f64>()
                            && seconds.is_finite()
                            && seconds > 0.0
                        {
                            g.delay = Some(Duration::from_secs_f64(seconds.min(MAX_DELAY.as_secs_f64())));
                        }
                    }
                }
                "sitemap" => {
                    if !value.is_empty() && sitemaps.len() < 50 {
                        sitemaps.push(value.to_owned());
                    }
                }
                _ => {
                    if let Some(g) = groups.last_mut() {
                        g.open = false;
                    }
                }
            }
        }
        let named = groups.iter().any(|g| g.agents.contains(&agent));
        let mut robots = Robots { sitemaps, ..Robots::default() };
        for g in groups.into_iter().filter(|g| g.agents.iter().any(|a| if named { *a == agent } else { a == "*" })) {
            robots.rules.extend(g.rules);
            robots.delay = robots.delay.or(g.delay);
        }
        robots
    }

    /// Whether `path` (the path and query of a URL, starting with `/`) may be fetched: the longest matching rule wins, and an
    /// allow wins a tie.
    pub fn allowed(&self, path: &str) -> bool {
        if self.deny_all {
            return false;
        }
        let mut best: Option<(usize, bool)> = None;
        for (allow, pattern) in &self.rules {
            if matches(pattern, path) {
                let length = pattern.len();
                best = match best {
                    Some((l, a)) if l > length || (l == length && a) => Some((l, a)),
                    _ => Some((length, *allow)),
                };
            }
        }
        best.is_none_or(|(_, allow)| allow)
    }
}

/// Whether `pattern` (a prefix with `*` for any run of characters, and a final `$` for the end) matches the start of `path`.
fn matches(pattern: &str, path: &str) -> bool {
    let (pattern, anchored) = match pattern.strip_suffix('$') {
        Some(p) => (p, true),
        None => (pattern, false),
    };
    let pieces: Vec<&str> = pattern.split('*').collect();
    let Some((first, rest)) = pieces.split_first() else { return true };
    let Some(mut at) = path.strip_prefix(first) else { return false };
    let Some((last, middle)) = rest.split_last() else {
        // No `*`: a prefix, or the whole path when anchored.
        return !anchored || at.is_empty();
    };
    for piece in middle {
        match at.find(piece) {
            Some(i) => at = at.get(i + piece.len()..).unwrap_or(""),
            None => return false,
        }
    }
    if anchored { at.ends_with(last) } else { at.contains(last) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_group_for_webcraft_beats_the_star_group() {
        let r = Robots::parse("User-agent: *\nDisallow: /\n\nUser-agent: WebCraft\nDisallow: /private\n", "WebCraft");
        assert!(r.allowed("/a"));
        assert!(!r.allowed("/private/x"));
        let r = Robots::parse("User-agent: *\nDisallow: /\n", "WebCraft");
        assert!(!r.allowed("/a"));
    }

    #[test]
    fn the_longest_rule_wins_and_allow_wins_a_tie() {
        let r = Robots::parse("User-agent: *\nDisallow: /a\nAllow: /a/b\nDisallow: /c\nAllow: /c\n", "WebCraft");
        assert!(!r.allowed("/a/x"));
        assert!(r.allowed("/a/b/c"));
        assert!(r.allowed("/c"));
    }

    #[test]
    fn wildcards_and_the_end_anchor() {
        let r = Robots::parse("User-agent: *\nDisallow: /*.pdf$\nDisallow: /tmp*/x\n", "WebCraft");
        assert!(!r.allowed("/a/b.pdf"));
        assert!(r.allowed("/a/b.pdf?x=1"));
        assert!(!r.allowed("/tmp1/x"));
        assert!(r.allowed("/tmp1/y"));
    }

    #[test]
    fn several_agents_share_a_group_and_an_empty_disallow_allows_everything() {
        let r = Robots::parse("User-agent: a\nUser-agent: webcraft\nDisallow: /x\n\nUser-agent: *\nDisallow:\n", "WebCraft");
        assert!(!r.allowed("/x"));
        let r = Robots::parse("User-agent: *\nDisallow:\n", "WebCraft");
        assert!(r.allowed("/x"));
    }

    #[test]
    fn crawl_delay_is_capped_and_sitemaps_are_listed() {
        let r = Robots::parse("Sitemap: https://x.test/s.xml\nUser-agent: *\nCrawl-delay: 9999\n", "WebCraft");
        assert_eq!(r.delay, Some(MAX_DELAY));
        assert_eq!(r.sitemaps, ["https://x.test/s.xml"]);
    }

    #[test]
    fn hostile_text_is_read_without_panic() {
        let long = format!("User-agent: *\nDisallow: /{}\n", "*a".repeat(100_000));
        let r = Robots::parse(&long, "WebCraft");
        assert!(r.allowed("/b"));
        let many = "User-agent: *\nDisallow: /*a*a*a*a*a*a*a*a*b\n".repeat(20_000);
        let _ = Robots::parse(&many, "WebCraft").allowed(&format!("/{}", "a".repeat(5000)));
        let _ = Robots::parse("\u{0}\u{ffff}:::#\n:\nuser-agent", "WebCraft");
    }

    #[test]
    fn deny_all_refuses_everything() {
        assert!(!Robots::deny_all().allowed("/"));
        assert!(Robots::allow_all().allowed("/"));
    }
}
