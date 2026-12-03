// WebCraft review layer: written into a review draft as review/review.js, linked from every page.
//
// The page marks what it asks with data- attributes; this script makes them work:
//   data-review="fill" data-review-id data-review-label   words to confirm or replace
//   data-review="ask" data-review-id                      a question, which gets an answer box
//   data-review-note="<label>"                            a section, which gets a comment button
//   data-review="slot" data-review-id data-review-label [data-review-ratio="4/5"]   a photo or video
//   <body data-review-site data-review-page [data-review-notes] [data-review-uploads] [data-review-gate] [data-review-status]>
//
// Everything typed is kept in this browser as it is typed. Notes go to the notes address as one JSON
// snapshot (each send is a whole snapshot, newest wins), or, with no notes address, are saved as a file.
// Files go to the uploads address, or, with none, travel inside the snapshot as data URLs. The format is
// docs/schema/review-notes.schema.json. No library, no network beyond those two addresses.
(() => {
  "use strict";

  // Every string the layer says, in one place, in plain English, ready to translate.
  const T = {
    gateTitle: "Private draft",
    gateLead: "This draft isn't public yet. Enter the shared word to continue.",
    gateLabel: "Shared word",
    gateEnter: "Enter",
    gateWrong: "That isn't the word. Try again.",
    dock: "Draft feedback",
    help: "Help",
    status: "Status",
    preview: "Preview",
    send: "Send my notes",
    save: "Save my notes",
    countNone: "Your notes save as you type",
    countSome: (n) => (n === 1 ? "1 note so far" : n + " notes so far"),
    countSent: (when) => " (last sent " + when + ")",
    helpTitle: "This is a draft to react to",
    helpLead: "Nothing here is final. Everything you type is kept in this browser as you go, so you can come back later.",
    helpFill: "Highlighted words are guesses. Select one and type the right words.",
    helpAsk: "Question boxes have an answer field. A rough answer is fine.",
    helpComment: "Each section with a Comment button takes a comment. Say anything: wrong, missing, love it.",
    helpSlot: "Picture boxes ask for your own photo or video. Use the button in the box.",
    helpSend: "Send my notes at the bottom sends everything back, with any files and general thoughts. Send as often as you like.",
    helpSave: "Save my notes at the bottom saves everything as a file. Email that file to the designer. Save as often as you like.",
    helpPreview: "Preview hides the notes so you can see the page as it will look.",
    helpClose: "Got it",
    close: "Close",
    done: "Done",
    comment: "Comment",
    commentAdded: "Comment added",
    commentOn: (label) => " on " + label,
    commentTitle: (label) => "Comment on “" + label + "”",
    commentLabel: (label) => "Your comment on “" + label + "”",
    commentHint: "Say anything: wrong, missing, love it, change this word.",
    commentSaved: "Comment saved on this device.",
    tagQuestion: "Question for you",
    answerHint: "Type your answer here. A rough answer is great.",
    answered: "Answered",
    blankSaved: "Saved on this device.",
    blankReset: "Back to the original words.",
    slotAdd: "Add your photo or video",
    slotChange: "Change photo or video",
    slotFor: (label) => " for " + label,
    slotProgress: (label) => "Upload progress for " + label,
    slotReady: "Ready to go with your notes.",
    slotSent: "Uploaded. It is included when you send.",
    slotStarted: (name) => "Uploading " + name,
    slotFailed: "That upload did not work.",
    sendTitle: "Send your notes back",
    saveTitle: "Save your notes",
    sendLead: "Everything you typed on this page comes along. Add anything else here.",
    saveLead: "Everything you typed on this page goes into a file on this device. Email that file to the designer.",
    name: "Your name",
    general: "General comments",
    generalHint: "Big-picture thoughts, things we forgot, ideas, anything at all.",
    attach: "Attach files",
    attachLabel: "Files",
    attachNone: "No files attached.",
    attachInMemory: "Files are kept only while this page stays open.",
    summaryTitle: "What is being sent",
    summary: (f, a, c, u, g) =>
      "Ready: " + f + (f === 1 ? " filled-in blank, " : " filled-in blanks, ") + a + (a === 1 ? " answer, " : " answers, ") +
      c + (c === 1 ? " section comment, " : " section comments, ") + u + (u === 1 ? " file" : " files") +
      (g ? ", and your general comments." : "."),
    nothing: "There is nothing to send yet. Type something first.",
    nothingSave: "There is nothing to save yet. Type something first.",
    sending: "Sending…",
    sentOk: "Sent. Thank you. Your notes are still here: keep adding and send again any time.",
    sentFail: "That didn't go through. Your notes are safe on this device. Try again in a minute.",
    savedOk: (file) => "Saved as " + file + ". Email that file to the designer.",
    savedSkipped: (names) => "These files were too big to put in the file; please email these too: " + names + ".",
    sendAgain: "Send again",
    tooBig: "That file is over 95 MB. Email it, or send a link to it in your comments.",
    tooMany: "That is as many files as one set of notes can hold.",
    tooManyNotes: "That is as many notes as one page can hold.",
    uploadFailed: (status) => "The upload failed (" + status + "). Try again in a minute.",
    noServer: "The upload could not reach the server. Check the connection and try again.",
    mb: (n) => (n / 1048576).toFixed(1) + " MB",
  };

  // The bounds the format sets (docs/schema/review-notes.schema.json).
  const MAX_TEXT = 20000;
  const MAX_ENTRIES = 200;
  const MAX_UPLOADS = 50;
  const MAX_DATA = 25 * 1024 * 1024;
  const MAX_UPLOAD = 95 * 1024 * 1024;
  const MAX_UPLOAD_NOTE = 300;

  const body = document.body;
  if (!body) return;
  const ID_OK = /^[a-z0-9-]{1,64}$/;
  const SLUG_OK = /^[a-z0-9-]{1,255}$/;
  const RATIO_OK = /^([1-9][0-9]{0,4})\/([1-9][0-9]{0,4})$/;

  // An address is an https URL, an http one to this machine (a name ending .localhost is this machine too, RFC 6761), or a
  // path on this site.
  function address(value) {
    if (!value || value.startsWith("//")) return "";
    try {
      const url = new URL(value, location.href);
      const local = url.hostname === "localhost" || url.hostname.endsWith(".localhost") || url.hostname === "127.0.0.1";
      if (url.protocol === "https:" || (url.protocol === "http:" && local)) return url.href;
    } catch (e) { /* not an address */ }
    return "";
  }

  const cfg = {
    site: SLUG_OK.test(body.dataset.reviewSite || "") ? body.dataset.reviewSite : "site",
    page: SLUG_OK.test(body.dataset.reviewPage || "") ? body.dataset.reviewPage : "index",
    notes: address(body.dataset.reviewNotes || ""),
    uploads: address(body.dataset.reviewUploads || ""),
    gate: body.dataset.reviewGate || "",
    // Only the page the draft itself wrote: a plain link, never an address from anywhere else.
    status: body.dataset.reviewStatus === "review/status.html" ? "review/status.html" : "",
  };
  if (!cfg.notes) cfg.uploads = "";

  // ---------- what is kept in this browser ----------
  const store = {
    get(key) { try { const v = localStorage.getItem(key); return v == null ? null : JSON.parse(v); } catch (e) { return null; } },
    set(key, value) { try { localStorage.setItem(key, JSON.stringify(value)); } catch (e) { /* kept for this visit only */ } },
  };
  const KEEP_SITE = "wcr:" + cfg.site;
  const KEEP_PAGE = "wcr:" + cfg.site + ":" + cfg.page;

  const isText = (v) => typeof v === "string" && v.length <= MAX_TEXT;
  function textMap(source, keyOk) {
    const out = {};
    if (!source || typeof source !== "object" || Array.isArray(source)) return out;
    for (const k of Object.keys(source).slice(0, MAX_ENTRIES)) {
      if (keyOk(k) && isText(source[k]) && source[k].trim()) out[k] = source[k];
    }
    return out;
  }
  function loadPage() {
    const saved = store.get(KEEP_PAGE) || {};
    const uploads = Array.isArray(saved.uploads) ? saved.uploads : [];
    return {
      general: isText(saved.general) ? saved.general : "",
      fills: textMap(saved.fills, (k) => ID_OK.test(k)),
      answers: textMap(saved.answers, (k) => ID_OK.test(k)),
      notes: textMap(saved.notes, (k) => k.length >= 1 && k.length <= 500),
      uploads: uploads.slice(0, MAX_UPLOADS).filter((u) => u && isText(u.name) && isText(u.key) && u.key).map((u) => ({
        slot: typeof u.slot === "string" && ID_OK.test(u.slot) ? u.slot : undefined,
        name: u.name, note: isText(u.note) ? u.note : "", key: u.key, size: Number.isFinite(u.size) ? u.size : 0,
      })),
      sentAt: typeof saved.sentAt === "string" ? saved.sentAt : "",
    };
  }
  function loadSite() {
    const saved = store.get(KEEP_SITE) || {};
    return { name: isText(saved.name) ? saved.name : "", unlocked: typeof saved.unlocked === "string" ? saved.unlocked : "", helped: saved.helped === true };
  }
  const state = loadPage();
  const mine = loadSite();
  // Files with no uploads address travel inside the snapshot (read when it is made), so they are kept only while the page is open.
  const inMemory = [];
  let countEl = null;
  const save = () => { store.set(KEEP_PAGE, state); store.set(KEEP_SITE, mine); updateCount(); };

  // ---------- small helpers ----------
  function h(tag, attrs, ...kids) {
    const node = document.createElement(tag);
    for (const [k, v] of Object.entries(attrs || {})) {
      if (k === "class") node.className = v;
      else if (k.startsWith("on")) node.addEventListener(k.slice(2), v);
      else node.setAttribute(k, v);
    }
    for (const kid of kids) node.append(kid);
    return node;
  }
  let serial = 0;
  const uid = () => "wcr-" + (++serial);

  // A polite live region outside everything a dialog makes inert.
  const live = h("div", { class: "wcr-sr", role: "status", "aria-live": "polite", "aria-atomic": "true" });
  function announce(text) {
    live.textContent = "";
    setTimeout(() => { live.textContent = text; }, 60);
  }

  // Puts every other child of the body out of reach while a dialog is open; returns the way back.
  function lockOthers(keep) {
    const locked = [];
    for (const child of Array.from(body.children)) {
      if (child === keep || child === live || child.inert) continue;
      child.inert = true;
      locked.push(child);
    }
    return () => { for (const child of locked) child.inert = false; };
  }

  function focusables(root) {
    return Array.from(root.querySelectorAll("a[href], button, input, select, textarea, [tabindex]"))
      .filter((n) => !n.disabled && !n.hidden && n.tabIndex >= 0 && n.type !== "hidden");
  }

  // A modal dialog: focus moves in, Tab stays in, Esc closes, and focus goes back to what opened it.
  function dialog(title, build) {
    const opener = document.activeElement;
    const titleId = uid();
    const back = h("div", { class: "wcr-backdrop" });
    const box = h("div", { class: "wcr-dialog", role: "dialog", "aria-modal": "true", "aria-labelledby": titleId, tabindex: "-1" });
    const heading = h("h2", { id: titleId }, title);
    box.append(heading);
    back.append(box);
    body.append(back);
    const release = lockOthers(back);
    const close = () => {
      document.removeEventListener("keydown", onKey, true);
      release();
      back.remove();
      if (opener && opener.isConnected && typeof opener.focus === "function") opener.focus();
    };
    const onKey = (e) => {
      if (e.key === "Escape") { e.preventDefault(); e.stopPropagation(); close(); return; }
      if (e.key !== "Tab") return;
      const items = focusables(box);
      if (!items.length) { e.preventDefault(); box.focus(); return; }
      const first = items[0], last = items[items.length - 1];
      if (e.shiftKey && (document.activeElement === first || document.activeElement === box)) { e.preventDefault(); last.focus(); }
      else if (!e.shiftKey && document.activeElement === last) { e.preventDefault(); first.focus(); }
    };
    document.addEventListener("keydown", onKey, true);
    back.addEventListener("mousedown", (e) => { if (e.target === back) close(); });
    const first = build(box, close);
    (first || box).focus();
    return close;
  }

  // ---------- the shared word (a theatre door, not security) ----------
  function gate(done) {
    if (!cfg.gate || mine.unlocked === cfg.gate) return done();
    const titleId = uid();
    const input = h("input", { type: "password", id: uid(), autocomplete: "off", spellcheck: "false" });
    const err = h("p", { class: "wcr-gate-err", role: "alert" });
    const card = h("form", { class: "wcr-gate-card", role: "dialog", "aria-modal": "true", "aria-labelledby": titleId },
      h("h1", { id: titleId }, T.gateTitle),
      h("p", {}, T.gateLead),
      h("label", { for: input.id }, T.gateLabel),
      input, err,
      h("button", { type: "submit", class: "wcr-btn wcr-primary" }, T.gateEnter));
    const wall = h("div", { class: "wcr-gate" }, card);
    body.append(wall);
    const release = lockOthers(wall);
    card.addEventListener("submit", (e) => {
      e.preventDefault();
      if (input.value.trim() === cfg.gate) {
        mine.unlocked = cfg.gate; save();
        release(); wall.remove(); done();
      } else {
        err.textContent = T.gateWrong;
        input.focus();
      }
    });
    input.focus();
  }

  // ---------- notes: the snapshot, and where it goes ----------
  const count = (m) => Object.keys(m).length;
  function noteCount() {
    return count(state.fills) + count(state.answers) + count(state.notes) + state.uploads.length + inMemory.length + (state.general.trim() ? 1 : 0);
  }
  function updateCount() {
    if (!countEl) return;
    const n = noteCount();
    let text = n ? T.countSome(n) : T.countNone;
    if (n && state.sentAt) text += T.countSent(new Date(state.sentAt).toLocaleDateString());
    countEl.textContent = text;
  }

  // Stores `text` under `key` in `map`, or removes it when empty. False when the page is full.
  function put(map, key, text) {
    const empty = !text || !text.trim();
    if (empty) { delete map[key]; return true; }
    if (!(key in map) && count(map) >= MAX_ENTRIES) { announce(T.tooManyNotes); return false; }
    map[key] = text.slice(0, MAX_TEXT);
    return true;
  }

  async function snapshot() {
    const uploads = state.uploads.map((u) => {
      const out = { name: u.name, note: u.note, key: u.key };
      if (u.slot) out.slot = u.slot;
      return out;
    });
    const skipped = [];
    let room = MAX_DATA;
    for (const f of inMemory) {
      if (uploads.length >= MAX_UPLOADS || f.size > room) { skipped.push(f.name); continue; }
      room -= f.size;
      const out = { name: f.name, note: f.note, data: await readData(f.file) };
      if (f.slot) out.slot = f.slot;
      uploads.push(out);
    }
    const snap = {
      format: "webcraft-review-notes", version: 1, site: cfg.site, page: cfg.page, sentAt: new Date().toISOString(),
      name: mine.name.slice(0, MAX_TEXT), general: state.general.slice(0, MAX_TEXT),
      fills: Object.assign({}, state.fills), answers: Object.assign({}, state.answers), notes: Object.assign({}, state.notes), uploads,
    };
    return { snap, skipped };
  }

  function download(snap) {
    const file = cfg.site + "-" + cfg.page + "-notes.json";
    const url = URL.createObjectURL(new Blob([JSON.stringify(snap, null, 2) + "\n"], { type: "application/json" }));
    const link = h("a", { href: url, download: file });
    body.append(link);
    link.click();
    link.remove();
    setTimeout(() => URL.revokeObjectURL(url), 10000);
    return file;
  }

  function headers() {
    return cfg.gate ? { "X-Review-Key": cfg.gate } : {};
  }

  // One file to the uploads address: the file as the body, the answer { key }.
  function upload(file, name, note, onProgress) {
    return new Promise((resolve, reject) => {
      if (file.size > MAX_UPLOAD) return reject(new Error(T.tooBig));
      const url = new URL(cfg.uploads);
      url.searchParams.set("name", name);
      url.searchParams.set("note", note || "");
      const xhr = new XMLHttpRequest();
      xhr.open("PUT", url.href);
      for (const [k, v] of Object.entries(headers())) xhr.setRequestHeader(k, v);
      if (file.type) xhr.setRequestHeader("Content-Type", file.type);
      xhr.upload.onprogress = (e) => { if (e.lengthComputable && onProgress) onProgress(e.loaded / e.total); };
      xhr.onload = () => {
        if (xhr.status < 200 || xhr.status >= 300) return reject(new Error(T.uploadFailed(xhr.status)));
        try {
          const key = JSON.parse(xhr.responseText).key;
          if (typeof key !== "string" || !key || key.length > MAX_TEXT) throw new Error("no key");
          resolve(key);
        } catch (e) { reject(new Error(T.uploadFailed(xhr.status))); }
      };
      xhr.onerror = () => reject(new Error(T.noServer));
      xhr.send(file);
    });
  }

  function readData(file) {
    return new Promise((resolve, reject) => {
      const reader = new FileReader();
      reader.onload = () => resolve(String(reader.result));
      reader.onerror = () => reject(new Error(T.slotFailed));
      reader.readAsDataURL(file);
    });
  }

  // Takes a file for a slot (or for the notes in general): to the uploads address, or into memory.
  // `slot` is the slot's id or "". Resolves when it is kept; progress is reported as a fraction.
  async function takeFile(file, slot, label, onProgress) {
    const others = (u) => !slot || u.slot !== slot;
    const room = state.uploads.filter(others).length + inMemory.filter(others).length;
    if (room >= MAX_UPLOADS) throw new Error(T.tooMany);
    // An upload's note travels in the address; hosts take 300 characters of it (n3xu5's member sites, docs/design.md §14.4).
    const note = slot ? ("For: " + label).slice(0, MAX_UPLOAD_NOTE) : "";
    const name = file.name.slice(-255) || "file";
    if (cfg.uploads) {
      const key = await upload(file, name, note, onProgress);
      state.uploads = state.uploads.filter(others);
      for (let i = inMemory.length - 1; i >= 0; i--) if (!others(inMemory[i])) inMemory.splice(i, 1);
      const rec = { name, note, key, size: file.size };
      if (slot) rec.slot = slot;
      state.uploads.push(rec);
    } else {
      for (let i = inMemory.length - 1; i >= 0; i--) if (!others(inMemory[i])) inMemory.splice(i, 1);
      const rec = { name, note, file, size: file.size };
      if (slot) rec.slot = slot;
      inMemory.push(rec);
      if (onProgress) onProgress(1);
    }
    save();
  }

  // ---------- blanks ----------
  function firstTextNode(el) {
    for (const n of Array.from(el.childNodes)) if (n.nodeType === Node.TEXT_NODE && n.nodeValue.trim()) return n;
    return null;
  }
  const blanks = [];
  function initFills() {
    document.querySelectorAll('[data-review="fill"]').forEach((host) => {
      const id = host.dataset.reviewId || "";
      const label = (host.dataset.reviewLabel || "").trim();
      const textNode = firstTextNode(host);
      if (!ID_OK.test(id) || !label || !textNode) return;
      // Only the element's own words are edited, so anything inside it stays.
      const blank = h("span", { class: "wcr-blank" });
      textNode.replaceWith(blank);
      blank.textContent = textNode.nodeValue.trim();
      const original = blank.textContent;
      const saved = state.fills[id];
      if (saved) { blank.textContent = saved; blank.classList.add("wcr-filled"); }
      const arm = (on) => {
        if (on) {
          blank.setAttribute("role", "textbox");
          blank.setAttribute("aria-label", label);
          blank.setAttribute("aria-multiline", "false");
          blank.setAttribute("tabindex", "0");
          blank.setAttribute("contenteditable", "plaintext-only");
          if (blank.contentEditable !== "plaintext-only") blank.setAttribute("contenteditable", "true");
        } else {
          for (const a of ["role", "aria-label", "aria-multiline", "tabindex", "contenteditable"]) blank.removeAttribute(a);
        }
      };
      arm(true);
      blanks.push(arm);
      const read = () => blank.textContent.replace(/\s*[\r\n]+\s*/g, " ").slice(0, MAX_TEXT);
      const commit = (finished) => {
        const value = read().trim();
        if (value && value !== original) {
          if (put(state.fills, id, value)) blank.classList.add("wcr-filled");
        } else {
          delete state.fills[id];
          blank.classList.remove("wcr-filled");
          if (finished) blank.textContent = original;
        }
        save();
      };
      blank.addEventListener("focus", () => {
        if (blank.classList.contains("wcr-filled")) return;
        const range = document.createRange();
        range.selectNodeContents(blank);
        const sel = getSelection();
        sel.removeAllRanges();
        sel.addRange(range);
      });
      blank.addEventListener("input", () => commit(false));
      blank.addEventListener("blur", () => { commit(true); announce(blank.classList.contains("wcr-filled") ? T.blankSaved : T.blankReset); });
      blank.addEventListener("keydown", (e) => { if (e.key === "Enter") e.preventDefault(); });
      blank.addEventListener("paste", (e) => {
        e.preventDefault();
        const text = ((e.clipboardData || window.clipboardData).getData("text/plain") || "").replace(/\s*[\r\n]+\s*/g, " ");
        const sel = getSelection();
        if (!sel.rangeCount) return;
        const range = sel.getRangeAt(0);
        range.deleteContents();
        const node = document.createTextNode(text);
        range.insertNode(node);
        range.setStartAfter(node);
        range.collapse(true);
        sel.removeAllRanges();
        sel.addRange(range);
        commit(false);
      });
      blank.addEventListener("drop", (e) => e.preventDefault());
    });
  }

  // ---------- questions ----------
  function initAsks() {
    document.querySelectorAll('[data-review="ask"]').forEach((host) => {
      const id = host.dataset.reviewId || "";
      const question = host.textContent.trim();
      if (!ID_OK.test(id) || !question) return;
      const qId = uid();
      const q = h("span", { class: "wcr-q", id: qId }, question);
      const box = h("textarea", { rows: "3", maxlength: String(MAX_TEXT), placeholder: T.answerHint, "aria-labelledby": qId });
      const status = h("span", { class: "wcr-sr" });
      box.value = state.answers[id] || "";
      const mark = () => {
        const has = !!box.value.trim();
        host.classList.toggle("wcr-answered", has);
        status.textContent = has ? T.answered : "";
      };
      box.addEventListener("input", () => { put(state.answers, id, box.value); mark(); save(); });
      box.addEventListener("blur", () => { if (box.value.trim()) announce(T.blankSaved); });
      host.replaceChildren(h("span", { class: "wcr-tag" }, T.tagQuestion), q, box, status);
      host.classList.add("wcr-ask");
      host.setAttribute("role", "group");
      host.setAttribute("aria-labelledby", qId);
      mark();
    });
  }

  // ---------- comments on sections ----------
  function initNotes() {
    document.querySelectorAll("[data-review-note]").forEach((host) => {
      const label = (host.dataset.reviewNote || "").trim();
      if (!label || label.length > 500) return;
      const btn = h("button", { class: "wcr-note-btn", type: "button", "aria-haspopup": "dialog" });
      const paint = () => {
        const has = !!(state.notes[label] || "").trim();
        btn.replaceChildren(has ? T.commentAdded : T.comment, h("span", { class: "wcr-sr" }, T.commentOn(label)));
        btn.classList.toggle("wcr-has", has);
      };
      btn.addEventListener("click", () => {
        dialog(T.commentTitle(label), (box, close) => {
          const areaId = uid();
          const area = h("textarea", { id: areaId, rows: "5", maxlength: String(MAX_TEXT), placeholder: T.commentHint });
          area.value = state.notes[label] || "";
          area.addEventListener("input", () => { put(state.notes, label, area.value); paint(); save(); });
          box.append(
            h("label", { for: areaId }, T.commentLabel(label)), area,
            h("div", { class: "wcr-actions" }, h("button", { class: "wcr-btn wcr-primary", type: "button", onclick: () => { announce(T.commentSaved); close(); } }, T.done)));
          return area;
        });
      });
      paint();
      if (getComputedStyle(host).position === "static") host.classList.add("wcr-rel");
      host.prepend(btn);
    });
  }

  // ---------- slots for a photo or video ----------
  function initSlots() {
    document.querySelectorAll('[data-review="slot"]').forEach((host) => {
      const id = host.dataset.reviewId || "";
      const label = (host.dataset.reviewLabel || "").trim();
      if (!ID_OK.test(id) || !label) return;
      const isImg = host.tagName === "IMG";
      const ratio = RATIO_OK.exec(host.dataset.reviewRatio || "");
      if (ratio && Number(ratio[1]) <= 65535 && Number(ratio[2]) <= 65535) host.style.setProperty("--wcr-ratio", ratio[1] + " / " + ratio[2]);
      const input = h("input", { type: "file", accept: "image/*,video/*", hidden: "", tabindex: "-1" });
      const status = h("span", { class: "wcr-slot-status" });
      const bar = h("progress", { max: "100", value: "0", "aria-label": T.slotProgress(label), hidden: "" });
      const btn = h("button", { class: "wcr-slot-btn", type: "button" });
      const paint = () => {
        const sent = state.uploads.find((u) => u.slot === id) || inMemory.find((u) => u.slot === id);
        btn.replaceChildren(sent ? T.slotChange : T.slotAdd, h("span", { class: "wcr-sr" }, T.slotFor(label)));
        if (sent && !status.textContent) status.textContent = sent.name;
      };
      const wrap = h("div", { class: "wcr-slot-bar" }, h("span", { class: "wcr-slot-label" }, label), btn, bar, status, input);
      if (isImg) { host.classList.add("wcr-slot-img"); host.after(wrap); }
      else { host.classList.add("wcr-slot-box"); host.append(wrap); }
      paint();
      // While a file goes up the button says it is not available but keeps the keyboard, which a disabled one would lose.
      let busy = false;
      btn.addEventListener("click", () => { if (!busy) input.click(); });
      input.addEventListener("change", async () => {
        const file = input.files && input.files[0];
        input.value = "";
        if (!file) return;
        const url = URL.createObjectURL(file);
        const video = file.type.startsWith("video/");
        if (isImg && !video) host.src = url;
        else if (!isImg) {
          host.querySelectorAll("img, video").forEach((n) => n.remove());
          host.prepend(video ? h("video", { src: url, controls: "", muted: "", playsinline: "", "aria-label": label }) : h("img", { src: url, alt: label }));
        }
        status.textContent = T.slotStarted(file.name);
        announce(status.textContent);
        bar.hidden = false; bar.value = 0; busy = true; btn.setAttribute("aria-disabled", "true");
        try {
          await takeFile(file, id, label, (p) => { bar.value = Math.round(p * 100); });
          status.textContent = file.name + ". " + (cfg.uploads ? T.slotSent : T.slotReady);
        } catch (e) {
          status.textContent = e.message || T.slotFailed;
        }
        bar.hidden = true; busy = false; btn.removeAttribute("aria-disabled");
        paint();
        announce(status.textContent);
      });
    });
  }

  // ---------- the dock and its dialogs ----------
  function showHelp() {
    dialog(T.helpTitle, (box, close) => {
      box.append(
        h("p", {}, T.helpLead),
        h("ul", {}, h("li", {}, T.helpFill), h("li", {}, T.helpAsk), h("li", {}, T.helpComment), h("li", {}, T.helpSlot),
          h("li", {}, cfg.notes ? T.helpSend : T.helpSave), h("li", {}, T.helpPreview)),
        h("div", { class: "wcr-actions" }, h("button", { class: "wcr-btn wcr-primary", type: "button", onclick: close }, T.helpClose)));
      return box.querySelector("button");
    });
    mine.helped = true; save();
  }

  function showSend() {
    dialog(cfg.notes ? T.sendTitle : T.saveTitle, (box, close) => {
      const nameId = uid(), genId = uid(), pickId = uid();
      const name = h("input", { type: "text", id: nameId, autocomplete: "name", maxlength: String(MAX_TEXT) });
      name.value = mine.name;
      name.addEventListener("input", () => { mine.name = name.value; save(); });
      const gen = h("textarea", { id: genId, rows: "5", maxlength: String(MAX_TEXT), placeholder: T.generalHint });
      gen.value = state.general;
      gen.addEventListener("input", () => { state.general = gen.value; save(); paintSummary(); });

      const list = h("ul", { class: "wcr-files" });
      const picker = h("input", { type: "file", id: pickId, multiple: "", hidden: "", tabindex: "-1" });
      const attach = h("button", { class: "wcr-btn", type: "button", onclick: () => picker.click() }, T.attach);
      const paintFiles = () => {
        const rows = state.uploads.concat(inMemory).map((u) => h("li", {}, h("span", {}, u.name), h("span", {}, T.mb(u.size))));
        list.replaceChildren(...(rows.length ? rows : [h("li", {}, T.attachNone)]));
      };
      picker.addEventListener("change", async () => {
        const files = Array.from(picker.files || []);
        picker.value = "";
        for (const file of files) {
          msg.className = "wcr-msg";
          msg.textContent = T.slotStarted(file.name);
          announce(msg.textContent);
          try {
            await takeFile(file, "", "", () => {});
            msg.textContent = file.name + ". " + (cfg.uploads ? T.slotSent : T.slotReady);
          } catch (e) { msg.className = "wcr-msg wcr-bad"; msg.textContent = e.message || T.slotFailed; }
          announce(msg.textContent);
          paintFiles(); paintSummary();
        }
      });

      const summary = h("p", { class: "wcr-summary" });
      const paintSummary = () => {
        summary.textContent = T.summary(count(state.fills), count(state.answers), count(state.notes), state.uploads.length + inMemory.length, !!state.general.trim());
      };
      const msg = h("p", { class: "wcr-msg" });
      const go = h("button", { class: "wcr-btn wcr-primary", type: "button" }, cfg.notes ? T.send : T.save);
      let sending = false;
      go.addEventListener("click", async () => {
        if (sending) return;
        if (!noteCount()) { msg.className = "wcr-msg wcr-bad"; msg.textContent = cfg.notes ? T.nothing : T.nothingSave; announce(msg.textContent); return; }
        sending = true;
        go.setAttribute("aria-disabled", "true");
        msg.className = "wcr-msg";
        try {
          const { snap, skipped } = await snapshot();
          if (cfg.notes) {
            msg.textContent = T.sending;
            announce(T.sending);
            const reply = await fetch(cfg.notes, { method: "POST", headers: Object.assign({ "Content-Type": "application/json" }, headers()), body: JSON.stringify(snap) });
            const answer = reply.ok ? await reply.json() : null;
            if (!answer || answer.ok !== true) throw new Error("not accepted");
            state.sentAt = snap.sentAt; save();
            msg.className = "wcr-msg wcr-ok";
            msg.textContent = T.sentOk;
            go.textContent = T.sendAgain;
          } else {
            const file = download(snap);
            state.sentAt = snap.sentAt; save();
            msg.className = "wcr-msg wcr-ok";
            msg.textContent = T.savedOk(file);
          }
          if (skipped.length) msg.textContent += " " + T.savedSkipped(skipped.join(", "));
        } catch (e) {
          msg.className = "wcr-msg wcr-bad";
          msg.textContent = T.sentFail;
        }
        announce(msg.textContent);
        sending = false;
        go.removeAttribute("aria-disabled");
      });

      paintFiles(); paintSummary();
      box.append(
        h("p", {}, cfg.notes ? T.sendLead : T.saveLead),
        h("label", { for: nameId }, T.name), name,
        h("label", { for: genId }, T.general), gen,
        h("label", { for: pickId }, T.attachLabel), attach, picker, list,
        ...(cfg.uploads ? [] : [h("p", {}, T.attachInMemory)]),
        h("h3", {}, T.summaryTitle), summary, msg,
        h("div", { class: "wcr-actions" }, h("button", { class: "wcr-btn", type: "button", onclick: close }, T.close), go));
      return name;
    });
  }

  function initDock() {
    countEl = h("span", { class: "wcr-count" });
    const preview = h("button", { type: "button", "aria-pressed": "false" }, T.preview);
    preview.addEventListener("click", () => {
      const on = body.classList.toggle("wcr-preview");
      preview.setAttribute("aria-pressed", String(on));
      blanks.forEach((arm) => arm(!on));
    });
    body.append(
      h("div", { class: "wcr-dock", role: "region", "aria-label": T.dock },
        countEl,
        h("button", { type: "button", "aria-haspopup": "dialog", onclick: showHelp }, T.help),
        ...(cfg.status ? [h("a", { href: cfg.status }, T.status)] : []),
        preview,
        h("button", { type: "button", class: "wcr-primary", "aria-haspopup": "dialog", onclick: showSend }, cfg.notes ? T.send : T.save)),
      h("div", { class: "wcr-dock-space", "aria-hidden": "true" }));
    updateCount();
  }

  function init() {
    body.append(live);
    initFills(); initAsks(); initNotes(); initSlots(); initDock();
    body.classList.add("wcr-on");
    gate(() => { if (!mine.helped) showHelp(); });
  }
  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", init);
  else init();
})();
