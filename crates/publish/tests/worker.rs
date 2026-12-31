//! The Cloudflare notes Worker (`assets/cloudflare/worker.js`), run with Node against a fake R2 bucket and fake assets: the
//! contract's requests and answers, the schema's limits enforced, the read endpoints refused without the key, writes refused
//! from anywhere but a draft's own address. Ignored when Node isn't there.

use std::fs;
use std::process::Command;

const WORKER_JS: &str = include_str!("../assets/cloudflare/worker.js");

/// The harness is test code for the Worker, which is itself JavaScript output, run only here.
const HARNESS: &str = r#"
import assert from "node:assert/strict";
import { webcrypto } from "node:crypto";
import worker from "./worker.mjs";

globalThis.crypto ??= webcrypto; // Node 18, which Ubuntu 24.04 has, does not make it global

class FakeR2 {
  constructor() { this.map = new Map(); this.clock = 1700000000000; }
  async put(key, value, options = {}) { this.clock += 1000; this.map.set(key, { value, uploaded: new Date(this.clock), customMetadata: options.customMetadata || {} }); }
  async get(key) {
    const o = this.map.get(key); if (!o) return null;
    const text = typeof o.value === "string" ? o.value : new TextDecoder().decode(o.value);
    return { body: new Response(o.value).body, text: async () => text, customMetadata: o.customMetadata };
  }
  async list({ prefix = "", cursor, limit = 1000 } = {}) {
    const objects = [...this.map.entries()].filter(([k]) => k.startsWith(prefix)).map(([key, o]) => ({ key, uploaded: o.uploaded, customMetadata: o.customMetadata }));
    return { objects, truncated: false };
  }
}

const READ_KEY = "read-key-0123456789abcdef0123456789";
const make = (extra = {}) => ({
  ASSETS: { fetch: async (req) => new Response("asset:" + new URL(req.url).pathname, { headers: { "Content-Type": "text/html" } }) },
  NOTES: new FakeR2(), READ_KEY, WORKER_NAME: "chair-co", ...extra,
});
const LIVE = "https://chair-co.sam.workers.dev";
const PREVIEW = "https://abcd1234-chair-co.sam.workers.dev";
const call = (env, url, init) => worker.fetch(new Request(url, init), env);
const json = (r) => r.json();
const snapshot = (over = {}) => ({ format: "webcraft-review-notes", version: 1, site: "chair-co", page: "index", sentAt: "2026-11-28T10:00:00Z", name: "Sam", general: "", fills: { headline: "Chairs" }, answers: {}, notes: { "Hero": "nice" }, uploads: [], ...over });
const post = (env, body, headers = {}, base = PREVIEW) => call(env, base + "/_webcraft/notes", { method: "POST", headers: { "Content-Type": "application/json", ...headers }, body: typeof body === "string" ? body : JSON.stringify(body) });

// The site and the draft.
{
  const env = make();
  assert.equal(await (await call(env, LIVE + "/index.html")).text(), "asset:/index.html");
  assert.equal(await (await call(env, LIVE + "/admin")).text(), "asset:/admin");
  assert.equal((await call(env, LIVE + "/_draft/index.html")).status, 404, "the draft is not on the live address");
  assert.equal((await call(env, "https://chair-co.example.com/_draft/")).status, 404, "nor on a custom domain");
  assert.equal((await call(env, "https://evil-chair-co.example.com/_draft/")).status, 404);
  const d = await call(env, PREVIEW + "/_draft/index.html");
  assert.equal(d.status, 200);
  assert.equal(await d.text(), "asset:/_draft/index.html");
  assert.match(d.headers.get("X-Robots-Tag"), /noindex/);
  assert.equal(d.headers.get("Cache-Control"), "no-store");
  assert.equal((await call(env, PREVIEW + "/_draft/index.html", { method: "POST", body: "x" })).status, 404);
}

// Notes in.
{
  const env = make();
  const ok = await post(env, snapshot());
  assert.equal(ok.status, 200);
  assert.deepEqual(await json(ok), { ok: true });
  assert.equal([...env.NOTES.map.keys()].filter((k) => k.startsWith("notes/")).length, 1);
  assert.equal((await post(env, snapshot(), {}, LIVE)).status, 403, "notes from the live address");
  assert.equal((await post(env, snapshot(), { Origin: "https://evil.example" })).status, 403, "notes from another origin");
  assert.equal((await post(env, snapshot(), { Origin: PREVIEW })).status, 200);
  assert.equal((await post(env, "{not json")).status, 400);
  assert.equal((await post(env, new Uint8Array([0xff, 0xfe]).toString())).status, 400);
  const bad = [
    snapshot({ format: "other" }), snapshot({ version: 2 }), snapshot({ site: "Has Space" }), snapshot({ page: "" }),
    snapshot({ sentAt: "yesterday" }), snapshot({ name: "x".repeat(20001) }), snapshot({ general: 5 }),
    snapshot({ fills: { "BAD ID": "x" } }), snapshot({ fills: { a: "x".repeat(20001) } }),
    snapshot({ fills: Object.fromEntries(Array.from({ length: 201 }, (_, i) => ["f" + i, "x"])) }),
    snapshot({ notes: { ["l".repeat(501)]: "x" } }), snapshot({ answers: [] }),
    snapshot({ uploads: Array.from({ length: 51 }, () => ({ name: "a.png", note: "", key: "0".repeat(32) })) }),
    snapshot({ uploads: [{ name: "a.png", note: "", data: "data:image/png;base64,AAAA" }] }),
    snapshot({ uploads: [{ name: "a.png", note: "", key: "../../etc" }] }),
    snapshot({ uploads: [{ name: "", note: "", key: "0".repeat(32) }] }),
    snapshot({ uploads: [{ name: "a.png", note: "", key: "0".repeat(32), slot: "BAD SLOT" }] }),
    [], null, "str",
  ];
  for (const b of bad) assert.equal((await post(env, JSON.stringify(b))).status, 422, JSON.stringify(b).slice(0, 80));
  assert.equal((await post(env, "x".repeat(2 * 1024 * 1024 + 1))).status, 413);
  const good = snapshot({ uploads: [{ name: "a.png", note: "hero", key: "0123456789abcdef0123456789abcdef", slot: "hero" }] });
  assert.equal((await post(env, good)).status, 200);
}

// Files in.
{
  const env = make();
  const put = (q, body, base = PREVIEW, headers = {}) => call(env, base + "/_webcraft/uploads" + q, { method: "PUT", body, headers });
  const r = await put("?name=photo.png&note=for%20the%20hero", new Uint8Array([1, 2, 3]));
  assert.equal(r.status, 200);
  const { key } = await json(r);
  assert.match(key, /^[a-f0-9]{32}$/);
  assert.deepEqual(env.NOTES.map.get("uploads/" + key).customMetadata, { name: "photo.png", note: "for the hero" });
  assert.equal((await put("?note=x", new Uint8Array([1]))).status, 400, "a file needs a name");
  assert.equal((await put("?name=a%00b", new Uint8Array([1]))).status, 400);
  assert.equal((await put("?name=a.png", new Uint8Array([1]), LIVE)).status, 403);
  assert.equal((await put("?name=a.png", new Uint8Array([1]), PREVIEW, { Origin: "https://evil.example" })).status, 403);
  assert.equal((await put("?name=a.png", new Uint8Array(25 * 1024 * 1024 + 1))).status, 413);
  const long = await put("?name=" + "n".repeat(400) + "&note=" + "w".repeat(900), new Uint8Array([1]));
  const meta = env.NOTES.map.get("uploads/" + (await json(long)).key).customMetadata;
  assert.equal(meta.name.length, 255); assert.equal(meta.note.length, 300);
}

// Reading back needs the key.
{
  const env = make();
  await post(env, snapshot({ page: "one" }));
  await post(env, snapshot({ page: "two" }));
  const up = await json(await call(env, PREVIEW + "/_webcraft/uploads?name=a.bin", { method: "PUT", body: new Uint8Array([9, 8, 7]) }));
  const read = (path, key, base = PREVIEW) => call(env, base + path, { headers: key === undefined ? {} : { Authorization: "Bearer " + key } });
  for (const path of ["/_webcraft/notes", "/_webcraft/uploads/" + up.key]) {
    assert.equal((await read(path)).status, 401, "no key: " + path);
    assert.equal((await read(path, "wrong")).status, 401);
    assert.equal((await read(path, READ_KEY.slice(0, -1) + "x")).status, 401);
    assert.equal((await read(path, READ_KEY + "x")).status, 401);
  }
  const all = await json(await read("/_webcraft/notes", READ_KEY));
  assert.deepEqual(all.notes.map((n) => n.snapshot.page), ["one", "two"]);
  assert.match(all.notes[0].id, /^[0-9]{17}-[a-f0-9]{16}$/);
  const since = await json(await read("/_webcraft/notes?since=" + encodeURIComponent(all.notes[0].uploaded), READ_KEY));
  assert.deepEqual(since.notes.map((n) => n.snapshot.page), ["two"]);
  assert.equal((await read("/_webcraft/notes?since=garbage", READ_KEY)).status, 400);
  const file = await read("/_webcraft/uploads/" + up.key, READ_KEY);
  assert.equal(file.status, 200);
  assert.deepEqual([...new Uint8Array(await file.arrayBuffer())], [9, 8, 7]);
  assert.equal(file.headers.get("Content-Disposition"), "attachment");
  assert.equal(file.headers.get("Content-Type"), "application/octet-stream");
  assert.equal((await read("/_webcraft/uploads/" + "f".repeat(32), READ_KEY)).status, 404);
  assert.equal((await read("/_webcraft/uploads/not-a-key", READ_KEY)).status, 404);
  // A Worker with no read key set refuses everything, even an empty key.
  const none = make({ READ_KEY: undefined });
  assert.equal((await call(none, PREVIEW + "/_webcraft/notes", { headers: { Authorization: "Bearer " } })).status, 401);
  const short = make({ READ_KEY: "short" });
  assert.equal((await call(short, PREVIEW + "/_webcraft/notes", { headers: { Authorization: "Bearer short" } })).status, 401, "a weak key is no key");
  assert.equal((await call(env, PREVIEW + "/_webcraft/other")).status, 404);
  assert.equal((await call(env, PREVIEW + "/_webcraft/notes", { method: "DELETE" })).status, 404);
}
console.log("worker ok");
"#;

fn node() -> Option<String> {
    let out = Command::new("node").arg("--version").output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).trim().to_owned())
}

#[test]
fn the_worker_keeps_the_contract_and_its_limits() {
    let Some(version) = node() else {
        eprintln!("Node isn't installed: the Worker's test is skipped");
        return;
    };
    let dir = std::env::temp_dir().join(format!("webcraft-worker-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("mkdir");
    fs::write(dir.join("worker.mjs"), WORKER_JS).expect("write");
    fs::write(dir.join("harness.mjs"), HARNESS).expect("write");
    let out = Command::new("node").arg("harness.mjs").current_dir(&dir).output().expect("run node");
    let _ = fs::remove_dir_all(&dir);
    assert!(out.status.success(), "node {version}:\n{}\n{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    assert!(String::from_utf8_lossy(&out.stdout).contains("worker ok"));
}

#[test]
fn the_worker_has_no_email_and_no_admin_page() {
    for word in ["mailto", "send_email", "SendGrid", "sendEmail", "nova", "@gmail"] {
        assert!(!WORKER_JS.contains(word), "{word}");
    }
    assert!(!WORKER_JS.contains("/admin\"") && !WORKER_JS.contains("'/admin'"));
}
