//! Pages that show data (WC-28b, `docs/design.md` §24.1): what `serve` reads for a page and how the page is written.
//!
//! **Writing.** The page is the export's own HTML, from the tree [`webcraft_export::site_ir_served`] builds at start, with holes, repeats
//! and addresses as typed data on it. [`webcraft_export::fill`] is the one place a value becomes markup: every value is text-escaped, or
//! attribute-escaped after the address rule, and no markup is ever read to find a hole. This module only decides *which* values.
//!
//! **Order of work for a request**, so a refused one costs nothing: the path is found in a table made at start (a path the site doesn't
//! have is a 404 before anything is read); the page's access is judged by the same gate as any page (the caller, [`crate::app`]); the
//! page's access is judged again against what it shows (defence in depth: the model's check was made at start, and this is the last
//! thing before a stored row leaves the server); only then are rows read, on the read-only connection, in at most [`READ_TIME`]; and
//! the page is written. An item's id is judged by its format before any query, and a row that isn't there is the site's own not-found
//! answer, the same as a path it doesn't have, so a page never says whether an id exists.
//!
//! **Logs:** one line when something goes wrong, naming the page (its slug, from the site file) and what went wrong in a few words. No
//! value, no id, no request path.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::time::Duration;

use axum::body::Body;
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::Response;
use chrono::{Datelike, Months, NaiveDate};
use openidconnect::url::Url;
use webcraft_export::fill::{self, Grid, Judge, PageFill, Row, Rows, Shown};
use webcraft_export::ir::SiteIr;
use webcraft_model::{
    ASKING, Element, Field, FieldKind, FilterBy, Page, RepeatFilter, RepeatGroup, RepeatOrder, SITE_SERVICE, SelectRows, ServedPart, Site, Tag,
    collections_shown, followed, hole_in, page_has_data,
};

use crate::ServeError;
use crate::app::{AppState, error, respond};
use crate::files::Files;
use crate::flow::literal;
use crate::months::Months as SiteMonths;
use crate::parts::{self, Places, Visit};
use crate::people::Person;
use crate::store::{Db, DbFault, Match, RowQuery};
use crate::value::Value;

/// How long a request has to read its rows.
pub const READ_TIME: Duration = Duration::from_secs(2);

/// The names holes read through a reference (`contact.name`, WC-38b): each reference, with the fields read of the row it refers to.
type Follows = BTreeMap<String, BTreeSet<String>>;

/// One repeat of a page: where it is, and what it shows.
struct Repeat {
    path: Vec<usize>,
    collection: String,
    filter: Option<RepeatFilter>,
    order: Option<RepeatOrder>,
    /// The designer's limit, if they set one.
    limit: Option<u32>,
    /// The query parameter that carries this repeat's cursor: `after` for the first repeat of a page, `after2` for the second, and so on.
    param: String,
    /// How its rows are grouped by month (#206e), if they are.
    group: Option<RepeatGroup>,
    /// The words for no rows, if it has any.
    empty: Option<String>,
    follows: Follows,
}

impl Repeat {
    /// The field and direction the rows are read in: a grouped repeat's by the field it groups by, earliest first unless its order says
    /// `desc` (the model allows no other field); any other by its order, if it has one.
    fn read_order(&self) -> Option<(&str, bool)> {
        match (&self.group, &self.order) {
            (Some(g), order) => Some((g.field.as_str(), order.as_ref().is_some_and(|o| o.desc))),
            (None, order) => order.as_ref().map(|o| (o.field.as_str(), o.desc)),
        }
    }
}

/// A total of a page (WC-38e): where it is, the rows it is of, and the field it adds up; without one it counts them.
struct Total {
    path: Vec<usize>,
    collection: String,
    filter: Option<RepeatFilter>,
    sum: Option<String>,
}

/// The month grid of a page (#206f): where it is, what it shows, and the item page its links lead to.
struct GridPlan {
    path: Vec<usize>,
    collection: String,
    field: String,
    title: String,
    /// The slug of the page that shows one row of the collection.
    item_page: String,
}

/// A page that shows data.
struct Plan {
    /// Its place in the site's pages, and so in the tree built for filling.
    index: usize,
    repeats: Vec<Repeat>,
    /// Its month grid, if it has one (the model allows at most one).
    grid: Option<GridPlan>,
    /// What the holes outside every repeat follow.
    follows: Follows,
    /// The choice lists that offer rows (WC-38d), and which.
    choices: Vec<(Vec<usize>, SelectRows)>,
    totals: Vec<Total>,
    /// The inputs it is searched by (WC-38f).
    searches: Vec<String>,
    /// The parts `serve` draws on it (WC-36), and where.
    parts: Vec<(Vec<usize>, ServedPart)>,
}

/// What a path asks for.
#[derive(Debug, PartialEq, Eq)]
pub struct Target {
    pub slug: String,
    /// The row's id, for an item page.
    pub id: Option<String>,
}

/// The pages of a site that show data, made once at start.
pub struct DataPages {
    ir: Option<SiteIr>,
    plans: HashMap<String, Plan>,
    /// The site's time zone and month names, for repeats grouped by month.
    months: SiteMonths,
    /// The operator's own limit on the rows one repeat or month grid reads for a request (`pages.rows` in `limits.toml`); `None`, the default, is no
    /// limit but the machine's.
    max_rows: Option<u32>,
    /// The site's own pages for signing in and the like.
    pub places: Places,
}

/// Every element of a page with its path, in document order, with an explicit stack.
fn elements(page: &Page) -> Vec<(Vec<usize>, &Element)> {
    let mut out = Vec::new();
    let mut todo: Vec<(Vec<usize>, &Element)> = page.body.iter().enumerate().rev().map(|(i, e)| (vec![i], e)).collect();
    while let Some((path, el)) = todo.pop() {
        for (i, child) in el.children.iter().enumerate().rev() {
            let mut p = path.clone();
            p.push(i);
            todo.push((p, child));
        }
        out.push((path, el));
    }
    out
}

/// The query parameter of the `n`th repeat (from 0) of a page.
fn param_of(n: usize) -> String {
    if n == 0 { "after".to_owned() } else { format!("after{}", n + 1) }
}

/// Whether `id` is shaped like the id of a row: what `serve` makes for one (32 lower-case hex digits). Judged before any query.
pub fn id_ok(id: &str) -> bool {
    id.len() == 32 && id.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

impl DataPages {
    /// The operator's limit on the rows a repeat or a month grid reads for one request (`pages.rows` in `limits.toml`): a repeat reads the smaller of it
    /// and its own limit, the rest a "More" link away; a month grid stops there and logs that it did.
    pub fn set_max_rows(&mut self, most: Option<u32>) {
        self.max_rows = most.map(|m| m.max(1));
    }

    /// The pages of `site` that show data, and the tree to fill them from.
    pub fn new(site: &Site) -> Result<Self, ServeError> {
        let mut plans = HashMap::new();
        for (index, page) in site.pages.iter().enumerate().filter(|(_, p)| page_has_data(p)) {
            let mut repeats: Vec<Repeat> = Vec::new();
            let mut grid = None;
            let mut follows = Follows::new();
            let mut choices = Vec::new();
            let mut totals = Vec::new();
            for (path, el) in elements(page) {
                if let Some((by, field)) = hole_in(el).and_then(followed) {
                    // Document order: an element is in the last repeat met or in none.
                    let of = repeats.last_mut().filter(|r| path.starts_with(&r.path)).map_or(&mut follows, |r| &mut r.follows);
                    of.entry(by.to_owned()).or_default().insert(field.to_owned());
                }
                if let Tag::Select { rows: Some(rows), .. } = &el.tag {
                    choices.push((path.clone(), rows.clone()));
                }
                if let Tag::Total { collection, filter, sum } = &el.tag {
                    totals.push(Total { path: path.clone(), collection: collection.clone(), filter: filter.clone(), sum: sum.clone() });
                }
                if let Tag::MonthGrid { collection, field, title } = &el.tag
                    && grid.is_none()
                {
                    let item_page = site.pages.iter().find(|p| p.item.as_deref() == Some(collection)).map(|p| p.slug.clone()).ok_or_else(|| {
                        ServeError::new(format!("the page {:?} has a month grid of {collection:?}, which no item page shows", page.slug))
                    })?;
                    grid =
                        Some(GridPlan { path: path.clone(), collection: collection.clone(), field: field.clone(), title: title.clone(), item_page });
                }
                if let Tag::Repeat { collection, filter, order, limit, group, empty } = &el.tag {
                    let param = param_of(repeats.len());
                    repeats.push(Repeat {
                        path,
                        collection: collection.clone(),
                        filter: filter.clone(),
                        order: order.clone(),
                        limit: *limit,
                        param,
                        group: group.clone(),
                        empty: empty.clone(),
                        follows: Follows::new(),
                    });
                }
            }
            let searches = webcraft_model::search_inputs(page).into_iter().map(str::to_owned).collect();
            plans.insert(
                page.slug.clone(),
                Plan { index, repeats, grid, follows, choices, totals, searches, parts: webcraft_model::served_parts(page) },
            );
        }
        let ir = if plans.is_empty() { None } else { Some(webcraft_export::site_ir_served(site).map_err(|e| ServeError::new(e.to_string()))?) };
        let months = SiteMonths::new(site).map_err(ServeError::new)?;
        Ok(Self { ir, plans, months, max_rows: None, places: Places::new(site) })
    }

    /// The day it is at `unix`, in the site's time zone.
    pub fn today(&self, unix: i64) -> Option<NaiveDate> {
        self.months.today(unix)
    }

    /// A day in the site's zone and language.
    pub fn day_in_words(&self, unix: i64) -> Option<String> {
        self.months.day_in_words(unix)
    }

    /// Whether the site's language has no month names of its own, so month headings are in English: said once at start.
    pub fn months_fell_back(&self) -> bool {
        self.months.fell_back && self.plans.values().any(|p| p.repeats.iter().any(|r| r.group.is_some()))
    }

    /// Whether the site has any page that shows data.
    pub fn any(&self) -> bool {
        !self.plans.is_empty()
    }

    /// Whether the page `slug` shows data.
    pub fn has(&self, slug: &str) -> bool {
        self.plans.contains_key(slug)
    }

    /// The slugs of the pages that show data.
    pub fn slugs(&self) -> impl Iterator<Item = &str> {
        self.plans.keys().map(String::as_str)
    }

    /// What `path` (a request path with its `%` escapes undone) asks for, when it is a page that shows data: `/` and `/<slug>.html` for
    /// a page, `/<slug>/<id>` for an item page. An item page has no address of its own without an id, and an id of the wrong shape is
    /// no address at all, so both are `None`, which the caller answers as it answers any path the site doesn't have.
    /// The slug of the page whose feed `path` asks for (#203g, #203h): `/<slug>.atom`, or `/<slug>.rss` for a podcast, for a page that
    /// has one. A feed is at one address only.
    pub fn feed_target(&self, site: &Site, path: &str) -> Option<String> {
        let (slug, ending) = path.strip_prefix('/')?.rsplit_once('.')?;
        let plan = self.plans.get(slug)?;
        let feed = site.pages.get(plan.index)?.feed.as_ref()?;
        (feed.ending() == ending).then(|| slug.to_owned())
    }

    pub fn target(&self, site: &Site, home: Option<&str>, path: &str) -> Option<Target> {
        let rest = path.strip_prefix('/')?;
        let plain = |slug: &str| -> Option<Target> {
            let plan = self.plans.get(slug)?;
            site.pages.get(plan.index).filter(|p| p.item.is_none())?;
            Some(Target { slug: slug.to_owned(), id: None })
        };
        if rest.is_empty() {
            return plain(home?);
        }
        if let Some((slug, id)) = rest.split_once('/') {
            let plan = self.plans.get(slug)?;
            site.pages.get(plan.index).filter(|p| p.item.is_some())?;
            return id_ok(id).then(|| Target { slug: slug.to_owned(), id: Some(id.to_owned()) });
        }
        plain(rest.strip_suffix(".html")?)
    }
}

/// What the site's files can answer for the checks of an address.
pub struct SiteJudge<'a> {
    pub files: &'a Files,
    /// `pages.bytes` in `limits.toml`: `usize::MAX` for no limit.
    pub most_bytes: usize,
}

impl Judge for SiteJudge<'_> {
    fn most_bytes(&self) -> usize {
        self.most_bytes
    }

    fn host(&self, value: &str) -> Option<String> {
        // `Url::parse` strips a tab or a newline and trims a space, which a browser does too; none of that is let through.
        let url = Url::parse(value).ok().filter(|_| !value.chars().any(|c| c.is_control() || c.is_whitespace()))?;
        url.host_str().filter(|h| !h.is_empty() && matches!(url.scheme(), "https" | "http")).map(str::to_owned)
    }

    fn file_ok(&self, path: &str) -> bool {
        crate::pictures::is_address(path) || (path != "/" && crate::app::unescape(path).is_some_and(|p| self.files.has(&p)))
    }
}

/// Why a page couldn't be drawn.
enum Fault {
    /// There is no such row.
    NotFound,
    /// The database was busy, or the time ran out.
    Busy,
    /// Anything else, in a few words for the log.
    Other(&'static str),
}

impl From<DbFault> for Fault {
    fn from(f: DbFault) -> Self {
        match f {
            DbFault::Busy => Fault::Busy,
            _ => Fault::Other(f.word()),
        }
    }
}

/// A value as it is shown: a number as the export writes its numbers, a yes-no as the word, a date as people write it, a list as its items
/// between commas.
fn shown(dates: &SiteMonths, kind: &FieldKind, value: &Value) -> Shown {
    let long = matches!(kind, FieldKind::LongText { .. } | FieldKind::Sealed);
    let text = match value {
        Value::Text(id) if crate::store::names_picture(kind) => format!("{}{id}", crate::pictures::PATH),
        Value::Text(t) => t.clone(),
        Value::Number(n) => fill::show_number(*n),
        Value::Bool(b) => (if *b { "yes" } else { "no" }).to_owned(),
        Value::List(items) => {
            let of = match kind {
                FieldKind::List { of } => of.as_ref(),
                other => other,
            };
            items.iter().map(|i| shown(dates, of, i).read().to_owned()).collect::<Vec<_>>().join(", ")
        }
    };
    Shown { text, long, sealed: kind.is_sealed(), date: dates.in_words(kind, value), size: None }
}

/// A row's values as the page shows them, each by its field's kind; `id` is text.
fn show_row(site: &Site, dates: &SiteMonths, collection: &str, row: &BTreeMap<String, Value>) -> Row {
    let Some(c) = site.backend.collection(collection) else { return Row::new() };
    row.iter()
        .filter_map(|(name, value)| match (name.as_str(), c.field(name)) {
            ("id", _) => Some((name.clone(), shown(dates, &FieldKind::Text { max: 64 }, value))),
            (_, Some(f)) => Some((name.clone(), shown(dates, &f.kind, value))),
            _ => None,
        })
        .collect()
}

/// What the query says for `name`: the first such pair of it.
fn asked(query: Option<&str>, name: &str) -> Option<String> {
    form_urlencoded::parse(query?.as_bytes()).take(crate::value::MAX_PAIRS).find(|(k, _)| k == name).map(|(_, v)| v.into_owned())
}

/// The open database that has the rows of `collection`.
fn db_of<'a>(st: &'a AppState, collection: &str) -> Result<&'a Db, Fault> {
    let service = st.site.backend.service_of_collection(collection).unwrap_or(SITE_SERVICE);
    st.db_of(service).ok_or(Fault::Other("the collection's database isn't here"))
}

/// The fields of `collection`.
fn fields_of<'a>(site: &'a Site, collection: &str) -> &'a [Field] {
    site.backend.collection(collection).map_or(&[], |c| &c.fields)
}

/// Adds to what each row (of these `fields`) shows the values its holes read through a reference (`contact.name`, WC-38b). A row referred
/// to is read once, however many refer to it; a reference with no value, or to a row that is gone, shows nothing.
async fn follow<'a>(
    st: &AppState,
    fields: &[Field],
    follows: &Follows,
    rows: impl IntoIterator<Item = (&'a BTreeMap<String, Value>, &'a mut Row)>,
) -> Result<(), Fault> {
    if follows.is_empty() {
        return Ok(());
    }
    let mut rows: Vec<_> = rows.into_iter().collect();
    for (by, wanted) in follows {
        let Some(FieldKind::Ref { collection: to }) = fields.iter().find(|f| f.name == *by).map(|f| &f.kind) else {
            return Err(Fault::Other("a hole follows a field that isn't a reference"));
        };
        let id_in = |row: &BTreeMap<String, Value>| if let Some(Value::Text(id)) = row.get(by) { Some(id.clone()) } else { None };
        let ids: BTreeSet<String> = rows.iter().filter_map(|(row, _)| id_in(row)).collect();
        let far = db_of(st, to)?.read_rows_by_id(to, &ids).await?;
        for (row, shows) in &mut rows {
            let Some(found) = id_in(row).and_then(|id| far.get(&id)) else { continue };
            let values = show_row(&st.site, &st.data.months, to, found).into_iter().filter(|(name, _)| wanted.contains(name));
            shows.extend(values.map(|(name, value)| (format!("{by}.{name}"), value)));
        }
    }
    Ok(())
}

/// What a filter asks for here, `today` being the day in the site's time zone: each field and what it must be, none for every row, and `None` for no row at all, when it asks for an input the page wasn't given or a
/// value its row doesn't have. So the rows are never all of them by mistake.
pub(crate) fn wanted<'a>(
    filter: Option<&'a RepeatFilter>,
    given: &BTreeMap<String, Value>,
    typed: &Row,
    who: Option<&str>,
    today: Option<NaiveDate>,
) -> Option<Vec<Match<'a>>> {
    let one = |f: &'a RepeatFilter| {
        // Days are stored as ISO 8601 writes them, so as text they are in order.
        let day = |days: i32| Some(Value::Text(today?.checked_add_signed(chrono::Duration::days(days.into()))?.format("%Y-%m-%d").to_string()));
        let (how, value) = match &f.by {
            FilterBy::Value(name) if name == ASKING => ("=", Value::Text(who?.to_owned())),
            FilterBy::Value(name) => ("=", given.get(name)?.clone()),
            FilterBy::Is(value) => ("=", literal(value)),
            FilterBy::IsNot(value) => ("IS NOT", literal(value)),
            FilterBy::BeforeDay(days) => ("<", day(*days)?),
            FilterBy::FromDay(days) => (">=", day(*days)?),
            FilterBy::Finds(_) => {
                let (input, fields) = f.finds()?;
                return Some(Match::finds(&f.field, fields, typed.get(&fill::typed(input)).map_or("", |v| v.text.as_str())));
            }
        };
        Some(Some(Match { field: f.field.as_str(), how, value }))
    };
    let each: Option<Vec<_>> = filter.into_iter().flat_map(RepeatFilter::each).map(one).collect();
    Some(each?.into_iter().flatten().collect())
}

/// Everything a page reads, or why it can't: the item's row, and the rows of each repeat.
async fn gather(
    st: &AppState,
    plan: &Plan,
    page: &Page,
    id: Option<&str>,
    query: Option<&str>,
    values: &BTreeMap<String, Value>,
    person: Option<&Person>,
) -> Result<PageFill, Fault> {
    let site = &st.site;
    let dates = &st.data.months;
    let who = person.map(|p| p.id.as_str());
    let mut fill = PageFill { asking: who.map(str::to_owned), ..PageFill::default() };
    // What a repeat's filter names: the page's inputs, or on an item page its row.
    let mut given = values;
    let row;
    match (&page.item, id) {
        (Some(collection), Some(id)) => {
            row = db_of(st, collection)?.read_row(collection, id).await?.ok_or(Fault::NotFound)?;
            let text = |f: &str| if let Some(Value::Text(t)) = row.get(f) { Some(t.as_str()) } else { None };
            let (id, roles) = person.map_or(("", &[][..]), |p| (p.id.as_str(), p.roles.as_slice()));
            // Someone else's row is answered as one that isn't there, so that its address says nothing.
            if site.backend.collection(collection).and_then(|c| c.shown_to.as_ref()).is_none_or(|to| !to.row_is_for(id, roles, text)) {
                return Err(Fault::NotFound);
            }
            fill.page = show_row(site, dates, collection, &row);
            follow(st, fields_of(site, collection), &plan.follows, [(&row, &mut fill.page)]).await?;
            given = &row;
        }
        (Some(_), None) => return Err(Fault::NotFound),
        (None, _) => {
            for input in &page.inputs {
                if let Some(v) = values.get(&input.name) {
                    fill.page.insert(input.name.clone(), shown(dates, &input.kind, v));
                }
            }
            follow(st, &page.inputs, &plan.follows, [(values, &mut fill.page)]).await?;
        }
    }
    for input in &plan.searches {
        if let Some(text) = asked(query, input) {
            fill.page.insert(fill::typed(input), shown(dates, &FieldKind::Text { max: 0 }, &Value::Text(text)));
        }
    }
    fill.title = webcraft_model::page_title(site, page, |name| fill.page.get(name).map(|v| v.read().to_owned()));
    let today = st.data.today((st.clock)());
    for repeat in &plan.repeats {
        let mut rows = Rows { param: repeat.param.clone(), empty: repeat.empty.clone(), ..Rows::default() };
        if let Some(wanted) = wanted(repeat.filter.as_ref(), given, &fill.page, who, today) {
            let after = asked(query, &repeat.param).filter(|v| id_ok(v));
            let set = db_of(st, &repeat.collection)?
                .read_rows(&RowQuery {
                    collection: &repeat.collection,
                    filter: &wanted,
                    between: None,
                    order: repeat.read_order(),
                    after: after.as_deref(),
                    limit: match (repeat.limit, st.data.max_rows) {
                        (Some(a), Some(b)) => Some(a.min(b)),
                        (a, b) => a.or(b),
                    },
                })
                .await?;
            rows.more = set.more;
            if let Some(g) = &repeat.group
                && let Some(field) = site.backend.collection(&repeat.collection).and_then(|c| c.field(&g.field))
            {
                rows.heads = st.data.months.heads(&field.kind, set.rows.iter().map(|(_, row)| row.get(&g.field)));
                rows.level = g.level;
            }
            rows.rows = set.rows.iter().map(|(id, row)| (id.clone(), show_row(site, dates, &repeat.collection, row))).collect();
            let read = set.rows.iter().map(|(_, row)| row).zip(rows.rows.iter_mut().map(|(_, shows)| shows));
            follow(st, fields_of(site, &repeat.collection), &repeat.follows, read).await?;
        }
        fill.repeats.insert(repeat.path.clone(), rows);
    }
    for Total { path, collection, filter, sum } in &plan.totals {
        let total = match wanted(filter.as_ref(), given, &fill.page, who, today) {
            Some(wanted) => db_of(st, collection)?.total(None, collection, &wanted, sum.as_deref()).await?,
            None => 0.0,
        };
        fill.totals.insert(path.clone(), fill::show_number(total));
    }
    for (path, SelectRows { collection, label }) in &plan.choices {
        let query = RowQuery { collection, filter: &[], between: None, order: None, after: None, limit: st.data.max_rows };
        let read = db_of(st, collection)?.read_rows(&query).await?.rows;
        let words = |row| show_row(site, dates, collection, row).remove(label).map(|s| s.read().to_owned()).unwrap_or_default();
        let mut options: Vec<(String, String)> = read.iter().map(|(id, row)| (id.clone(), words(row))).collect();
        // As a person looks for a name: capitals don't count.
        options.sort_by_cached_key(|(id, words)| (words.to_lowercase(), id.clone()));
        fill.options.insert(path.clone(), options);
    }
    measure(st, &mut fill).await?;
    if let Some(g) = &plan.grid {
        let grid = month_grid(st, g, query, db_of(st, &g.collection)?).await?;
        fill.grids.insert(g.path.clone(), grid);
    }
    Ok(fill)
}

/// Says of each picture that the page shows how large it is.
async fn measure(st: &AppState, fill: &mut PageFill) -> Result<(), Fault> {
    fn id_of(v: &Shown) -> Option<&str> {
        v.text.strip_prefix(crate::pictures::PATH).filter(|id| id_ok(id))
    }
    let rows = || std::iter::once(&fill.page).chain(fill.repeats.values().flat_map(|r| r.rows.iter().map(|(_, row)| row)));
    let ids: BTreeSet<&str> = rows().flat_map(BTreeMap::values).filter_map(id_of).collect();
    if ids.is_empty() {
        return Ok(());
    }
    let mut sizes = BTreeMap::new();
    for db in st.all_dbs().iter().map(|(_, db)| db).filter(|db| db.has_pictures()) {
        sizes.extend(db.picture_sizes(&ids).await?);
    }
    let rows = std::iter::once(&mut fill.page).chain(fill.repeats.values_mut().flat_map(|r| r.rows.iter_mut().map(|(_, row)| row)));
    for shown in rows.flat_map(BTreeMap::values_mut) {
        shown.size = id_of(shown).and_then(|id| sizes.get(id)).copied();
    }
    Ok(())
}

/// The month a request asks a grid for: `?month=2026-11`, the first such pair of the query, a year 1 to 9999 and a month 1 to 12.
fn asked_month(query: Option<&str>) -> Option<(i32, u32)> {
    let value = asked(query, "month")?;
    let (y, m) = value.split_once('-')?;
    if y.len() != 4 || m.len() != 2 || !y.bytes().chain(m.bytes()).all(|b| b.is_ascii_digit()) {
        return None;
    }
    let (y, m) = (y.parse::<i32>().ok()?, m.parse::<u32>().ok()?);
    ((1..=9999).contains(&y) && (1..=12).contains(&m)).then_some((y, m))
}

/// The first day of the month after `first`.
fn month_after(first: NaiveDate) -> Option<NaiveDate> {
    first.checked_add_months(Months::new(1))
}

/// A page's month grid (#206f): the month asked for, or this month in the site's time zone; the rows whose field is in it, read in that
/// field's order, every one of them (in batches of [`crate::store::GRID_BATCH`]); each put on its day with a link to its item page.
async fn month_grid(st: &AppState, g: &GridPlan, query: Option<&str>, db: &Db) -> Result<Grid, Fault> {
    let site = &st.site;
    let months = &st.data.months;
    let today = months.today((st.clock)());
    let (year, month) = asked_month(query).or_else(|| today.map(|t| (t.year(), t.month()))).unwrap_or((1970, 1));
    let first = NaiveDate::from_ymd_opt(year, month, 1).ok_or(Fault::Other("the month isn't a month"))?;
    let next = month_after(first).ok_or(Fault::Other("the month after isn't a month"))?;
    let prev = first.checked_sub_months(Months::new(1)).unwrap_or(first);
    let Some(field) = site.backend.collection(&g.collection).and_then(|c| c.field(&g.field)) else {
        return Err(Fault::Other("the grid's field isn't in the site"));
    };
    // Stored text is compared: a date as it is, a date and time with two days either side, since its offset may move its day.
    let spill = chrono::Days::new(if field.kind == FieldKind::DateTime { 2 } else { 0 });
    let from = first.checked_sub_days(spill).unwrap_or(first).format("%Y-%m-%d").to_string();
    let below = next.checked_add_days(spill).unwrap_or(next).format("%Y-%m-%d").to_string();
    // Every row of the month, a batch at a time, each batch going on from the last row of the one before (by field, then id).
    let mut rows = Vec::new();
    let most = st.data.max_rows.map_or(usize::MAX, |m| usize::try_from(m).unwrap_or(usize::MAX));
    loop {
        let left = most.saturating_sub(rows.len());
        let batch = u32::try_from(left).unwrap_or(u32::MAX).min(crate::store::GRID_BATCH);
        let after = rows.last().map(|(id, _): &(String, _)| id.clone());
        let set = db
            .read_rows(&RowQuery {
                collection: &g.collection,
                filter: &[],
                between: Some((&g.field, &from, &below)),
                order: Some((&g.field, false)),
                after: after.as_deref(),
                limit: Some(batch),
            })
            .await?;
        let read = set.rows.len();
        rows.extend(set.rows);
        if !set.more || read == 0 {
            break;
        }
        if rows.len() >= most {
            st.log(&format!(
                "a month grid of {:?}: the month has more rows than the operator's pages.rows (limits.toml); the rest aren't on the grid",
                g.collection
            ));
            break;
        }
    }
    let title_kind = site.backend.collection(&g.collection).and_then(|c| c.field(&g.title)).map_or(FieldKind::Text { max: 64 }, |f| f.kind.clone());
    let events = rows.iter().filter_map(|(id, row)| {
        let day = row.get(&g.field).and_then(|v| months.day_of(&field.kind, v))?;
        if day < first || day >= next {
            return None;
        }
        let name = match row.get(&g.title) {
            Some(v) => shown(months, &title_kind, v).read().to_owned(),
            None if g.title == "id" => id.clone(),
            None => String::new(),
        };
        Some((u8::try_from(day.day()).ok()?, format!("/{}/{id}", g.item_page), name))
    });
    let weekdays = months.weekdays();
    let lead = weekdays.iter().position(|(d, _, _)| *d == first.weekday()).unwrap_or(0);
    let days = u8::try_from((next - first).num_days()).unwrap_or(31);
    let today = today.filter(|t| *t >= first && *t < next).and_then(|t| u8::try_from(t.day()).ok());
    let weeks = fill::lay_out_month(lead, days, today, events);
    let ym = |d: NaiveDate| (i64::from(d.year()), u8::try_from(d.month()).unwrap_or(1));
    Ok(Grid {
        caption: months.heading(ym(first)),
        prev: ym(prev),
        next: ym(next),
        weekdays: weekdays.into_iter().map(|(_, short, full)| (short, full)).collect(),
        weeks,
    })
}

/// Whether `page` may show everything it shows: each collection a value of it comes from has a `shown_to`, and the page is at
/// least as strict. The model refuses a site that breaks this (`data_pages_ok`); this is asked again at run time. The sentence is for
/// the log.
pub fn may_show(site: &Site, page: &Page) -> Result<(), String> {
    for name in collections_shown(site, page) {
        let Some(c) = site.backend.collection(name) else { return Err("a collection it shows isn't in the site".to_owned()) };
        match &c.shown_to {
            Some(to) if webcraft_model::at_least_as_strict(&page.access, to) => {}
            Some(_) => return Err("the page is less strict than a collection it shows".to_owned()),
            None => return Err("a collection it shows isn't shown to anyone".to_owned()),
        }
    }
    Ok(())
}

/// The answer for the page `slug`, filled: the id of its row when it is an item page, the request's query for the cursors, and the values
/// a flow's answer gave its inputs. The caller has judged who may see the page, and says who is asking (`who`) when someone is
/// signed in. `visit` is what the parts that `serve` draws need, and `head` leaves the body out.
pub async fn page(
    st: &AppState,
    target: &Target,
    query: Option<&str>,
    values: &BTreeMap<String, Value>,
    who: Option<&Person>,
    visit: &Visit<'_>,
    head: bool,
) -> Response {
    let slug = target.slug.as_str();
    let (Some(plan), Some(ir)) = (st.data.plans.get(slug), st.data.ir.as_ref()) else {
        return crate::app::not_found();
    };
    let Some(page) = st.site.pages.get(plan.index) else { return crate::app::not_found() };
    let counters = st.status.page(slug);
    let sorry = || error(false, StatusCode::INTERNAL_SERVER_ERROR, "Something went wrong", None, "Something went wrong on our side.");
    if let Err(why) = may_show(&st.site, page) {
        counters.inspect(|c| c.refused());
        st.log(&format!("page {slug}: refused: {why}"));
        return sorry();
    }
    let mut gathered = match tokio::time::timeout(READ_TIME, gather(st, plan, page, target.id.as_deref(), query, values, who)).await {
        Ok(Ok(fill)) => fill,
        Ok(Err(Fault::NotFound)) => return crate::app::not_found(),
        Ok(Err(Fault::Busy)) | Err(_) => {
            st.log(&format!("page {slug}: the rows weren't read in time"));
            let mut r = error(false, StatusCode::SERVICE_UNAVAILABLE, "Try again", None, "The site is busy. Please try again in a moment.");
            r.headers_mut().insert(header::RETRY_AFTER, HeaderValue::from_static("1"));
            return r;
        }
        Ok(Err(Fault::Other(what))) => {
            st.log(&format!("page {slug}: {what}"));
            return sorry();
        }
    };
    let cookie = if plan.parts.is_empty() { None } else { parts::show(st, slug, &plan.parts, visit, &mut gathered).await };
    let judge = SiteJudge { files: &st.files, most_bytes: crate::Limits::count(st.limits.page_bytes) };
    let filled = match fill::render_filled(ir, plan.index, &gathered, &judge) {
        Some(Ok(f)) => f,
        Some(Err(_)) | None => {
            st.log(&format!("page {slug}: the page couldn't be written"));
            return sorry();
        }
    };
    if filled.refused_addresses > 0 {
        st.log(&format!("page {slug}: {} address(es) were left out for failing the address rule", filled.refused_addresses));
    }
    if filled.cut {
        st.log(&format!("page {slug}: it was cut short at {} bytes", judge.most_bytes));
    }
    counters.inspect(|c| c.rendered());
    let len = filled.html.len();
    let body = if head { Body::empty() } else { Body::from(filled.html.into_bytes()) };
    let mut r = respond(visit.said.map_or(StatusCode::OK, |s| s.status), "text/html; charset=utf-8", body);
    if let Some(cookie) = cookie {
        r.headers_mut().append(header::SET_COOKIE, cookie);
    }
    if head && let Ok(len) = HeaderValue::try_from(len.to_string()) {
        r.headers_mut().insert(header::CONTENT_LENGTH, len);
    }
    // What is shown comes from the rows as they are now, and maybe for some people only: nobody in between keeps it.
    r.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    r.extensions_mut().insert(crate::islands::PageFile(format!("{slug}.html")));
    r
}

/// The file of the site's `media/` folder that a row names for an episode (#203h): `media/one.mp3`, or `/media/one.mp3`, of a media type
/// that `kind` accepts. `None` for anything else, so a row never names a file outside `media/`; [`webcraft_export::open_plain`] then
/// refuses a path that climbs out or passes through a link.
pub fn episode_path(value: &str, kind: impl Fn(&str) -> bool) -> Option<String> {
    let rel = value.strip_prefix('/').unwrap_or(value);
    let name = rel.strip_prefix("media/")?;
    (!name.is_empty() && kind(crate::files::content_type(rel))).then(|| rel.to_owned())
}

/// Whether a file of this media type is an episode's audio.
fn is_audio(media_type: &str) -> bool {
    media_type.starts_with("audio/")
}

/// Whether a file of this media type is an episode's transcript: WebVTT.
fn is_transcript(media_type: &str) -> bool {
    media_type.starts_with("text/vtt")
}

/// A feed's field that names an episode's file, and what that file must be.
type Named<'a> = (Option<&'a str>, fn(&str) -> bool);

/// An RFC 3339 instant as RFC 822, as RSS 2.0 dates are written.
fn rfc822(instant: &str) -> Option<String> {
    Some(chrono::DateTime::parse_from_rfc3339(instant).ok()?.to_rfc2822())
}

/// The feed of the page `slug` (#203g, #203h, `docs/design.md` §37.5): its collection's rows, newest first, each linked to its item page
/// at the version's public address, as Atom, or as a podcast's RSS 2.0 when the feed names an audio field. The caller has judged who may
/// see the page. A site with no public address has no feed to give: an entry's id is a whole address, never guessed.
pub async fn feed(st: &AppState, slug: &str, head: bool) -> Response {
    let site = &st.site;
    let Some(plan) = st.data.plans.get(slug) else { return crate::app::not_found() };
    let Some(page) = site.pages.get(plan.index) else { return crate::app::not_found() };
    let Some(feed) = &page.feed else { return crate::app::not_found() };
    let (Some(base), Some(item)) = (site.public_address(), site.pages.iter().find(|p| p.item.as_deref() == Some(feed.collection.as_str()))) else {
        return crate::app::not_found();
    };
    let base = base.trim_end_matches('/').to_owned();
    let sorry = || error(false, StatusCode::INTERNAL_SERVER_ERROR, "Something went wrong", None, "Something went wrong on our side.");
    if let Err(why) = may_show(site, page).and_then(|()| may_show(site, item)) {
        st.log(&format!("feed {slug}: refused: {why}"));
        return sorry();
    }
    let Some(c) = site.backend.collection(&feed.collection) else { return sorry() };
    let Some(date) = c.field(&feed.date) else { return sorry() };
    let read = async {
        let service = site.backend.service_of_collection(&feed.collection).unwrap_or(SITE_SERVICE);
        let db = st.db_of(service).ok_or(Fault::Other("the collection's database isn't here"))?;
        let query = RowQuery {
            collection: &feed.collection,
            filter: &[],
            between: None,
            order: Some((feed.date.as_str(), true)),
            after: None,
            limit: st.data.max_rows,
        };
        Ok::<_, Fault>(db.read_rows(&query).await?)
    };
    let set = match tokio::time::timeout(READ_TIME, read).await {
        Ok(Ok(set)) => set,
        Ok(Err(Fault::Other(what))) => {
            st.log(&format!("feed {slug}: {what}"));
            return sorry();
        }
        Ok(Err(_)) | Err(_) => {
            st.log(&format!("feed {slug}: the rows weren't read in time"));
            let mut r = error(false, StatusCode::SERVICE_UNAVAILABLE, "Try again", None, "The site is busy. Please try again in a moment.");
            r.headers_mut().insert(header::RETRY_AFTER, HeaderValue::from_static("1"));
            return r;
        }
    };
    let text = |row: &BTreeMap<String, Value>, field: &str| {
        let kind = c.field(field).map_or(FieldKind::Text { max: 0 }, |f| f.kind.clone());
        row.get(field).map(|v| shown(&st.data.months, &kind, v).text)
    };
    // Each row with a date, as its address, its values and its date (RFC 3339). A row with no date can't be put in order or dated: it
    // isn't an entry.
    let dated: Vec<(String, &BTreeMap<String, Value>, String)> = set
        .rows
        .iter()
        .filter_map(|(id, row)| Some((format!("{base}/{}/{id}", item.slug), row, st.data.months.instant_of(&date.kind, row.get(&feed.date)?)?)))
        .collect();
    let newest = dated.iter().map(|(_, _, d)| d.as_str()).max_by_key(|d| chrono::DateTime::parse_from_rfc3339(d).ok());
    let updated = match newest {
        Some(d) => d.to_owned(),
        None => chrono::DateTime::from_timestamp((st.clock)(), 0).unwrap_or_default().to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
    };
    let page_url = if st.files.home_slug().as_deref() == Some(slug) { format!("{base}/") } else { format!("{base}/{slug}.html") };
    let title = if page.title.is_empty() { site.name.clone() } else { page.title.clone() };
    let url = format!("{base}/{slug}.{}", feed.ending());
    let (xml, media_type) = match &feed.audio {
        None => {
            let entries = dated
                .iter()
                .map(|(entry, row, updated)| webcraft_export::atom::Entry {
                    url: entry.clone(),
                    title: text(row, &feed.title).unwrap_or_default(),
                    updated: updated.clone(),
                    summary: feed.summary.as_deref().and_then(|s| text(row, s)),
                })
                .collect();
            let atom = webcraft_export::atom::Feed { url, page_url, title, author: site.name.clone(), updated, entries };
            (atom.xml(), "application/atom+xml; charset=utf-8")
        }
        Some(audio) => {
            // Each episode's files, judged by their path and then looked at on disk, away from the server's threads: an episode whose
            // audio isn't there to play isn't in the feed, and a transcript that isn't there is left out of its episode.
            let wanted: Vec<(Option<String>, Option<String>)> = dated
                .iter()
                .map(|(_, row, _)| {
                    let named = |field: Option<&str>, kind: fn(&str) -> bool| text(row, field?).and_then(|v| episode_path(&v, kind));
                    (named(Some(audio.as_str()), is_audio), named(feed.transcript.as_deref(), is_transcript))
                })
                .collect();
            let root = st.files.root().map(std::path::Path::to_path_buf);
            let looked = tokio::task::spawn_blocking(move || {
                let size = |rel: &Option<String>| {
                    let (root, rel) = (root.as_ref()?, rel.as_ref()?);
                    webcraft_export::open_plain(root, rel, crate::files::MAX_DISK_FILE_BYTES).ok().map(|(_, len)| len)
                };
                wanted.into_iter().map(|(a, t)| (a.clone().zip(size(&a)), t.clone().filter(|_| size(&t).is_some()))).collect::<Vec<_>>()
            })
            .await
            .unwrap_or_default();
            let mut missing = 0usize;
            let mut episodes = Vec::new();
            for ((entry, row, instant), (played, transcript)) in dated.iter().zip(looked) {
                let (Some((rel, length)), Some(date)) = (played, rfc822(instant)) else {
                    missing = missing.saturating_add(1);
                    continue;
                };
                let kind = crate::files::content_type(&rel).to_owned();
                episodes.push(webcraft_export::podcast::Episode {
                    url: entry.clone(),
                    title: text(row, &feed.title).unwrap_or_default(),
                    date,
                    summary: feed.summary.as_deref().and_then(|s| text(row, s)),
                    audio: (format!("{base}/{rel}"), length, kind),
                    transcript: transcript.map(|t| format!("{base}/{t}")),
                });
            }
            if missing > 0 {
                st.log(&format!("feed {slug}: {missing} episode(s) left out, their audio isn't a file of media/ that can be played"));
            }
            let podcast = webcraft_export::podcast::Podcast {
                url,
                page_url,
                title,
                lang: site.lang.clone(),
                updated: rfc822(&updated).unwrap_or_default(),
                episodes,
            };
            (podcast.xml(), "application/rss+xml; charset=utf-8")
        }
    };
    let len = xml.len();
    let body = if head { Body::empty() } else { Body::from(xml.into_bytes()) };
    let mut r = respond(StatusCode::OK, media_type, body);
    if head && let Ok(len) = HeaderValue::try_from(len.to_string()) {
        r.headers_mut().insert(header::CONTENT_LENGTH, len);
    }
    r.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    r
}

/// A file of `media/` that a podcast's episode names (#203h), sent from disk a part at a time as any audio is; `None` when `path` isn't
/// one, so the caller answers as it would have. Only a file that a row of a podcast feed names is sent this way, and only while that
/// row is there: nothing else in the folder becomes public because a page has a podcast.
pub async fn episode_file(st: &AppState, path: &str, method: &axum::http::Method, headers: &axum::http::HeaderMap) -> Option<Response> {
    let root = st.files.root()?;
    let rel = path.strip_prefix('/')?;
    let site = &st.site;
    for page in &site.pages {
        let Some(feed) = page.feed.as_ref().filter(|f| f.is_podcast()) else { continue };
        if !page.access.is_anyone() || may_show(site, page).is_err() {
            continue;
        }
        let Some(db) = st.db_of(site.backend.service_of_collection(&feed.collection).unwrap_or(SITE_SERVICE)) else { continue };
        let fields: [Named<'_>; 2] = [(feed.audio.as_deref(), is_audio), (feed.transcript.as_deref(), is_transcript)];
        for (field, kind) in fields {
            let Some(field) = field else { continue };
            if episode_path(rel, kind).is_none() {
                continue;
            }
            // A row may name the file with or without the leading slash.
            for value in [rel.to_owned(), format!("/{rel}")] {
                let wanted = Value::Text(value);
                let query = RowQuery {
                    collection: &feed.collection,
                    filter: &[Match::is(field, wanted)],
                    between: None,
                    order: None,
                    after: None,
                    limit: Some(1),
                };
                let found = tokio::time::timeout(READ_TIME, db.read_rows(&query)).await;
                if matches!(&found, Ok(Ok(set)) if !set.rows.is_empty()) {
                    return Some(crate::ranges::from_disk(root, rel, crate::files::content_type(rel), method, headers).await);
                }
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use webcraft_model::file::from_json;

    use super::*;

    const BLOG: &str = include_str!("../../../docs/examples/wc28a/blog.webcraft");

    fn site() -> Site {
        from_json(BLOG).expect("the example opens")
    }

    #[test]
    fn an_id_is_32_lower_case_hex_digits() {
        assert!(id_ok(&"0123456789abcdef".repeat(2)));
        for bad in ["", "abc", &"A".repeat(32), &"g".repeat(32), &"a".repeat(33), &format!("{}/", "a".repeat(31)), "../etc/passwd"] {
            assert!(!id_ok(bad), "{bad:?}");
        }
    }

    #[test]
    fn paths_find_the_pages_that_show_data_and_nothing_else() {
        let site = site();
        let data = DataPages::new(&site).expect("plans");
        let id = "a".repeat(32);
        assert_eq!(data.target(&site, Some("index"), "/"), Some(Target { slug: "index".into(), id: None }));
        assert_eq!(data.target(&site, Some("index"), "/index.html"), Some(Target { slug: "index".into(), id: None }));
        assert_eq!(data.target(&site, Some("index"), &format!("/post/{id}")), Some(Target { slug: "post".into(), id: Some(id.clone()) }));
        // An item page has no address without its row, and none with an id of the wrong shape or more path after it.
        for no in ["/post.html", "/post", "/post/", "/post/x", &format!("/post/{id}/more"), &format!("/index/{id}"), "/nothing.html", "/style.css"] {
            assert_eq!(data.target(&site, Some("index"), no), None, "{no}");
        }
    }

    #[test]
    fn a_page_less_strict_than_what_it_shows_is_refused_at_run_time() {
        let mut site = site();
        let inbox = site.pages.iter().position(|p| p.slug == "inbox").expect("a page");
        assert_eq!(may_show(&site, &site.pages[inbox]), Ok(()));
        site.pages[inbox].access = webcraft_model::Access::Anyone;
        assert!(may_show(&site, &site.pages[inbox]).is_err());
        site.pages[inbox].access = webcraft_model::Access::SignedIn;
        assert!(may_show(&site, &site.pages[inbox]).is_err(), "signed in is less strict than a role");
        site.pages[inbox].access = webcraft_model::Access::Role { name: "editor".into() };
        for c in &mut site.backend.collections {
            c.shown_to = None;
        }
        assert!(may_show(&site, &site.pages[inbox]).is_err(), "a collection shown to no one is shown on no page");
    }

    #[test]
    fn a_page_may_have_any_number_of_repeats() {
        let mut site = site();
        let index = site.pages.iter().position(|p| p.slug == "index").expect("a page");
        let main = &mut site.pages[index].body[0];
        let repeat = main.children.iter().find(|e| matches!(e.tag, Tag::Repeat { .. })).expect("a repeat").clone();
        // Sixteen was the most, a ceiling of taste (Nova, 2026-12-23); forty is fine, each with a cursor of its own.
        for _ in 0..40 {
            main.children.push(repeat.clone());
        }
        let data = DataPages::new(&site).expect("starts");
        assert_eq!(data.plans.get("index").map(|p| p.repeats.len()), Some(41));
        assert_eq!(data.plans.get("index").and_then(|p| p.repeats.last()).map(|r| r.param.as_str()), Some("after41"));
    }

    #[test]
    fn a_hole_value_is_shown_by_its_kind() {
        let mut site = webcraft_model::file::from_json(include_str!("../../../docs/examples/wc28a/blog.webcraft")).expect("opens");
        (site.lang, site.time_zone) = ("en".to_owned(), Some("America/New_York".to_owned()));
        let dates = SiteMonths::new(&site).expect("dates");
        let shown = |kind: &FieldKind, value: &Value| shown(&dates, kind, value);
        // A date reads as people write it, on the site's own clock, and keeps what was stored for machines.
        let text = |t: &str| Value::Text(t.to_owned());
        let at = shown(&FieldKind::DateTime, &text("2027-01-09T02:05:00Z"));
        assert_eq!((at.text.as_str(), at.read()), ("2027-01-09T02:05:00Z", "January 8, 2027 at 9:05\u{202f}PM"));
        assert_eq!(shown(&FieldKind::Date, &text("2027-01-08")).read(), "January 8, 2027");
        assert_eq!(shown(&FieldKind::Date, &text("soon")).read(), "soon", "what isn't a date is shown as it is");
        assert_eq!(shown(&FieldKind::Text { max: 10 }, &text("2027-01-08")).date, None, "a text that looks like one is a text");
        assert_eq!(shown(&FieldKind::Number { min: None, max: None, whole: false }, &Value::Number(12.0)).text, "12");
        assert_eq!(shown(&FieldKind::Number { min: None, max: None, whole: false }, &Value::Number(1.5)).text, "1.5");
        assert_eq!(shown(&FieldKind::Bool, &Value::Bool(true)).text, "yes");
        assert!(shown(&FieldKind::LongText { max: 10 }, &Value::Text("a\nb".into())).long);
        assert!(!shown(&FieldKind::Text { max: 10 }, &Value::Text("a".into())).long);
        // A sealed value is long text that the page also offers as a file (WC-35b); nothing else is.
        assert!(shown(&FieldKind::Sealed, &Value::Text("a".into())).sealed);
        assert!(!shown(&FieldKind::LongText { max: 10 }, &Value::Text("a".into())).sealed);
        let list = FieldKind::List { of: Box::new(FieldKind::Text { max: 10 }) };
        assert_eq!(shown(&list, &Value::List(vec![Value::Text("a".into()), Value::Text("b".into())])).text, "a, b");
    }
}
