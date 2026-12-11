#!/usr/bin/env python3
"""Writes The Quiet Ledger, a fictional site for WebCraft's dogfood run (docs/dogfood/quiet-ledger.md), as ledger.webcraft.

It is one design with a mirror (docs/design.md section 26): the site itself is on the clearnet and signs people in with n3xu5; the mirror
"onion" holds itself to the onion profile and keeps local accounts. Run it from the repository root:
python3 docs/dogfood/quiet-ledger/generate.py
"""

import json
import pathlib

OUT = pathlib.Path(__file__).parent


def el(tag, name, text=None, children=(), **value):
    t = {"type": tag}
    if value:
        t["value"] = value["value"] if "value" in value else value
    return {
        "tag": t,
        "name": name,
        "text": text,
        "layout": {"type": "flow"},
        "width": {"type": "auto"},
        "height": {"type": "auto"},
        "style": {"background": None, "color": None, "fontSize": None},
        "at": {},
        "children": list(children),
    }


def h(level, text):
    return el("heading", text, text, value=level)


def p(text):
    return el("p", text[:40], text)


def on(version, element):
    """An element only this version shows."""
    return {**element, "shownOn": [version]}


def link(text, page=None, url=None):
    href = {"type": "page", "value": page} if page else {"type": "url", "value": url}
    return el("a", text, text, value={"href": href})


def labelled(label, control):
    return el("label", label, label, [control], value={"value": {}})


def nav():
    items = [("Home", "index"), ("Blog", "blog"), ("Send a tip", "tipline"), ("Shop", "shop"), ("Canary", "canary")]
    return el("nav", "Site navigation", None, [el("ul", "Links", None, [el("li", n, None, [link(n, page=s)]) for n, s in items])])


def page(slug, title, body, access=None):
    pg = {"slug": slug, "title": title, "body": [nav(), el("main", "Content", None, body)]}
    if access:
        pg["access"] = access
    return pg


def field(name, kind, required=True):
    return {"name": name, "kind": kind, "required": required}


def wire(node, output):
    return {"node": node, "output": output}


def ledger():
    editor = {"type": "role", "name": "editor"}
    pages = [
        page("index", "The Quiet Ledger", [
            h(1, "The Quiet Ledger"),
            on("main", p("Independent reporting by Wren. Read it here or on our onion mirror. "
                         "Send tips safely: nothing about you is kept.")),
            on("onion", p("Independent reporting by Wren. Read it here or on our clearnet mirror.")),
            h(2, "Latest"),
            el("article", "Latest post", None, [h(3, "The ledger that wasn't"), p("A short story about a long paper trail."),
                                               link("Read it", page="blog")]),
        ]),
        page("blog", "Blog", [
            h(1, "Blog"),
            el("article", "Post", None, [h(2, "The ledger that wasn't"), p("Every number in this story was checked twice."),
                                         p("Sources are protected; documents were read on an offline machine.")]),
        ]),
        page("tipline", "Send a tip", [
            h(1, "Send a tip"),
            on("main", p("Write what you know. Don't include your name unless you want to. For more safety, use the onion mirror.")),
            on("onion", p("Write what you know. Don't include your name unless you want to. This page is on Tor and keeps no address.")),
            el("form", "Tip form", None, [
                labelled("Your tip", el("textarea", "Tip", value={"name": "message", "required": True})),
                labelled("A way to reach you (optional)", el("input", "Contact", value={"kind": "text", "name": "contact"})),
                el("submit", "Send", "Send the tip"),
            ], value={"action": "/tip", "flow": "tip_form"}),
        ]),
        page("thanks", "Thank you", [h(1, "Thank you"), p("It reached us. Nothing about you was kept.")]),
        page("shop", "Shop", [
            h(1, "Shop"),
            p("Zines and stickers. Paid in Monero; the payment is held until you say it arrived."),
            el("form", "Order form", None, [
                labelled("What you want", el("select", "Item", None, [
                    el("option", "Zine", "Issue 1 zine", value={"value": "zine-1"}),
                    el("option", "Stickers", "Sticker pack", value={"value": "stickers"}),
                ], value={"name": "item", "required": True})),
                labelled("Where to send it", el("textarea", "Address", value={"name": "ship_to", "required": True})),
                el("submit", "Order", "Order"),
            ], value={"action": "/order", "flow": "order_form"}),
            h(2, "Reviews"),
            el("form", "Review form", None, [
                labelled("Order code", el("input", "Order", value={"kind": "text", "name": "order", "required": True})),
                labelled("Stars, 1 to 5", el("input", "Stars", value={"kind": "number", "name": "stars", "required": True})),
                labelled("Your review", el("textarea", "Review", value={"name": "text", "required": True})),
                el("submit", "Review", "Post the review"),
            ], value={"action": "/review", "flow": "review_form"}),
        ]),
        page("canary", "Canary", [
            h(1, "Canary"),
            p("Wren signs a statement every week. If it is old, or doesn't verify, assume something is wrong."),
            link("The signed canary", url="/canary.txt"), link("Our mirrors, signed", url="/mirrors.txt"),
        ]),
        page("workspace", "Workspace", [
            h(1, "Workspace"),
            p("For Wren and editors only."),
            el("ul", "Tools", None, [
                el("li", "Files", None, [link("Story files on n3xu5", url="https://n3xu5.art/files")]),
                el("li", "Docs", None, [link("Drafts on n3xu5", url="https://n3xu5.art/docs")]),
            ]),
            el("form", "Check-in form", None, [
                labelled("Check in (resets the dead-man switch)", el("input", "Note", value={"kind": "text", "name": "note"})),
                el("submit", "Check in", "I'm fine: check in"),
            ], value={"action": "/checkin", "flow": "checkin_form"}),
            el("signOut", "Sign out", "Sign out"),
        ], access=editor),
    ]
    text = lambda m: {"type": "text", "max": m}
    long = lambda m: {"type": "longText", "max": m}
    collections = [
        {"name": "tips", "fields": [field("tip", {"type": "sealed"})]},
        {"name": "orders", "fields": [
            field("item", {"type": "choice", "options": ["zine-1", "stickers"]}),
            field("ship_to", long(10000)),
            field("status", {"type": "choice", "options": ["awaiting_payment", "paid", "shipped", "released", "disputed", "refunded"]}),
        ]},
        {"name": "reviews", "fields": [field("order", text(1000)), field("stars", {"type": "number"}),
                                       field("text", long(10000))]},
        {"name": "checkins", "fields": [field("note", text(1000), False)]},
    ]
    flows = [
        {"id": "tip_form", "trigger": {"type": "form"}, "start": "seal", "nodes": [
            # Sealed here, before anything is written: the message waits in this service's own database.
            {"id": "seal", "kind": {"type": "seal", "to": "tips", "fields": [field("message", long(10000)), field("contact", text(1000), False)]},
             "inputs": {"message": wire("trigger", "message"), "contact": wire("trigger", "contact")}, "next": {"next": "send"}},
            {"id": "send", "kind": {"type": "send", "message": "tip_received"}, "inputs": {"tip": wire("seal", "sealed")}, "next": {"next": "thanks"}},
            {"id": "thanks", "kind": {"type": "respond", "response": {"type": "page", "page": "thanks"}}},
        ]},
        {"id": "take_tip", "trigger": {"type": "message", "name": "tip_received",
                                       "fields": [field("tip", {"type": "sealed"})]},
         "start": "store", "nodes": [
            {"id": "store", "kind": {"type": "store", "collection": "tips"}, "inputs": {"tip": wire("trigger", "tip")}, "next": {"next": "tell"}},
            {"id": "tell", "kind": {"type": "notify", "subject": "A new tip"}, "inputs": {"message": "A new tip arrived. Read it in the workspace."}},
        ]},
        {"id": "order_form", "trigger": {"type": "form"}, "start": "send", "nodes": [
            {"id": "send", "kind": {"type": "send", "message": "order_placed"},
             "inputs": {"item": wire("trigger", "item"), "ship_to": wire("trigger", "ship_to")}, "next": {"next": "thanks"}},
            {"id": "thanks", "kind": {"type": "respond", "response": {"type": "page", "page": "thanks"}}},
        ]},
        {"id": "take_order", "trigger": {"type": "message", "name": "order_placed",
                                         "fields": [field("item", {"type": "choice", "options": ["zine-1", "stickers"]}),
                                                    field("ship_to", long(10000))]},
         "start": "store", "nodes": [
            {"id": "store", "kind": {"type": "store", "collection": "orders"},
             "inputs": {"item": wire("trigger", "item"), "ship_to": wire("trigger", "ship_to"), "status": "awaiting_payment"}},
        ]},
        {"id": "review_form", "trigger": {"type": "form"}, "start": "send", "nodes": [
            {"id": "send", "kind": {"type": "send", "message": "review_written"},
             "inputs": {"order": wire("trigger", "order"), "stars": wire("trigger", "stars"), "text": wire("trigger", "text")},
             "next": {"next": "thanks"}},
            {"id": "thanks", "kind": {"type": "respond", "response": {"type": "page", "page": "thanks"}}},
        ]},
        {"id": "take_review", "trigger": {"type": "message", "name": "review_written",
                                          "fields": [field("order", text(1000)),
                                                     field("stars", {"type": "number"}),
                                                     field("text", long(10000))]},
         "start": "store", "nodes": [
            {"id": "store", "kind": {"type": "store", "collection": "reviews"},
             "inputs": {"order": wire("trigger", "order"), "stars": wire("trigger", "stars"), "text": wire("trigger", "text")}},
        ]},
        {"id": "checkin_form", "trigger": {"type": "form"}, "access": editor, "start": "store", "nodes": [
            {"id": "store", "kind": {"type": "store", "collection": "checkins"}, "inputs": {"note": wire("trigger", "note")},
             "next": {"next": "back"}},
            {"id": "back", "kind": {"type": "respond", "response": {"type": "redirect", "to": "/workspace.html"}}},
        ]},
        {"id": "deadman", "trigger": {"type": "schedule", "every": "hour"}, "start": "latest", "nodes": [
            {"id": "latest", "kind": {"type": "list", "collection": "checkins", "limit": 1}},
        ]},
    ]
    services = [
        {"id": "web", "flows": ["tip_form", "order_form", "review_form"]},
        {"id": "tips", "collections": ["tips"], "flows": ["take_tip"]},
        {"id": "shop", "collections": ["orders", "reviews"], "flows": ["take_order", "take_review"]},
        {"id": "desk", "collections": ["checkins"], "flows": ["checkin_form", "deadman"]},
    ]
    site = {
        "name": "The Quiet Ledger",
        "lang": "en",
        "pages": pages,
        "breakpoints": [],
        "tokens": [],
        "backend": {"collections": collections, "flows": flows, "services": services, "front": "web", "auth": [{"id": "n3xu5", "kind": {"type": "n3xu5"}, "label": "Sign in with n3xu5"}], "roles": ["editor"]},
        "mirrors": [{
            "id": "onion",
            "name": "The Quiet Ledger (onion)",
            "profile": "onion",
            "signIn": [{"id": "here", "kind": {"type": "local", "signUp": "closed"}, "label": "Sign in here"}],
        }],
    }
    return {"format": "webcraft", "version": 2, "site": site}


(OUT / "ledger.webcraft").write_text(json.dumps(ledger(), indent=2) + "\n")
print("wrote ledger.webcraft")
