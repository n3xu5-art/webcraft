// WebCraft's Worker for one site (docs/design.md §14.5). It serves the site's static assets and keeps what the
// review layer (docs/design.md §14.4) sends back. WebCraft is the admin: there is no page of its own and no email.
//
// Bindings (set by WebCraft when it uploads a version):
//   ASSETS    the static assets of this version: the live site at /, the review draft at /_draft/
//   NOTES     an R2 bucket for this site: notes/<id>.json and uploads/<key>
//   READ_KEY  a secret: the key WebCraft reads notes and uploads with
//   WORKER_NAME  this Worker's name, plain text
//
// Endpoints (all under /_webcraft/ or /_draft/, which run this Worker first):
//   GET  /_draft/...                  the review draft, on this version's own preview address only
//   PUT  /_webcraft/uploads?name&note a file from the review layer; answers {"key"}
//   POST /_webcraft/notes             a snapshot (docs/schema/review-notes.schema.json); answers {"ok": true}
//   GET  /_webcraft/notes?since=      with the read key: the snapshots stored after `since`
//   GET  /_webcraft/uploads/<key>     with the read key: the file
// Everything else is the site, served from ASSETS. No other origin is allowed to write.

const MAX_NOTES_BODY = 2 * 1024 * 1024;
const MAX_UPLOAD = 25 * 1024 * 1024;
const MAX_TEXT = 20000;
const MAX_ENTRIES = 200;
const MAX_UPLOADS = 50;
const MAX_LABEL = 500;
const MAX_NAME = 255;
const MAX_PAGE = 255;
const MAX_SITE = 64;
const MAX_NOTE_QUERY = 300;
const MAX_LISTED = 200;
const ID = /^[a-z0-9-]{1,64}$/;
const SLUG = /^[a-z0-9-]+$/;
const KEY = /^[a-f0-9]{32}$/;

const json = (value, status = 200, extra = {}) =>
  new Response(JSON.stringify(value), {
    status,
    headers: { "Content-Type": "application/json", "Cache-Control": "no-store", "X-Content-Type-Options": "nosniff", ...extra },
  });

const refuse = (status, why) => json({ ok: false, error: why }, status);

// A version's preview address is <prefix>-<worker>.<subdomain>.workers.dev (or <alias>-<worker>...): its first label is
// something, a dash, then this Worker's name. The live address (<worker>.<subdomain>.workers.dev) and a custom domain are not.
function onPreview(url, env) {
  const worker = typeof env.WORKER_NAME === "string" ? env.WORKER_NAME : "";
  if (!worker || !url.hostname.endsWith(".workers.dev")) return false;
  const label = url.hostname.split(".")[0];
  return label.length > worker.length + 1 && label.endsWith("-" + worker);
}

// Writes are accepted from the draft's own origin only: a browser sends Origin on a cross-origin write.
function sameOrigin(request, url) {
  const origin = request.headers.get("Origin");
  return origin === null || origin === url.origin;
}

// Equal-time comparison of the read key with what was sent.
function holdsReadKey(request, env) {
  const key = typeof env.READ_KEY === "string" ? env.READ_KEY : "";
  const sent = (request.headers.get("Authorization") || "").replace(/^Bearer /, "");
  if (key.length < 16 || sent.length !== key.length) return false;
  let diff = 0;
  for (let i = 0; i < key.length; i++) diff |= key.charCodeAt(i) ^ sent.charCodeAt(i);
  return diff === 0;
}

const isText = (v, max = MAX_TEXT) => typeof v === "string" && v.length <= max;
const isMap = (v, keyOk, valueOk) => {
  if (v === null || typeof v !== "object" || Array.isArray(v)) return false;
  const keys = Object.keys(v);
  return keys.length <= MAX_ENTRIES && keys.every((k) => keyOk(k) && valueOk(v[k]));
};

// The snapshot's limits, from the schema. Returns a sentence when it breaks one, else "".
function snapshotProblem(s) {
  if (s === null || typeof s !== "object" || Array.isArray(s)) return "the notes aren't an object";
  if (s.format !== "webcraft-review-notes" || s.version !== 1) return "these aren't WebCraft review notes, version 1";
  if (typeof s.site !== "string" || !SLUG.test(s.site) || s.site.length > MAX_SITE) return "the site's name is not a slug of 1 to 64 characters";
  if (typeof s.page !== "string" || !SLUG.test(s.page) || s.page.length > MAX_PAGE) return "the page's name is not a slug of 1 to 255 characters";
  if (typeof s.sentAt !== "string" || Number.isNaN(Date.parse(s.sentAt)) || s.sentAt.length > 64) return "the time it was sent is not a date";
  if (!isText(s.name) || !isText(s.general)) return "the reader's name or general comments are too long";
  if (!isMap(s.fills, (k) => ID.test(k), (v) => isText(v))) return "the filled blanks break a limit";
  if (!isMap(s.answers, (k) => ID.test(k), (v) => isText(v))) return "the answers break a limit";
  if (!isMap(s.notes, (k) => k.length >= 1 && k.length <= MAX_LABEL, (v) => isText(v))) return "the comments break a limit";
  if (!Array.isArray(s.uploads) || s.uploads.length > MAX_UPLOADS) return "there are too many files";
  for (const u of s.uploads) {
    if (u === null || typeof u !== "object") return "a file entry is not an object";
    if (!isText(u.name, MAX_NAME) || u.name.length < 1 || !isText(u.note)) return "a file's name or note breaks a limit";
    if (u.slot !== undefined && !(typeof u.slot === "string" && ID.test(u.slot))) return "a file's slot is not an id";
    if (u.data !== undefined) return "files go to the uploads address, not inside the notes";
    if (typeof u.key !== "string" || !KEY.test(u.key)) return "a file has no key this Worker gave";
  }
  return "";
}

const hex = (bytes) => Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join("");
const random = (n) => hex(crypto.getRandomValues(new Uint8Array(n)));

async function readLimited(request, max) {
  const declared = Number(request.headers.get("Content-Length"));
  if (Number.isFinite(declared) && declared > max) return null;
  const buffer = await request.arrayBuffer();
  return buffer.byteLength > max ? null : buffer;
}

async function putNotes(request, env) {
  const buffer = await readLimited(request, MAX_NOTES_BODY);
  if (buffer === null) return refuse(413, "the notes are too large");
  let snapshot;
  try {
    snapshot = JSON.parse(new TextDecoder("utf-8", { fatal: true }).decode(buffer));
  } catch (e) {
    return refuse(400, "the notes are not JSON");
  }
  const problem = snapshotProblem(snapshot);
  if (problem) return refuse(422, problem);
  const id = new Date().toISOString().replace(/[^0-9]/g, "") + "-" + random(8);
  await env.NOTES.put("notes/" + id + ".json", JSON.stringify(snapshot), { customMetadata: { site: snapshot.site, page: snapshot.page } });
  return json({ ok: true });
}

async function putUpload(request, url, env) {
  const name = (url.searchParams.get("name") || "").slice(0, MAX_NAME);
  const note = (url.searchParams.get("note") || "").slice(0, MAX_NOTE_QUERY);
  if (name.length < 1 || /[\u0000-\u001f\u007f]/.test(name)) return refuse(400, "the file needs a name");
  const buffer = await readLimited(request, MAX_UPLOAD);
  if (buffer === null) return refuse(413, "the file is larger than 25 MB");
  const key = random(16);
  await env.NOTES.put("uploads/" + key, buffer, { customMetadata: { name, note } });
  return json({ key });
}

async function listNotes(url, env) {
  const since = url.searchParams.get("since");
  const after = since ? Date.parse(since) : Number.NEGATIVE_INFINITY;
  if (since && Number.isNaN(after)) return refuse(400, "since is not a date");
  const out = [];
  let cursor;
  let truncated = false;
  for (let guard = 0; guard < 20; guard++) {
    const page = await env.NOTES.list({ prefix: "notes/", cursor, limit: 1000 });
    for (const object of page.objects) {
      if (object.uploaded.getTime() <= after) continue;
      if (out.length >= MAX_LISTED) { truncated = true; break; }
      out.push(object);
    }
    if (truncated || !page.truncated) break;
    cursor = page.cursor;
  }
  out.sort((a, b) => a.uploaded.getTime() - b.uploaded.getTime());
  const notes = [];
  for (const object of out) {
    const body = await env.NOTES.get(object.key);
    if (body === null) continue;
    let snapshot;
    try { snapshot = JSON.parse(await body.text()); } catch (e) { continue; }
    notes.push({ id: object.key.slice("notes/".length, -".json".length), uploaded: object.uploaded.toISOString(), snapshot });
  }
  return json({ notes, truncated });
}

async function getUpload(key, env) {
  if (!KEY.test(key)) return refuse(404, "no such file");
  const object = await env.NOTES.get("uploads/" + key);
  if (object === null) return refuse(404, "no such file");
  return new Response(object.body, {
    headers: {
      "Content-Type": "application/octet-stream",
      "Content-Disposition": "attachment",
      "X-Content-Type-Options": "nosniff",
      "Cache-Control": "no-store",
      "X-WebCraft-Name": encodeURIComponent((object.customMetadata && object.customMetadata.name) || ""),
    },
  });
}

export default {
  async fetch(request, env) {
    const url = new URL(request.url);
    const path = url.pathname;

    if (path === "/_draft" || path.startsWith("/_draft/")) {
      if (!onPreview(url, env) || (request.method !== "GET" && request.method !== "HEAD")) return new Response("Not found", { status: 404 });
      const reply = await env.ASSETS.fetch(request);
      const headers = new Headers(reply.headers);
      headers.set("X-Robots-Tag", "noindex, nofollow");
      headers.set("Cache-Control", "no-store");
      headers.set("Referrer-Policy", "no-referrer");
      return new Response(reply.body, { status: reply.status, headers });
    }

    if (path.startsWith("/_webcraft/")) {
      if (path === "/_webcraft/notes" && request.method === "POST") {
        if (!onPreview(url, env) || !sameOrigin(request, url)) return refuse(403, "notes are taken from the draft's own address only");
        return putNotes(request, env);
      }
      if (path === "/_webcraft/uploads" && request.method === "PUT") {
        if (!onPreview(url, env) || !sameOrigin(request, url)) return refuse(403, "files are taken from the draft's own address only");
        return putUpload(request, url, env);
      }
      if (request.method === "GET" && (path === "/_webcraft/notes" || path.startsWith("/_webcraft/uploads/"))) {
        if (!holdsReadKey(request, env)) return refuse(401, "the read key is needed");
        return path === "/_webcraft/notes" ? listNotes(url, env) : getUpload(path.slice("/_webcraft/uploads/".length), env);
      }
      return refuse(404, "no such address");
    }

    return env.ASSETS.fetch(request);
  },
};
