//! What "the same site" means after an export and an import: all but the names export doesn't write
//! (layers, breakpoint ids, colour names, the site's own name), and the things that write nothing (an
//! override that changes nothing from the width below, a breakpoint nothing changes at).

use webcraft_import::breakpoint_id;
use webcraft_model::{Element, Overrides, Site};

pub fn normalised(site: &Site) -> Site {
    let mut site = site.clone();
    site.name = String::new();
    for t in &mut site.tokens {
        t.name = t.id.clone();
    }
    site.breakpoints.sort_by(|a, b| a.min_width.total_cmp(&b.min_width));
    let ids: Vec<(String, String)> = site.breakpoints.iter().map(|b| (b.id.clone(), breakpoint_id(b.min_width))).collect();
    let mut used = std::collections::BTreeSet::new();
    for page in &mut site.pages {
        let mut stack: Vec<&mut Element> = page.body.iter_mut().collect();
        while let Some(el) = stack.pop() {
            el.name = String::new();
            let mut at = std::mem::take(&mut el.at);
            let (mut layout, mut width) = (el.layout.clone(), el.width);
            for (old, new) in &ids {
                let Some(o) = at.remove(old) else { continue };
                let mut kept = Overrides::default();
                if let Some(l) = o.layout.filter(|l| *l != layout) {
                    layout = l.clone();
                    kept.layout = Some(l);
                }
                if let Some(w) = o.width.filter(|w| *w != width) {
                    width = w;
                    kept.width = Some(w);
                }
                if kept != Overrides::default() {
                    used.insert(new.clone());
                    el.at.insert(new.clone(), kept);
                }
            }
            stack.extend(el.children.iter_mut());
        }
    }
    for b in &mut site.breakpoints {
        b.id = breakpoint_id(b.min_width);
    }
    site.breakpoints.retain(|b| used.contains(&b.id));
    site
}
