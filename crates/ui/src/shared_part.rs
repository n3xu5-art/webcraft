//! Parts that pages share (`docs/design.md` §40) in the window: what Properties says of the selected element, and the rows of Insert….

use egui::Ui;
use webcraft_edit::ElementPath;
use webcraft_model::{Element, Site, parts, places};

use crate::App;
use crate::fits::Trial;
use crate::tips::Tip;
use crate::{tf, tr};

/// Where the selected element stands.
pub(crate) enum Standing {
    /// In no part. Whether it can become one: a part holds no other.
    Own(bool),
    /// It is a copy of this part, which this many places have.
    Copy(String, usize),
    /// It is inside a copy of one.
    Inside(String, usize),
}

/// Where the element at `path` stands.
pub(crate) fn standing(site: &Site, body: &[Element], path: &ElementPath) -> Standing {
    let mut list = body;
    for (depth, index) in path.iter().enumerate() {
        let Some(el) = list.get(*index) else { break };
        let last = depth + 1 == path.len();
        if let Some(name) = &el.part {
            let count = places(site, name);
            return if last { Standing::Copy(name.clone(), count) } else { Standing::Inside(name.clone(), count) };
        }
        if last {
            return Standing::Own(!holds_a_part(&el.children));
        }
        list = &el.children;
    }
    Standing::Own(false)
}

fn holds_a_part(list: &[Element]) -> bool {
    let mut todo: Vec<&Element> = list.iter().collect();
    while let Some(el) = todo.pop() {
        if el.part.is_some() {
            return true;
        }
        todo.extend(&el.children);
    }
    false
}

/// What a new part is first called: after the element's name, else its tag, and nothing the site has.
pub(crate) fn name_for(site: &Site, element: &Element) -> String {
    let there = parts(site);
    let tag = crate::layers::tag_name(&element.tag);
    let base = Some(crate::pages::suggest_slug(&element.name)).filter(|name| webcraft_model::valid_slug(name)).unwrap_or(tag);
    crate::backend_area::fresh_name(&base, |name| there.contains_key(name))
}

/// What the group says, and what was pressed: `Some(None)` to share it, `Some(Some(…))` for the new name of a copy, an empty one to stop.
pub(crate) fn sentence(standing: &Standing) -> String {
    match standing {
        Standing::Own(_) => tr("Only on this page. Shared, it is one part that every page can have, changed in one place.").to_owned(),
        Standing::Copy(_, 1) => tr("Shared, and only here so far. To add it to another page, open that page and choose it in Insert….").to_owned(),
        Standing::Copy(_, places) => tf("Shared by {places} places. A change here is made in all of them.", &[("places", &places.to_string())]),
        Standing::Inside(name, places) => tf(
            "In the shared part {name}, which {places} places have. A change here is made in all of them.",
            &[("name", name), ("places", &places.to_string())],
        ),
    }
}

/// The buttons of the group. `true` to share the element or to stop sharing this copy.
pub(crate) fn button(ui: &mut Ui, standing: &Standing) -> bool {
    let (label, tip) = match standing {
        Standing::Own(true) => {
            (tr("Share with other pages"), tr("Makes this one part for the whole site. Whatever is the same on other pages becomes that part too."))
        }
        Standing::Copy(..) => (tr("Stop sharing here"), tr("Makes this copy a part of this page alone. The other pages keep theirs.")),
        Standing::Own(false) | Standing::Inside(..) => return false,
    };
    ui.button(label).tip(tip).clicked()
}

impl App {
    /// The site's shared parts that fit where the selection is, by name.
    pub(crate) fn shared_parts_that_fit(&self) -> Vec<String> {
        let mut trial = Trial::new(self.doc.site(), self.doc.page(), self.doc.selection());
        parts(self.doc.site()).into_iter().filter(|(_, part)| trial.place(part).is_ok()).map(|(name, _)| name).collect()
    }

    /// Adds the shared part `name` where the selection is.
    pub(crate) fn insert_shared_part(&mut self, name: &str) {
        if let Some(part) = parts(self.doc.site()).remove(name) {
            self.insert_element(part, name);
        }
    }
}
