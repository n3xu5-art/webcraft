// WebCraft editing layer: written into an edit build as edit/edit.js, linked from every page (docs/design.md section 33).
//
// The page marks each element whose words are its own:
//   data-wce-path="0/2/1" tabindex="0"     the element's path in the page, from the body down
//   <body data-wce-page="<slug>">          which page this is
//
// Enter or F2 (or a click) edits an element's words as plain text. Enter ends the edit in a one-line element and adds a line break
// in a paragraph; Escape puts the words back; leaving the element saves. A save posts { page, path, version, text } as JSON to the
// editor's server, found from this script's own address, and the editor applies it as a command. Nothing is sent as HTML.
// The layer asks for the editor's version once a second while the tab is visible, and reloads when the editor changed something.
// No library, no address but the editor's own.
(() => {
  "use strict";

  // Every string the layer says, in one place, in plain English, ready to translate.
  const T = {
    saved: "Saved",
    changed: "This page changed in WebCraft. Reload to edit it.",
    refused: "WebCraft didn't take that change: ",
    offline: "WebCraft isn't answering. Your words are back as they were.",
    editing: "Editing. Enter or leaving the box saves, Escape puts the words back.",
  };

  // The editor's server: this script is at <base>edit/edit.js.
  const script = document.currentScript;
  if (!script || !script.src) return;
  const base = new URL("../", script.src);
  const page = document.body.dataset.wcePage || "";

  // Elements whose Enter ends the edit: their words are one line.
  const ONE_LINE = new Set(["H1", "H2", "H3", "H4", "H5", "H6", "BUTTON", "A", "LABEL", "LEGEND", "SUMMARY", "OPTION", "TH", "TD", "LI", "DT", "CAPTION", "FIGCAPTION"]);
  const SCROLL_KEY = "wce-scroll";
  const FOCUS_KEY = "wce-focus";

  let version = null;
  let editing = null; // { el, before }

  const say = document.createElement("div");
  say.className = "wce-say";
  say.setAttribute("role", "status");
  say.setAttribute("aria-live", "polite");
  document.body.appendChild(say);
  const tell = (text) => {
    say.textContent = "";
    // A fresh node each time, so the same words are read again.
    window.setTimeout(() => { say.textContent = text; }, 50);
  };

  const plainOnly = (() => {
    const probe = document.createElement("div");
    probe.contentEditable = "plaintext-only";
    return probe.contentEditable === "plaintext-only";
  })();

  // The element's words as plain text, line breaks kept.
  const wordsOf = (el) => el.innerText.replace(/\r\n?/g, "\n");

  const start = (el) => {
    if (editing && editing.el === el) return;
    if (editing) finish(true);
    editing = { el, before: wordsOf(el) };
    el.contentEditable = plainOnly ? "plaintext-only" : "true";
    el.classList.add("wce-editing");
    el.setAttribute("aria-description", T.editing);
    el.focus();
    const range = document.createRange();
    range.selectNodeContents(el);
    range.collapse(false);
    const sel = window.getSelection();
    sel.removeAllRanges();
    sel.addRange(range);
  };

  const stop = (el) => {
    el.removeAttribute("contenteditable");
    el.classList.remove("wce-editing");
    el.removeAttribute("aria-description");
  };

  const finish = (save) => {
    if (!editing) return;
    const { el, before } = editing;
    editing = null;
    const text = wordsOf(el);
    stop(el);
    if (!save || text === before) {
      el.textContent = before;
      return;
    }
    // What the person sees is the words alone, whatever was pasted.
    el.textContent = text;
    send(el, text, before);
  };

  const send = async (el, text, before) => {
    const body = JSON.stringify({ page, path: el.dataset.wcePath, version, text });
    let answer;
    try {
      answer = await fetch(new URL("_wce/text", base), { method: "POST", headers: { "Content-Type": "application/json" }, body, cache: "no-store", credentials: "omit" });
    } catch (_) {
      el.textContent = before;
      tell(T.offline);
      return;
    }
    if (answer.status === 409) {
      el.textContent = before;
      tell(T.changed);
      return;
    }
    let reply = {};
    try {
      reply = await answer.json();
    } catch (_) {
      reply = {};
    }
    if (!answer.ok) {
      el.textContent = before;
      tell(T.refused + (typeof reply.error === "string" ? reply.error : String(answer.status)));
      return;
    }
    if (typeof reply.version === "number") version = reply.version;
    tell(T.saved);
  };

  // A paste is text, whatever the clipboard holds.
  document.addEventListener("paste", (e) => {
    if (!editing || !editing.el.contains(e.target)) return;
    e.preventDefault();
    const text = (e.clipboardData && e.clipboardData.getData("text/plain")) || "";
    document.execCommand("insertText", false, text);
  });

  document.addEventListener("keydown", (e) => {
    if (editing) {
      if (e.key === "Escape") {
        e.preventDefault();
        const el = editing.el;
        finish(false);
        el.focus();
      } else if (e.key === "Enter" && !e.shiftKey && ONE_LINE.has(editing.el.tagName)) {
        e.preventDefault();
        const el = editing.el;
        finish(true);
        el.focus();
      }
      return;
    }
    const el = e.target instanceof Element ? e.target.closest("[data-wce-path]") : null;
    if (el && e.target === el && (e.key === "Enter" || e.key === "F2")) {
      e.preventDefault();
      start(el);
    }
  });

  document.addEventListener("click", (e) => {
    const el = e.target instanceof Element ? e.target.closest("[data-wce-path]") : null;
    if (!el) return;
    // A link or a button goes nowhere while its words are edited.
    e.preventDefault();
    start(el);
  });

  document.addEventListener("focusout", (e) => {
    if (editing && e.target === editing.el) finish(true);
  });

  // A form sends nothing from an edit build.
  document.addEventListener("submit", (e) => e.preventDefault());

  // Follow the editor: once a second while the tab is visible, reload when its version moved on.
  const poll = async () => {
    if (document.visibilityState !== "visible" || editing) return;
    let now;
    try {
      const answer = await fetch(new URL("_wce/version", base), { cache: "no-store", credentials: "omit" });
      if (!answer.ok) return;
      now = (await answer.json()).version;
    } catch (_) {
      return;
    }
    if (typeof now !== "number") return;
    if (version === null) {
      version = now;
    } else if (now !== version) {
      try {
        sessionStorage.setItem(SCROLL_KEY, String(window.scrollY));
        const focused = document.activeElement && document.activeElement.dataset ? document.activeElement.dataset.wcePath : null;
        if (focused) sessionStorage.setItem(FOCUS_KEY, focused);
      } catch (_) {
        // A browser that keeps nothing reloads at the top.
      }
      window.location.reload();
    }
  };

  try {
    const y = sessionStorage.getItem(SCROLL_KEY);
    const focus = sessionStorage.getItem(FOCUS_KEY);
    sessionStorage.removeItem(SCROLL_KEY);
    sessionStorage.removeItem(FOCUS_KEY);
    if (y !== null) window.scrollTo(0, Number(y) || 0);
    if (focus) {
      const el = document.querySelector('[data-wce-path="' + CSS.escape(focus) + '"]');
      if (el) el.focus({ preventScroll: true });
    }
  } catch (_) {
    // Nothing kept: start at the top.
  }

  poll();
  window.setInterval(poll, 1000);
})();
