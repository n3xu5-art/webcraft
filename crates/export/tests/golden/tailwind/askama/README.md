# Templates for askama

These templates were written by WebCraft for a site built with [askama](https://askama.rs). The Rust that renders them is the site's own; WebCraft writes none.

Each page template holds its content as it is, with no variables, so each needs only a unit struct. Put the folders `templates` and `static` where askama looks for them (`templates` beside `Cargo.toml` by default), then:

```rust
#[derive(askama::Template)]
#[template(path = "index.html")]
struct Index;

#[derive(askama::Template)]
#[template(path = "about.html")]
struct About;

```

Serve each page at its own name (`about.html` at `/about.html`: the links between pages use those names) and `static/style.css` at `/style.css`, which every page links to.

`static/style.css` is built by Tailwind from `tailwind.css`: run `npm install`, then `npm run css`, before serving.
