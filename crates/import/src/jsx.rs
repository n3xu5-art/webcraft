//! JSX and TSX source read with `oxc` (`docs/design.md` §12.1 item 3, WC-14c2).
//!
//! [`parse`] reads one file and keeps only what the importer needs, as owned data: the imports, and for each
//! exported function the JSX it returns, as a [`Jx`] tree. Nothing is run, evaluated or printed back: an
//! island is a pair of offsets into the file's text, and the text is sliced when the island is made. The file
//! is parsed once; the arena `oxc` builds is gone when [`parse`] returns.
//!
//! What a piece of JSX becomes (brief WC-14c2 items 3 to 5):
//!
//! - an element whose attributes are all static text (a string, `{"…"}`, a template literal without `${}`,
//!   a number) is an element; one with any other attribute (a handler, `style={{…}}`, a spread,
//!   `className={x}`) is an island as a whole;
//! - an expression container among the children is an island of its own (`{items.map(…)}`), except
//!   static text (`{" "}`), a comment, and `{children}` or `{props.children}`, which is a [`Jx::Slot`];
//! - a capitalised tag is a [`Jx::Use`], a component the project may follow.
//!
//! Input is hostile. A file nested more than [`MAX_NESTING`] brackets deep is refused before `oxc` sees it
//! (its parser recurses), nothing here panics, and no walk over the JSX recurses.

use std::collections::{BTreeSet, HashMap};
use std::rc::Rc;

use oxc_allocator::Allocator;
use oxc_ast::ast::{
    ArrowFunctionBody, ArrowFunctionExpression, Declaration, Expression, FormalParameters, Function, ImportDeclarationSpecifier, JSXAttribute,
    JSXAttributeItem, JSXAttributeName, JSXAttributeValue, JSXChild, JSXElement, JSXElementName, JSXExpression, JSXFragment, JSXText, Program,
    Statement, VariableDeclaration,
};
use oxc_parser::Parser;
use oxc_span::SourceType;
use webcraft_htmlread::{Element, Limits, Node};
use webcraft_model::{IslandSyntax, MAX_ISLAND_BYTES};

use crate::page::{ISLAND_TAG, Island, NAME_ATTR};

/// Offsets into a file's text: where a node starts and ends.
pub(crate) type Span = (usize, usize);

/// The most nested brackets (`(`, `[`, `{`, and the open tags of JSX) a file may have.
pub(crate) const MAX_NESTING: usize = 256;

/// The most JSX elements open at once that [`convert`] follows; `oxc` has built the tree already, so this
/// only keeps our own stack bounded if the bracket scan was fooled.
const MAX_OPEN: usize = 1024;

/// JSX, as the importer sees it.
#[derive(Clone, Debug)]
pub(crate) enum Jx {
    /// Text, as JSX reads it (lines trimmed, line breaks dropped, entities decoded); never empty.
    Text(String),
    /// An HTML element with only static attributes (names in HTML's spelling: `class`, `for`), and its span.
    El { name: String, attrs: Vec<(String, String)>, kids: Vec<Jx>, span: Span },
    /// `<>…</>`: its children stand where it stood.
    Frag(Vec<Jx>),
    /// Code WebCraft can't draw: the text at `span` is kept as it is. `expr` is true for an expression
    /// container among the children, which stands for content of the parent element.
    Island { span: Span, expr: bool },
    /// `{children}` or `{props.children}`.
    Slot { span: Span },
    /// A capitalised tag: a component. `plain` is true when it has no attribute at all.
    /// `expr` is true for what stands for content of its parent (a template's `{% include %}`): kept as an
    /// expression island when it can't be followed.
    Use { local: String, plain: bool, kids: Vec<Jx>, span: Span, expr: bool },
}

/// One binding an `import` declaration makes.
#[derive(Clone, Debug)]
pub(crate) struct Binding {
    pub local: String,
    /// The name it takes from the module: `None` for the default export.
    pub imported: Option<String>,
}

/// One `import` declaration.
#[derive(Clone, Debug)]
pub(crate) struct Import {
    pub spec: String,
    /// The whole declaration.
    pub span: Span,
    pub bindings: Vec<Binding>,
}

/// What a function returns.
#[derive(Clone, Debug)]
pub(crate) enum Returned {
    /// No JSX.
    None,
    /// One `return` of JSX at the top level of the function (or an arrow function's JSX body): the JSX, its
    /// span, and, when it is a fragment or a `div` with no attribute (a wrapper), the span of its content.
    One { root: Jx, span: Span, inner: Option<Span> },
    /// Several returns, or one that isn't at the top level: the span of the last JSX one, if any returns JSX.
    Many { last: Option<Span> },
}

/// A function the file exports.
#[derive(Clone, Debug)]
pub(crate) struct Func {
    pub returned: Returned,
    /// The function holds more than its `return`: parameters, directives, other statements.
    pub extra: bool,
}

/// A file, read.
#[derive(Clone, Debug)]
pub(crate) struct Parsed {
    pub text: String,
    pub imports: Vec<Import>,
    /// The functions it exports: `default`, or the name.
    pub exports: Vec<(String, Func)>,
    /// The file holds a top-level statement beyond its imports and the default export: a helper, a type,
    /// a constant, a directive such as `"use client"`.
    pub other_code: bool,
}

impl Parsed {
    pub(crate) fn export(&self, name: &str) -> Option<&Func> {
        self.exports.iter().find(|(n, _)| n == name).map(|(_, f)| f)
    }
}

/// The text of a span, or nothing if it isn't one.
pub(crate) fn slice(text: &str, span: Span) -> &str {
    text.get(span.0..span.1).unwrap_or("")
}

fn span_of(s: oxc_span::Span) -> Span {
    (usize::try_from(s.start).unwrap_or(0), usize::try_from(s.end).unwrap_or(0))
}

/// Whether the file nests brackets more than [`MAX_NESTING`] deep, by a scan of `( [ {` and the tags of
/// JSX (`<X` opens, `</` and `/>` close). A `<` that follows a name is a type argument or a comparison, not
/// a tag. It doesn't read strings or comments, so a closing bracket in one fools it: it refuses deep files
/// early and says why, but the parsing thread's stack ([`parse`]) is what bounds the stack used.
pub(crate) fn too_deep(text: &str) -> bool {
    let bytes = text.as_bytes();
    let mut depth = 0usize;
    let mut prev = 0u8;
    for (i, &b) in bytes.iter().enumerate() {
        let next = bytes.get(i.saturating_add(1)).copied().unwrap_or(0);
        let opens = match b {
            b'(' | b'[' | b'{' => true,
            b')' | b']' | b'}' => {
                depth = depth.saturating_sub(1);
                false
            }
            b'<' if next == b'/' => {
                depth = depth.saturating_sub(1);
                false
            }
            b'<' => {
                let tag = next.is_ascii_alphabetic() || matches!(next, b'_' | b'$' | b'>');
                let after_name = prev.is_ascii_alphanumeric() || matches!(prev, b'_' | b'$' | b')' | b']');
                tag && !after_name
            }
            b'/' if next == b'>' => {
                depth = depth.saturating_sub(1);
                false
            }
            _ => false,
        };
        if opens {
            depth = depth.saturating_add(1);
            if depth > MAX_NESTING {
                return true;
            }
        }
        prev = b;
    }
    false
}

/// The largest file read as code by default (`import.jsx_bytes` in `[limits]` is the person's own). `oxc`'s parser recurses and has no depth limit, and no cheap scan can tell
/// every bracket inside a string, a regular expression or JSX text from one in code, so the parse runs on a
/// thread of its own whose stack holds the deepest nesting a file this size can have (below).
#[cfg(test)]
pub(crate) const MAX_PARSE_BYTES: usize = 128 * 1024;

/// The stack of the parsing thread: [`STACK_BASE`] and [`STACK_PER_BYTE`] for each byte of the file. Measured
/// with `oxc` 0.160 in a debug build, the costliest nesting is one `(` or `[` per byte, about 4 KiB of stack
/// each; this allows twice that. The stack is reserved, not used: only a file that nests that deep touches it.
/// A newer `oxc` is measured again (`deep_nesting_of_every_kind_never_overflows`).
const STACK_BASE: usize = 16 * 1024 * 1024;
const STACK_PER_BYTE: usize = 8 * 1024;

/// Reads `text` as a TSX file (`tsx`) or a JSX one. The error is `oxc`'s first message.
pub(crate) fn parse(text: &str, tsx: bool) -> Result<Parsed, String> {
    if text.len() > crate::limits::parse_bytes() {
        return Err(format!("it is over {} KiB, more than is read as code", crate::limits::parse_bytes() / 1024));
    }
    // Early, for files nested deeper than anyone writes; the stack below is what keeps any file safe.
    if too_deep(text) {
        return Err(format!("it nests more than {MAX_NESTING} brackets deep"));
    }
    sized(text.len(), || parse_here(text, tsx))
}

/// Runs `work` on a thread whose stack holds the deepest nesting a text of `len` bytes can have: the one way
/// anything here calls `oxc`.
pub(crate) fn sized<T: Send>(len: usize, work: impl FnOnce() -> Result<T, String> + Send) -> Result<T, String> {
    let stack = STACK_BASE.saturating_add(len.saturating_mul(STACK_PER_BYTE));
    std::thread::scope(|scope| match std::thread::Builder::new().name("webcraft-jsx".to_owned()).stack_size(stack).spawn_scoped(scope, work) {
        Ok(worker) => worker.join().unwrap_or_else(|_| Err("it can't be parsed".to_owned())),
        Err(why) => Err(format!("there was no room to read it ({why})")),
    })
}

/// Checks that `text` is one expression, as the templates of Vue, Svelte and Astro hold them (TypeScript, so
/// types are allowed; JSX too when `jsx`, as Astro's expressions hold markup). `Some` is the value when the
/// expression is one string literal. The error is `oxc`'s first message. It must run on a thread made by
/// [`sized`], for a text no longer than the one that thread was sized for.
pub(crate) fn expression(text: &str, jsx: bool) -> Result<Option<String>, String> {
    if text.len() > crate::limits::parse_bytes() {
        return Err(format!("it is over {} KiB, more than is read as code", crate::limits::parse_bytes() / 1024));
    }
    if too_deep(text) {
        return Err(format!("it nests more than {MAX_NESTING} brackets deep"));
    }
    let allocator = Allocator::default();
    let source_type = if jsx { SourceType::tsx() } else { SourceType::ts() };
    match Parser::new(&allocator, text, source_type).parse_expression() {
        Ok(expr) => Ok(match expr.get_inner_expression() {
            Expression::StringLiteral(s) => s.value.as_str().map(str::to_owned),
            _ => None,
        }),
        Err(diagnostics) => {
            let first = diagnostics.errors().next().map(ToString::to_string).unwrap_or_default();
            Err(if first.is_empty() { "it can't be parsed".to_owned() } else { first })
        }
    }
}

/// [`parse`] on the current thread, whose stack must be large enough for `text`.
fn parse_here(text: &str, tsx: bool) -> Result<Parsed, String> {
    let allocator = Allocator::default();
    let source_type = if tsx { SourceType::tsx() } else { SourceType::jsx() };
    let parsed = Parser::new(&allocator, text, source_type).parse();
    if parsed.fatal_error || parsed.diagnostics.has_errors() {
        let first = parsed.diagnostics.errors().next().map(ToString::to_string).unwrap_or_default();
        return Err(if first.is_empty() { "it can't be parsed".to_owned() } else { first });
    }
    Ok(analyse(&parsed.program, text))
}

/// A function the file defines.
#[derive(Clone, Copy)]
enum FuncRef<'a> {
    Fn(&'a Function<'a>),
    Arrow(&'a ArrowFunctionExpression<'a>),
}

/// The function an expression is, through parentheses and TypeScript's `as` and `satisfies`.
fn func_of<'a>(expr: &'a Expression<'a>) -> Option<FuncRef<'a>> {
    match expr.get_inner_expression() {
        Expression::ArrowFunctionExpression(a) => Some(FuncRef::Arrow(a)),
        Expression::FunctionExpression(f) => Some(FuncRef::Fn(f)),
        _ => None,
    }
}

fn declare_fn<'a>(locals: &mut HashMap<&'a str, FuncRef<'a>>, f: &'a Function<'a>) {
    if let Some(id) = &f.id {
        locals.insert(id.name.as_str(), FuncRef::Fn(f));
    }
}

fn declare_vars<'a>(locals: &mut HashMap<&'a str, FuncRef<'a>>, v: &'a VariableDeclaration<'a>) {
    for d in &v.declarations {
        if let (Some(id), Some(init)) = (d.id.get_binding_identifier(), &d.init)
            && let Some(f) = func_of(init)
        {
            locals.insert(id.name.as_str(), f);
        }
    }
}

fn analyse<'a>(program: &'a Program<'a>, text: &str) -> Parsed {
    // The functions defined at the top level, by name (exported or not): `export default Name` finds its own.
    let mut locals: HashMap<&'a str, FuncRef<'a>> = HashMap::new();
    for st in &program.body {
        match st {
            Statement::FunctionDeclaration(f) => declare_fn(&mut locals, f),
            Statement::VariableDeclaration(v) => declare_vars(&mut locals, v),
            Statement::ExportDeclaration(e) => match &e.declaration {
                Declaration::FunctionDeclaration(f) => declare_fn(&mut locals, f),
                Declaration::VariableDeclaration(v) => declare_vars(&mut locals, v),
                _ => {}
            },
            _ => {}
        }
    }

    let mut imports = Vec::new();
    let mut exports: Vec<(String, Func)> = Vec::new();
    // The local declaration the default export names (`export default Page;`): part of the default export.
    let mut default_local: Option<&str> = None;
    let mut other_code = !program.directives.is_empty();
    for st in &program.body {
        match st {
            Statement::ImportDeclaration(i) => {
                let mut bindings = Vec::new();
                for s in i.specifiers.iter().flatten() {
                    match s {
                        ImportDeclarationSpecifier::ImportSpecifier(s) => {
                            bindings.push(Binding { local: s.local.name.to_string(), imported: Some(s.imported.name().to_string()) });
                        }
                        ImportDeclarationSpecifier::ImportDefaultSpecifier(s) => {
                            bindings.push(Binding { local: s.local.name.to_string(), imported: None });
                        }
                        ImportDeclarationSpecifier::ImportNamespaceSpecifier(s) => {
                            bindings.push(Binding { local: s.local.name.to_string(), imported: Some("*".to_owned()) });
                        }
                    }
                }
                imports.push(Import { spec: i.source.value.display().to_string(), span: span_of(i.span), bindings });
            }
            Statement::ExportDefaultDeclaration(d) => {
                use oxc_ast::ast::ExportDefaultDeclarationKind as Kind;
                let found = match &d.declaration {
                    Kind::FunctionDeclaration(f) => Some(FuncRef::Fn(f)),
                    Kind::ClassDeclaration(_) | Kind::TSInterfaceDeclaration(_) => None,
                    other => match other.as_expression().map(Expression::get_inner_expression) {
                        Some(Expression::Identifier(id)) => {
                            default_local = Some(id.name.as_str());
                            locals.get(id.name.as_str()).copied()
                        }
                        Some(_) => other.as_expression().and_then(func_of),
                        None => None,
                    },
                };
                if let Some(f) = found {
                    exports.push(("default".to_owned(), func(f, text)));
                }
            }
            Statement::ExportDeclaration(e) => {
                let mut named = |name: &str| {
                    if let Some(f) = locals.get(name) {
                        exports.push((name.to_owned(), func(*f, text)));
                    }
                };
                match &e.declaration {
                    Declaration::FunctionDeclaration(f) => {
                        if let Some(id) = &f.id {
                            named(id.name.as_str());
                        }
                    }
                    Declaration::VariableDeclaration(v) => {
                        for d in &v.declarations {
                            if let Some(id) = d.id.get_binding_identifier() {
                                named(id.name.as_str());
                            }
                        }
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }
    // Everything else at the top level is code around the page, unless it is what `export default Name`
    // names.
    for st in &program.body {
        let part_of_default = |name: &str| default_local == Some(name);
        match st {
            Statement::ImportDeclaration(_) | Statement::ExportDefaultDeclaration(_) | Statement::ExportDeclaration(_) => {}
            Statement::FunctionDeclaration(f) if f.id.as_ref().is_some_and(|id| part_of_default(id.name.as_str())) => {}
            Statement::VariableDeclaration(v)
                if v.declarations.len() == 1
                    && v.declarations.iter().all(|d| d.id.get_binding_identifier().is_some_and(|id| part_of_default(id.name.as_str()))) => {}
            _ => other_code = true,
        }
    }
    Parsed { text: text.to_owned(), imports, exports, other_code }
}

/// What a function returns, and whether it holds more than that.
fn func(f: FuncRef<'_>, text: &str) -> Func {
    let (params, props) = match f {
        FuncRef::Fn(f) => (&*f.params, props_of(&f.params)),
        FuncRef::Arrow(a) => (&*a.params, props_of(&a.params)),
    };
    let has_params = !params.items.is_empty() || params.rest.is_some();
    let mut extra = has_params;
    let returned = match f {
        FuncRef::Fn(Function { body: Some(body), .. }) => {
            extra |= !body.directives.is_empty() || body.statements.len() != 1;
            returns(&body.statements, props.as_deref(), text)
        }
        FuncRef::Arrow(a) => match &a.body {
            ArrowFunctionBody::FunctionBody(body) => {
                extra |= !body.directives.is_empty() || body.statements.len() != 1;
                returns(&body.statements, props.as_deref(), text)
            }
            other => match other.as_expression().and_then(|e| jsx_root(e, props.as_deref(), text)) {
                Some(one) => one,
                None => Returned::None,
            },
        },
        FuncRef::Fn(_) => Returned::None,
    };
    Func { returned, extra }
}

/// The name of the first parameter, when it is one name (`props`).
fn props_of(params: &FormalParameters<'_>) -> Option<String> {
    params.items.first().and_then(|p| p.pattern.get_binding_identifier()).map(|id| id.name.to_string())
}

/// `expr` as a returned JSX root: through parentheses, a fragment or an element.
fn jsx_root(expr: &Expression<'_>, props: Option<&str>, text: &str) -> Option<Returned> {
    let (jx, span, inner) = match expr.get_inner_expression() {
        Expression::JSXElement(e) => (convert(Open::El(e), props, text), span_of(e.span), element_inner(e)),
        Expression::JSXFragment(f) => (convert(Open::Frag(f), props, text), span_of(f.span), fragment_inner(f)),
        _ => return None,
    };
    Some(Returned::One { root: jx, span, inner })
}

/// The span of what is between `<div>` and `</div>`, for a `div` with no attribute, trimmed.
fn element_inner(e: &JSXElement<'_>) -> Option<Span> {
    let plain_div =
        e.opening_element.attributes.is_empty() && matches!(&e.opening_element.name, JSXElementName::Identifier(i) if i.name.as_str() == "div");
    let close = e.closing_element.as_ref()?;
    plain_div.then(|| (span_of(e.opening_element.span).1, span_of(close.span).0))
}

fn fragment_inner(f: &JSXFragment<'_>) -> Option<Span> {
    Some((span_of(f.opening_fragment.span).1, span_of(f.closing_fragment.span).0))
}

/// The returns of a function body: what it returns, by the rule of the brief. Walks the statements
/// without recursion and without entering nested functions.
fn returns(body: &[Statement<'_>], props: Option<&str>, text: &str) -> Returned {
    let mut todo: Vec<&Statement<'_>> = body.iter().rev().collect();
    let mut count = 0usize;
    let mut top: Option<Returned> = None;
    let mut last: Option<Span> = None;
    while let Some(st) = todo.pop() {
        match st {
            Statement::ReturnStatement(r) => {
                count = count.saturating_add(1);
                let jsx = r.argument.as_ref().and_then(|a| match a.get_inner_expression() {
                    Expression::JSXElement(e) => Some(span_of(e.span)),
                    Expression::JSXFragment(f) => Some(span_of(f.span)),
                    _ => None,
                });
                if let Some(span) = jsx
                    && last.is_none_or(|l| l.0 < span.0)
                {
                    last = Some(span);
                }
                // Only a `return` that stands in the function's own list of statements is a top-level one.
                if body.iter().any(|b| matches!(b, Statement::ReturnStatement(top) if top.span == r.span))
                    && let Some(arg) = &r.argument
                {
                    top = jsx_root(arg, props, text);
                }
            }
            Statement::BlockStatement(b) => todo.extend(b.body.iter().rev()),
            Statement::IfStatement(i) => {
                todo.extend(i.alternate.iter());
                todo.push(&i.consequent);
            }
            Statement::ForStatement(s) => todo.push(&s.body),
            Statement::ForInStatement(s) => todo.push(&s.body),
            Statement::ForOfStatement(s) => todo.push(&s.body),
            Statement::WhileStatement(s) => todo.push(&s.body),
            Statement::DoWhileStatement(s) => todo.push(&s.body),
            Statement::LabeledStatement(s) => todo.push(&s.body),
            Statement::WithStatement(s) => todo.push(&s.body),
            Statement::SwitchStatement(s) => {
                for case in &s.cases {
                    todo.extend(case.consequent.iter().rev());
                }
            }
            Statement::TryStatement(t) => {
                todo.extend(t.block.body.iter().rev());
                if let Some(h) = &t.handler {
                    todo.extend(h.body.body.iter().rev());
                }
                if let Some(f) = &t.finalizer {
                    todo.extend(f.body.iter().rev());
                }
            }
            _ => {}
        }
    }
    match (count, top) {
        (1, Some(one)) => one,
        (_, _) if last.is_some() => Returned::Many { last },
        _ => Returned::None,
    }
}

/// The root of a piece of JSX to convert.
#[derive(Clone, Copy)]
enum Open<'a> {
    El(&'a JSXElement<'a>),
    Frag(&'a JSXFragment<'a>),
}

/// What a JSX element or fragment that is being converted turns into when its children are done.
enum ConvHead {
    El { name: String, attrs: Vec<(String, String)>, span: Span },
    Use { local: String, plain: bool, span: Span },
    Frag,
}

struct ConvFrame<'a> {
    head: ConvHead,
    iter: std::slice::Iter<'a, JSXChild<'a>>,
    kids: Vec<Jx>,
}

/// The JSX, converted. Walks with its own stack.
fn convert(root: Open<'_>, props: Option<&str>, text: &str) -> Jx {
    let root_span = match root {
        Open::El(e) => span_of(e.span),
        Open::Frag(f) => span_of(f.span),
    };
    let mut stack: Vec<ConvFrame<'_>> = Vec::new();
    match begin(root, text) {
        Began::Done(jx) => return jx,
        Began::Open(frame) => stack.push(frame),
    }
    loop {
        if stack.len() > MAX_OPEN {
            return Jx::Island { span: root_span, expr: false };
        }
        let Some(top) = stack.last_mut() else {
            return Jx::Island { span: root_span, expr: false };
        };
        let Some(child) = top.iter.next() else {
            let Some(done) = stack.pop() else { continue };
            let jx = match done.head {
                ConvHead::El { name, attrs, span } => {
                    let (attrs, kids) = textarea_default(&name, attrs, done.kids);
                    Jx::El { name, attrs, kids, span }
                }
                ConvHead::Use { local, plain, span } => Jx::Use { local, plain, kids: done.kids, span, expr: false },
                ConvHead::Frag => Jx::Frag(done.kids),
            };
            match stack.last_mut() {
                Some(parent) => parent.kids.push(jx),
                None => return jx,
            }
            continue;
        };
        match child {
            JSXChild::Text(t) => {
                let cleaned = jsx_text(t, text);
                if !cleaned.is_empty() {
                    top.kids.push(Jx::Text(cleaned));
                }
            }
            JSXChild::Element(e) => match begin(Open::El(e), text) {
                Began::Done(jx) => top.kids.push(jx),
                Began::Open(frame) => stack.push(frame),
            },
            JSXChild::Fragment(f) => match begin(Open::Frag(f), text) {
                Began::Done(jx) => top.kids.push(jx),
                Began::Open(frame) => stack.push(frame),
            },
            JSXChild::ExpressionContainer(c) => {
                let span = span_of(c.span);
                match &c.expression {
                    JSXExpression::EmptyExpression(_) => {}
                    other => match other.as_expression() {
                        Some(e) if is_children(e, props) => top.kids.push(Jx::Slot { span }),
                        Some(e) => match static_text(e, text) {
                            Some(s) if !s.is_empty() => top.kids.push(Jx::Text(s)),
                            Some(_) => {}
                            None => top.kids.push(Jx::Island { span, expr: true }),
                        },
                        None => top.kids.push(Jx::Island { span, expr: true }),
                    },
                }
            }
            JSXChild::Spread(s) => top.kids.push(Jx::Island { span: span_of(s.span), expr: true }),
        }
    }
}

enum Began<'a> {
    Done(Jx),
    Open(ConvFrame<'a>),
}

/// Starts an element or a fragment: an island at once when its tag or attributes can't be drawn, else a
/// frame whose children are still to be read.
fn begin<'a>(open: Open<'a>, text: &str) -> Began<'a> {
    let e = match open {
        Open::Frag(f) => return Began::Open(ConvFrame { head: ConvHead::Frag, iter: f.children.iter(), kids: Vec::new() }),
        Open::El(e) => e,
    };
    let span = span_of(e.span);
    let island = || Began::Done(Jx::Island { span, expr: false });
    let opening = &e.opening_element;
    match &opening.name {
        JSXElementName::IdentifierReference(r) => {
            let head = ConvHead::Use { local: r.name.to_string(), plain: opening.attributes.is_empty(), span };
            Began::Open(ConvFrame { head, iter: e.children.iter(), kids: Vec::new() })
        }
        JSXElementName::Identifier(i) => {
            let name = i.name.to_string();
            let mut attrs = Vec::with_capacity(opening.attributes.len());
            for item in &opening.attributes {
                let JSXAttributeItem::Attribute(a) = item else { return island() };
                let Some(value) = attr_value(a, text) else { return island() };
                attrs.push((attr_name(&a.name, &name), value));
            }
            let head = ConvHead::El { name, attrs, span };
            Began::Open(ConvFrame { head, iter: e.children.iter(), kids: Vec::new() })
        }
        _ => island(),
    }
}

/// An attribute's name as HTML spells it. `tag` is the element it is on: a textarea keeps `defaultValue`
/// under that name so [`textarea_default`] can read it as the element's starting text. On any other
/// element it is `value`, which is what React calls an input's starting value.
fn attr_name(name: &JSXAttributeName<'_>, tag: &str) -> String {
    let raw = match name {
        JSXAttributeName::Identifier(i) => i.name.to_string(),
        JSXAttributeName::NamespacedName(n) => format!("{}:{}", n.namespace.name, n.name.name),
    };
    match raw.as_str() {
        "className" => "class".to_owned(),
        "htmlFor" => "for".to_owned(),
        "defaultValue" if tag.eq_ignore_ascii_case("textarea") => "defaultValue".to_owned(),
        "defaultValue" => "value".to_owned(),
        _ => raw.to_ascii_lowercase(),
    }
}

/// A textarea's `defaultValue` is its starting text. The attribute is removed and the text is the element's
/// content, which is where the model reads a textarea's starting text from. Text already written as children
/// is dropped: React's starting text is the attribute, and both at once is the warning export avoids.
fn textarea_default(tag: &str, mut attrs: Vec<(String, String)>, mut kids: Vec<Jx>) -> (Vec<(String, String)>, Vec<Jx>) {
    if !tag.eq_ignore_ascii_case("textarea") {
        return (attrs, kids);
    }
    let Some(at) = attrs.iter().position(|(name, _)| name == "defaultValue") else {
        return (attrs, kids);
    };
    let (_, value) = attrs.remove(at);
    kids.retain(|kid| !matches!(kid, Jx::Text(_)));
    if !value.is_empty() {
        kids.insert(0, Jx::Text(value));
    }
    (attrs, kids)
}

/// An attribute's value when it is text: a string, `{"…"}`, a template literal without `${}`, a number.
fn attr_value(a: &JSXAttribute<'_>, text: &str) -> Option<String> {
    match &a.value {
        None => Some(String::new()),
        Some(JSXAttributeValue::StringLiteral(s)) => {
            // The text between the quotes: JSX strings have no escapes, only character references.
            let raw = slice(text, span_of(s.span));
            let inner = raw.get(1..raw.len().checked_sub(1)?)?;
            Some(craft_html::unescape_attr(inner))
        }
        Some(JSXAttributeValue::ExpressionContainer(c)) => c.expression.as_expression().and_then(|e| static_text(e, text)),
        Some(JSXAttributeValue::Element(_) | JSXAttributeValue::Fragment(_)) => None,
    }
}

/// An expression that is text: a string, a template literal without `${}`, a number.
fn static_text(expr: &Expression<'_>, text: &str) -> Option<String> {
    match expr.get_inner_expression() {
        Expression::StringLiteral(s) => s.value.as_str().map(str::to_owned),
        Expression::TemplateLiteral(t) if t.expressions.is_empty() && t.quasis.len() == 1 => {
            t.quasis.first().and_then(|q| q.value.cooked).and_then(|c| c.as_str()).map(str::to_owned)
        }
        Expression::NumericLiteral(n) => {
            let raw = slice(text, span_of(n.span));
            Some(if raw.is_empty() { n.value.to_string() } else { raw.to_owned() })
        }
        _ => None,
    }
}

/// `children`, or `<props>.children` for the function's first parameter `props`.
fn is_children(expr: &Expression<'_>, props: Option<&str>) -> bool {
    match expr.get_inner_expression() {
        Expression::Identifier(id) => id.name.as_str() == "children",
        Expression::StaticMemberExpression(m) => {
            m.property.name.as_str() == "children"
                && !m.optional
                && matches!(m.object.get_inner_expression(), Expression::Identifier(o) if Some(o.name.as_str()) == props)
        }
        _ => false,
    }
}

/// JSX text as the JSX rule reads it: the lines are trimmed (the first keeps its leading space, the last its
/// trailing space), empty lines are dropped and the rest joined by one space; then character references are
/// decoded. A text with no line break is kept as written.
fn jsx_text(t: &JSXText<'_>, text: &str) -> String {
    let raw = slice(text, span_of(t.span));
    let lines: Vec<&str> = raw.split('\n').map(|l| l.strip_suffix('\r').unwrap_or(l)).collect();
    let last_index = lines.len().saturating_sub(1);
    let last_filled = lines.iter().rposition(|l| l.chars().any(|c| c != ' ' && c != '\t')).unwrap_or(0);
    let mut out = String::new();
    for (i, line) in lines.iter().enumerate() {
        let mut line = line.replace('\t', " ");
        if i != 0 {
            line = line.trim_start_matches(' ').to_owned();
        }
        if i != last_index {
            line = line.trim_end_matches(' ').to_owned();
        }
        if !line.is_empty() {
            if i != last_filled {
                line.push(' ');
            }
            out.push_str(&line);
        }
    }
    craft_html::unescape(&out)
}

// ---- following components and building the tree ----

/// What the expansion asks of the project: the text and language of a file, and the component a tag stands for.
pub(crate) trait Loader {
    fn text(&self, file: usize) -> &str;
    fn syntax(&self, file: usize) -> IslandSyntax;
    /// A class-like name (`site-header`) for what the component a tag names draws.
    fn name(&self, local: &str) -> String;
    /// The component `local` stands for in the file `from`, when it is imported from a relative path inside
    /// the project and the file returns JSX: its file and that JSX.
    fn component(&mut self, from: usize, local: &str) -> Option<(usize, Jx)>;
    /// The component of `file` was followed: its JSX stands where its tag stood. Called once the tag has
    /// been expanded, never for one that turned out to hold code.
    fn followed(&mut self, _file: usize) {}
}

/// The most components inside components that are followed.
pub(crate) const MAX_COMPONENT_DEPTH: usize = 16;

/// Where JSX is read: the file it is in, and what `{children}` stands for there.
pub(crate) struct Ctx {
    pub(crate) file: usize,
    pub(crate) slot: Option<Slot>,
}

/// The children a component's tag was given, and where that tag was.
pub(crate) struct Slot {
    kids: Vec<Jx>,
    ctx: Rc<Ctx>,
}

/// What a page's expansion collects.
pub(crate) struct State<'a> {
    /// The code of every page, in the order the trees refer to it.
    pub(crate) islands: &'a mut Vec<Island>,
    /// What couldn't be kept: what, and why.
    pub(crate) notes: Vec<(String, String)>,
    /// A limit stopped the tree: it holds what came before.
    pub(crate) truncated: bool,
    /// The names, in the page's file, of the components that were followed.
    pub(crate) followed: BTreeSet<String>,
    nodes: usize,
    /// Items of JSX looked at, so a component that uses components that use components can't run for ever.
    work: usize,
}

impl<'a> State<'a> {
    pub(crate) fn new(islands: &'a mut Vec<Island>) -> State<'a> {
        State { islands, notes: Vec::new(), truncated: false, followed: BTreeSet::new(), nodes: 0, work: 0 }
    }
}

enum Head {
    Root,
    /// Its children stand where it stood: a fragment, a component, `{children}`.
    Pass,
    El {
        name: String,
        attrs: Vec<(String, String)>,
        span: Span,
    },
}

struct Frame {
    iter: std::vec::IntoIter<Jx>,
    ctx: Rc<Ctx>,
    head: Head,
    kids: Vec<Node>,
    /// Elements open from the top of the page down to this frame, itself included.
    depth: usize,
}

/// `source` without the indentation of the line it starts on, from its second line on: what export puts
/// back when it writes an island at a depth.
fn dedent(text: &str, start: usize, source: &str) -> String {
    // One line has no second line to take the indentation from; and the look back to the start of the line,
    // done for every piece of code on a long line, made reading a file quadratic.
    if !source.contains('\n') {
        return source.strip_suffix('\r').unwrap_or(source).to_owned();
    }
    let line_start = text.get(..start).and_then(|before| before.rfind('\n')).map_or(0, |i| i.saturating_add(1));
    let lead: &str = text.get(line_start..start).map_or("", |line| {
        let n = line.len().saturating_sub(line.trim_start_matches([' ', '\t']).len());
        line.get(..n).unwrap_or("")
    });
    let mut out = String::with_capacity(source.len());
    for (i, line) in source.split('\n').enumerate() {
        let line = line.strip_suffix('\r').unwrap_or(line);
        if i > 0 {
            out.push('\n');
        }
        out.push_str(if i == 0 { line } else { line.strip_prefix(lead).unwrap_or(line) });
    }
    out
}

/// The element for a piece of code of `file`, with its source in the table; `None` when it is empty or over
/// the limit (the page keeps what it can, and says so).
fn island<L: Loader>(lo: &L, st: &mut State<'_>, file: usize, span: Span) -> Option<Node> {
    let text = lo.text(file);
    let source = dedent(text, span.0, slice(text, span));
    if source.trim().is_empty() {
        return None;
    }
    if source.len() > MAX_ISLAND_BYTES {
        let what = format!("a piece of code of {} bytes", source.len());
        st.notes.push((what, format!("a piece of code may hold {MAX_ISLAND_BYTES} bytes, so it was left out")));
        return None;
    }
    st.nodes = st.nodes.saturating_add(1);
    let index = st.islands.len();
    st.islands.push(Island { syntax: lo.syntax(file), source, expr: false });
    Some(Node::Element(Element { name: ISLAND_TAG.to_owned(), attrs: vec![("index".to_owned(), index.to_string())], children: Vec::new() }))
}

/// Whether `node` is a piece of code that stood for content of its parent.
fn is_expression(node: &Node, st: &State<'_>) -> bool {
    match node {
        Node::Element(e) if e.name == ISLAND_TAG => {
            e.attr("index").and_then(|i| i.parse::<usize>().ok()).and_then(|i| st.islands.get(i)).is_some_and(|i| i.expr)
        }
        _ => false,
    }
}

/// `items` read as `ctx` reads them, with the components they use followed. `page` is the context of the
/// page's own file: code may stand only there, since what a component holds can't be copied out of its
/// file. `None` when `items` hold code of a component's own (so the component isn't followed).
/// `level` is how many components deep this is, `chain` the files being followed, `depth` the elements
/// open around `items`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn expand<L: Loader>(
    lo: &mut L,
    st: &mut State<'_>,
    items: Vec<Jx>,
    ctx: Rc<Ctx>,
    page: &Rc<Ctx>,
    level: usize,
    chain: &mut Vec<usize>,
    depth: usize,
) -> Option<Vec<Node>> {
    let limits = Limits::DEFAULT;
    let mut stack = vec![Frame { iter: items.into_iter(), ctx, head: Head::Root, kids: Vec::new(), depth }];
    loop {
        let Some(top) = stack.last_mut() else { return Some(Vec::new()) };
        let next = if st.work > crate::limits::work() {
            st.truncated = true;
            None
        } else {
            st.work = st.work.saturating_add(1);
            top.iter.next()
        };
        let Some(jx) = next else {
            let Some(done) = stack.pop() else { continue };
            let here = Rc::clone(&done.ctx);
            let nodes = match done.head {
                Head::Root | Head::Pass => done.kids,
                Head::El { name, attrs, span } => {
                    let text_and_code = done.kids.iter().any(|k| matches!(k, Node::Text(_))) && done.kids.iter().any(|k| is_expression(k, st));
                    if text_and_code {
                        // Code among text has no place yet: the whole element is kept as code.
                        if !Rc::ptr_eq(&here, page) {
                            return None;
                        }
                        island(lo, st, here.file, span).into_iter().collect()
                    } else {
                        vec![Node::Element(Element { name, attrs, children: done.kids })]
                    }
                }
            };
            match stack.last_mut() {
                Some(parent) => parent.kids.extend(nodes),
                None => return Some(nodes),
            }
            continue;
        };
        let here = Rc::clone(&top.ctx);
        let here_depth = top.depth;
        // Code (an island) may stand only in the page's own file.
        let code = |lo: &L, st: &mut State<'_>, top: &mut Frame, span: Span, expr: bool| -> bool {
            if !Rc::ptr_eq(&here, page) {
                return false;
            }
            if let Some(node) = island(lo, st, here.file, span) {
                if expr && let Node::Element(e) = &node {
                    let index = e.attr("index").and_then(|i| i.parse::<usize>().ok());
                    if let Some(i) = index.and_then(|i| st.islands.get_mut(i)) {
                        i.expr = true;
                    }
                }
                top.kids.push(node);
            }
            true
        };
        match jx {
            Jx::Text(t) => {
                st.nodes = st.nodes.saturating_add(1);
                if st.nodes > limits.nodes {
                    st.truncated = true;
                } else {
                    top.kids.push(Node::Text(t));
                }
            }
            Jx::El { name, attrs, kids, span } => {
                st.nodes = st.nodes.saturating_add(1);
                if st.nodes > limits.nodes || here_depth >= limits.depth {
                    st.truncated = true;
                } else {
                    stack.push(Frame {
                        iter: kids.into_iter(),
                        ctx: here,
                        head: Head::El { name, attrs, span },
                        kids: Vec::new(),
                        depth: here_depth.saturating_add(1),
                    });
                }
            }
            Jx::Frag(kids) => {
                stack.push(Frame { iter: kids.into_iter(), ctx: here, head: Head::Pass, kids: Vec::new(), depth: here_depth });
            }
            Jx::Island { span, expr } => {
                if !code(lo, st, top, span, expr) {
                    return None;
                }
            }
            Jx::Slot { span } => match &here.slot {
                Some(slot) => {
                    let (kids, ctx) = (slot.kids.clone(), Rc::clone(&slot.ctx));
                    stack.push(Frame { iter: kids.into_iter(), ctx, head: Head::Pass, kids: Vec::new(), depth: here_depth });
                }
                None => {
                    // `{children}` of a file nothing wraps: code.
                    if !code(lo, st, top, span, true) {
                        return None;
                    }
                }
            },
            Jx::Use { local, plain, kids, span, expr } => {
                let followed = if plain && level < MAX_COMPONENT_DEPTH { lo.component(here.file, &local) } else { None };
                let nodes = followed.filter(|(file, _)| !chain.contains(file)).and_then(|(file, root)| {
                    let saved = (st.islands.len(), st.notes.len(), st.nodes);
                    chain.push(file);
                    let inner = Rc::new(Ctx { file, slot: Some(Slot { kids, ctx: Rc::clone(&here) }) });
                    let out = expand(lo, st, vec![root], inner, page, level.saturating_add(1), chain, here_depth);
                    chain.pop();
                    if out.is_none() {
                        st.islands.truncate(saved.0);
                        st.notes.truncate(saved.1);
                        st.nodes = saved.2;
                    } else {
                        lo.followed(file);
                    }
                    out
                });
                match nodes {
                    Some(mut nodes) => {
                        if Rc::ptr_eq(&here, page) {
                            st.followed.insert(local.clone());
                        }
                        // What one component draws as one element is named for the component, unless a class
                        // already names it.
                        if let [Node::Element(only)] = nodes.as_mut_slice()
                            && only.attr(NAME_ATTR).is_none()
                        {
                            only.attrs.push((NAME_ATTR.to_owned(), lo.name(&local)));
                        }
                        top.kids.extend(nodes);
                    }
                    // A component that can't be followed is code, as written where the tag was.
                    None => {
                        if !code(lo, st, top, span, expr) {
                            return None;
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn code_on_one_line_is_kept_as_it_is_and_code_on_many_loses_its_first_lines_indentation() {
        let text = "  <p>{a}</p>\n    {b &&\n      <i/>}\n";
        let a = text.find("{a}").expect("a");
        assert_eq!(dedent(text, a, "{a}"), "{a}");
        let b = text.find("{b").expect("b");
        let source = &text[b..text.rfind('}').expect("end") + 1];
        assert_eq!(dedent(text, b, source), "{b &&\n  <i/>}");
    }

    fn returned(source: &str, tsx: bool) -> Returned {
        let parsed = parse(source, tsx).expect("parses");
        parsed.exports.into_iter().find(|(n, _)| n == "default").expect("a default export").1.returned
    }

    fn root(source: &str) -> Jx {
        match returned(source, true) {
            Returned::One { root, .. } => root,
            other => panic!("one return expected: {other:?}"),
        }
    }

    #[test]
    fn jsx_text_follows_the_jsx_rule() {
        let jx = root("export default function P() { return <p>\n  Hello,   world\n  and more\n  <b>x</b> &amp; y\n</p>; }");
        let Jx::El { kids, .. } = jx else { panic!("an element") };
        let texts: Vec<String> = kids.iter().filter_map(|k| if let Jx::Text(t) = k { Some(t.clone()) } else { None }).collect();
        assert_eq!(texts, ["Hello,   world and more", " & y"]);
    }

    #[test]
    fn attributes_that_are_text_are_attributes_and_the_rest_make_an_island() {
        let jx = root("export default () => <a className=\"x y\" href={`/a`} data-n={3} htmlFor=\"f\" title=\"a &amp; b\">hi</a>;");
        let Jx::El { attrs, .. } = jx else { panic!("an element") };
        assert_eq!(
            attrs,
            [
                ("class".into(), "x y".into()),
                ("href".into(), "/a".into()),
                ("data-n".into(), "3".into()),
                ("for".into(), "f".into()),
                ("title".into(), "a & b".into())
            ]
        );
        for source in [
            "export default () => <a onClick={go}>hi</a>;",
            "export default () => <a {...props}>hi</a>;",
            "export default () => <a className={x}>hi</a>;",
            "export default () => <a style={{ color: 'red' }}>hi</a>;",
        ] {
            assert!(matches!(root(source), Jx::Island { expr: false, .. }), "{source}");
        }
    }

    #[test]
    fn expression_children_are_islands_but_text_and_comments_and_children_are_not() {
        let jx = root("export default function L({ children }) { return <div>{\" \"}{/* note */}{\"a\"}{children}{items.map((i) => <b />)}</div>; }");
        let Jx::El { kids, .. } = jx else { panic!("an element") };
        assert!(matches!(kids.as_slice(), [Jx::Text(a), Jx::Text(b), Jx::Slot { .. }, Jx::Island { expr: true, .. }] if a == " " && b == "a"));
    }

    #[test]
    fn the_function_and_its_returns_are_found_in_each_form() {
        for source in [
            "export default function Page() { return <main />; }",
            "export default function Page() { return (<main />); }",
            "const Page = () => <main />; export default Page;",
            "const Page = () => (<main />); export default Page;",
            "function Page() { return <main />; } export default Page;",
            "export default () => <main />;",
            "export default function Page(): JSX.Element { return <main />; }",
        ] {
            assert!(matches!(returned(source, true), Returned::One { .. }), "{source}");
        }
        assert!(matches!(returned("export default function P() { if (a) return null; return <main />; }", true), Returned::Many { last: Some(_) }));
        assert!(matches!(returned("export default function P() { if (a) { return <b />; } }", true), Returned::Many { last: Some(_) }));
        assert!(matches!(returned("export default function P() { return null; }", true), Returned::None));
        assert!(matches!(returned("export default () => 3;", true), Returned::None));
    }

    #[test]
    fn a_wrapper_has_its_content_span() {
        let source = "export default function P() {\n  return (\n    <div>\n      <p>a</p>\n    </div>\n  );\n}\n";
        let Returned::One { inner: Some(inner), .. } = returned(source, false) else { panic!("a wrapper") };
        assert_eq!(slice(source, inner).trim(), "<p>a</p>");
        let with_class = "export default function P() { return <div className=\"a\"><p /></div>; }";
        assert!(matches!(returned(with_class, false), Returned::One { inner: None, .. }));
    }

    #[test]
    fn what_a_file_holds_beyond_the_page_is_found() {
        let page = parse("import X from './x';\nexport default function P() { return <X />; }\n", false).expect("parses");
        assert!(!page.other_code && !page.exports[0].1.extra);
        assert_eq!(page.imports[0].spec, "./x");
        for source in [
            "const a = 1;\nexport default function P() { return <p />; }\n",
            "'use client';\nexport default function P() { return <p />; }\n",
            "export default function P() { const [a] = useState(0); return <p />; }\n",
        ] {
            let parsed = parse(source, false).expect("parses");
            assert!(parsed.other_code || parsed.exports[0].1.extra, "{source}");
        }
        let named = parse("const P = () => <p />;\nexport default P;\n", false).expect("parses");
        assert!(!named.other_code);
    }

    #[test]
    fn a_file_that_cannot_be_parsed_says_why_and_deep_nesting_is_refused() {
        let error = parse("export default function P( { return <p>; }", true).expect_err("a syntax error");
        assert!(!error.is_empty());
        assert!(parse(&"(".repeat(300), true).is_err());
        assert!(too_deep(&"<div>".repeat(300)));
        assert!(!too_deep(&"const a: Array<number> = useState<number>(0);\n".repeat(1000)));
        assert!(!too_deep(&"if (a < b && c > d) {}\n".repeat(1000)));
        let big = format!("export default () => <p>{}</p>;", "a".repeat(MAX_PARSE_BYTES));
        assert!(parse(&big, true).expect_err("too big").contains("KiB"));
    }

    /// Each of these overflowed the stack and aborted the process when parsed on an ordinary thread (the
    /// bracket scan doesn't see them, or is fooled by a `)` in a string or in JSX text). Each fills a file of
    /// the largest size read; a newer `oxc` that needs more stack per level fails here, not in a person's hands.
    #[test]
    fn deep_nesting_of_every_kind_never_overflows() {
        let fill = |open: &str, close: &str| {
            let n = (MAX_PARSE_BYTES - 64) / (open.len() + close.len());
            format!("x = {}1{};", open.repeat(n), close.repeat(n))
        };
        let cases = [
            fill("(\")\"", ")"),
            fill("[\"]\",", "]"),
            fill("!", ""),
            fill("a?", ":b"),
            fill("a=", ""),
            fill("()=>", ""),
            fill("<b>)", "</b>"),
            fill("`${", "}`"),
            fill("<a b={", "}/>"),
            format!("let x: {}1{};", "A<".repeat((MAX_PARSE_BYTES - 64) / 3), ">".repeat((MAX_PARSE_BYTES - 64) / 3)),
        ];
        for text in cases {
            assert!(text.len() <= MAX_PARSE_BYTES);
            // Read or refused; the point is that the process is still here.
            let _ = parse(&text, true);
        }
    }
}
