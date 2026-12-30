//! The agent tools of the rated catalogue (`docs/design.md` §15.5, WC-17b): `list_widgets`, `insert_widget` and
//! `site_rating`. They say what the window says (`crate::rating` makes the sentences for both), place a widget through the
//! same `Command::Add` as Insert, so `Document::apply` judges it (roles and handover as for any add), and never place
//! anything that brings another party in: those are added in WebCraft's window (WC-17c adds the confirmation).

use serde::{Deserialize, Serialize};
use serde_json::Value;
use webcraft_catalogue::{Kind, Part, PartKind, Rating, get, widgets};
use webcraft_edit::{Command, ElementPath};

use crate::App;
use crate::control::{arguments, json};
use crate::fits::Trial;
use crate::tr;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ListArgs {
    min: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct InsertArgs {
    id: String,
    path: Option<ElementPath>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NoArgs {}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct WidgetOut {
    id: String,
    name: String,
    code: String,
    meaning: String,
    /// Who gets to see a visitor's data because of it.
    visitors_data: &'static str,
    /// What a part that holds a secret protects, what it doesn't, and what stands behind that.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    protection: Vec<String>,
    /// The day it was rated; `None` when it hasn't been.
    rated: Option<String>,
}

#[derive(Serialize)]
struct Widgets {
    widgets: Vec<WidgetOut>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Inserted {
    changed: bool,
    path: ElementPath,
    open_page: usize,
    said: String,
    code: String,
}

#[derive(Serialize)]
struct PartOut {
    /// `accessibility` or `security`: the digit this part set.
    sets: &'static str,
    page: String,
    path: ElementPath,
    kind: &'static str,
    name: String,
}

#[derive(Serialize)]
struct PageOut {
    page: String,
    code: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SiteOut {
    /// `None` when there is nothing on the site to rate.
    code: Option<String>,
    meaning: Option<String>,
    said: String,
    /// Who gets to see a visitor's data, and because of what.
    visitors_data: String,
    parts: Vec<PartOut>,
    pages: Vec<PageOut>,
}

fn part_out(sets: &'static str, part: &Part) -> PartOut {
    let kind = match part.kind {
        PartKind::Widget { .. } => "widget",
        PartKind::Element { .. } => "element",
        PartKind::Island => "code",
        PartKind::PageCode => "page code",
        PartKind::StyleIsland => "stylesheet code",
        PartKind::Component { .. } => "component",
        PartKind::SignIn { .. } => "sign-in",
    };
    PartOut { sets, page: part.page.clone(), path: part.path.clone(), kind, name: part.name.clone() }
}

impl App {
    /// `list_widgets`: every widget with its code, its words and the day it was rated, those at or above `min` (`"AS32"`) on
    /// both axes. A digit that isn't rated is below every digit.
    pub(crate) fn tool_list_widgets(&mut self, params: &Value) -> Result<Value, String> {
        let ListArgs { min } = arguments(params)?;
        let floor = match min {
            None => None,
            Some(text) => match Rating::parse(&text) {
                Some(code) if code.letters.text().is_empty() => Some(code),
                _ => {
                    return Err(format!(
                        "{} {text:?}: {}",
                        tr("min is a code of two digits, like AS32, not"),
                        tr("a digit is 0 to 5, then 0 to 4, or X.")
                    ));
                }
            },
        };
        let widgets = widgets()
            .filter(|w| floor.as_ref().is_none_or(|min| w.rating().at_least(min)))
            .map(|w| WidgetOut {
                id: w.entry.id.clone(),
                name: w.entry.name.clone(),
                code: w.rating().to_string(),
                meaning: webcraft_catalogue::words::meaning(&w.rating()),
                visitors_data: webcraft_catalogue::words::sees_words(w.sees()),
                protection: webcraft_catalogue::words::protection_lines(&w.entry),
                rated: w.record.as_ref().map(|r| r.date.clone()),
            })
            .collect();
        json(Widgets { widgets })
    }

    /// `insert_widget`: places the widget as Insert does, after the element at `path` or inside it (the selection when `path`
    /// is left out, the end of the page when nothing is selected).
    pub(crate) fn tool_insert_widget(&mut self, params: &Value) -> Result<Value, String> {
        self.refuse_while_asking()?;
        let InsertArgs { id, path } = arguments(params)?;
        let Some(item) = get(&id) else {
            return Err(format!("{} {id:?}; {}", tr("There is no catalogue entry called"), tr("list_widgets lists the widgets.")));
        };
        match item.entry.kind {
            Kind::Widget => {}
            Kind::Element => return Err(format!("{} {}", item.entry.name, tr("is an element, not a widget: apply an add with its tag instead."))),
            Kind::ThirdParty => return Err(tr("Third-party features are added in WebCraft's window").to_owned()),
        }
        let page = self.doc.page();
        let element = webcraft_catalogue::place(item, self.doc.site(), page).map_err(|e| e.to_string())?;
        let selection = path.clone().or_else(|| self.doc.selection().cloned());
        if let Some(at) = &path
            && self.doc.open_page().and_then(|p| crate::layers::element_at(&p.body, at)).is_none()
        {
            return Err(format!("{} {at:?}", tr("There is no element at")));
        }
        let (command, _) = Trial::new(self.doc.site(), page, selection.as_ref())
            .place(&element)
            .map_err(|why| format!("{} {why}", tr("Couldn't change the page:")))?;
        let Command::Add { parent, index, .. } = &command else { return Err(tr("The widget didn't become an add.").to_owned()) };
        let mut at_path = parent.clone();
        at_path.push(*index);
        let (_, said) = self.agent_apply(vec![command])?;
        let _ = self.doc.select(Some(at_path.clone()));
        self.announced = (self.generation, self.doc.selection().cloned());
        json(Inserted { changed: true, path: at_path, open_page: self.doc.page(), said, code: item.rating().to_string() })
    }

    /// `site_rating`: the site's code, its words, the part that sets each digit and every page's code.
    pub(crate) fn tool_site_rating(&mut self, params: &Value) -> Result<Value, String> {
        let NoArgs {} = arguments(params)?;
        let rated = self.site_rating();
        let said = self.site_rating_line();
        let mut parts = Vec::new();
        if let Some(by) = &rated.rated.a_by {
            parts.push(part_out("accessibility", by));
        }
        if let Some(by) = &rated.rated.s_by {
            parts.push(part_out("security", by));
        }
        let nothing = rated.parts == 0;
        json(SiteOut {
            code: (!nothing).then(|| rated.rated.rating.to_string()),
            meaning: (!nothing).then(|| webcraft_catalogue::words::meaning(&rated.rated.rating)),
            said,
            visitors_data: self.site_sees_line(),
            parts,
            pages: rated.pages.iter().map(|p| PageOut { page: p.page.clone(), code: p.rated.rating.to_string() }).collect(),
        })
    }
}
