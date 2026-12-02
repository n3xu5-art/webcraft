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
    for f in &mut site.fonts {
        f.name = f.id.clone();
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

/// What a generated site holds of type, to say the property test did exercise it: fonts, faces, elements with each of the
/// five properties, and the theme's two.
#[derive(Default, Debug)]
#[allow(dead_code)]
pub struct TypeCount {
    pub fonts: usize,
    pub faces: usize,
    pub font: usize,
    pub weight: usize,
    pub line_height: usize,
    pub letter_spacing: usize,
    pub case: usize,
    pub theme: usize,
}

#[allow(dead_code)]
impl TypeCount {
    pub fn add(&mut self, site: &Site) {
        self.fonts += site.fonts.len();
        self.faces += site.fonts.iter().map(|f| f.files.len()).sum::<usize>();
        self.theme += usize::from(site.theme.font.is_some()) + usize::from(site.theme.line_height.is_some());
        for page in &site.pages {
            let mut stack: Vec<&Element> = page.body.iter().collect();
            while let Some(el) = stack.pop() {
                let s = &el.style;
                self.font += usize::from(s.font.is_some());
                self.weight += usize::from(s.weight.is_some());
                self.line_height += usize::from(s.line_height.is_some());
                self.letter_spacing += usize::from(s.letter_spacing.is_some());
                self.case += usize::from(s.case.is_some());
                stack.extend(el.children.iter());
            }
        }
    }

    /// Every kind was made, many times over.
    pub fn assert_enough(&self) {
        let all = [self.fonts, self.faces, self.font, self.weight, self.line_height, self.letter_spacing, self.case, self.theme];
        assert!(all.iter().all(|n| *n > 50), "the generator makes too little type: {self:?}");
    }
}
