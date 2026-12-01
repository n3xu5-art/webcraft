//! The stylesheet before any page is read: WebCraft's own base rules taken out, the colours turned
//! into tokens, and the widths the sheet uses.

use std::collections::BTreeSet;

use webcraft_export::base_rules;
use webcraft_htmlread::css::{CssLimits, Media, Sheet};
use webcraft_model::{Colour, Token, valid_slug};

use crate::{MAX_BREAKPOINTS, report::Report};

/// What a token's value is rewritten to in the copy of the sheet that pages are cascaded with, so
/// that `var(--id)` comes out of the cascade as a reference and not as the colour it holds. A page
/// that writes this text itself as a value, naming one of the sheet's colours, is read as using
/// that colour; nothing else can be mistaken for it.
pub(crate) const TOKEN_MARK: &str = "webcraft-token(";

pub(crate) struct Prepared {
    pub(crate) sheet: Sheet,
    /// The breakpoints a Tailwind input's `@theme` names, as variant names with their widths.
    pub(crate) breakpoints: Vec<(String, f64)>,
    /// The stylesheet is a Tailwind input.
    pub(crate) tailwind: bool,
    pub(crate) tokens: Vec<Token>,
    /// The `min-width`s the sheet uses, smallest first.
    pub(crate) widths: Vec<f64>,
}

impl Prepared {
    pub(crate) fn token_ids(&self) -> BTreeSet<String> {
        self.tokens.iter().map(|t| t.id.clone()).collect()
    }
}

fn is_root_only(rule: &webcraft_htmlread::css::Rule) -> bool {
    rule.selectors.iter().all(|s| s.root && s.ty.is_none() && s.classes.is_empty())
}

pub(crate) fn prepare(css: &str, report: &mut Report) -> Prepared {
    // A Tailwind input is read as the plain stylesheet it means (`tailwind.rs`).
    let input = crate::tailwind::read_input(css, report);
    let (breakpoints, tailwind) = input.as_ref().map_or((Vec::new(), false), |i| (i.breakpoints.clone(), true));
    let mut sheet = Sheet::parse(input.as_ref().map_or(css, |i| i.css.as_str()), CssLimits::default());
    // WebCraft's own rules are not the designer's: take out every rule that is exactly one of them,
    // and the selectors the reader skipped in them (`*::before`). A Tailwind input's base layer also
    // holds the rules that put back what preflight takes away.
    // The rule a plain player brings is WebCraft's own too.
    let own = if tailwind {
        format!("{}{}{}", base_rules(), webcraft_export::tailwind::restore_rules(), webcraft_export::video::VIDEO_RULES)
    } else {
        format!("{}{}", base_rules(), webcraft_export::video::VIDEO_RULES)
    };
    let base = Sheet::parse(&own, CssLimits::default());
    sheet.rules.retain(|r| !base.rules.contains(r));
    let mut own_skips = base.skipped.clone();
    sheet.skipped.retain(|s| match own_skips.iter().position(|b| b == s) {
        Some(i) => {
            own_skips.remove(i);
            false
        }
        None => true,
    });
    for s in &sheet.skipped {
        report.add("", &[], format!("`{}` in the stylesheet", s.text), format!("this isn't read ({})", s.reason));
    }
    if sheet.truncated {
        report.add("", &[], "the end of the stylesheet".to_owned(), "the stylesheet is over the reader's limits, so the rest wasn't read".to_owned());
    }

    // Colours: `:root` custom properties, and the dark block's.
    let mut tokens: Vec<Token> = Vec::new();
    let mut darks: Vec<(String, Colour)> = Vec::new();
    for rule in &mut sheet.rules {
        if !is_root_only(rule) {
            if matches!(rule.media, Media::Dark | Media::MinWidthDark(_)) {
                for d in &rule.decls {
                    report.add_once(
                        "",
                        format!("dark {} {}", d.name, d.value),
                        &[],
                        format!("`{}: {}` in a dark-mode rule", d.name, d.value),
                        "dark mode only changes the colours of `:root`".to_owned(),
                    );
                }
            }
            continue;
        }
        let media = rule.media;
        for d in &mut rule.decls {
            let Some(id) = d.name.strip_prefix("--") else { continue };
            let known = matches!(media, Media::All | Media::Dark);
            if !known {
                report.add_once(
                    "",
                    format!("{} {}", d.name, d.value),
                    &[],
                    format!("`{}: {}`", d.name, d.value),
                    "only plain and dark-mode `:root` colours are read".to_owned(),
                );
                continue;
            }
            if !valid_slug(id) {
                report.add_once(
                    "",
                    d.name.clone(),
                    &[],
                    format!("the custom property `{}`", d.name),
                    "colour names use only a-z, 0-9 and -".to_owned(),
                );
                continue;
            }
            let Ok(colour) = Colour::parse(&d.value) else {
                report.add_once(
                    "",
                    format!("{} {}", d.name, d.value),
                    &[],
                    format!("`{}: {}`", d.name, d.value),
                    "only colours like #1d2a3a are kept (as tokens)".to_owned(),
                );
                continue;
            };
            if media == Media::Dark {
                darks.push((id.to_owned(), colour));
            } else {
                match tokens.iter_mut().find(|t| t.id == id) {
                    Some(t) => t.light = colour,
                    None => tokens.push(Token { id: id.to_owned(), name: id.to_owned(), light: colour, dark: None, role: Default::default() }),
                }
                d.value = format!("{TOKEN_MARK}{id})");
            }
        }
    }
    for (id, colour) in darks {
        match tokens.iter_mut().find(|t| t.id == id) {
            Some(t) => t.dark = Some(colour),
            None => report.add_once(
                "",
                format!("dark --{id}"),
                &[],
                format!("the dark value of `--{id}`"),
                "no light value of that name is set".to_owned(),
            ),
        }
    }

    // The widths.
    let mut widths: Vec<f64> = sheet
        .rules
        .iter()
        .filter_map(|r| match r.media {
            Media::MinWidth(n) if n.is_finite() && n > 0.0 => Some(n),
            _ => None,
        })
        .collect();
    widths.sort_by(f64::total_cmp);
    widths.dedup();
    Prepared { sheet, breakpoints, tailwind, tokens, widths }
}

/// `widths` smallest first without repeats, and at most [`MAX_BREAKPOINTS`] of them (the rest are said
/// to be left out).
pub(crate) fn cap_widths(widths: &mut Vec<f64>, report: &mut Report) {
    widths.sort_by(f64::total_cmp);
    widths.dedup();
    if widths.len() > MAX_BREAKPOINTS {
        report.add(
            "",
            &[],
            "some widths in the stylesheet".to_owned(),
            format!("only the first {MAX_BREAKPOINTS} different min-widths are read as breakpoints"),
        );
        widths.truncate(MAX_BREAKPOINTS);
    }
}
