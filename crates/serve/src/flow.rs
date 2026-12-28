//! Runs one flow (`docs/design.md` §18.2, §18.3): from its first node, by `next`, until a `Respond` or the end of the chain.
//!
//! Nothing here runs code from a site file: a node is one of a fixed set, and what it does is written below. A node sees only
//! what is wired to its inputs (by name, from [`Node::inputs`]); the request itself is reached only through a wire from
//! `trigger` or a `Value` node that names a field. The whole run is bounded by the operator's limits (`limits.toml`): `flows.steps`
//! nodes in all, `flows.each` times round one `ForEach`, `flows.depth` loops deep and `flows.seals` seals.
//!
//! A run is one transaction: if anything fails, nothing it stored stays. A `Notify` is not sent as it runs: the messages are
//! handed back with the answer, and the caller writes them once the transaction has been committed. A `Send` (WC-26b) writes a row
//! into the outbox of the flow's own service in that same transaction (`crate::messages`), and wakes the service's dispatcher once the
//! transaction has been committed.

use std::collections::{BTreeMap, HashMap};
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use chrono::{DateTime, NaiveDate};
use webcraft_model::{
    Compare, FieldKind, Flow, Input, Literal, MAX_LIST_LIMIT, MAX_SUBJECT_CHARS, Node, NodeKind, Port, Response, Site, TRIGGER, Trigger, ValueSource,
    action_ok,
};

use crate::canary::Clock;
use crate::messages::{self, Push};
use crate::pictures::{Desk, Pictures};
use crate::sealing::Sealing;
use crate::store::{Db, DbFault, Tx};
use crate::value::{Refusal, Value, expect, fits, to_json};
use webcraft_seal::{self as seal, SealFault};

/// What a flow answers with.
#[derive(Debug, PartialEq)]
pub enum Answer {
    /// The page of this slug, with the values wired to it, by the name of the page's input (WC-28b).
    Page { page: String, values: BTreeMap<String, Value> },
    /// A redirect to this path.
    Redirect(String),
    /// A JSON object.
    Json(serde_json::Value),
    /// Nothing to send back: the flow had no `Respond` on its way.
    NoContent,
}

/// A message a `Notify` made, to be written to the outbox after the commit.
#[derive(Debug, PartialEq, Eq)]
pub struct Message {
    pub subject: String,
    pub body: String,
}

/// A finished run.
#[derive(Debug)]
pub struct Done {
    pub answer: Answer,
    pub outbox: Vec<Message>,
}

/// Why a run stopped without an answer.
#[derive(Debug)]
pub enum Stop {
    /// The request failed a `Validate`: the request's fault, a 400.
    Refused(Refusal),
    /// A `Get` for a row that isn't there: a 404.
    NotFound,
    /// A node couldn't do its work: a 500. Never holds a value of the request.
    Fault { node: String, what: &'static str },
    /// A `Send` found the outbox of this service full (`messages.waiting` in `limits.toml`): the flow fails, and nothing is dropped.
    OutboxFull(String),
    /// The database was busy: a 503.
    Busy,
    /// A picture had no room (`pictures.kept_bytes` in `limits.toml`): the flow fails, and nothing is kept.
    PicturesFull,
    /// A `Seal` found no key of this list that can be used (WC-35a): the flow fails, and nothing is kept.
    NoKey(String),
}

impl Stop {
    /// Why, in a few words, for the log or the operator of a flow no one is waiting for (one run from a message or a schedule). It names
    /// a field or a node, never a value.
    pub fn reason(&self) -> String {
        match self {
            Stop::Refused(r) => format!("the flow refused it: {}", messages::refusal(r)),
            Stop::NotFound => "a row the flow asked for wasn't there".to_owned(),
            Stop::Busy => DbFault::Busy.word().to_owned(),
            Stop::NoKey(list) => format!("no key for {} can be used", messages::plain(list, 64)),
            Stop::Fault { node, what } => format!("node {}: {what}", messages::plain(node, 64)),
            Stop::PicturesFull => "there is no room for more pictures".to_owned(),
            Stop::OutboxFull(service) => format!("the outbox of service {} is full", messages::plain(service, 64)),
        }
    }
}

/// A value as a person reads it: a yes or no in words, a list one item a line.
fn in_words(value: &Value) -> String {
    match value {
        Value::Text(t) => t.clone(),
        Value::Number(n) => webcraft_export::fill::show_number(*n),
        Value::Bool(b) => (if *b { "yes" } else { "no" }).to_owned(),
        Value::List(items) => items.iter().map(in_words).collect::<Vec<_>>().join("\n"),
    }
}

fn fault(node: &str, what: &'static str) -> Stop {
    Stop::Fault { node: node.to_owned(), what }
}

fn db_stop(node: &str, f: DbFault) -> Stop {
    match f {
        DbFault::Busy => Stop::Busy,
        DbFault::NotFound => Stop::NotFound,
        DbFault::Referred => Stop::Refused(Refusal::new("", "Other things here still refer to this, so it wasn't removed. Remove those first.")),
        DbFault::Gone => Stop::Refused(Refusal::new("", "Something this refers to isn't here any more. Choose another.")),
        other => fault(node, other.word()),
    }
}

/// Stops a flow that would store a value another row has, in a field that is unique (WC-38d).
fn free(taken: Result<Option<String>, DbFault>, node: &str) -> Result<(), Stop> {
    match taken.map_err(|f| db_stop(node, f))? {
        Some(field) => Err(Stop::Refused(Refusal::new(&field, "is the same as one that is already here, and no two may be alike"))),
        None => Ok(()),
    }
}

/// How a chain ended.
enum End {
    /// It ran out of nodes.
    Out,
    /// A `Respond` ended the whole flow.
    Answered(Answer),
}

type Chain<'r> = Pin<Box<dyn Future<Output = Result<End, Stop>> + Send + 'r>>;

/// Where a run is, for a `Send`: the service it is in, the time, and the dispatcher to wake after it commits.
#[derive(Clone, Copy)]
pub struct Here<'a> {
    pub service: &'a str,
    pub clock: &'a Clock,
    pub wake: &'a tokio::sync::Notify,
}

/// One run of one flow.
pub struct Run<'a> {
    site: &'a Site,
    flow: &'a Flow,
    db: Option<&'a Db>,
    tx: Option<Tx>,
    request: BTreeMap<String, Value>,
    /// The pictures the request brought, which are kept when a row that names one is.
    pictures: Pictures,
    /// Where one of them waits its turn to be sealed.
    desk: Option<&'a Desk>,
    outputs: HashMap<(String, String), Value>,
    steps: usize,
    seals: usize,
    outbox: Vec<Message>,
    here: Option<Here<'a>>,
    /// The operator's keys, for a `Seal`.
    sealing: Option<&'a Arc<Sealing>>,
    /// The day it is for the site, for a `Total` that asks about days.
    today: Option<chrono::NaiveDate>,
    /// Whether a `Send` wrote a row.
    sent: bool,
    /// The operator's limits on a run (`flows.*`) and on a message's data.
    limits: crate::Limits,
}

pub(crate) fn literal(l: &Literal) -> Value {
    match l {
        Literal::Bool(b) => Value::Bool(*b),
        Literal::Number(n) => Value::Number(*n),
        Literal::Text(t) => Value::Text(t.clone()),
    }
}

impl<'a> Run<'a> {
    /// A run of `flow` for a request whose fields, already checked against the trigger's, are `request`.
    pub fn new(site: &'a Site, flow: &'a Flow, db: Option<&'a Db>, request: BTreeMap<String, Value>) -> Self {
        Run {
            site,
            flow,
            db,
            tx: None,
            request,
            pictures: Pictures::new(),
            desk: None,
            outputs: HashMap::new(),
            steps: 0,
            seals: 0,
            outbox: Vec::new(),
            here: None,
            sealing: None,
            today: None,
            sent: false,
            limits: crate::Limits::default(),
        }
    }

    /// Keeps the run to the operator's limits (`limits.toml`); without this, to the defaults.
    pub fn within(mut self, limits: &crate::Limits) -> Self {
        self.limits = limits.clone();
        self
    }

    /// Says which service the run is in and how to wake its dispatcher, which a `Send` needs.
    pub fn here(mut self, here: Here<'a>) -> Self {
        self.here = Some(here);
        self
    }

    /// Says when it is: the moment, in seconds since 1970, and the day that is for the site.
    pub fn at(mut self, unix: i64, today: Option<chrono::NaiveDate>) -> Self {
        self.today = today;
        let now = chrono::DateTime::from_timestamp(unix, 0).map(|t| t.to_rfc3339_opts(chrono::SecondsFormat::Secs, true));
        let day = today.map(|d| d.format("%Y-%m-%d").to_string());
        self.request.extend([("time.now", now), ("time.today", day)].into_iter().filter_map(|(name, v)| Some((name.to_owned(), Value::Text(v?)))));
        self
    }

    /// Gives the run the pictures the request brought.
    pub fn with(mut self, pictures: Pictures, desk: &'a Desk) -> Self {
        (self.pictures, self.desk) = (pictures, Some(desk));
        self
    }

    /// Gives the run the operator's keys, which a `Seal` needs.
    pub fn sealing(mut self, sealing: &'a Arc<Sealing>) -> Self {
        self.sealing = Some(sealing);
        self
    }

    /// Starts from a transaction already begun, so what the caller wrote in it (a message's id in the inbox) commits or rolls back with
    /// the run.
    pub fn begun(mut self, tx: Tx) -> Self {
        self.tx = Some(tx);
        self
    }

    /// Runs the flow. On success the transaction is committed before this returns.
    pub async fn run(mut self) -> Result<Done, Stop> {
        let end = match self.flow.start.as_deref() {
            Some(start) => self.chain(Some(start.to_owned()), 0).await?,
            None => End::Out,
        };
        let answer = match end {
            End::Answered(a) => a,
            End::Out => Answer::NoContent,
        };
        if let Some(tx) = self.tx.take() {
            tx.commit().await.map_err(|_| fault("(commit)", "the database couldn't save"))?;
        }
        // Only now, with the rows committed, is the dispatcher woken.
        if self.sent
            && let Some(here) = &self.here
        {
            here.wake.notify_one();
        }
        Ok(Done { answer, outbox: self.outbox })
    }

    /// The value wired to `node`'s input `name`, or `None` when it is unwired or what it comes from has no value.
    fn input(&self, node: &Node, name: &str) -> Option<Value> {
        match node.wired().get(name)? {
            Input::Literal(l) => Some(literal(l)),
            Input::Wire { node: from, output } => {
                if from == TRIGGER {
                    return self.request.get(output).cloned();
                }
                if let Some(v) = self.outputs.get(&(from.clone(), output.clone())) {
                    return Some(v.clone());
                }
                // A `Value` node is pure: it gives its value whether or not a `next` chain has reached it.
                match &self.flow.node(from)?.kind {
                    NodeKind::Value { source } if output == "value" => self.value_of(source),
                    _ => None,
                }
            }
        }
    }

    fn value_of(&self, source: &ValueSource) -> Option<Value> {
        match source {
            ValueSource::Literal { value, .. } => Some(literal(value)),
            ValueSource::Request { field } => self.request.get(field).cloned(),
        }
    }

    fn put(&mut self, node: &str, output: &str, value: Value) {
        self.outputs.insert((node.to_owned(), output.to_owned()), value);
    }

    /// The transaction, begun on first use.
    async fn tx(&mut self, node: &str) -> Result<(&'a Db, &mut Tx), Stop> {
        let db = self.db.ok_or_else(|| fault(node, "the site has no collections"))?;
        if self.tx.is_none() {
            self.tx = Some(db.begin().await.map_err(|f| db_stop(node, f))?);
        }
        match self.tx.as_mut() {
            Some(tx) => Ok((db, tx)),
            None => Err(fault(node, "no transaction")),
        }
    }

    /// Keeps the pictures that `values`, of a row about to be written, name and that came with this request.
    async fn keep(&mut self, node: &str, values: &BTreeMap<String, Option<Value>>) -> Result<(), Stop> {
        for value in values.values() {
            let Some((id, picture)) = (if let Some(Value::Text(t)) = value { self.pictures.remove_entry(t) } else { None }) else { continue };
            let most = self.limits.pictures_kept_bytes;
            let (db, tx) = self.tx(node).await?;
            if !db.keep_picture(tx, &id, &picture, most).await.map_err(|f| db_stop(node, f))? {
                return Err(Stop::PicturesFull);
            }
        }
        Ok(())
    }

    /// Runs the nodes from `start` by `next` until the chain ends or a `Respond` answers.
    fn chain(&mut self, start: Option<String>, depth: usize) -> Chain<'_> {
        Box::pin(async move {
            let mut at = start;
            while let Some(id) = at {
                self.steps += 1;
                if self.steps > crate::Limits::count(self.limits.flow_steps) {
                    return Err(fault(&id, "the flow ran too many steps"));
                }
                let Some(node) = self.flow.node(&id) else {
                    return Err(fault(&id, "there is no such node"));
                };
                let port = match &node.kind {
                    NodeKind::Respond { response } => return Ok(End::Answered(self.respond(node, response)?)),
                    NodeKind::ForEach => {
                        if depth >= crate::Limits::count(self.limits.flow_depth) {
                            return Err(fault(&id, "loops are nested too deep"));
                        }
                        let items = match self.input(node, "items") {
                            Some(Value::List(items)) => items,
                            None => Vec::new(),
                            Some(_) => return Err(fault(&id, "the items aren't a list")),
                        };
                        for item in items.into_iter().take(crate::Limits::count(self.limits.flow_each)) {
                            self.put(&id, "item", item);
                            if let End::Answered(a) = self.chain(node.next.get(&Port::Each).cloned(), depth + 1).await? {
                                return Ok(End::Answered(a));
                            }
                        }
                        Port::Done
                    }
                    NodeKind::If { op } => {
                        if self.compare(node, *op)? {
                            Port::Then
                        } else {
                            Port::Else
                        }
                    }
                    kind => {
                        self.step(node, kind).await?;
                        Port::Next
                    }
                };
                at = node.next.get(&port).cloned();
            }
            Ok(End::Out)
        })
    }

    /// One node that doesn't branch or answer.
    async fn step(&mut self, node: &'a Node, kind: &'a NodeKind) -> Result<(), Stop> {
        let id = node.id.as_str();
        match kind {
            NodeKind::Validate { fields } => {
                for f in fields {
                    match self.input(node, &f.name) {
                        Some(v) if fits(&f.kind, &v) => {
                            let v = match (&f.looks, v) {
                                // What is pasted often has a space or a line's end around it.
                                (Some(looks), Value::Text(t)) => {
                                    let t = t.trim();
                                    if let Some(why) = looks.fault(t) {
                                        return Err(Stop::Refused(Refusal::new(&f.name, why)));
                                    }
                                    Value::Text(t.to_owned())
                                }
                                (_, v) => v,
                            };
                            self.put(id, &f.name, v);
                        }
                        Some(_) => return Err(Stop::Refused(Refusal::new(&f.name, format!("must be {}", expect(&f.kind))))),
                        None if f.required => return Err(Stop::Refused(Refusal::new(&f.name, "is required"))),
                        None => {}
                    }
                }
            }
            NodeKind::Store { collection } => {
                let table = self.site.backend.collection(collection).ok_or_else(|| fault(id, "there is no such collection"))?;
                let mut values = BTreeMap::new();
                for f in &table.fields {
                    match self.input(node, &f.name) {
                        Some(v) if fits(&f.kind, &v) => {
                            values.insert(f.name.clone(), Some(v));
                        }
                        Some(_) => return Err(fault(id, "a value doesn't fit its field")),
                        None if f.required => return Err(fault(id, "a field of the row has nothing wired to it")),
                        None => {}
                    }
                }
                self.keep(id, &values).await?;
                let (db, tx) = self.tx(id).await?;
                free(db.taken(tx, collection, "", &values).await, id)?;
                let row = db.insert(tx, collection, None, &values).await.map_err(|f| db_stop(id, f))?;
                self.put(id, "id", Value::Text(row));
            }
            NodeKind::Get { collection } => {
                let Some(Value::Text(row)) = self.input(node, "id") else {
                    return Err(fault(id, "no row id is wired to it"));
                };
                let (db, tx) = self.tx(id).await?;
                let fields = db.get(tx, collection, &row).await.map_err(|f| db_stop(id, f))?;
                for (name, value) in fields {
                    self.put(id, &name, value);
                }
            }
            NodeKind::Update { collection } => {
                let table = self.site.backend.collection(collection).ok_or_else(|| fault(id, "there is no such collection"))?;
                let Some(Value::Text(row)) = self.input(node, "id") else {
                    return Err(fault(id, "no row id is wired to it"));
                };
                // Only what is wired changes. A field that is wired and has no value was left empty, so it is emptied, as an empty literal asks.
                let mut values = BTreeMap::new();
                for f in table.fields.iter().filter(|f| node.inputs.contains_key(&f.name)) {
                    // No browser can show in a form the file that a row already has, so a picture field left alone leaves the picture alone.
                    if matches!(f.kind, FieldKind::Picture { .. }) && self.input(node, &f.name).is_none() {
                        continue;
                    }
                    match self.input(node, &f.name).filter(|v| f.required || *v != Value::Text(String::new())) {
                        Some(v) if !fits(&f.kind, &v) => return Err(fault(id, "a value doesn't fit its field")),
                        None if f.required => return Err(Stop::Refused(Refusal::new(&f.name, "is required"))),
                        value => values.insert(f.name.clone(), value),
                    };
                }
                self.keep(id, &values).await?;
                let (db, tx) = self.tx(id).await?;
                free(db.taken(tx, collection, &row, &values).await, id)?;
                db.update(tx, collection, &row, &values).await.map_err(|f| db_stop(id, f))?;
                self.put(id, "id", Value::Text(row));
            }
            NodeKind::Delete { collection, with_referrers } => {
                let Some(Value::Text(row)) = self.input(node, "id") else {
                    return Err(fault(id, "no row id is wired to it"));
                };
                let (db, tx) = self.tx(id).await?;
                db.delete(tx, collection, &row, *with_referrers).await.map_err(|f| db_stop(id, f))?;
            }
            NodeKind::List { collection, filter, limit } => {
                let wanted = match filter {
                    Some(field) => {
                        Some((field.as_str(), self.input(node, "value").ok_or_else(|| fault(id, "no value to filter by is wired to it"))?))
                    }
                    None => None,
                };
                let (db, tx) = self.tx(id).await?;
                let ids =
                    db.list(tx, collection, wanted.as_ref().map(|(f, v)| (*f, v)), (*limit).min(MAX_LIST_LIMIT)).await.map_err(|f| db_stop(id, f))?;
                self.put(id, "items", Value::List(ids.into_iter().map(Value::Text).collect()));
            }
            NodeKind::Total { collection, filter, sum } => {
                let given = node.inputs.keys().filter_map(|name| Some((name.clone(), self.input(node, name)?))).collect();
                if self.today.is_none() {
                    return Err(fault(id, "it doesn't know the day"));
                }
                // As on a page: a filter whose value is missing finds no row, never every row.
                let total = match crate::render::wanted(filter.as_ref(), &given, &BTreeMap::new(), None, self.today) {
                    Some(wanted) => {
                        let (db, tx) = self.tx(id).await?;
                        db.total(Some(tx), collection, &wanted, sum.as_deref()).await.map_err(|f| db_stop(id, f))?
                    }
                    None => 0.0,
                };
                self.put(id, "total", Value::Number(total));
            }
            NodeKind::Text { text } => {
                let put = |part| match part {
                    Ok(words) => String::from(words),
                    Err(name) => self.input(node, name).map(|v| in_words(&v)).unwrap_or_default(),
                };
                let text: String = webcraft_model::text_parts(text).into_iter().map(put).collect();
                self.put(id, "text", Value::Text(text));
            }
            NodeKind::Notify { subject } => {
                let Some(Value::Text(body)) = self.input(node, "message") else {
                    return Err(fault(id, "no message is wired to it"));
                };
                let subject: String = subject.chars().filter(|c| !c.is_control()).take(MAX_SUBJECT_CHARS).collect();
                self.outbox.push(Message { subject, body });
            }
            NodeKind::Value { source } => {
                if let Some(v) = self.value_of(source) {
                    self.put(id, "value", v);
                }
            }
            NodeKind::Send { message } => {
                let Some(here) = self.here else { return Err(fault(id, "there is no service to send from")) };
                // What is sent is the receiving trigger's fields, each judged by its kind, and nothing else.
                let Some(Trigger::Message { fields, .. }) = self.site.backend.flow_taking(message).map(|f| &f.trigger) else {
                    return Err(fault(id, "no flow takes this message"));
                };
                let mut data = serde_json::Map::new();
                for f in fields {
                    match self.input(node, &f.name) {
                        Some(v) if fits(&f.kind, &v) => {
                            data.insert(f.name.clone(), to_json(&v));
                        }
                        Some(_) => return Err(fault(id, "a value doesn't fit its field")),
                        None if f.required => return Err(fault(id, "a field of the message has nothing wired to it")),
                        None => {}
                    }
                }
                let data = serde_json::Value::Object(data).to_string();
                if data.len() > self.limits.data_bytes() {
                    // It is made of what was sent, so trying again can't help: the sender is told, and a message is given up.
                    return Err(Stop::Refused(Refusal::new("", "What you sent is too long.")));
                }
                let most = self.limits.messages_waiting;
                let (_, tx) = self.tx(id).await?;
                let now = (here.clock)();
                messages::push(tx, message, &data, now, most).await.map_err(|e| match e {
                    Push::Full => Stop::OutboxFull(here.service.to_owned()),
                    Push::Db(f) => db_stop(id, f),
                })?;
                self.sent = true;
            }
            NodeKind::Seal { to, fields } => {
                let photos: Vec<&str> = fields.iter().filter(|f| matches!(f.kind, FieldKind::Picture { .. })).map(|f| f.name.as_str()).collect();
                self.seals += 1 + photos.len();
                if self.seals > crate::Limits::count(self.limits.flow_seals) {
                    // It will ask for as many again, so it isn't tried again.
                    return Err(Stop::Refused(Refusal::new("", "What you sent is too much at once.")));
                }
                // Every value is judged by its kind, as a `Store` judges its own, then written as text.
                let mut texts: Vec<(&str, Option<String>)> = Vec::with_capacity(fields.len());
                for f in fields {
                    match self.input(node, &f.name) {
                        // A picture is sealed by itself, below; whoever reads the words is told to look for it.
                        Some(v) if fits(&f.kind, &v) && photos.contains(&f.name.as_str()) => {
                            texts.push((&f.name, Some("(a picture, sealed on its own)".to_owned())));
                        }
                        Some(v) if fits(&f.kind, &v) => texts.push((&f.name, Some(in_words(&v)))),
                        Some(_) => return Err(fault(id, "a value doesn't fit its field")),
                        None if f.required => return Err(fault(id, "a field to seal has nothing wired to it")),
                        None => texts.push((&f.name, None)),
                    }
                }
                let text = seal::layout(texts.iter().map(|(name, text)| (*name, text.as_deref())))
                    .ok_or_else(|| Stop::Refused(Refusal::new("", "What you sent is too long.")))?;
                let sealing = self.sealing.ok_or_else(|| fault(id, "there are no keys to seal to"))?;
                let stop = |why| match why {
                    SealFault::NoUsableKey => Stop::NoKey(to.clone()),
                    SealFault::Failed => fault(id, "it couldn't be sealed"),
                };
                if photos.len() < fields.len() {
                    let sealed = sealing.seal(to, text).await.map_err(stop)?;
                    self.put(id, "sealed", Value::Text(sealed));
                }
                for name in photos {
                    let Some(Value::Text(photo)) = self.input(node, name) else { continue };
                    let (Some(picture), Some(desk)) = (self.pictures.get(&photo), self.desk) else {
                        return Err(fault(id, "a picture to seal didn't come with this request"));
                    };
                    let (kept, picture) = desk.seal(sealing, to, picture).await.map_err(stop)?;
                    self.pictures.insert(kept.clone(), picture);
                    self.put(id, name, Value::Text(kept));
                }
            }
            // `start` refuses a site that has one (WC-27a); components run from WC-27b.
            NodeKind::Component { .. } => return Err(fault(id, "components don't run yet")),
            // Handled by `chain`.
            NodeKind::Respond { .. } | NodeKind::If { .. } | NodeKind::ForEach => return Err(fault(id, "a node ran as the wrong kind")),
        }
        Ok(())
    }

    /// What an `If` decides. A side with no value is equal only to another with none, and orders against nothing.
    fn compare(&self, node: &Node, op: Compare) -> Result<bool, Stop> {
        use std::cmp::Ordering;
        let left = self.input(node, "left");
        let right = self.input(node, "right");
        let order: Option<Ordering> = match (&left, &right) {
            (None, None) => Some(Ordering::Equal),
            (Some(Value::Number(a)), Some(Value::Number(b))) => a.partial_cmp(b),
            (Some(Value::Bool(a)), Some(Value::Bool(b))) => (a == b).then_some(Ordering::Equal),
            (Some(Value::Text(a)), Some(Value::Text(b))) => text_order(a, b, op),
            (Some(Value::List(a)), Some(Value::List(b))) => (a == b).then_some(Ordering::Equal),
            _ => None,
        };
        Ok(match (op, order) {
            (Compare::Eq, o) => o == Some(Ordering::Equal),
            (Compare::Ne, o) => o != Some(Ordering::Equal),
            (Compare::Lt, o) => o == Some(Ordering::Less),
            (Compare::Le, o) => matches!(o, Some(Ordering::Less | Ordering::Equal)),
            (Compare::Gt, o) => o == Some(Ordering::Greater),
            (Compare::Ge, o) => matches!(o, Some(Ordering::Greater | Ordering::Equal)),
        })
    }

    fn respond(&self, node: &Node, response: &Response) -> Result<Answer, Stop> {
        let id = node.id.as_str();
        match response {
            Response::Page { page, .. } => {
                // What the page's inputs are given, each judged by its kind, as every other answer's values are.
                let target = self.site.pages.iter().find(|p| p.slug == *page).ok_or_else(|| fault(id, "the answer's page isn't in the site"))?;
                if target.item.is_some() {
                    // An item page is answered at its row's own address (WC-38b), so it can be kept, sent and read again.
                    return match self.input(node, "id") {
                        Some(Value::Text(row)) if crate::render::id_ok(&row) => Ok(Answer::Redirect(format!("/{page}/{row}"))),
                        _ => Err(fault(id, "no row is wired to the item page")),
                    };
                }
                let mut values = BTreeMap::new();
                for f in &target.inputs {
                    match self.input(node, &f.name) {
                        Some(v) if fits(&f.kind, &v) => {
                            values.insert(f.name.clone(), v);
                        }
                        Some(_) => return Err(fault(id, "a value doesn't fit its field")),
                        None if f.required => return Err(fault(id, "an input of the page has nothing wired to it")),
                        None => {}
                    }
                }
                Ok(Answer::Page { page: page.clone(), values })
            }
            Response::Redirect { to } => {
                action_ok(to).map_err(|_| fault(id, "the redirect isn't a path on this site"))?;
                Ok(Answer::Redirect(to.clone()))
            }
            Response::Json { fields } => {
                let mut object = serde_json::Map::new();
                for f in fields {
                    match self.input(node, &f.name) {
                        Some(v) if fits(&f.kind, &v) => {
                            object.insert(f.name.clone(), to_json(&v));
                        }
                        Some(_) => return Err(fault(id, "a value doesn't fit its field")),
                        None if f.required => return Err(fault(id, "a field of the answer has nothing wired to it")),
                        None => {}
                    }
                }
                Ok(Answer::Json(serde_json::Value::Object(object)))
            }
        }
    }
}

/// How two texts compare: as moments or as days when both are, else only equal or not.
fn text_order(a: &str, b: &str, op: Compare) -> Option<std::cmp::Ordering> {
    if matches!(op, Compare::Eq | Compare::Ne) {
        return (a == b).then_some(std::cmp::Ordering::Equal);
    }
    if let (Ok(x), Ok(y)) = (DateTime::parse_from_rfc3339(a), DateTime::parse_from_rfc3339(b)) {
        return Some(x.cmp(&y));
    }
    if let (Ok(x), Ok(y)) = (NaiveDate::parse_from_str(a, "%Y-%m-%d"), NaiveDate::parse_from_str(b, "%Y-%m-%d")) {
        return Some(x.cmp(&y));
    }
    None
}
