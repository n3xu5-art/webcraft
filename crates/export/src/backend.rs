//! What a site's backend is written as (WC-13b1, `docs/design.md` §18.5), beside the pages and only when the site has one:
//!
//! - `openapi.json`, OpenAPI 3.1, for the triggers that are HTTP: a request trigger at its method and path, and a form
//!   trigger at each action of the forms that name the flow (a post of the form's fields). Schedules and messages are not
//!   HTTP and are not in it.
//! - `schemas/<collection>.schema.json`, JSON Schema 2020-12, one per collection: the shape of a stored row.
//! - `migrations/0001_init.sql`, SQLite, one `CREATE TABLE` per collection.
//!
//! All three are generated from the same fields, written by hand as data (no schema or SQL crate), and are the same text
//! for the same site: maps are sorted, and nothing but the site goes in.

use std::collections::BTreeMap;

use serde_json::{Map, Value, json};
use webcraft_model::{Collection, Field, FieldKind, Flow, Method, NodeKind, Response, Site, Trigger, forms_naming, trigger_fields};

use crate::OutFile;

/// The path of the OpenAPI document.
pub const OPENAPI: &str = "openapi.json";
/// The folder of the collections' JSON Schemas.
pub const SCHEMAS: &str = "schemas";
/// The first migration.
pub const MIGRATION: &str = "migrations/0001_init.sql";
/// The JSON Schema dialect.
pub const DIALECT: &str = "https://json-schema.org/draft/2020-12/schema";

/// The files the backend of `site` is written as: none when it has none.
pub fn files(site: &Site) -> Vec<OutFile> {
    if site.backend.is_empty() {
        return Vec::new();
    }
    let mut out = vec![OutFile { path: OPENAPI.to_owned(), contents: pretty(&openapi(site)) }];
    for c in &site.backend.collections {
        out.push(OutFile { path: format!("{SCHEMAS}/{}.schema.json", c.name), contents: pretty(&collection_schema(c)) });
    }
    out.push(OutFile { path: MIGRATION.to_owned(), contents: migration(site) });
    out
}

fn pretty(value: &Value) -> String {
    let mut text = serde_json::to_string_pretty(value).unwrap_or_default();
    text.push('\n');
    text
}

/// The JSON Schema of one field's value. A required text is also not empty.
pub fn kind_schema(kind: &FieldKind, required: bool) -> Value {
    let min = u32::from(required);
    match kind {
        FieldKind::Text { max } | FieldKind::LongText { max } => json!({"type": "string", "minLength": min, "maxLength": max}),
        FieldKind::Email => json!({"type": "string", "format": "email", "minLength": min, "maxLength": webcraft_model::EMAIL_BOUND}),
        FieldKind::Url => json!({"type": "string", "format": "uri", "minLength": min, "maxLength": webcraft_model::URL_BOUND}),
        FieldKind::Number { min, max, whole } => {
            let mut m = Map::new();
            m.insert("type".to_owned(), json!(if *whole { "integer" } else { "number" }));
            if let Some(n) = min {
                m.insert("minimum".to_owned(), json!(n));
            }
            if let Some(n) = max {
                m.insert("maximum".to_owned(), json!(n));
            }
            Value::Object(m)
        }
        FieldKind::Bool => json!({"type": "boolean"}),
        FieldKind::Date => json!({"type": "string", "format": "date"}),
        FieldKind::DateTime => json!({"type": "string", "format": "date-time"}),
        FieldKind::Choice { options } => json!({"type": "string", "enum": options}),
        FieldKind::Ref { collection } => {
            json!({"type": "string", "minLength": 1, "description": format!("The id of a row of {collection}.")})
        }
        FieldKind::List { of } => json!({"type": "array", "items": kind_schema(of, false), "maxItems": webcraft_model::MAX_LIST_LIMIT}),
    }
}

/// An object of `fields`, with the required ones required, and no others allowed.
fn object_schema(fields: &[Field], extra: Option<(&str, Value)>) -> Value {
    let mut properties = Map::new();
    let mut required: Vec<&str> = Vec::new();
    if let Some((name, schema)) = extra {
        properties.insert(name.to_owned(), schema);
        required.push("id");
    }
    for f in fields {
        properties.insert(f.name.clone(), kind_schema(&f.kind, f.required));
        if f.required {
            required.push(&f.name);
        }
    }
    json!({"type": "object", "properties": properties, "required": required, "additionalProperties": false})
}

/// The row of a collection: its `id` and its fields.
fn row_schema(c: &Collection) -> Value {
    object_schema(&c.fields, Some(("id", json!({"type": "string", "minLength": 1, "description": "Made by the server."}))))
}

/// The JSON Schema (draft 2020-12) of one collection's rows.
pub fn collection_schema(c: &Collection) -> Value {
    let mut schema = row_schema(c);
    if let Value::Object(m) = &mut schema {
        m.insert("$schema".to_owned(), json!(DIALECT));
        m.insert("title".to_owned(), json!(c.name));
    }
    schema
}

/// What a flow answers with, as OpenAPI responses: one per kind of `Respond` it has, and a 400 for a request that doesn't
/// match its fields (nothing ran). A flow with no `Respond` answers 204.
fn responses(site: &Site, flow: &Flow) -> Value {
    let mut out: BTreeMap<String, Value> = BTreeMap::new();
    for node in &flow.nodes {
        if let NodeKind::Respond { response } = &node.kind {
            let (status, body) = match response {
                Response::Page { page } => {
                    ("200", json!({"description": format!("The page {page}."), "content": {"text/html": {"schema": {"type": "string"}}}}))
                }
                Response::Redirect { to } => {
                    ("303", json!({"description": format!("Redirects to {to}."), "headers": {"Location": {"schema": {"type": "string"}}}}))
                }
                Response::Json { fields } => {
                    ("200", json!({"description": "A JSON object.", "content": {"application/json": {"schema": object_schema(fields, None)}}}))
                }
            };
            out.entry(status.to_owned()).or_insert(body);
        }
    }
    if out.is_empty() {
        out.insert("204".to_owned(), json!({"description": "Done; nothing to send back."}));
    }
    let _ = site;
    out.insert("400".to_owned(), json!({"description": "The request didn't match the fields: nothing ran."}));
    Value::Object(out.into_iter().collect())
}

/// An operation: its id, the flow it runs, its request and its responses.
fn operation(site: &Site, flow: &Flow, id: String, fields: &[Field], method: Method, content: &str) -> Value {
    let mut op = Map::new();
    op.insert("operationId".to_owned(), json!(id));
    op.insert("summary".to_owned(), json!(format!("Runs the flow {}.", flow.id)));
    if matches!(method, Method::Get | Method::Delete) {
        let parameters: Vec<Value> = fields
            .iter()
            .map(|f| json!({"name": f.name, "in": "query", "required": f.required, "schema": kind_schema(&f.kind, f.required)}))
            .collect();
        if !parameters.is_empty() {
            op.insert("parameters".to_owned(), Value::Array(parameters));
        }
    } else {
        let required = fields.iter().any(|f| f.required);
        op.insert("requestBody".to_owned(), json!({"required": required, "content": {content: {"schema": object_schema(fields, None)}}}));
    }
    op.insert("responses".to_owned(), responses(site, flow));
    Value::Object(op)
}

/// The OpenAPI 3.1 document for the site's backend.
pub fn openapi(site: &Site) -> Value {
    let mut paths: BTreeMap<String, Map<String, Value>> = BTreeMap::new();
    for flow in &site.backend.flows {
        let fields = trigger_fields(site, flow).unwrap_or_default();
        match &flow.trigger {
            Trigger::Request { method, path, .. } => {
                let op = operation(site, flow, flow.id.clone(), &fields, *method, "application/json");
                paths.entry(path.clone()).or_default().insert(method.word().to_owned(), op);
            }
            Trigger::Form => {
                let mut actions: Vec<String> = Vec::new();
                for form in forms_naming(site, &flow.id) {
                    if let webcraft_model::Tag::Form { action, .. } = &form.tag
                        && !action.is_empty()
                        && !actions.contains(action)
                    {
                        actions.push(action.clone());
                    }
                }
                for (i, action) in actions.iter().enumerate() {
                    let id = if i == 0 { flow.id.clone() } else { format!("{}_{}", flow.id, i + 1) };
                    let op = operation(site, flow, id, &fields, Method::Post, "application/x-www-form-urlencoded");
                    paths.entry(action.clone()).or_default().insert("post".to_owned(), op);
                }
            }
            Trigger::Schedule { .. } | Trigger::Message { .. } => {}
        }
    }
    let schemas: Map<String, Value> = site.backend.collections.iter().map(|c| (c.name.clone(), row_schema(c))).collect();
    json!({
        "openapi": "3.1.0",
        "info": {"title": site.name, "version": "1.0.0", "description": "Written by WebCraft from the site's backend."},
        "paths": paths.into_iter().map(|(p, ops)| (p, Value::Object(ops))).collect::<Map<String, Value>>(),
        "components": {"schemas": schemas},
    })
}

/// A string as an SQL literal.
fn sql_text(text: &str) -> String {
    format!("'{}'", text.replace('\'', "''"))
}

/// The SQL column of one field: its name, type and what is checked (`NOT NULL` when required).
fn column(f: &Field) -> String {
    let name = format!("\"{}\"", f.name);
    let (ty, checks): (&str, Vec<String>) = match &f.kind {
        FieldKind::Text { max } | FieldKind::LongText { max } => {
            let low = u32::from(f.required);
            ("TEXT", vec![format!("length({name}) BETWEEN {low} AND {max}")])
        }
        FieldKind::Email => ("TEXT", vec![format!("length({name}) <= {}", webcraft_model::EMAIL_BOUND)]),
        FieldKind::Url => ("TEXT", vec![format!("length({name}) <= {}", webcraft_model::URL_BOUND)]),
        FieldKind::Number { min, max, whole } => {
            let mut checks = Vec::new();
            if let Some(n) = min {
                checks.push(format!("{name} >= {n}"));
            }
            if let Some(n) = max {
                checks.push(format!("{name} <= {n}"));
            }
            (if *whole { "INTEGER" } else { "REAL" }, checks)
        }
        FieldKind::Bool => ("INTEGER", vec![format!("{name} IN (0, 1)")]),
        FieldKind::Date => ("TEXT", vec![format!("date({name}) = {name}")]),
        FieldKind::DateTime => ("TEXT", vec![format!("julianday({name}) IS NOT NULL")]),
        FieldKind::Choice { options } => {
            let list: Vec<String> = options.iter().map(|o| sql_text(o)).collect();
            ("TEXT", vec![format!("{name} IN ({})", list.join(", "))])
        }
        FieldKind::Ref { .. } => ("TEXT", Vec::new()),
        FieldKind::List { .. } => ("TEXT", vec![format!("json_valid({name}) AND json_type({name}) = 'array'")]),
    };
    let mut line = format!("  {name} {ty}");
    if f.required {
        line.push_str(" NOT NULL");
    }
    if let FieldKind::Ref { collection } = &f.kind {
        line.push_str(&format!(" REFERENCES \"{collection}\" (\"id\")"));
    }
    for check in checks {
        line.push_str(&format!(" CHECK ({check})"));
    }
    line
}

/// The first migration: one `CREATE TABLE` per collection, each with its `id` and its fields.
pub fn migration(site: &Site) -> String {
    let mut sql = String::from("-- Written by WebCraft from the site's backend. 0001: one table per collection.\n");
    for c in &site.backend.collections {
        sql.push_str(&format!("\nCREATE TABLE \"{}\" (\n  \"id\" TEXT PRIMARY KEY NOT NULL", c.name));
        for f in &c.fields {
            sql.push_str(",\n");
            sql.push_str(&column(f));
        }
        sql.push_str("\n);\n");
    }
    sql
}
