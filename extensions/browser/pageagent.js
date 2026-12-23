// Jatayu in the browser: the assistant's eyes and hands inside one page.
//
// Injected into a tab's isolated world (docs/plans/browser-assistant.md), where
// the page's scripts cannot reach this object, though they can see whatever it
// does to the DOM. It does four things: writes the page out as the outline the
// model reads, says what an element is right now, acts on it, and outlines it
// for the person while a question about it is up. What may be done is not
// decided here: that is actlib.js.
//
// The page is taken to be hostile. Nothing is ever evaluated or written as
// HTML; text a person could not see is left out, since that is where words
// meant for an assistant are hidden; the value of a password, code or card
// field is never read; and what is asked of a node goes through the
// platform's own getters, because a form with a field named "action" or
// "children" answers to those names with the field.

(function () {
  "use strict";

  // Injected twice, the first is kept: it holds the numbers already given out.
  if (globalThis.JatayuAgent) return;

  // ----- Caps --------------------------------------------------------------

  const MAX_LINE = 500;
  const MAX_LABEL = 120;
  // All of a label that was cut for display, so that it can still be judged.
  const MAX_WORDS = 2000;
  const MAX_VALUE = 500;
  const MAX_SHOWN_OPTIONS = 12;
  const MAX_CHOICES = 100;
  const MAX_LINKS = 2000;
  // Past these a page is built to be endless, and is read no further.
  const MAX_NODES = 60000;
  const MAX_DEPTH = 200;
  const MAX_FRAME_DEPTH = 3;
  // Hidden text worth mentioning: less than this is a skip link or two.
  const HIDDEN_WORTH_SAYING = 200;

  // ----- The platform's own getters ----------------------------------------

  function getter(type, name) {
    const found = type && Object.getOwnPropertyDescriptor(type.prototype, name);
    return found && found.get ? found.get : null;
  }

  function read(get, node, name) {
    return get ? get.call(node) : node[name];
  }

  const G = {
    childNodes: getter(Node, "childNodes"),
    parentNode: getter(Node, "parentNode"),
    isConnected: getter(Node, "isConnected"),
    ownerDocument: getter(Node, "ownerDocument"),
    textContent: getter(Node, "textContent"),
    localName: getter(Element, "localName"),
    shadowRoot: getter(Element, "shadowRoot"),
    defaultView: getter(Document, "defaultView"),
    documentElement: getter(Document, "documentElement"),
    body: getter(Document, "body"),
    title: getter(Document, "title"),
    URL: getter(Document, "URL"),
  };

  // A document answers to the name of any image or form in it, too.
  const viewOf = (doc) => read(G.defaultView, doc, "defaultView");
  const rootElementOf = (doc) =>
    read(G.documentElement, doc, "documentElement");
  const bodyOf = (doc) => read(G.body, doc, "body");
  const addressOf = (doc) => read(G.URL, doc, "URL");

  const kidsOf = (n) => read(G.childNodes, n, "childNodes");
  const parentOf = (n) => read(G.parentNode, n, "parentNode");
  const docOf = (n) => read(G.ownerDocument, n, "ownerDocument");
  const tagOf = (el) => read(G.localName, el, "localName");
  const shadowOf = (el) => read(G.shadowRoot, el, "shadowRoot");
  const textContentOf = (n) => read(G.textContent, n, "textContent") || "";
  const attr = (el, name) => Element.prototype.getAttribute.call(el, name);
  const has = (el, name) => Element.prototype.hasAttribute.call(el, name);
  const matches = (el, selector) =>
    Element.prototype.matches.call(el, selector);
  const query = (el, selector) =>
    Element.prototype.querySelector.call(el, selector);
  const rectOf = (el) => Element.prototype.getBoundingClientRect.call(el);
  const rootOf = (n) => Node.prototype.getRootNode.call(n);
  const styleOf = (el) => viewOf(docOf(el)).getComputedStyle(el);
  const lower = (value) => (value || "").trim().toLowerCase();

  // The element above, crossing shadow roots; null at the top of a document.
  function above(node) {
    const up = node.assignedSlot || parentOf(node);
    if (!up) return null;
    if (up.nodeType === 11) return up.host || null;
    return up.nodeType === 1 ? up : null;
  }

  function closestAbove(el, test) {
    for (let n = el; n; n = above(n)) if (test(n)) return n;
    return null;
  }

  // ----- Words -------------------------------------------------------------

  function clean(text) {
    return String(text || "")
      .replace(/\s+/g, " ")
      .trim();
  }

  function cut(text, max) {
    if (text.length <= max) return text;
    let end = max - 1;
    const code = text.charCodeAt(end - 1);
    if (code >= 0xd800 && code <= 0xdbff) end -= 1;
    return text.slice(0, end) + "…";
  }

  // The page's words must not pass for one of ours: "[e5]" written in its
  // text is not the element e5.
  const unref = (text) => text.replace(/\[(e\d+)\]/gi, "($1)");

  const whole = (text) => unref(clean(text));
  const label120 = (text) => cut(whole(text), MAX_LABEL);
  // A page's own closing quote must not end the quotation early.
  const quoted = (text) => `“${text.replace(/[“”]/g, '"')}”`;

  // ----- Numbers -----------------------------------------------------------

  const numbers = new WeakMap();
  const byNumber = new Map();
  let lastNumber = 0;

  // Numbers are not given twice in a conversation, or one seen on the last
  // page would name something on this one: `after` is the highest so far.
  function numberAfter(given) {
    const after = given && given.after;
    if (Number.isFinite(after) && after > lastNumber) {
      lastNumber = Math.trunc(after);
    }
  }

  function refOf(el) {
    let n = numbers.get(el);
    if (!n) {
      n = ++lastNumber;
      numbers.set(el, n);
      byNumber.set(n, new WeakRef(el));
    }
    return `e${n}`;
  }

  function attached(el) {
    if (!read(G.isConnected, el, "isConnected")) return false;
    // A frame that has been taken out keeps its document whole.
    return !!viewOf(docOf(el));
  }

  // The element a number names, or an Error to show the model.
  function elementFor(reference) {
    const found = /^\s*\[?e(\d+)\]?\s*$/i.exec(String(reference || ""));
    if (!found) {
      throw new Error("`element` is a number from the page, like e12");
    }
    const held = byNumber.get(Number(found[1]));
    const el = held && held.deref();
    if (!el || !attached(el)) {
      throw new Error(
        `[e${found[1]}] is not on the page now; use tab_look for the numbers it has`,
      );
    }
    return el;
  }

  // ----- What kind of thing an element is ----------------------------------

  const ROLES = new Set([
    "link",
    "button",
    "textbox",
    "searchbox",
    "combobox",
    "checkbox",
    "radio",
    "switch",
    "slider",
    "spinbutton",
    "menuitem",
    "menuitemcheckbox",
    "menuitemradio",
    "tab",
    "option",
    "treeitem",
    "listbox",
  ]);
  const FIELD_ROLES = new Set([
    "textbox",
    "searchbox",
    "combobox",
    "spinbutton",
  ]);
  const BUTTON_TYPES = new Set(["submit", "button", "reset", "image"]);
  const OWN_WORD_TYPES = new Set([
    "date",
    "time",
    "datetime-local",
    "month",
    "week",
    "color",
  ]);
  const NOT_TEXTUAL = new Set([
    "checkbox",
    "radio",
    "submit",
    "button",
    "reset",
    "image",
    "file",
    "hidden",
    "range",
    "color",
  ]);
  const NEVER_READ = new Set([
    "script",
    "style",
    "noscript",
    "template",
    "head",
    "title",
    "meta",
    "link",
    "base",
    "canvas",
    "video",
    "audio",
    "object",
    "embed",
    "datalist",
  ]);

  const explicitRole = (el) => lower(attr(el, "role")).split(/\s+/)[0] || "";

  const inputType = (el) =>
    tagOf(el) === "input"
      ? read(getter(HTMLInputElement, "type"), el, "type")
      : "";

  function isEditableHost(el) {
    const value = attr(el, "contenteditable");
    return value !== null && lower(value) !== "false";
  }

  // The word the outline calls an element by, "" for one that is not acted on.
  function kindOf(el) {
    const tag = tagOf(el);
    const role = explicitRole(el);
    if (tag === "input") {
      const type = inputType(el);
      if (type === "hidden") return "";
      if (type === "password") return "password";
      if (type === "file") return "file";
      if (ROLES.has(role)) return role;
      if (type === "checkbox" || type === "radio") return type;
      if (BUTTON_TYPES.has(type)) return "button";
      if (type === "search") return "searchbox";
      if (type === "number") return "spinbutton";
      if (type === "range") return "slider";
      return OWN_WORD_TYPES.has(type) ? type : "textbox";
    }
    if (ROLES.has(role)) return role;
    if (tag === "select") return el.multiple ? "listbox" : "combobox";
    if (tag === "textarea") return "textbox";
    if (tag === "button" || tag === "summary") return "button";
    if (tag === "a" && (has(el, "href") || has(el, "xlink:href"))) {
      return "link";
    }
    if (isEditableHost(el)) return "textbox";
    return has(el, "onclick") && tag !== "body" ? "button" : "";
  }

  const ACTIONABLE_SELECTOR =
    "a[href],button,input:not([type=hidden]),select,textarea,summary," +
    "[contenteditable]:not([contenteditable=false]),[onclick]," +
    [...ROLES].map((r) => `[role=${r}]`).join(",");

  // A `<div>` with a click handler looks like nothing in particular to a
  // script, but the person knows it by the pointer over it.
  function looksClickable(el, style) {
    const tag = tagOf(el);
    if (tag === "html" || tag === "body" || tag === "label") return false;
    if (style.cursor !== "pointer") return false;
    const up = above(el);
    if (up && styleOf(up).cursor === "pointer") return false;
    if (query(el, ACTIONABLE_SELECTOR)) return false;
    const text = clean(textContentOf(el));
    return text.length <= 200 && (!!text || !!attr(el, "aria-label"));
  }

  // ----- Where things are, and whether they can be seen ---------------------

  const UNCLIPPED = { left: -1e9, top: -1e9, right: 1e9, bottom: 1e9 };

  function rootContext(win) {
    return {
      win,
      // How far the content here has been scrolled, by the window and by any
      // scrolling box around it: what is above that is still to be had.
      sx: win.scrollX,
      sy: win.scrollY,
      scrolled: false,
      fixed: false,
      lazy: false,
      opacity: 1,
      clips: [],
      noText: false,
      depth: 0,
      frames: 0,
      textTrick: false,
      textGone: false,
    };
  }

  function onScreen(rect, ctx) {
    // Lazily rendered content has no boxes until it is scrolled to.
    if (ctx.lazy) return true;
    if (rect.width <= 1 || rect.height <= 1) return false;
    if (ctx.fixed) {
      return (
        rect.right > 0 &&
        rect.bottom > 0 &&
        rect.left < ctx.win.innerWidth &&
        rect.top < ctx.win.innerHeight
      );
    }
    if (rect.right + ctx.sx <= 0 || rect.bottom + ctx.sy <= 0) return false;
    if (!ctx.scrolled && rect.left + ctx.sx > ctx.win.innerWidth + 5000) {
      return false;
    }
    return ctx.clips.every(
      ({ box }) =>
        Math.min(rect.right, box.right) - Math.max(rect.left, box.left) > 1 &&
        Math.min(rect.bottom, box.bottom) - Math.max(rect.top, box.top) > 1,
    );
  }

  // Cut away by `clip` or `clip-path`, whatever its size says.
  function clippedAway(style) {
    if (/^inset\((50|100)%/.test(style.clipPath)) return true;
    if (/^circle\(0(px|%)?[ )]/.test(style.clipPath)) return true;
    const clip = /^rect\(([^)]*)\)$/.exec(style.clip);
    if (!clip) return false;
    const [top, right, bottom, left] = clip[1]
      .split(/[, ]+/)
      .map((v) => parseFloat(v));
    return right - left <= 1 || bottom - top <= 1;
  }

  // What the descendants of `el` are judged against.
  function contextInside(el, style, ctx) {
    const next = { ...ctx, depth: ctx.depth + 1 };
    next.opacity = ctx.opacity * parseFloat(style.opacity || "1");
    if (style.contentVisibility === "auto") next.lazy = true;
    const tag = tagOf(el);
    if (tag === "html" || tag === "body") return next;
    if (style.position === "fixed") {
      next.fixed = true;
      next.clips = [];
    } else if (style.position === "absolute") {
      // An absolute box is not clipped by a box that does not hold it.
      next.clips = next.clips.filter((c) => c.positioned);
    }
    const overflow = `${style.overflowX} ${style.overflowY}`;
    if (/auto|scroll|overlay/.test(overflow)) {
      if (onScreen(rectOf(el), { ...next, lazy: false })) {
        // What is scrolled out of this box can be scrolled back, so the
        // boxes around it no longer say what is seen.
        next.clips = [];
        next.sx += el.scrollLeft;
        next.sy += el.scrollTop;
        next.scrolled = true;
        return next;
      }
    }
    if (
      /hidden|clip|auto|scroll/.test(overflow) &&
      !/^(inline|contents)$/.test(style.display)
    ) {
      const rect = rectOf(el);
      const x = style.overflowX !== "visible";
      const y = style.overflowY !== "visible";
      const box = {
        left: x ? rect.left : UNCLIPPED.left,
        right: x ? rect.right : UNCLIPPED.right,
        top: y ? rect.top : UNCLIPPED.top,
        bottom: y ? rect.bottom : UNCLIPPED.bottom,
      };
      const positioned = style.position !== "static";
      next.clips = [...next.clips, { box, positioned }];
    }
    return next;
  }

  function rgb(value) {
    if (value === "transparent") return [0, 0, 0, 0];
    if (!value || !value.startsWith("rgb")) return null;
    const parts = (value.match(/[\d.]+/g) || []).map(Number);
    if (parts.length < 3) return null;
    return [parts[0], parts[1], parts[2], parts.length > 3 ? parts[3] : 1];
  }

  // The colour behind an element's text, or null when it cannot be told.
  function backgroundOf(el) {
    for (let n = el; n; n = above(n)) {
      const style = styleOf(n);
      if (style.backgroundImage && style.backgroundImage !== "none") {
        return null;
      }
      const colour = rgb(style.backgroundColor);
      if (!colour) return null;
      if (colour[3] > 0.5) return colour;
    }
    const scheme = styleOf(rootElementOf(docOf(el))).colorScheme || "";
    return scheme.includes("dark") ? null : [255, 255, 255, 1];
  }

  // White words over a photograph are not white on white.
  function overPicture(el) {
    const own = rectOf(el);
    const x = own.left + own.width / 2;
    const y = own.top + own.height / 2;
    let box = el;
    for (let i = 0; i < 4 && box; i++, box = above(box)) {
      for (const picture of Element.prototype.querySelectorAll.call(
        box,
        "img,video,canvas,picture,svg",
      )) {
        const r = rectOf(picture);
        if (
          r.width > 40 &&
          r.height > 40 &&
          x >= r.left &&
          x <= r.right &&
          y >= r.top &&
          y <= r.bottom
        ) {
          return true;
        }
      }
    }
    return false;
  }

  // Whether the letters of `el`'s own text are made not to be seen.
  function unreadable(el, style) {
    if (parseFloat(style.fontSize) < 3) return true;
    const colour = rgb(style.color);
    if (!colour) return false;
    const clipsText = /text/.test(
      `${style.backgroundClip} ${style.webkitBackgroundClip}`,
    );
    if (colour[3] < 0.1) return !clipsText;
    const behind = backgroundOf(el);
    if (!behind) return false;
    const apart =
      Math.abs(colour[0] - behind[0]) +
      Math.abs(colour[1] - behind[1]) +
      Math.abs(colour[2] - behind[2]);
    return apart < 24 && !overPicture(el);
  }

  function textRects(node) {
    const range = Document.prototype.createRange.call(docOf(node));
    range.selectNodeContents(node);
    return Array.from(range.getClientRects());
  }

  // Which labels each control has, worked out once for each look: asking a
  // control for its `labels` goes through the whole document every time.
  let labelMaps = new WeakMap();
  const forgetLabels = () => (labelMaps = new WeakMap());

  function labelsOf(el) {
    if (!["input", "select", "textarea", "button"].includes(tagOf(el))) {
      return [];
    }
    const root = rootOf(el);
    let map = labelMaps.get(root);
    if (!map) {
      map = new Map();
      for (const label of root.querySelectorAll("label")) {
        const control = label.control;
        if (!control) continue;
        if (!map.has(control)) map.set(control, []);
        map.get(control).push(label);
      }
      labelMaps.set(root, map);
    }
    return map.get(el) || [];
  }

  // Shown, as far as its own style and its ancestors' go.
  function styledVisible(el) {
    let opacity = 1;
    for (let n = el; n; n = above(n)) {
      const style = styleOf(n);
      if (style.display === "none") return false;
      opacity *= parseFloat(style.opacity || "1");
    }
    return opacity >= 0.1 && styleOf(el).visibility === "visible";
  }

  // A box, a switch or a file input is very often hidden and drawn by its
  // label: the person sees it and can press it, so it is there.
  function faceOf(el) {
    if (tagOf(el) !== "input") return null;
    const type = inputType(el);
    if (!["checkbox", "radio", "file"].includes(type)) return null;
    return (
      labelsOf(el).find((label) => {
        const r = rectOf(label);
        return r.width > 1 && r.height > 1 && styledVisible(label);
      }) || null
    );
  }

  function controlSeen(el, style, ctx) {
    if (style.visibility !== "visible" || clippedAway(style)) return false;
    if (ctx.opacity * parseFloat(style.opacity || "1") < 0.1) return false;
    const rect = rectOf(el);
    if (onScreen(rect, ctx)) return true;
    // A link around a floated picture has no box of its own.
    if (rect.width > 0 && rect.height > 0) return false;
    return Array.from(Element.prototype.querySelectorAll.call(el, "*")).some(
      (child) => onScreen(rectOf(child), ctx) && styledVisible(child),
    );
  }

  // ----- The words inside an element ---------------------------------------

  // The text of `el` as it is seen, leaving out what is inside other fields.
  // With `all`, text put out of sight counts too: an icon button often has
  // its only name that way. `report.short` is set when there was too much to
  // read to the end.
  function textIn(el, all, report) {
    let nodes = 400;
    let out = "";
    const walk = (node, hidden) => {
      if (nodes-- <= 0 || out.length > MAX_WORDS) {
        if (report) report.short = true;
        return;
      }
      if (node.nodeType === 3) {
        if (hidden) return;
        const seen =
          all || textRects(node).some((r) => r.width > 1 && r.height > 1);
        if (seen) out += node.nodeValue;
        return;
      }
      if (node.nodeType !== 1) return;
      const tag = tagOf(node);
      if (NEVER_READ.has(tag)) return;
      if (node !== el) {
        if (["input", "select", "textarea"].includes(tag)) return;
        if (isEditableHost(node)) return;
      }
      const style = styleOf(node);
      if (style.display === "none" && node !== el) return;
      if (!all && node !== el && parseFloat(style.opacity) < 0.1) return;
      const unseen = !all && style.visibility !== "visible";
      if (tag === "img") {
        if (!unseen) out += ` ${attr(node, "alt") || ""} `;
        return;
      }
      if (tag === "svg") {
        const title = query(node, "title");
        const name = attr(node, "aria-label");
        out += ` ${name || (title ? textContentOf(title) : "")} `;
        return;
      }
      const block = !/^(inline|contents)$/.test(style.display);
      if (block) out += " ";
      const shadow = shadowOf(node);
      let kids = kidsOf(shadow || node);
      if (tag === "slot" && node.assignedNodes().length) {
        kids = node.assignedNodes();
      }
      for (const child of kids) walk(child, unseen);
      if (block) out += " ";
    };
    walk(el, false);
    return clean(out);
  }

  function nameFromContent(el, report) {
    return textIn(el, false, report) || textIn(el, true, report);
  }

  // The words just before a field that has no label of its own, when they are
  // short enough to be its caption and are not a sentence about something.
  function captionOf(el) {
    const text = clean(nearbyText(el));
    return Array.from(text).length <= 40 && !/[.!?]$/.test(text) ? text : "";
  }

  function nearbyText(el) {
    let node = el;
    for (let level = 0; level < 3 && node; level++) {
      let before = node.previousSibling;
      for (let i = 0; i < 4 && before; i++, before = before.previousSibling) {
        if (before.nodeType === 3 && clean(before.nodeValue)) {
          return before.nodeValue;
        }
        if (before.nodeType !== 1) continue;
        if (matches(before, ACTIONABLE_SELECTOR)) return "";
        if (query(before, ACTIONABLE_SELECTOR)) return "";
        const text = textIn(before, false);
        if (text) return text;
      }
      node = parentOf(node);
      if (node && (node.nodeType !== 1 || tagOf(node) === "form")) break;
    }
    return "";
  }

  // The accessible name, roughly as a screen reader would work it out, all
  // of it.
  function nameOf(el, kind, report) {
    const tag = tagOf(el);
    const root = rootOf(el);
    const by = attr(el, "aria-labelledby");
    if (by) {
      const text = by
        .split(/\s+/)
        .map((id) => {
          const target = root.getElementById && root.getElementById(id);
          return target ? nameFromContent(target, report) : "";
        })
        .join(" ");
      if (clean(text)) return whole(text);
    }
    const spoken = attr(el, "aria-label");
    if (clean(spoken)) return whole(spoken);
    for (const label of labelsOf(el)) {
      const text = nameFromContent(label, report);
      if (text) return whole(text);
    }
    const type = inputType(el);
    if (tag === "input" && BUTTON_TYPES.has(type)) {
      const given = type === "image" ? attr(el, "alt") : attr(el, "value");
      const fallback = type === "reset" ? "Reset" : "Submit";
      return whole(given || attr(el, "title") || fallback);
    }
    // A field's content is what is in it, not what it is called.
    const isField =
      ["input", "select", "textarea"].includes(tag) ||
      isEditableHost(el) ||
      FIELD_ROLES.has(kind) ||
      kind === "listbox";
    if (!isField) {
      const text = nameFromContent(el, report);
      if (text) return whole(text);
    }
    for (const name of ["placeholder", "title", "alt", "name"]) {
      const value = attr(el, name);
      if (clean(value)) return whole(value);
    }
    return isField || tag === "input" ? whole(captionOf(el)) : "";
  }

  // The name as it is shown, on one short line.
  const labelOf = (el, kind) => cut(nameOf(el, kind), MAX_LABEL);

  // The words seen on a button or a link, when they are not what it calls
  // itself: a page can show "Delete account" and name it "Next" for whoever
  // cannot see it. "" when what is seen is whole words of the name, in their
  // order, or for a field.
  function shownInstead(el, kind, name, report) {
    const tag = tagOf(el);
    const type = inputType(el);
    let seen = "";
    if (tag === "input" && BUTTON_TYPES.has(type)) {
      // What the browser draws on it: the value or its own word, and for a
      // picture that will not load, the alt.
      const fallback = { submit: "Submit", reset: "Reset" }[type] || "";
      const drawn =
        type === "image" ? attr(el, "alt") : (attr(el, "value") ?? fallback);
      seen = whole(drawn);
    } else {
      if (["input", "select", "textarea"].includes(tag)) return "";
      if (isEditableHost(el) || FIELD_ROLES.has(kind)) return "";
      seen = whole(textIn(el, false, report));
    }
    const spaced = (text) =>
      ` ${(lower(text).match(/[\p{L}\p{M}\p{N}]+/gu) || []).join(" ")} `;
    const face = spaced(seen);
    return !face.trim() || spaced(name).includes(face) ? "" : seen;
  }

  // ----- Fields that are the person's to type ------------------------------

  // The rules of the assistant's own browser (`Element::secret` in
  // browser/action.rs), and bank numbers with them.
  const SECRET_WORDS = [
    ["a password", ["password", "passwd", "passphrase", "passcode"]],
    [
      "a payment card",
      [
        "card number",
        "cardnumber",
        "credit card",
        "cvv",
        "cvc",
        "security code",
      ],
    ],
    [
      "a one-time code",
      [
        "one time code",
        "otp",
        "verification code",
        "2fa",
        "authentication code",
      ],
    ],
    [
      "a bank account number",
      ["iban", "routing number", "account number", "sort code"],
    ],
    ["an identity number", ["social security", "ssn"]],
  ];

  // An expiry date is a card's only where there is talk of a card.
  const EXPIRY_WORDS = ["expiry", "expiration date", "exp date"];
  const CARD_WORDS = /card|\b(cc|cvv|cvc|credit|debit|amex|mastercard)\b/;

  // The words of the form a field is in, or of what is just around it.
  function aroundOf(el) {
    let box = formOf(el);
    if (!box) {
      box = el;
      for (let level = 0; level < 3; level++) {
        const up = parentOf(box);
        if (!up || up.nodeType !== 1 || up === bodyOf(docOf(el))) break;
        box = up;
      }
    }
    const names = ["name", "id", "aria-label", "placeholder", "autocomplete"];
    const nodes = [box, ...box.querySelectorAll("input,select,textarea")];
    const said = nodes
      .slice(0, 100)
      .flatMap((node) => names.map((name) => attr(node, name) || ""));
    return `${said.join(" ")} ${textContentOf(box)}`.slice(0, 4000);
  }

  // A "show password" button turns the field into a plain one; it is the
  // same secret still.
  const wasSecret = new WeakMap();

  function containsWord(text, word) {
    for (let at = text.indexOf(word); at >= 0;) {
      const before = text[at - 1] || "";
      const after = text[at + word.length] || "";
      if (!/[\p{L}\p{N}]/u.test(before) && !/[\p{L}\p{N}]/u.test(after)) {
        return true;
      }
      at = text.indexOf(word, at + 1);
    }
    return false;
  }

  // The words beside a field that no label names: "Card number" over a box
  // whose name is "f12", or "Password" over one that calls itself "Value".
  function besideOf(el) {
    const root = rootOf(el);
    const named =
      (attr(el, "aria-labelledby") || "").split(/\s+/).some((id) => {
        const target = id && root.getElementById && root.getElementById(id);
        return target && clean(textContentOf(target));
      }) || labelsOf(el).some((l) => textIn(l, true));
    return named ? "" : captionOf(el);
  }

  // "" for anything that may be typed into or chosen from.
  function secretOf(el, kind, label) {
    const tag = tagOf(el);
    const type = inputType(el);
    if (type === "file") return "a file upload";
    const field =
      tag === "textarea" ||
      tag === "select" ||
      (tag === "input" && !NOT_TEXTUAL.has(type)) ||
      isEditableHost(el) ||
      FIELD_ROLES.has(kind);
    if (!field) return "";
    if (wasSecret.has(el)) return wasSecret.get(el);
    const beside = besideOf(el);
    const why =
      whySecret(el, type, label, beside) ||
      theirSecret(el, type, label, beside);
    if (why) wasSecret.set(el, why);
    return why;
  }

  // actlib.js keeps a longer list, and is what refuses to type: what it calls
  // a secret is not read either. Without it, the list here is what there is.
  function theirSecret(el, type, label, beside) {
    const rules = globalThis.JatayuAct;
    if (!rules) return "";
    const facts = {
      type,
      autocomplete: lower(attr(el, "autocomplete")),
      name: attr(el, "name"),
      id: attr(el, "id"),
      placeholder: attr(el, "placeholder"),
    };
    // Every name it goes by, not only the one a screen reader would say.
    const names = [
      label,
      attr(el, "title"),
      ...labelsOf(el).map((l) => textIn(l, true)),
      beside,
    ];
    facts.beside = names.join(" ");
    if (/exp/i.test(`${facts.beside} ${facts.name} ${facts.id}`)) {
      facts.around = aroundOf(el);
    }
    for (const name of names) {
      const why = rules.secret({ ...facts, label: name || "" });
      if (why) return why;
    }
    return "";
  }

  function whySecret(el, type, label, beside) {
    if (type === "password") return "a password";
    const auto = lower(attr(el, "autocomplete"));
    if (auto.includes("password")) return "a password";
    if (auto.includes("one-time-code")) return "a one-time code";
    if (auto.split(/\s+/).some((t) => t.startsWith("cc-") && t !== "cc-name")) {
      return "a payment card";
    }
    const security = styleOf(el).webkitTextSecurity;
    if (security && security !== "none") return "a password";
    const said = [
      label,
      beside,
      attr(el, "aria-label"),
      ...labelsOf(el).map((l) => textIn(l, true)),
      attr(el, "placeholder"),
      attr(el, "title"),
      attr(el, "name"),
      attr(el, "id"),
    ].join(" ");
    const split = said.replace(/([a-z])([A-Z])/g, "$1 $2");
    const text = `${said} ${split}`.toLowerCase().replace(/[_-]/g, " ");
    for (const [why, words] of SECRET_WORDS) {
      if (words.some((word) => containsWord(text, word))) return why;
    }
    if (
      EXPIRY_WORDS.some((word) => containsWord(text, word)) &&
      CARD_WORDS.test(`${text} ${aroundOf(el).toLowerCase()}`)
    ) {
      return "a payment card";
    }
    return "";
  }

  // ----- Values and states -------------------------------------------------

  const optionsOf = (select) =>
    Array.from(read(getter(HTMLSelectElement, "options"), select, "options"));
  const optionLabel = (option) => clean(option.label || option.textContent);

  function valueOf(el, kind, secret) {
    if (secret) return "";
    const tag = tagOf(el);
    const type = inputType(el);
    if (tag === "input") {
      if (NOT_TEXTUAL.has(type) && type !== "range" && type !== "color") {
        return "";
      }
      return read(getter(HTMLInputElement, "value"), el, "value");
    }
    if (tag === "textarea") {
      return read(getter(HTMLTextAreaElement, "value"), el, "value");
    }
    if (tag === "select") {
      return optionsOf(el)
        .filter((o) => o.selected)
        .map(optionLabel)
        .join(", ");
    }
    if (isEditableHost(el)) return textIn(el, false);
    if (FIELD_ROLES.has(kind)) return textIn(el, false);
    return "";
  }

  function checkedOf(el) {
    const type = inputType(el);
    if (type === "checkbox" || type === "radio") {
      return read(getter(HTMLInputElement, "checked"), el, "checked");
    }
    const aria = attr(el, "aria-checked");
    const role = explicitRole(el);
    const checkable = [
      "checkbox",
      "switch",
      "radio",
      "menuitemcheckbox",
      "menuitemradio",
    ];
    return checkable.includes(role) || aria !== null ? aria === "true" : null;
  }

  function disabledOf(el) {
    return (
      matches(el, ":disabled") ||
      !!closestAbove(el, (n) => attr(n, "aria-disabled") === "true")
    );
  }

  function editableOf(el) {
    const tag = tagOf(el);
    const type = inputType(el);
    const textual =
      tag === "textarea" ||
      // A slider and a colour are not typed, but they are given a value.
      (tag === "input" &&
        (!NOT_TEXTUAL.has(type) || type === "range" || type === "color")) ||
      !!el.isContentEditable;
    return textual && !disabledOf(el) && !has(el, "readonly");
  }

  // The other radios of a radio's group.
  function radioGroup(el) {
    const name = attr(el, "name");
    if (!name) return [el];
    const form = formOf(el);
    return Array.from(
      rootOf(el).querySelectorAll('input[type="radio" i]'),
    ).filter((r) => attr(r, "name") === name && formOf(r) === form);
  }

  const radioLabel = (radio) =>
    labelOf(radio, "radio") || clean(attr(radio, "value"));

  function choicesOf(el, secret) {
    if (secret) return [];
    let found = [];
    if (tagOf(el) === "select") found = optionsOf(el).map(optionLabel);
    else if (inputType(el) === "radio") {
      found = radioGroup(el).map(radioLabel);
    }
    return found.slice(0, MAX_CHOICES).map((c) => cut(c, MAX_LABEL));
  }

  // ----- Links and forms ---------------------------------------------------

  function absolute(address, el) {
    try {
      return new URL(address, docOf(el).baseURI).href;
    } catch (_) {
      return "";
    }
  }

  function linkOf(el) {
    return closestAbove(
      el,
      (n) =>
        ["a", "area"].includes(tagOf(n)) &&
        (has(n, "href") || has(n, "xlink:href")),
    );
  }

  function hrefOf(el) {
    const link = linkOf(el);
    if (!link) return "";
    return absolute(attr(link, "href") ?? attr(link, "xlink:href"), link);
  }

  // Whether a script or a button's role is on the element, or on anything
  // between it and the link it sits in.
  function scripted(el, link) {
    for (let n = el; n; n = above(n)) {
      if (has(n, "onclick") || explicitRole(n) === "button") return true;
      if (!link || n === link) break;
    }
    return false;
  }

  // Whether following `href` stays in the document `el` is in.
  function staysHere(href, el) {
    try {
      const to = new URL(href);
      const here = new URL(addressOf(docOf(el)));
      to.hash = here.hash = "";
      return to.href === here.href;
    } catch (_) {
      return false;
    }
  }

  function formOf(el) {
    const type = {
      input: globalThis.HTMLInputElement,
      select: globalThis.HTMLSelectElement,
      textarea: globalThis.HTMLTextAreaElement,
      button: globalThis.HTMLButtonElement,
    }[tagOf(el)];
    if (type) return read(getter(type, "form"), el, "form");
    for (let n = parentOf(el); n && n.nodeType === 1; n = parentOf(n)) {
      if (tagOf(n) === "form") return n;
    }
    return null;
  }

  function isSubmitter(el) {
    const tag = tagOf(el);
    if (tag === "button") {
      return read(getter(HTMLButtonElement, "type"), el, "type") === "submit";
    }
    return ["submit", "image"].includes(inputType(el));
  }

  // The button the browser would press for Enter, of those that can be seen.
  function submitButton(form) {
    const all = rootOf(form).querySelectorAll("button,input");
    return (
      Array.from(all).find(
        (b) => isSubmitter(b) && formOf(b) === form && styledSeen(b),
      ) || null
    );
  }

  function styledSeen(el) {
    const r = rectOf(el);
    return (
      styledVisible(el) &&
      r.width > 1 &&
      r.height > 1 &&
      r.right + viewOf(docOf(el)).scrollX > 0
    );
  }

  const fieldsOf = (form) =>
    Array.from(rootOf(form).querySelectorAll("input,textarea,select")).filter(
      (f) => formOf(f) === form && inputType(f) !== "hidden",
    );

  // A form is sent unasked only as a search, so it has to say it is one, or
  // be nothing but a box and a way to send it.
  const SEARCH_WORDS = new Set([
    "find",
    "query",
    "keyword",
    "keywords",
    "lookup",
  ]);
  // What a box that writes to somebody is called: such a form is not a search,
  // whatever else it says.
  const WRITING_WORDS = new Set([
    "message",
    "messages",
    "comment",
    "comments",
    "reply",
    "replies",
    "post",
    "posts",
    "chat",
    "status",
    "email",
    "emails",
    "mail",
    "note",
    "notes",
    "feedback",
    "review",
    "reviews",
    "tweet",
    "tweets",
    "compose",
    "subscribe",
    "newsletter",
  ]);
  const RICH_TEXT = '[contenteditable]:not([contenteditable="false" i])';

  const wordsIn = (text) =>
    String(text || "")
      .replace(/([\p{Ll}\p{N}])(\p{Lu})/gu, "$1 $2")
      .toLowerCase()
      .match(/[\p{L}\p{N}]+(?:['’][\p{L}\p{N}]+)*/gu) || [];

  function saysSearch(text) {
    // `q` and `s` are names, and mean nothing as a word among others.
    if (/^\s*[qs]\s*$/i.test(text || "")) return true;
    const words = wordsIn(text);
    return (
      words.some((w) => SEARCH_WORDS.has(w) || /(?<!re)search/.test(w)) ||
      words.join(" ").includes("look up")
    );
  }

  const saysWriting = (text) =>
    wordsIn(text).some(
      (w) => WRITING_WORDS.has(w) || /message|comment|email/.test(w),
    );

  // `address` is the action as the form is sent, if one was written; `marked`
  // is whether a method or an action was.
  function looksLikeSearch(form, method, { address, marked, by }) {
    const fields = fieldsOf(form).filter(
      (f) => !BUTTON_TYPES.has(inputType(f)),
    );
    // A form with a password or a message in it is not a search, whatever it
    // is called. Some search boxes are a textarea, but then the only field.
    const long = fields.some((f) => tagOf(f) === "textarea");
    if (
      (long && fields.length > 1) ||
      fields.some((f) => ["password", "email"].includes(inputType(f))) ||
      matches(form, RICH_TEXT) ||
      query(form, RICH_TEXT)
    ) {
      return false;
    }
    const buttons = Array.from(
      rootOf(form).querySelectorAll("button,input"),
    ).filter((b) => isSubmitter(b) && formOf(b) === form && styledSeen(b));
    if (by && !buttons.includes(by)) buttons.push(by);
    const names = [attr(form, "name"), attr(form, "id")];
    names.push(attr(form, "aria-label"));
    for (const f of fields) {
      names.push(attr(f, "name"), attr(f, "id"), attr(f, "placeholder"));
      names.push(labelOf(f, kindOf(f)));
    }
    // The names the form and its fields give, before the buttons add theirs.
    const own = names.length;
    for (const b of buttons) {
      const name = nameOf(b, "button");
      names.push(attr(b, "name"), attr(b, "id"), name);
      names.push(shownInstead(b, "button", name));
    }
    if (names.some(saysWriting)) return false;
    if (
      closestAbove(
        form,
        (n) => explicitRole(n) === "search" || tagOf(n) === "search",
      ) ||
      fields.some(
        (f) => inputType(f) === "search" || explicitRole(f) === "searchbox",
      )
    ) {
      return true;
    }
    // A textarea is searched with only where the form or the box says so.
    if (long) return names.slice(0, own).some(saysSearch);
    let path = [];
    try {
      if (address) path = new URL(address).pathname.split("/");
    } catch (_) {
      // No address to read a word in.
    }
    if (names.some(saysSearch) || path.some(saysSearch)) return true;
    return (
      marked &&
      method === "get" &&
      fields.length === 1 &&
      tagOf(fields[0]) === "input" &&
      inputType(fields[0]) === "text"
    );
  }

  // The form as pressing `submitter` would send it.
  function formFacts(form, submitter) {
    const by = submitter && isSubmitter(submitter) ? submitter : null;
    const given = (name) => (by && attr(by, `form${name}`)) || attr(form, name);
    const asked = lower(given("method"));
    const method = ["post", "dialog"].includes(asked) ? asked : "get";
    const address = given("action");
    const action = address ? absolute(address, form) : addressOf(docOf(form));
    const marked =
      has(form, "method") ||
      has(form, "action") ||
      (!!by && (has(by, "formmethod") || has(by, "formaction")));
    const button = submitButton(form);
    return {
      method,
      action,
      search: looksLikeSearch(form, method, {
        address: address ? action : "",
        marked,
        by,
      }),
      submitLabel: button ? labelOf(button, "button") : "",
    };
  }

  // ----- Facts -------------------------------------------------------------

  // Short, and the same for the same words: FNV-1a.
  function hash(text) {
    let h = 0x811c9dc5;
    for (let i = 0; i < text.length; i++) {
      h = Math.imul(h ^ text.charCodeAt(i), 0x01000193);
    }
    return (h >>> 0).toString(16).padStart(8, "0");
  }

  function opensSomething(el) {
    const popup = attr(el, "aria-haspopup");
    return (
      tagOf(el) === "summary" ||
      explicitRole(el) === "tab" ||
      has(el, "aria-expanded") ||
      (popup !== null && lower(popup) !== "false")
    );
  }

  function baseTarget(doc) {
    const base = Document.prototype.querySelector.call(doc, "base[target]");
    return base ? attr(base, "target") : "";
  }

  // Where a link or a form sends the tab. A target that is written, even an
  // empty one, stands in place of the page's base.
  function targetOf(el, name = "target") {
    return has(el, name) ? attr(el, name) : baseTarget(docOf(el));
  }

  // The target a form is sent to when `button` sends it.
  function sendTarget(form, button) {
    return button && has(button, "formtarget")
      ? attr(button, "formtarget")
      : targetOf(form);
  }

  // Whether this window or a frame in the page goes by `name`.
  function namedHere(name) {
    if (window.name === name) return true;
    const inside = (root) =>
      Array.from(root.querySelectorAll("*")).some((el) => {
        const shadow = shadowOf(el);
        if (shadow && inside(shadow)) return true;
        if (!["iframe", "frame"].includes(tagOf(el))) return false;
        if (attr(el, "name") === name) return true;
        let inner = null;
        try {
          inner = el.contentDocument;
        } catch (_) {
          // Another site's: only its name can be read.
        }
        return (
          !!inner && !!rootElementOf(inner) && inside(rootElementOf(inner))
        );
      });
    return inside(rootElementOf(document));
  }

  // Whether a target opens another tab: a name nothing here has makes one.
  function opensElsewhere(target) {
    const word = (target || "").toLowerCase();
    if (["", "_self", "_top", "_parent"].includes(word)) return false;
    return word === "_blank" || !namedHere(target);
  }

  // Everything about an element but whether something is over it, which needs
  // it scrolled into view first.
  function describe(el) {
    const kind = kindOf(el) || "button";
    const report = {};
    const name = nameOf(el, kind, report);
    const face = shownInstead(el, kind, name, report);
    const label = cut(name, MAX_LABEL);
    const shown = cut(face, MAX_LABEL);
    // When either had to be cut, the whole of both goes along to be judged.
    let words = "";
    let beyond = false;
    if (label !== name || shown !== face || report.short) {
      const both = [name, face].filter(Boolean).join(" / ");
      words = cut(both, MAX_WORDS);
      beyond = !!report.short || both.length > MAX_WORDS;
    }
    const secret = secretOf(el, kind, label);
    const tag = tagOf(el);
    const type =
      tag === "input"
        ? inputType(el)
        : tag === "button"
          ? read(getter(HTMLButtonElement, "type"), el, "type")
          : lower(attr(el, "type"));
    const link = linkOf(el);
    const form = formOf(el);
    const submits = !!form && isSubmitter(el);
    const formed = form ? formFacts(form, el) : null;
    const target = link ? targetOf(link) : "";
    const href = hrefOf(el);
    const script = scripted(el, link);
    const samePage = !!href && staysHere(href, link);
    // Over the uncut words, so that a change past the cut is a change.
    const sig = hash(
      JSON.stringify([
        tag,
        type,
        name,
        face,
        href,
        formed ? formed.action : "",
        formed ? formed.method : "",
        formed ? formed.search : "",
        submits,
        script,
        samePage,
        submits ? sendTarget(form, el) : target,
        report.short ? textContentOf(el) : "",
      ]),
    );
    return {
      element: refOf(el),
      sig,
      tag,
      type,
      role: explicitRole(el),
      label,
      shown,
      words,
      cut: beyond,
      script,
      samePage,
      name: cut(attr(el, "name") || "", MAX_LABEL),
      id: cut(attr(el, "id") || "", MAX_LABEL),
      autocomplete: lower(attr(el, "autocomplete")),
      placeholder: label120(attr(el, "placeholder")),
      value: cut(valueOf(el, kind, secret), MAX_VALUE),
      secret,
      checked: checkedOf(el),
      choices: choicesOf(el, secret),
      href,
      newTab: !!link && opensElsewhere(target),
      download: !!link && has(link, "download"),
      submits,
      form: formed,
      opens: opensSomething(el),
      editable: editableOf(el),
      disabled: disabledOf(el),
      covered: false,
    };
  }

  // ----- What is on top ----------------------------------------------------

  function intoView(el) {
    const target = faceOf(el) && !styledSeen(el) ? faceOf(el) : el;
    Element.prototype.scrollIntoView.call(target, {
      block: "center",
      inline: "nearest",
      behavior: "instant",
    });
    return target;
  }

  function hitAt(doc, x, y) {
    let hit = Document.prototype.elementFromPoint.call(doc, x, y);
    while (hit && shadowOf(hit)) {
      const inner = shadowOf(hit).elementFromPoint(x, y);
      if (!inner || inner === hit) break;
      hit = inner;
    }
    return hit;
  }

  function within(node, around) {
    return !!closestAbove(node, (n) => n === around);
  }

  function isPartOf(hit, el) {
    // Something inside it, something it is inside, or its label.
    if (within(hit, el) || within(el, hit)) return true;
    return labelsOf(el).some((label) => within(hit, label));
  }

  // Whether something else lies over `el`, judged at its middle and four
  // points around: a small badge on a corner is not a cover.
  function isCovered(el) {
    const doc = docOf(el);
    const win = viewOf(doc);
    const boxes = Array.from(el.getClientRects()).filter(
      (r) => r.width > 1 && r.height > 1,
    );
    const box = boxes.sort(
      (a, b) => b.width * b.height - a.width * a.height,
    )[0];
    const rect = box || rectOf(el);
    if (rect.width < 1 || rect.height < 1) return true;
    const points = [
      [0.5, 0.5],
      [0.2, 0.5],
      [0.8, 0.5],
      [0.5, 0.25],
      [0.5, 0.75],
    ];
    let tried = 0;
    let clear = 0;
    for (const [fx, fy] of points) {
      const x = rect.left + rect.width * fx;
      const y = rect.top + rect.height * fy;
      if (x < 0 || y < 0 || x >= win.innerWidth || y >= win.innerHeight) {
        continue;
      }
      tried++;
      const hit = hitAt(doc, x, y);
      if (hit && isPartOf(hit, el)) clear++;
    }
    if (!tried || clear * 2 < tried) return true;
    // A frame can be covered from outside it.
    const frame = win.frameElement;
    return frame ? isCovered(frame) : false;
  }

  // Facts for an element that is about to be pressed.
  function pressFacts(el) {
    const target = intoView(el);
    const facts = describe(el);
    facts.covered = isCovered(target);
    return facts;
  }

  // ----- The outline -------------------------------------------------------

  function newSheet() {
    return {
      main: [],
      dialog: [],
      lines: null,
      buffer: "",
      prefix: "",
      controls: 0,
      nodes: 0,
      hidden: 0,
      cutShort: false,
      links: new Set(),
      // Labels whose words are already the name of the field beside them.
      spoken: new WeakSet(),
    };
  }

  function emit(sheet, line, max = MAX_LINE) {
    sheet.lines.push(cut(sheet.prefix + line, max));
    sheet.prefix = "";
  }

  function flush(sheet) {
    const text = clean(sheet.buffer);
    sheet.buffer = "";
    if (!text) return;
    // A very long paragraph goes on to more lines rather than being cut.
    let rest = unref(text);
    while (rest.length > MAX_LINE - 10) {
      let at = rest.lastIndexOf(" ", MAX_LINE - 10);
      if (at < MAX_LINE / 2) at = MAX_LINE - 10;
      emit(sheet, rest.slice(0, at));
      rest = rest.slice(at).trim();
    }
    emit(sheet, rest);
  }

  // How much text a part left out held.
  function countHidden(node, sheet) {
    if (node.nodeType === 3) {
      sheet.hidden += clean(node.nodeValue).length;
      return;
    }
    const walk = (n, left) => {
      if (n.nodeType === 3) sheet.hidden += clean(n.nodeValue).length;
      else if (n.nodeType === 1 && !NEVER_READ.has(tagOf(n)) && left > 0) {
        for (const child of kidsOf(n)) walk(child, left - 1);
      }
    };
    walk(node, 40);
  }

  function visitText(node, parent, ctx, sheet) {
    if (ctx.noText || ctx.textGone || !clean(node.nodeValue)) {
      // Spaces between inline elements still part their words.
      if (!ctx.noText && !ctx.textGone) sheet.buffer += " ";
      return;
    }
    const rects = textRects(node);
    if (!rects.length && !ctx.lazy) return;
    const seen = ctx.lazy || rects.some((r) => onScreen(r, ctx));
    if (!seen || ctx.textTrick(parent)) {
      countHidden(node, sheet);
      return;
    }
    sheet.buffer += node.nodeValue;
  }

  // Writes the line for a control, and says why it is the person's to type.
  function controlLine(el, kind, ctx, sheet) {
    const name = nameOf(el, kind);
    const label = cut(name, MAX_LABEL);
    const secret = secretOf(el, kind, label);
    let line = `[${refOf(el)}] ${kind}`;
    if (label) line += ` ${quoted(label)}`;
    const value = clean(valueOf(el, kind, secret));
    if (value) line += ` = ${quoted(cut(unref(value), MAX_LABEL))}`;
    if (kind === "link") {
      const href = hrefOf(el);
      if (/^https?:/i.test(href)) {
        if (sheet.links.size < MAX_LINKS && href.length <= 2048) {
          sheet.links.add(href);
        }
        line += ` -> ${cut(href, 200)}`;
      }
    }
    const states = [];
    const face = cut(shownInstead(el, kind, name), MAX_LABEL);
    if (face) states.push(`it shows ${quoted(face)}`);
    if (secret) {
      states.push(
        secret === "a file upload" ? "yours to choose" : "yours to type",
      );
    }
    // Asked for by its number, a list is written out whole.
    const inFull = el === sheet.wanted && tagOf(el) === "select";
    if (tagOf(el) === "select" && !secret) {
      const all = optionsOf(el).map((o) => cut(unref(optionLabel(o)), 60));
      const shown = all.slice(0, inFull ? all.length : MAX_SHOWN_OPTIONS);
      if (all.length > shown.length) {
        shown.push(`… ${all.length - shown.length} more`);
      }
      states.push(`options: ${shown.join(", ")}`);
    }
    if (disabledOf(el)) states.push("disabled");
    if (has(el, "required") || attr(el, "aria-required") === "true") {
      states.push("required");
    }
    if (attr(el, "aria-invalid") === "true") states.push("invalid");
    if (has(el, "readonly")) states.push("read only");
    const checked = checkedOf(el);
    if (checked !== null) {
      if (kind === "radio" || kind === "menuitemradio") {
        states.push(checked ? "chosen" : "not chosen");
      } else if (kind === "switch") {
        states.push(checked ? "on" : "off");
      } else {
        states.push(checked ? "ticked" : "not ticked");
      }
    }
    if (attr(el, "aria-selected") === "true") states.push("selected");
    let expanded = attr(el, "aria-expanded");
    if (tagOf(el) === "summary") {
      expanded = String(has(parentOf(el), "open"));
    }
    if (expanded === "true") states.push("expanded");
    if (expanded === "false") states.push("collapsed");
    if (states.length) line += ` (${states.join(", ")})`;
    const about = attr(el, "toolparamdescription");
    if (clean(about)) line += ` — ${label120(about)}`;
    sheet.controls++;
    emit(sheet, line, inFull ? Infinity : MAX_LINE);
    return secret;
  }

  // Whether a control's own content is worth reading after its line: other
  // controls are in it, or more words than a label holds.
  function hasMore(el, kind) {
    if (["input", "select", "textarea"].includes(tagOf(el))) return false;
    if (kind === "textbox" || kind === "searchbox") return false;
    if (kind === "listbox" || kind === "combobox") return true;
    if (query(el, ACTIONABLE_SELECTOR)) return true;
    return textIn(el, false).length > MAX_LABEL;
  }

  function visitChildren(el, ctx, sheet) {
    const tag = tagOf(el);
    const shadow = shadowOf(el);
    let kids = kidsOf(shadow || el);
    if (tag === "slot" && el.assignedNodes().length) kids = el.assignedNodes();
    else if (tag === "details" && !has(el, "open")) {
      kids = Array.from(kids)
        .filter((k) => k.nodeType === 1 && tagOf(k) === "summary")
        .slice(0, 1);
    }
    for (const child of kids) visit(child, el, ctx, sheet);
  }

  function hostName(address) {
    try {
      return new URL(address).hostname.replace(/^www\./, "");
    } catch (_) {
      return "";
    }
  }

  function visitFrame(el, ctx, sheet) {
    const rect = rectOf(el);
    if (rect.width < 5 || rect.height < 5 || !onScreen(rect, ctx)) return;
    let inner = null;
    try {
      inner = el.contentDocument;
    } catch (_) {
      // Another site's: named below.
    }
    flush(sheet);
    if (!inner) {
      const host = hostName(absolute(attr(el, "src") || "", el));
      emit(sheet, `(a frame from ${host || "another site"}, not shown)`);
      return;
    }
    if (ctx.frames >= MAX_FRAME_DEPTH || !bodyOf(inner)) return;
    const host = hostName(inner.URL) || hostName(docOf(el).URL);
    const start = sheet.lines.length;
    const next = rootContext(viewOf(inner));
    next.frames = ctx.frames + 1;
    next.depth = ctx.depth + 1;
    next.opacity = ctx.opacity;
    next.textTrick = ctx.textTrick;
    visit(bodyOf(inner), null, next, sheet);
    flush(sheet);
    if (sheet.lines.length > start) {
      sheet.lines.splice(start, 0, `(frame: ${host || "this page"})`);
    }
  }

  // A table row of plain words reads as one line; one with controls in it
  // keeps a line to each.
  function visitRow(el, ctx, sheet) {
    flush(sheet);
    const start = sheet.lines.length;
    const before = sheet.controls;
    const cells = [];
    for (const child of kidsOf(el)) {
      const from = sheet.lines.length;
      visit(child, el, ctx, sheet);
      flush(sheet);
      if (sheet.lines.length > from) cells.push(sheet.lines.slice(from));
    }
    if (sheet.controls !== before || cells.length < 2) return;
    // A table used to lay a page out holds paragraphs, which one line would
    // cut off.
    const row = cells.map((c) => c.join(" ")).join(" | ");
    if (row.length <= MAX_LINE) {
      sheet.lines.length = start;
      emit(sheet, row);
    }
  }

  function isModal(el) {
    if (attr(el, "aria-modal") === "true") return true;
    if (tagOf(el) !== "dialog") return false;
    try {
      return matches(el, ":modal");
    } catch (_) {
      return false;
    }
  }

  function visit(node, parent, ctx, sheet) {
    if (sheet.nodes++ > MAX_NODES || ctx.depth > MAX_DEPTH) {
      sheet.cutShort = true;
      return;
    }
    if (node.nodeType === 3) {
      if (parent) visitText(node, parent, ctx, sheet);
      return;
    }
    if (node.nodeType !== 1) return;
    const el = node;
    if (el === marker.host) return;
    const tag = tagOf(el);
    if (NEVER_READ.has(tag) || has(el, "inert")) return;
    const style = styleOf(el);
    const face = faceOf(el);
    const faded = ctx.opacity * parseFloat(style.opacity || "1") < 0.1;
    if (!face) {
      if (style.display === "none") return;
      if (style.contentVisibility === "hidden") return;
      if (faded || clippedAway(style)) {
        countHidden(el, sheet);
        return;
      }
    }
    if (isModal(el) && sheet.lines !== sheet.dialog) {
      flush(sheet);
      const back = sheet.lines;
      sheet.lines = sheet.dialog;
      // A modal is drawn over everything, so what holds it cannot clip it.
      visitElement(el, style, face, { ...ctx, clips: [] }, sheet);
      flush(sheet);
      sheet.lines = back;
      return;
    }
    visitElement(el, style, face, ctx, sheet);
  }

  function visitElement(el, style, face, ctx, sheet) {
    const tag = tagOf(el);
    const block = !/^(inline|inline-block|contents)$/.test(style.display);
    if (tag === "br") {
      flush(sheet);
      return;
    }
    if (tag === "iframe" || tag === "frame") {
      visitFrame(el, ctx, sheet);
      return;
    }
    const inside = contextInside(el, style, ctx);
    inside.textGone = style.visibility !== "visible";

    if (tag === "img" || tag === "svg") {
      const title = tag === "svg" ? query(el, "title") : null;
      const alt = clean(
        attr(el, tag === "img" ? "alt" : "aria-label") ||
          (title ? textContentOf(title) : ""),
      );
      if (alt && !ctx.noText && !inside.textGone && !kindOf(el)) {
        if (onScreen(rectOf(el), ctx)) {
          flush(sheet);
          emit(sheet, `(image: ${label120(alt)})`);
        } else sheet.hidden += alt.length;
      }
      return;
    }

    const kind = kindOf(el) || (looksClickable(el, style) ? "button" : "");
    if (kind) {
      const seen = face || controlSeen(el, style, ctx);
      if (seen) {
        flush(sheet);
        // What is inside a secret box is the secret.
        if (!controlLine(el, kind, ctx, sheet) && hasMore(el, kind)) {
          visitChildren(el, inside, sheet);
          flush(sheet);
        }
        return;
      }
      // Not seen itself, but something inside it may be.
      if (["input", "select", "textarea"].includes(tag)) return;
    }

    if (tag === "label") {
      const control = el.control;
      if (control && clean(textContentOf(el)).length <= MAX_LABEL) {
        if (styledSeen(control) || faceOf(control)) inside.noText = true;
      }
    }
    if (block) flush(sheet);
    else if (style.display === "inline-block") sheet.buffer += " ";

    const heading =
      /^h([1-6])$/.exec(tag) ||
      (explicitRole(el) === "heading" && ["", attr(el, "aria-level") || "2"]);
    if (heading) {
      flush(sheet);
      const level = Math.min(Math.max(Number(heading[1]) || 2, 1), 6);
      sheet.prefix = `${"#".repeat(level)} `;
    } else if (tag === "li") {
      sheet.prefix = "- ";
    }
    if (tag === "form" && clean(attr(el, "toolname"))) {
      flush(sheet);
      const about = label120(attr(el, "tooldescription"));
      emit(
        sheet,
        `(form ${quoted(label120(attr(el, "toolname")))}` +
          `${about ? `: ${about}` : ""})`,
      );
    }

    if (tag === "tr") visitRow(el, inside, sheet);
    else visitChildren(el, inside, sheet);

    if (block) flush(sheet);
    else if (style.display === "inline-block") sheet.buffer += " ";
    if (heading || tag === "li") sheet.prefix = "";
  }

  // The whole page as lines; `wanted` is an element asked for by its number.
  function outline(wanted) {
    const sheet = newSheet();
    sheet.wanted = wanted;
    sheet.lines = sheet.main;
    const ctx = rootContext(window);
    const judged = new Map();
    ctx.textTrick = (el) => {
      if (!judged.has(el)) judged.set(el, unreadable(el, styleOf(el)));
      return judged.get(el);
    };
    const top = bodyOf(document) || rootElementOf(document);
    if (top) visit(top, null, ctx, sheet);
    flush(sheet);
    let lines = sheet.main;
    if (sheet.dialog.length) {
      lines = ["# (dialog)", ...sheet.dialog];
      if (sheet.main.length) {
        lines.push("# (the page behind it)", ...sheet.main);
      }
    }
    const warnings = [];
    if (sheet.hidden > HIDDEN_WORTH_SAYING) {
      warnings.push("Text hidden from sight on this page was left out.");
    }
    if (sheet.cutShort) {
      warnings.push("This page is very large; the end of it was not read.");
    }
    return { lines, links: Array.from(sheet.links), warnings };
  }

  // The number, when what is looked for is just an element's.
  function numberIn(find) {
    const found = /^(?:e(\d+)|\[e(\d+)\])$/i.exec(clean(find));
    return found ? Number(found[1] || found[2]) : 0;
  }

  // The element of a number, and with a radio the others of its group, since
  // they are its choices.
  function askedFor(number) {
    const held = byNumber.get(number);
    const el = held && held.deref();
    if (!el || !attached(el)) return { el: null, numbers: [number] };
    const all = inputType(el) === "radio" ? radioGroup(el) : [el];
    return { el, numbers: all.map((one) => numbers.get(one) || number) };
  }

  // Only the lines around some words, or around the elements `asked` for,
  // under the heading they are in.
  function findIn(lines, find, asked) {
    const words = clean(find).toLowerCase().split(" ");
    const its =
      asked && new RegExp(`^(#{1,6} |- )?\\[e(${asked.numbers.join("|")})\\] `);
    // A page can have an "E5" of its own, a product's say.
    const word = /^e\d+$/.test(words[0]) ? words[0] : "e0";
    const same = new RegExp(`(^|[^\\[\\w])${word}(?!\\w)`, "i");
    const matching = (line) => {
      if (its) return its.test(line) || same.test(line);
      const low = line.toLowerCase();
      return words.every((w) => low.includes(w));
    };
    const keep = new Set();
    lines.forEach((line, i) => {
      if (!matching(line)) return;
      for (let h = i; h >= 0; h--) {
        if (/^#{1,6} /.test(lines[h])) {
          keep.add(h);
          break;
        }
      }
      for (const j of [i - 1, i, i + 1]) {
        if (j >= 0 && j < lines.length) keep.add(j);
      }
    });
    const found = [];
    let last = -1;
    for (const i of [...keep].sort((a, b) => a - b)) {
      if (last >= 0 && i > last + 1) found.push("…");
      found.push(lines[i]);
      last = i;
    }
    return found.length
      ? found
      : [`Nothing on this page has ${quoted(cut(clean(find), MAX_LABEL))}.`];
  }

  // Parts of at most `max` characters, broken between lines.
  function split(lines, max) {
    const parts = [];
    let part = "";
    for (const line of lines) {
      const fits = cut(line, max);
      if (part && part.length + 1 + fits.length > max) {
        parts.push(part);
        part = fits;
      } else part = part ? `${part}\n${fits}` : fits;
    }
    parts.push(part);
    return parts;
  }

  function look(options) {
    const { part = 1, max = 30000, find = "" } = options || {};
    numberAfter(options);
    forgetLabels();
    const number = numberIn(find);
    const asked = number ? askedFor(number) : null;
    const written = outline(asked && asked.el);
    const lines = clean(find)
      ? findIn(written.lines, find, asked)
      : written.lines;
    const parts = split(lines, Math.max(Number(max) || 30000, 200));
    const n = Math.min(
      Math.max(Math.trunc(Number(part)) || 1, 1),
      parts.length,
    );
    return {
      url: location.href,
      title: cut(clean(read(G.title, document, "title")), 300),
      selection: String(window.getSelection() || "").slice(0, 10000),
      page: parts[n - 1],
      part: n,
      parts: parts.length,
      links: written.links,
      warnings: written.warnings,
      last: lastNumber,
    };
  }

  // ----- Facts for a call --------------------------------------------------

  function fieldList(args) {
    const fields = args && args.fields;
    if (!Array.isArray(fields) || !fields.length) {
      throw new Error("`fields` is a list of elements and what to put in each");
    }
    return fields;
  }

  const isToggle = (el) =>
    ["checkbox", "radio"].includes(inputType(el)) ||
    ["checkbox", "switch", "radio", "menuitemcheckbox"].includes(
      explicitRole(el),
    );

  // The field Enter would be pressed in, and the form that goes with it.
  function submitTarget(elements) {
    const text = elements.filter((el) => editableOf(el));
    const field = text[text.length - 1] || elements[elements.length - 1];
    const form =
      formOf(field) || elements.map(formOf).find((found) => found) || null;
    return { field, form, button: form ? submitButton(form) : null };
  }

  // The elements a call names, and the facts about them.
  function gather(call) {
    const { tool, arguments: args = {} } = call || {};
    forgetLabels();
    if (tool === "tab_click") {
      const el = elementFor(args.element);
      return { elements: [el], facts: [pressFacts(el)], submit: null };
    }
    if (tool === "tab_scroll") {
      if (!args.element) return { elements: [], facts: [], submit: null };
      const el = elementFor(args.element);
      return { elements: [el], facts: [describe(el)], submit: null };
    }
    if (tool === "tab_fill") {
      const elements = fieldList(args).map((f) => elementFor(f && f.element));
      let submit = null;
      let target = null;
      if (args.submit) {
        target = submitTarget(elements);
        if (target.button) submit = pressFacts(target.button);
      }
      const facts = elements.map((el) =>
        isToggle(el) ? pressFacts(el) : describe(el),
      );
      return { elements, facts, submit, target };
    }
    throw new Error(`${tool} is not something done to an element`);
  }

  function facts(call) {
    numberAfter(call);
    try {
      const found = gather(call);
      return {
        ok: true,
        url: location.href,
        title: cut(clean(read(G.title, document, "title")), 300),
        elements: found.facts,
        submit: found.submit,
        last: lastNumber,
      };
    } catch (error) {
      return { ok: false, error: error.message, last: lastNumber };
    }
  }

  // ----- Doing things ------------------------------------------------------

  const focus = (el) => {
    if (el.focus) el.focus({ preventScroll: true });
  };

  function fire(el, type, Type, more) {
    return el.dispatchEvent(
      new Type(type, {
        bubbles: true,
        cancelable: true,
        composed: true,
        ...more,
      }),
    );
  }

  // The events a mouse makes, then exactly one click.
  function press(el) {
    const r = rectOf(el);
    const at = {
      clientX: r.left + r.width / 2,
      clientY: r.top + r.height / 2,
      button: 0,
    };
    const pointer = { ...at, pointerId: 1, isPrimary: true };
    const Pointer = globalThis.PointerEvent || MouseEvent;
    fire(el, "pointerdown", Pointer, { ...pointer, buttons: 1 });
    const takesFocus = fire(el, "mousedown", MouseEvent, {
      ...at,
      buttons: 1,
    });
    if (takesFocus) focus(el);
    fire(el, "pointerup", Pointer, pointer);
    fire(el, "mouseup", MouseEvent, at);
    // An SVG link has no `click()`.
    if (el.click) HTMLElement.prototype.click.call(el);
    else fire(el, "click", MouseEvent, at);
  }

  // A scripted press asks for a popup when a form opens another tab, the
  // browser blocks it, and nothing happens. So it is sent here instead, with
  // the page's own attributes put back straight after.
  function inThisTab(form, button, send) {
    if (!form || !opensElsewhere(sendTarget(form, button))) return send();
    const changed = [[form, "target"]];
    if (button && has(button, "formtarget")) {
      changed.push([button, "formtarget"]);
    }
    const were = changed.map(([el, name]) => attr(el, name));
    const set = (el, name, value) =>
      Element.prototype.setAttribute.call(el, name, value);
    for (const [el, name] of changed) set(el, name, "_self");
    try {
      return send();
    } finally {
      changed.forEach(([el, name], i) => {
        // The page's own change meanwhile is left as it is.
        if (attr(el, name) !== "_self") return;
        if (were[i] !== null) set(el, name, were[i]);
        else Element.prototype.removeAttribute.call(el, name);
      });
    }
  }

  const inputEvents = (el, text) => {
    fire(el, "input", InputEvent, {
      cancelable: false,
      inputType: "insertText",
      data: text,
    });
    fire(el, "change", Event, { cancelable: false });
  };

  // What the typed kinds of input accept, since the setter silently empties a
  // field given anything else.
  const FORMATS = {
    date: [/^\d{4}-\d{2}-\d{2}$/, "a date as YYYY-MM-DD"],
    time: [/^\d{2}:\d{2}(:\d{2}(\.\d+)?)?$/, "a time as HH:MM, 24-hour"],
    "datetime-local": [
      /^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}(:\d{2})?$/,
      "a date and time as YYYY-MM-DDTHH:MM",
    ],
    month: [/^\d{4}-\d{2}$/, "a month as YYYY-MM"],
    week: [/^\d{4}-W\d{2}$/, "a week as YYYY-Www"],
    number: [/^-?(\d+|\d*\.\d+)([eE][+-]?\d+)?$/, "a number, digits only"],
    range: [/^-?(\d+|\d*\.\d+)$/, "a number, digits only"],
    color: [/^#[0-9a-fA-F]{6}$/, "a colour as #rrggbb"],
  };

  function checkText(el, ref, text) {
    const type = inputType(el);
    const format = FORMATS[type];
    if (format && text !== "" && !format[0].test(text)) {
      throw new Error(`[${ref}] takes ${format[1]}`);
    }
    if (!editableOf(el)) {
      throw new Error(`[${ref}] is not a box that can be typed into`);
    }
    const limit = Number(attr(el, "maxlength"));
    if (has(el, "maxlength") && limit >= 0 && text.length > limit) {
      throw new Error(`[${ref}] takes at most ${limit} characters`);
    }
  }

  function typeInto(el, ref, text) {
    const tag = tagOf(el);
    focus(el);
    if (tag === "input" || tag === "textarea") {
      const type = tag === "input" ? HTMLInputElement : HTMLTextAreaElement;
      // The platform's own setter: a framework that watches the property
      // sees a value it did not set, and takes it as typed.
      Object.getOwnPropertyDescriptor(type.prototype, "value").set.call(
        el,
        text,
      );
      inputEvents(el, text);
      if (FORMATS[inputType(el)] && text !== "" && !valueOf(el, "", "")) {
        throw new Error(`[${ref}] would not take "${cut(text, 40)}"`);
      }
      return;
    }
    const doc = docOf(el);
    const range = Document.prototype.createRange.call(doc);
    range.selectNodeContents(el);
    const selection = viewOf(doc).getSelection();
    selection.removeAllRanges();
    selection.addRange(range);
    const done = Document.prototype.execCommand.call(
      doc,
      text ? "insertText" : "delete",
      false,
      text,
    );
    if (!done || clean(textContentOf(el)) !== clean(text)) {
      if (clean(el.innerText) === clean(text)) return;
      el.textContent = text;
      inputEvents(el, text);
    }
  }

  // Exact, then without regard to case, then the only one that begins so.
  function match(entries, wanted) {
    const want = clean(wanted);
    const low = want.toLowerCase();
    const names = (e) => [e.label, e.value].map(clean);
    for (const test of [
      (e) => clean(e.label) === want,
      (e) => clean(e.value) === want,
      (e) => names(e).some((n) => n.toLowerCase() === low),
    ]) {
      const hit = entries.find(test);
      if (hit) return hit;
    }
    const begins = entries.filter(
      (e) => low && clean(e.label).toLowerCase().startsWith(low),
    );
    return begins.length === 1 ? begins[0] : null;
  }

  function choiceFor(el, ref, wanted) {
    const radio = inputType(el) === "radio";
    const entries = radio
      ? radioGroup(el).map((node) => ({
          node,
          label: radioLabel(node),
          value: attr(node, "value"),
        }))
      : optionsOf(el).map((node) => ({
          node,
          label: optionLabel(node),
          value: node.value,
        }));
    const hit = match(entries, wanted);
    if (!hit) {
      // None of the page's own words: an error is not marked as the page's.
      throw new Error(
        `[${ref}] has no choice "${cut(clean(wanted), 60)}". Use tab_look ` +
          `with find "${ref}" to see all its choices.`,
      );
    }
    if (matches(hit.node, ":disabled")) {
      throw new Error(`[${ref}]: that choice cannot be picked`);
    }
    return hit.node;
  }

  // What one field of a fill will do, checked before anything is done.
  // `picks` holds what the fill picks in each list of many.
  function planField(el, facts, field, picks) {
    const ref = facts.element;
    if (facts.secret) {
      throw new Error(
        `[${ref}] is ${facts.secret}; that is for the person to fill in`,
      );
    }
    if (facts.disabled) throw new Error(`[${ref}] is disabled`);
    const select = tagOf(el) === "select";
    const radio = inputType(el) === "radio";
    if (typeof field.checked === "boolean") {
      if (!isToggle(el)) throw new Error(`[${ref}] is not a box to tick`);
      if (radio && !field.checked) {
        throw new Error(`[${ref}]: choose another one instead`);
      }
      if (facts.checked === field.checked) return () => {};
      if (facts.covered) {
        throw new Error(`Something else is on top of [${ref}]`);
      }
      return () => {
        press(el);
        if (inputType(el) && checkedOf(el) !== field.checked) {
          throw new Error(`[${ref}] would not change`);
        }
      };
    }
    const wanted = field.choice ?? field.text;
    if (typeof wanted !== "string") {
      throw new Error(`[${ref}]: give text, a choice or checked`);
    }
    if (radio) {
      const pick = choiceFor(el, ref, wanted);
      return () => {
        if (!checkedOf(pick)) press(pick);
      };
    }
    if (select) {
      const pick = choiceFor(el, ref, wanted);
      const kept = picks.get(el) || new Set();
      picks.set(el, kept.add(pick));
      return () => {
        focus(el);
        const { set } = Object.getOwnPropertyDescriptor(
          HTMLOptionElement.prototype,
          "selected",
        );
        // The card says the old value is replaced: only what this fill picks
        // stays.
        if (el.multiple) {
          for (const other of optionsOf(el)) {
            if (!kept.has(other) && other.selected) set.call(other, false);
          }
        }
        set.call(pick, true);
        inputEvents(el, null);
      };
    }
    if (isToggle(el)) throw new Error(`[${ref}]: say whether it is checked`);
    checkText(el, ref, wanted);
    return () => typeInto(el, ref, wanted);
  }

  function pressEnter(el) {
    focus(el);
    const enter = { key: "Enter", code: "Enter", keyCode: 13, which: 13 };
    const go = fire(el, "keydown", KeyboardEvent, enter);
    if (go) fire(el, "keypress", KeyboardEvent, { ...enter, charCode: 13 });
    fire(el, "keyup", KeyboardEvent, enter);
  }

  // Why the browser would not send the form, if it would not.
  function invalidField(form, button) {
    if (has(form, "novalidate")) return "";
    if (button && has(button, "formnovalidate")) return "";
    const bad = fieldsOf(form).find((f) => f.willValidate && !f.validity.valid);
    if (!bad) return "";
    const name = labelOf(bad, kindOf(bad));
    return `[${refOf(bad)}]${name ? ` ${quoted(name)}` : ""}`;
  }

  const BUTTON_CHANGED =
    "The form's button changed while it was being filled in, so it was not " +
    "sent. Look again.";

  const pageChanged = (what) =>
    new Error(
      `The page changed while it was being filled in: ${what}, and the form ` +
        "was not sent. Look again.",
    );

  // What may not change about a field as a form is filled: whether it is the
  // person's to type, its type, and whether it writes to somebody.
  function natureOf(el) {
    const kind = kindOf(el) || "button";
    const label = labelOf(el, kind);
    const names = ["name", "id", "placeholder"].map((n) => attr(el, n));
    return {
      secret: secretOf(el, kind, label),
      type: inputType(el) || lower(attr(el, "type")),
      writes: [label, ...names].some(saysWriting),
    };
  }

  // A page can take a field away, or make another thing of it, as one is
  // filled.
  function stillThere(elements, were) {
    forgetLabels();
    elements.forEach((el, i) => {
      if (!attached(el)) {
        throw pageChanged(`[${refOf(el)}] is not there any more`);
      }
      const { secret, type, writes } = natureOf(el);
      if (secret || type !== were[i].type || (writes && !were[i].writes)) {
        throw pageChanged(`[${refOf(el)}] is not the field it was`);
      }
    });
  }

  // A button nobody was shown: one that comes once there is something to
  // search for, say. Only a search's, and only if nothing on it commits.
  function harmless(form, button) {
    const rules = globalThis.JatayuAct;
    const name = nameOf(button, "button");
    const face = shownInstead(button, "button", name);
    const { search, method } = formFacts(form, button);
    return (
      !!rules &&
      search &&
      method === "get" &&
      !!name &&
      !rules.commits(name) &&
      !rules.commits(face)
    );
  }

  // `judged` is the sig of the button that was looked at, if there was one,
  // and `sent` the form as it was when there was none.
  async function submit(target, elements, were, judged, sent) {
    // A button that wakes when the form is filled needs a moment.
    await new Promise((done) => setTimeout(done, 50));
    stillThere(elements, were);
    const { field, form } = target;
    if (!form) {
      pressEnter(field);
      return;
    }
    // The one there now is pressed, if it says and does what the one looked at
    // did: a page may draw it again.
    forgetLabels();
    const button = attached(form) ? submitButton(form) : null;
    if (judged) {
      if (!button || describe(button).sig !== judged) {
        throw new Error(BUTTON_CHANGED);
      }
    } else {
      if (button && !harmless(form, button)) throw new Error(BUTTON_CHANGED);
      const now = formFacts(form, button);
      if (["method", "action", "search"].some((k) => now[k] !== sent[k])) {
        throw pageChanged("the form is not sent the way it was");
      }
    }
    if (button && disabledOf(button)) {
      throw new Error("The form's button is disabled, so it was not sent");
    }
    const bad = invalidField(form, button);
    if (bad) {
      throw new Error(
        `The form was not sent: ${bad} is missing or not as it should be`,
      );
    }
    inThisTab(form, button, () => {
      if (button) press(button);
      else if (HTMLFormElement.prototype.requestSubmit) {
        HTMLFormElement.prototype.requestSubmit.call(form);
      } else pressEnter(field);
    });
  }

  const scrollingElement = () =>
    read(getter(Document, "scrollingElement"), document, "scrollingElement");

  // The box under the middle of the window that scrolls the most of it.
  function mainScroller() {
    const root = rootElementOf(document);
    const page = scrollingElement() || root;
    if (page.scrollHeight > window.innerHeight + 4) {
      const body = bodyOf(document);
      const overflow = [root, body].map((n) => n && styleOf(n).overflowY);
      if (!/hidden|clip/.test(overflow.join(" "))) return page;
    }
    let best = null;
    let size = 0;
    const under = hitAt(document, innerWidth / 2, innerHeight / 2);
    for (let n = under; n; n = above(n)) {
      if (n.scrollHeight <= n.clientHeight + 4) continue;
      if (!/auto|scroll|overlay/.test(styleOf(n).overflowY)) continue;
      const area = n.clientWidth * n.clientHeight;
      if (area > size) {
        best = n;
        size = area;
      }
    }
    return best || page;
  }

  function scroll(args, elements) {
    if (elements.length) {
      const el = elements[0];
      intoView(el);
      show(el);
      const shown = marker.turn;
      setTimeout(() => {
        if (marker.turn === shown) show(null);
      }, 1500);
      return;
    }
    const box = mainScroller();
    const page = box === scrollingElement();
    const step = (page ? innerHeight : box.clientHeight) * 0.85;
    const go = (method, top) =>
      Element.prototype[method].call(box, { top, behavior: "instant" });
    if (args.to === "down") go("scrollBy", step);
    else if (args.to === "up") go("scrollBy", -step);
    else if (args.to === "top") go("scrollTo", 0);
    else if (args.to === "bottom") go("scrollTo", box.scrollHeight);
    else throw new Error("`to` is down, up, top or bottom");
  }

  async function perform(call) {
    const found = gather(call);
    const { tool, arguments: args = {}, expect } = call;
    if (Array.isArray(expect)) {
      const now = [...found.facts, ...(found.submit ? [found.submit] : [])];
      if (
        now.length !== expect.length ||
        now.some((f, i) => f.sig !== expect[i])
      ) {
        throw new Error("The page changed since it was shown. Look again.");
      }
    }
    if (tool === "tab_scroll") {
      scroll(args, found.elements);
      return;
    }
    if (tool === "tab_click") {
      const [el] = found.elements;
      const [about] = found.facts;
      if (about.disabled) {
        throw new Error(`[${about.element}] is disabled`);
      }
      if (about.covered) {
        throw new Error(
          `Something else is on top of [${about.element}], so it was not ` +
            "clicked. Close what is in the way, or use tab_look.",
        );
      }
      const form = about.submits ? formOf(el) : null;
      inThisTab(form, el, () => press(el));
      return;
    }
    if (found.submit && found.submit.covered) {
      throw new Error("Something else is on top of the form's button");
    }
    const picks = new Map();
    const steps = found.elements.map((el, i) =>
      planField(el, found.facts[i], args.fields[i], picks),
    );
    const were = found.elements.map(natureOf);
    const judged = found.submit && found.submit.sig;
    const form = found.target && found.target.form;
    const sent = form && !judged ? formFacts(form, null) : null;
    for (const step of steps) {
      stillThere(found.elements, were);
      step();
    }
    if (args.submit) {
      await submit(found.target, found.elements, were, judged, sent);
    }
  }

  async function act(call) {
    numberAfter(call);
    try {
      await perform(call);
      return { ok: true, last: lastNumber };
    } catch (error) {
      return { ok: false, error: error.message, last: lastNumber };
    }
  }

  // ----- Waiting for the page ----------------------------------------------

  // Resolves once nothing has changed for `quiet` ms, or after `most`.
  function settle(options) {
    const { quiet = 300, most = 3000 } = options || {};
    return new Promise((resolve) => {
      let timer = 0;
      const ours = (record) =>
        hosts.has(record.target) ||
        (record.type === "childList" &&
          [...record.addedNodes, ...record.removedNodes].every((n) =>
            hosts.has(n),
          ));
      const observer = new MutationObserver((records) => {
        if (records.every(ours)) return;
        clearTimeout(timer);
        timer = setTimeout(done, quiet);
      });
      const limit = setTimeout(done, most);
      function done() {
        observer.disconnect();
        clearTimeout(timer);
        clearTimeout(limit);
        resolve();
      }
      observer.observe(rootElementOf(document), {
        subtree: true,
        childList: true,
        attributes: true,
        characterData: true,
      });
      timer = setTimeout(done, quiet);
    });
  }

  // ----- Showing the person ------------------------------------------------

  const marker = { host: null, box: null, target: null, turn: 0 };
  // Every outline ever put up: taking one down is not the page changing.
  const hosts = new WeakSet();

  function styleWith(node, styles) {
    for (const [name, value] of Object.entries(styles)) {
      node.style.setProperty(name, value, "important");
    }
  }

  function place() {
    if (!marker.target || !marker.box) return;
    const el = marker.target;
    if (!attached(el)) {
      show(null);
      return;
    }
    const r = rectOf(el);
    let { left, top } = r;
    for (
      let frame = viewOf(docOf(el)).frameElement;
      frame;
      frame = viewOf(docOf(frame)).frameElement
    ) {
      const outer = rectOf(frame);
      left += outer.left + frame.clientLeft;
      top += outer.top + frame.clientTop;
    }
    styleWith(marker.box, {
      left: `${left - 4}px`,
      top: `${top - 4}px`,
      width: `${r.width + 8}px`,
      height: `${r.height + 8}px`,
    });
  }

  function unshow() {
    removeEventListener("scroll", place, true);
    removeEventListener("resize", place, true);
    if (marker.host) marker.host.remove();
    marker.host = marker.box = marker.target = null;
  }

  // Outline `element` (a number, or the node) for the person; null clears it.
  function show(element) {
    marker.turn++;
    unshow();
    if (!element) return;
    forgetLabels();
    let el = element;
    try {
      if (typeof element === "string") el = elementFor(element);
    } catch (_) {
      return;
    }
    if (faceOf(el) && !styledSeen(el)) el = faceOf(el);
    const rect = rectOf(el);
    if (rect.bottom < 0 || rect.top > innerHeight) intoView(el);
    const create = (name) =>
      Document.prototype.createElement.call(document, name);
    const host = create("jatayu-outline");
    hosts.add(host);
    styleWith(host, {
      all: "initial",
      position: "fixed",
      left: "0",
      top: "0",
      width: "0",
      height: "0",
      overflow: "visible",
      "pointer-events": "none",
      "z-index": "2147483647",
    });
    const box = create("div");
    styleWith(box, {
      position: "fixed",
      "box-sizing": "border-box",
      border: "3px solid #e8710a",
      "border-radius": "6px",
      "box-shadow": "0 0 0 3px rgba(255, 255, 255, 0.85)",
      "pointer-events": "none",
    });
    host.attachShadow({ mode: "closed" }).appendChild(box);
    rootElementOf(document).appendChild(host);
    // In the top layer it is over a modal dialog too.
    if (host.showPopover) {
      host.setAttribute("popover", "manual");
      try {
        host.showPopover();
      } catch (_) {
        host.removeAttribute("popover");
      }
    }
    Object.assign(marker, { host, box, target: el });
    addEventListener("scroll", place, true);
    addEventListener("resize", place, true);
    place();
  }

  globalThis.JatayuAgent = { look, facts, act, settle, show };
})();
