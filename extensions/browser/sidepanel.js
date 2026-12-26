// Jatayu in the browser: the drawer beside the page, where you ask the
// assistant about what is in front of you, or tell it to do something there
// (docs/plans/browser-assistant.md).
//
// What it does, in order, when you send a message:
//
//   1. If the page is shared, reads it: with Act on, the outline the tab's
//      driver makes (tabs.js); with Act off, what the background reads
//      (`readPage`, clip.js). If the browser has not allowed that, a card
//      offers the permission and sends the message again.
//   2. Posts `{conversationId?, prompt, page?, act?, asksPrivate?}` to
//      `/v1/extension/ask` and reads the NDJSON stream (pagelib.js) as it
//      arrives.
//   3. Draws the reply as it grows -- with `createElement` and `textContent`
//      only. The reply was written by a model that has read a stranger's
//      page, so it is never given to `innerHTML`, a picture in it is never
//      drawn, and a link is an anchor that opens only on a click
//      (pagelib.js's renderer decides which; this file only builds nodes).
//   4. With Act on, carries out each thing the assistant asks for in the tab
//      and posts back what came of it. What may be done, and what has to be
//      asked first, is decided in the extension (actlib.js); this file only
//      shows the card and reports the answer.
//
// The drawer talks to the app directly with `fetch` (the background could
// not hold a stream open for a long answer), using the `config` the options
// page saved. The page goes nowhere else.

"use strict";

(function () {
  const { ext, ask } = globalThis.ScreenTimeUi;
  const P = globalThis.JatayuPage;
  const U = globalThis.JatayuUpdate;
  const $ = (id) => document.getElementById(id);

  // Opened as a window of its own (Safari has no side panel).
  const standalone = /[?&]window=1\b/.test(location.search);
  const SAID_KEPT = 30;
  const SAID_CHARS = 4000;
  // A click on a card's yes sooner than this is one that was already on its
  // way when the card appeared under the pointer.
  const CARD_SETTLE_MS = 400;
  // The app waits ten minutes for an answer; the no goes a little before
  // that, so that it is still listening. A call has this long in all, however
  // many cards it puts up.
  const CARD_WAIT_MS = 9.5 * 60 * 1000;
  // What a card nobody answered resolves with. Falsy like a no, and told
  // apart from one.
  const UNANSWERED = undefined;
  const HALTED =
    "The person turned Act off, so nothing more is done in the page.";
  const KEPT_TITLE = "Share the page to let Jatayu act in it";
  const CLOSED_TITLE = "This page can’t be shared, so Jatayu can’t act in it";
  const ACT_TITLE = document.getElementById("act-label").title;
  const TOAST_MS = 6000;

  let config = null;
  let windowId = null;
  let conversationId = null;
  let tab = null; // the page in front
  let running = null; // the turn being answered
  let actOn = true;
  let said = []; // what was typed in this conversation
  // Sites a yes covers, for this conversation. The drivers keep the links
  // seen against it too, so a new conversation takes a new one.
  let granted = new Set();
  // The highest element number given in this conversation; the driver moves it
  // on. Kept with the conversation, which a drawer opened again goes on with.
  let numbers = { last: 0 };
  // Cards still up: a function that drops each, and whether it stands apart
  // from any turn (a save's does).
  const cards = new Map();

  const sessionArea = ext.storage.session || ext.storage.local;
  const convKey = () => "conversation:" + (standalone ? "window" : windowId);

  // ----- Small builders ----------------------------------------------------

  function node(tag, className, text) {
    const el = document.createElement(tag);
    if (className) el.className = className;
    if (text !== undefined) el.textContent = text;
    return el;
  }

  function button(text, className, onClick) {
    const el = node("button", className, text);
    el.type = "button";
    el.addEventListener("click", onClick);
    return el;
  }

  function icon(...paths) {
    const NS = "http://www.w3.org/2000/svg";
    const svg = document.createElementNS(NS, "svg");
    svg.setAttribute("viewBox", "0 0 24 24");
    svg.setAttribute("aria-hidden", "true");
    for (const d of paths) {
      const path = document.createElementNS(NS, "path");
      path.setAttribute("d", d);
      svg.appendChild(path);
    }
    return svg;
  }

  const ICONS = {
    busy: ["M12 3a9 9 0 1 0 9 9"],
    done: ["M5 12.5l4.5 4.5L19 7.5"],
    failed: ["M7 7l10 10M17 7L7 17"],
  };

  // ----- What is on screen -------------------------------------------------

  function showProblem(text) {
    $("problem").textContent = text || "";
    $("problem").hidden = !text;
  }

  let toastTimer = 0;
  function toast(text) {
    clearTimeout(toastTimer);
    $("toast").textContent = text || "";
    $("toast").hidden = !text;
    if (text) toastTimer = setTimeout(() => toast(""), TOAST_MS);
  }

  function can(what) {
    return !!config && Array.isArray(config.can) && config.can.includes(what);
  }

  // Which of the three panels shows: not connected, no leave to ask, or the
  // conversation.
  function gate() {
    if (!config) {
      $("gate-text").textContent =
        "Jatayu is not connected. Paste the code from Settings → Connections → Browser in this extension's options.";
      $("gate-steps").hidden = true;
    } else if (!can("ask")) {
      $("gate-text").textContent =
        "This connection can't ask the assistant yet. To turn it on:";
      $("gate-steps").hidden = false;
    }
    const ready = !!config && can("ask");
    $("gate").hidden = ready;
    $("chat").hidden = !ready;
    $("new").hidden = !ready;
    $("more-wrap").hidden = !ready;
    $("save-link").hidden = !can("clip");
    $("save-note").hidden = !can("clip");
    $("act-label").hidden = !can("act");
  }

  async function loadConfig() {
    const got = await ext.storage.local.get("config");
    const c = got.config;
    config = c && c.endpoint && c.token ? c : null;
    gate();
    void suggest();
  }

  function scrollDown(force) {
    const log = $("log");
    const near = log.scrollHeight - log.scrollTop - log.clientHeight < 80;
    if (force || near) log.scrollTop = log.scrollHeight;
  }

  function addToLog(el) {
    $("empty").hidden = true;
    $("log").appendChild(el);
    scrollDown(true);
    return el;
  }

  // ----- Which page --------------------------------------------------------

  const shareable = () => !!tab && !!P.safeHttpUrl(tab.url || "");
  const sharing = () => shareable() && $("include").checked;
  // A page kept back is not one to act in, nor is a web page that cannot be
  // shared, as one with too long an address cannot. An empty tab, or one of
  // the browser's own pages, is: there is nothing to read, and from there the
  // assistant can be told to go somewhere.
  const actable = () =>
    !!tab &&
    $("include").checked &&
    (shareable() || !/^https?:/i.test(String(tab.url || "")));

  async function refreshPage() {
    tab = await P.findActiveTab(ext, standalone ? undefined : windowId);
    $("include").disabled = !shareable();
    showChip();
    showAct();
    void showElsewhere();
    void suggest();
  }

  function showChip() {
    const include = $("include");
    let text;
    if (!tab) text = "No page open";
    else if (!shareable()) text = "This page can’t be shared";
    else if (!include.checked) text = "Page not shared";
    else text = P.describePage({ url: tab.url, title: tab.title }).title;
    $("page").textContent = text;
    const title = (tab && tab.title) || "";
    $("chip").title = shareable()
      ? (include.checked ? "Sharing this page: " : "Not sharing this page: ") +
        title
      : text;
    include.setAttribute(
      "aria-label",
      shareable() ? "Share this page: " + title : text,
    );
  }

  // Acting in a page takes seeing it. The stored choice is left as it is.
  function showAct() {
    const kept = !$("include").checked;
    // A turn goes on in its own tab whatever is in front, and the switch is
    // what takes that back.
    const acting =
      !!running && !running.ended && !!running.driver && !running.halted;
    const off = kept || (!acting && !!tab && !actable());
    $("act").disabled = off;
    $("act").checked = !off && actOn;
    $("act-label").title = kept ? KEPT_TITLE : off ? CLOSED_TITLE : ACT_TITLE;
  }

  // Acting can be taken back while a reply runs: nothing more is done in the
  // page, and the reply goes on. It is given again with the next question.
  function haltIfTakenBack() {
    const turn = running;
    if (!turn || turn.ended || !turn.driver || turn.halted) return;
    if (actOn && $("include").checked) return;
    turn.halted = true;
    turn.driver.stop();
    takeDownCards();
    void showElsewhere();
  }

  // The turn works in one tab; say so when another is in front.
  async function showElsewhere() {
    const turn = running;
    const working =
      turn && turn.driver && !turn.halted ? turn.driver.tabId : undefined;
    let other = null;
    if (working !== undefined && tab && tab.id !== working) {
      try {
        other = await ext.tabs.get(working);
      } catch (_) {
        other = null;
      }
    }
    if (running !== turn) return;
    $("elsewhere").hidden = !other;
    if (other) {
      $("elsewhere-text").textContent =
        "Working in “" + (other.title || other.url || "another tab") + "”";
      $("show-tab").onclick = () => {
        Promise.resolve(ext.tabs.update(working, { active: true })).catch(
          () => {},
        );
      };
    }
  }

  function watchTabs() {
    const again = () => void refreshPage();
    if (ext.tabs.onActivated) ext.tabs.onActivated.addListener(again);
    if (ext.tabs.onUpdated) {
      ext.tabs.onUpdated.addListener((_id, change, t) => {
        if (t && t.active && ("url" in change || "title" in change)) again();
      });
    }
    if (ext.windows && ext.windows.onFocusChanged) {
      ext.windows.onFocusChanged.addListener(again);
    }
  }

  // ----- The empty drawer --------------------------------------------------

  // Whether the page has a form worth offering to fill. Looked at only where
  // the browser already lets the extension in: a suggestion is not a reason
  // to ask for leave.
  async function hasForm(tabId) {
    try {
      const results = await ext.scripting.executeScript({
        target: { tabId },
        func: () =>
          [...document.forms].some(
            (form) =>
              [...form.elements].filter(
                (el) =>
                  /^(INPUT|SELECT|TEXTAREA)$/.test(el.tagName) &&
                  !/^(hidden|submit|button|reset|image)$/.test(el.type) &&
                  el.getClientRects().length > 0,
              ).length >= 2,
          ),
      });
      return !!(results && results[0] && results[0].result);
    } catch (_) {
      return false;
    }
  }

  let suggestion = 0;
  async function suggest() {
    const mine = ++suggestion;
    const box = $("suggestions");
    if (!config || $("empty").hidden || !sharing()) {
      box.textContent = "";
      return;
    }
    const acting = can("act") && actOn;
    const form = acting && (await hasForm(tab.id));
    if (mine !== suggestion) return;
    const now = (text) => [text, () => void send(text, false)];
    const wanted = [
      now("Summarize this page"),
      now("What are the key points?"),
    ];
    if (form) wanted.push(now("Help me fill in this form"));
    else if (acting) {
      wanted.push([
        "Find something on this page…",
        () => {
          $("prompt").value = "Find ";
          grow();
          $("prompt").focus();
        },
      ]);
    }
    // A page that loads asks again and again: a button somebody is on, or is
    // about to press, is not swapped for another like it.
    const same =
      box.children.length === wanted.length &&
      wanted.every(([words], i) => box.children[i].textContent === words);
    if (same) return;
    box.textContent = "";
    for (const [words, press] of wanted) {
      box.appendChild(button(words, "", press));
    }
  }

  // ----- Drawing a reply ---------------------------------------------------

  // Runs to nodes. Only text nodes and the few elements named here are ever
  // made, and their words go in through `textContent`.
  function drawRuns(parent, runs) {
    for (const run of runs) {
      let made = document.createTextNode(run.text);
      const wrap = (tag, el) => {
        const outer = el || document.createElement(tag);
        outer.appendChild(made);
        made = outer;
      };
      if (run.code) wrap("code");
      if (run.italic) wrap("em");
      if (run.bold) wrap("strong");
      if (run.href) {
        const a = document.createElement("a");
        a.href = run.href;
        a.target = "_blank";
        a.rel = "noopener noreferrer";
        wrap("a", a);
      }
      parent.appendChild(made);
    }
  }

  function drawBlocks(parent, blocks) {
    for (const block of blocks) {
      let el;
      switch (block.type) {
        case "heading":
          el = document.createElement(
            "h" + Math.min(5, Math.max(3, block.level + 2)),
          );
          drawRuns(el, block.runs);
          break;
        case "list":
          el = document.createElement(block.ordered ? "ol" : "ul");
          for (const item of block.items) {
            const li = document.createElement("li");
            if (item.depth) li.className = "depth-" + item.depth;
            drawRuns(li, item.runs);
            el.appendChild(li);
          }
          break;
        case "quote":
          el = document.createElement("blockquote");
          drawRuns(el, block.runs);
          break;
        case "code": {
          el = document.createElement("pre");
          const code = document.createElement("code");
          code.textContent = block.text;
          el.appendChild(code);
          break;
        }
        case "rule":
          el = document.createElement("hr");
          break;
        default:
          el = document.createElement("p");
          drawRuns(el, block.runs || []);
      }
      parent.appendChild(el);
    }
  }

  // A reply is text and steps in the order they happened. Text that came
  // before a step stays above it, so the reply's text is kept in pieces.
  function createReply() {
    const el = node("div", "msg jatayu");
    el.setAttribute("aria-busy", "true");
    const flow = node("div", "flow");
    const activity = node("p", "activity", "Thinking…");
    el.append(flow, activity);

    const segments = [];
    const dirty = new Set();
    let current = null;
    let frame = 0;

    function segment() {
      if (!current) {
        current = { text: "", el: node("div", "said") };
        segments.push(current);
        flow.appendChild(current.el);
      }
      return current;
    }

    function draw() {
      cancelAnimationFrame(frame);
      frame = 0;
      for (const s of dirty) {
        s.el.textContent = "";
        drawBlocks(s.el, P.renderMarkdown(s.text));
        s.el.hidden = !s.text.trim();
      }
      dirty.clear();
      scrollDown(false);
    }

    function changed(s) {
      dirty.add(s);
      if (!frame) frame = requestAnimationFrame(draw);
    }

    return {
      el,
      flow,
      activity,
      draw,
      hasText: () => segments.some((s) => s.text.trim()),
      add(text) {
        if (!current && !text.trim()) return;
        const s = segment();
        s.text += text;
        changed(s);
      },
      // The step is asked again from its start: `text` is the whole reply as
      // it stood then, so each piece keeps what still agrees with it.
      replace(text) {
        let at = 0;
        for (const s of segments) {
          if (text.startsWith(s.text, at)) {
            at += s.text.length;
            continue;
          }
          s.text = text.slice(at);
          at = text.length;
          changed(s);
        }
        if (at < text.length) {
          const s = segment();
          s.text += text.slice(at);
          changed(s);
        }
      },
      addStep(words) {
        current = null;
        let list = flow.lastElementChild;
        if (!list || !list.classList.contains("acts")) {
          list = node("ul", "acts");
          flow.appendChild(list);
        }
        const li = node("li", "step");
        const line = node("div", "step-line");
        const text = node("span", "step-text");
        const note = node("span", "step-note");
        note.hidden = true;
        const body = node("span", "step-words");
        body.append(text, note);
        line.append(icon(), body);
        li.appendChild(line);
        list.appendChild(li);
        const step = {
          li,
          line,
          text,
          note,
          state: "",
          allowed: false,
          denied: false,
          set(state, say, aside) {
            step.state = state;
            line.className = "step-line " + state;
            line.replaceChild(icon(...ICONS[state]), line.firstChild);
            if (say !== undefined) text.textContent = say;
            note.textContent = aside || "";
            note.hidden = !aside;
            // "Clicked “Buy now” · You allowed it", without the full stop.
            if (aside) text.textContent = text.textContent.replace(/\.$/, "");
          },
        };
        step.set("busy", words);
        scrollDown(false);
        return step;
      },
      // Once the reply is over, a long run of steps folds away.
      fold() {
        if (flow.querySelectorAll("li.step").length <= 3) return;
        for (const list of flow.querySelectorAll("ul.acts")) {
          const n = list.children.length;
          if (n < 2) continue;
          const failed = list.querySelectorAll(".step-line.failed").length;
          const details = node("details", "folded");
          const summary = node(
            "summary",
            "",
            n + " steps" + (failed ? ", " + failed + " not done" : ""),
          );
          list.replaceWith(details);
          details.append(summary, list);
        }
      },
      problem(message) {
        const p = node("p", "problem", message);
        p.setAttribute("role", "alert");
        el.appendChild(p);
      },
      note(message) {
        el.appendChild(node("p", "note", message));
      },
    };
  }

  // ----- Cards -------------------------------------------------------------

  // A card in `parent`, resolving with what was chosen, or null when it was
  // taken down unanswered. Focus goes to the card and not to a button: a
  // person in the middle of typing must not press yes by pressing Enter.
  // `ms` is what is left of a call's time; a card outside one has the whole.
  function showCard(parent, label, fill, apart, ms = CARD_WAIT_MS) {
    const el = node("div", "card ask");
    el.setAttribute("role", "group");
    el.setAttribute("aria-label", label);
    el.tabIndex = -1;
    return new Promise((resolve) => {
      let timer = 0;
      const before = document.activeElement;
      const done = (answer) => {
        if (!cards.delete(drop)) return;
        clearTimeout(timer);
        const focused = el.contains(document.activeElement);
        el.remove();
        if (focused) giveFocusBack(before);
        resolve(answer);
      };
      const drop = () => done(null);
      cards.set(drop, !!apart);
      timer = setTimeout(() => done(UNANSWERED), ms);
      fill(el, done);
      $("empty").hidden = true;
      parent.appendChild(el);
      el.focus({ preventScroll: true });
      el.scrollIntoView({ block: "nearest" });
    });
  }

  // Where focus was before a card took it, or else the message box.
  function giveFocusBack(before) {
    const there =
      before &&
      before !== document.body &&
      before.isConnected &&
      !before.disabled &&
      !before.closest("[hidden]");
    (there ? before : $("prompt")).focus();
  }

  // The turn's cards, or with `all` every one.
  function takeDownCards(all) {
    for (const [drop, apart] of [...cards]) {
      if (all || !apart) drop();
    }
  }

  function actionCard(parent, card, ms) {
    const fill = (el, done) => {
      const since = performance.now();
      el.append(node("h3", "", card.title), node("p", "card-site", card.site));
      const list = node("dl");
      for (const line of card.lines || []) {
        const value = node("dd");
        // A long value scrolls, and the keyboard must be able to reach it.
        const long = String(line.value).length + String(line.was || "").length;
        value.tabIndex = long > 300 ? 0 : -1;
        // What it will be first: a long old value must not push the new one
        // out of sight.
        value.appendChild(document.createTextNode(String(line.value)));
        if (line.was) {
          const was = node("span", "card-was", "was ");
          was.appendChild(node("s", "", String(line.was)));
          value.appendChild(was);
        }
        list.append(node("dt", "", line.label), value);
      }
      if (list.children.length) el.appendChild(list);
      if (card.warning) {
        el.appendChild(node("p", "card-warning", card.warning));
      }
      const actions = node("div", "card-actions");
      actions.append(
        button(card.yes, "primary card-yes", () => {
          if (performance.now() - since >= CARD_SETTLE_MS) done(true);
        }),
        button(card.no || "Don't", "card-no", () => done(false)),
      );
      el.appendChild(actions);
      if (card.grants) {
        el.appendChild(
          node(
            "p",
            "card-grants",
            "Jatayu won't ask again for ordinary clicks and your own words on " +
              card.site +
              " in this conversation.",
          ),
        );
      }
    };
    return showCard(parent, card.title, fill, false, ms);
  }

  // The browser has not let the extension into a site. `permissions.request`
  // has to be called in the click itself, or no prompt is shown.
  function accessCard(parent, url, apart, ms) {
    let parsed = null;
    try {
      parsed = new URL(url);
    } catch (_) {
      parsed = null;
    }
    const site = P.hostOf(url) || "this site";
    const title = "The browser hasn't let Jatayu work on " + site + " yet.";
    const fill = (el, done) => {
      const problem = node("p", "card-warning");
      problem.hidden = true;
      const request = (origins) => () => {
        let asked;
        try {
          asked = ext.permissions.request({ origins });
        } catch (e) {
          asked = Promise.reject(e);
        }
        Promise.resolve(asked).then(
          (yes) => {
            if (yes) return done(true);
            problem.textContent = "The browser did not allow it.";
            problem.hidden = false;
          },
          (e) => {
            problem.textContent = (e && e.message) || String(e);
            problem.hidden = false;
          },
        );
      };
      const actions = node("div", "card-actions");
      // No port: a match pattern does not take one everywhere.
      if (parsed && parsed.hostname) {
        actions.appendChild(
          button(
            "Allow on this site",
            "primary card-yes",
            request([parsed.protocol + "//" + parsed.hostname + "/*"]),
          ),
        );
      }
      actions.append(
        button(
          "Allow on every site",
          "",
          request(["https://*/*", "http://*/*"]),
        ),
        button("Not now", "card-no", () => done(false)),
      );
      el.append(node("h3", "", title), actions, problem);
    };
    return showCard(parent, title, fill, apart, ms);
  }

  // The driver's `ask`: the card stands in the step's place, and leaves one
  // quiet line there once answered.
  async function askPerson(turn, card, ms) {
    const step = turn.step;
    if (turn.ended) return false;
    if (step) step.line.hidden = true;
    const answer = await actionCard(step ? step.li : $("log"), card, ms);
    if (step) step.line.hidden = false;
    if (answer === null) return false;
    const chose =
      answer === UNANSWERED
        ? "Not answered, so not done: "
        : answer
          ? "You allowed: "
          : "You said no: ";
    const words = chose + (card.said || card.title);
    if (step) {
      // A step can ask twice: to do it, and then to read where it went.
      step.allowed = step.allowed || answer === true;
      step.denied = !answer;
      step.set(answer ? "busy" : "failed", words);
    } else {
      addToLog(node("p", "note", words));
    }
    return answer;
  }

  async function askAccess(turn, url, ms) {
    const step = turn.step;
    if (turn.ended) return false;
    turn.askedAccess = true;
    if (step) step.line.hidden = true;
    const parent = step ? step.li : $("log");
    const answer = await accessCard(parent, url, false, ms);
    if (step) step.line.hidden = false;
    return answer === null ? false : answer;
  }

  // ----- Asking ------------------------------------------------------------

  function setRunning(on) {
    $("send").hidden = on;
    $("stop").hidden = !on;
    showAct();
    void offerUpdate();
    if (!on) $("elsewhere").hidden = true;
  }

  // The app has put a newer version in this extension's folder (update.js). It
  // waits for the drawer to close, which can be days, so the drawer offers it.
  async function offerUpdate() {
    let ready;
    try {
      ready = (await sessionArea.get(U.READY))[U.READY];
    } catch (_) {
      ready = null;
    }
    $("update").hidden = !ready || !!running;
  }

  function remember() {
    sessionArea
      .set({ [convKey()]: { id: conversationId, said, last: numbers.last } })
      .catch(() => {});
  }

  // Send `prompt`; `typed` when the person wrote it, which is what makes its
  // words theirs (a suggestion's are not). False when nothing was sent.
  async function send(prompt, typed) {
    if (running || !config) return false;
    takeDownCards();
    showProblem("");
    const turn = {
      controller: new AbortController(),
      driver: null,
      step: null,
      ended: false,
      halted: false, // Act, or the page, was taken back while it ran
      dropped: false,
      askedAccess: false,
      after: null, // what to do once the turn is over
    };
    running = turn;
    setRunning(true);
    try {
      return await U.busy(() => converse(turn, prompt, typed));
    } finally {
      endTurn(turn);
      // A new conversation may have replaced this turn already.
      if (running === turn) {
        running = null;
        setRunning(false);
        $("prompt").focus();
        // A card put up now outlives the turn, which takes its own down.
        if (turn.after) turn.after();
      }
    }
  }

  function endTurn(turn) {
    if (turn.ended) return;
    turn.ended = true;
    if (turn.driver) {
      try {
        turn.driver.stop();
      } catch (_) {
        // The tab may be gone already.
      }
    }
    takeDownCards();
  }

  function stop() {
    if (!running) return;
    running.controller.abort();
    endTurn(running);
  }

  // The page for the question, or null when none is shared.
  async function readForQuestion(turn) {
    if (can("act") && actOn && actable()) {
      turn.driver = globalThis.JatayuTab.create({
        ext,
        tabId: tab.id,
        endpoint: config.endpoint,
        said: () => said.slice(),
        granted,
        numbers,
        ask: (card, ms) => askPerson(turn, card, ms),
        access: (url, ms) => askAccess(turn, url, ms),
        moved: () => void showElsewhere(),
      });
      return shareable() ? turn.driver.first() : null;
    }
    if (!sharing()) return null;
    const reply = await ask("readPage", { tabId: tab.id });
    return reply.page;
  }

  // Rejects when the turn is stopped.
  function stopped(signal) {
    return new Promise((_, reject) => {
      const no = () => reject(new Error("Stopped."));
      if (signal.aborted) no();
      else signal.addEventListener("abort", no, { once: true });
    });
  }

  function needsPermission(e) {
    return !!(e && (e.needsPermission || (e.reply && e.reply.needsPermission)));
  }

  async function converse(turn, prompt, typed) {
    const signal = turn.controller.signal;

    // 1. The page.
    let page = null;
    const asked = tab ? { id: tab.id, url: tab.url } : null;
    for (;;) {
      try {
        // Stop must not wait for a page that never answers.
        page = await Promise.race([readForQuestion(turn), stopped(signal)]);
      } catch (e) {
        if (signal.aborted) return false;
        if (!turn.halted) {
          if (needsPermission(e) && !turn.askedAccess && asked) {
            turn.after = () => offerAccess(asked, prompt, typed);
          } else {
            showProblem((e && e.message) || String(e));
          }
          return false;
        }
      }
      if (signal.aborted) return false;
      if (!turn.halted) break;
      // A switch moved while the page was being read: read it again, as
      // things now stand.
      turn.halted = false;
      turn.driver = null;
      page = null;
    }
    // Unticked since the question was sent: then it is not shared.
    if (!$("include").checked) page = null;

    let prepared;
    try {
      prepared = P.askBody({
        conversationId,
        prompt,
        page,
        act: !!turn.driver,
      });
    } catch (e) {
      showProblem(e.message);
      return false;
    }

    // 2. The question and the reply's place on screen.
    if (typed) {
      said = [...said, prompt.slice(0, SAID_CHARS)].slice(-SAID_KEPT);
    }
    remember();
    addToLog(node("div", "msg you", prompt));
    for (const text of prepared.notes) addToLog(node("p", "note", text));
    const reply = createReply();
    addToLog(reply.el);

    // 3. The reply.
    await stream(turn, reply, prepared.body);
    return true;
  }

  // Words that were not sent go back in the box, ahead of any typed since.
  function putBack(prompt) {
    const box = $("prompt");
    box.value = box.value ? prompt + "\n" + box.value : prompt;
    grow();
  }

  // Nothing was sent for want of leave to read the page. Allowing it sends
  // the message again -- about that page, so only while it is still in front.
  function offerAccess(asked, prompt, typed) {
    void accessCard($("log"), asked.url).then(async (answer) => {
      if (answer === null) return;
      if (!answer) {
        if (!$("prompt").value) putBack(prompt);
        return;
      }
      await refreshPage();
      if (tab && tab.id === asked.id && tab.url === asked.url) {
        void send(prompt, typed);
        return;
      }
      putBack(prompt);
      addToLog(
        node(
          "p",
          "note",
          "Not sent: the page in front changed while this was waiting. Your " +
            "message is back in the box.",
        ),
      );
    });
  }

  async function post(turn, path, body) {
    // The same connection is checked and sent to, whatever is connected
    // meanwhile.
    const to = config;
    await globalThis.JatayuProof.check(to);
    return fetch(to.endpoint + path, {
      method: "POST",
      headers: {
        Authorization: "Bearer " + to.token,
        "Content-Type": "application/json",
      },
      body: JSON.stringify(body),
      signal: turn.controller.signal,
      cache: "no-store",
      credentials: "omit",
    });
  }

  // What came of a call, to the app. Once more if it does not arrive; after
  // that the turn cannot go on, so it is stopped. So it is when the app says
  // it had already given the call up. Said of the second try, that may only
  // mean the first arrived and its answer was lost.
  async function answerCall(turn, body) {
    for (let attempt = 0; attempt < 2; attempt++) {
      try {
        const res = await post(turn, "/v1/extension/result", body);
        if (res.ok) {
          const reply = await res.json().catch(() => null);
          if (attempt === 0 && reply && reply.taken === false) break;
          return;
        }
      } catch (_) {
        // Tried again, or given up below.
      }
      if (turn.controller.signal.aborted) return;
    }
    // Stopped, or over, while the answer was read: nothing was cut off.
    if (turn.ended || turn.controller.signal.aborted) return;
    turn.dropped = true;
    turn.controller.abort();
  }

  async function runCall(turn, reply, step, event, until) {
    if (turn.ended) return;
    turn.step = step;
    let out;
    try {
      out = turn.driver
        ? await turn.driver.run(
            event.tool,
            event.arguments || {},
            until,
            // Something of the person's own has been read for this question.
            event.private === true,
          )
        : { ok: false, error: "This panel is not acting in pages." };
    } catch (e) {
      out = { ok: false, error: (e && e.message) || String(e) };
    }
    turn.step = null;
    if (turn.ended) return;
    // Before the app is told: the page it is sent has numbers in it.
    remember();
    if (turn.halted && !(out && out.ok)) out = { ok: false, error: HALTED };
    if (out && out.ok) {
      const done = out.result && out.result.done;
      step.set(
        "done",
        done || step.text.textContent,
        step.allowed ? "You allowed it" : "",
      );
    } else if (step.denied) {
      step.set("failed");
    } else {
      step.set(
        "failed",
        (out && out.error) || "That did not work.",
        step.allowed ? "You allowed it" : "",
      );
    }
    void showElsewhere();
    reply.activity.textContent = "Thinking…";
    reply.activity.hidden = false;
    scrollDown(false);
    await answerCall(turn, {
      callId: event.callId,
      ...(out && out.ok
        ? { ok: true, result: out.result }
        : { ok: false, error: (out && out.error) || "That did not work." }),
    });
  }

  async function stream(turn, reply, body) {
    const signal = turn.controller.signal;
    const activity = reply.activity;
    let finished = false;
    let failed = false;
    let steps = 0;
    let calls = Promise.resolve(); // answered one at a time, in order

    const handle = (event) => {
      if (signal.aborted) return;
      switch (event.type) {
        case "conversation":
          if (typeof event.id === "string" && event.id) {
            conversationId = event.id;
            remember();
          }
          break;
        case "delta":
          if (typeof event.text === "string") {
            reply.add(event.text);
            activity.hidden = true;
          }
          break;
        case "retrying":
          reply.replace(typeof event.text === "string" ? event.text : "");
          break;
        case "thinking":
          if (!reply.hasText()) activity.textContent = "Thinking…";
          break;
        case "toolPreparing":
        case "toolStarted":
          activity.textContent = P.describeTool(event.name);
          activity.hidden = false;
          break;
        case "tab": {
          if (typeof event.callId !== "string") break;
          steps += 1;
          activity.hidden = true;
          reply.draw();
          const step = reply.addStep(P.describeTool(event.tool));
          // From now, not from its turn in the queue: the app's clock runs.
          const until = Date.now() + CARD_WAIT_MS;
          calls = calls.then(() => runCall(turn, reply, step, event, until));
          break;
        }
        case "finished":
          finished = true;
          break;
        case "failed":
          failed = true;
          reply.problem(event.message || "Something went wrong.");
          break;
        default:
      }
    };

    try {
      const res = await post(turn, "/v1/extension/ask", body);
      if (!res.ok) {
        const words = await P.refusalMessage(res);
        throw new Refusal(P.explainRefusal(res.status, "ask", where(), words));
      }
      const reader = res.body.getReader();
      const decoder = new TextDecoder();
      const lines = P.createNdjsonReader();
      const feed = (out) => {
        for (const event of out.events) handle(event);
      };
      for (;;) {
        const { done, value } = await reader.read();
        if (done) break;
        feed(lines.push(decoder.decode(value, { stream: true })));
      }
      feed(lines.push(decoder.decode()));
      feed(lines.end());
    } catch (e) {
      if (signal.aborted) {
        // Said below.
      } else if (e instanceof Refusal || globalThis.JatayuProof.says(e)) {
        reply.problem(e.message);
        failed = true;
      } else {
        reply.problem(
          failed || finished || reply.hasText() || steps
            ? "The connection dropped."
            : P.unreachable(where()),
        );
        failed = true;
      }
    } finally {
      endTurn(turn);
      reply.draw();
      activity.remove();
      for (const line of reply.flow.querySelectorAll(".step-line.busy")) {
        line.className = "step-line failed";
        line.replaceChild(icon(...ICONS.failed), line.firstChild);
        line.querySelector(".step-text").textContent = "Not finished.";
        line.hidden = false;
      }
      reply.fold();
      if (turn.dropped) {
        reply.problem("The connection dropped.");
      } else if (signal.aborted) {
        reply.note("Stopped.");
      } else if (!finished && !failed && !reply.hasText()) {
        reply.problem("The reply ended before it said anything. Try again.");
      }
      reply.el.removeAttribute("aria-busy");
      scrollDown(false);
    }
  }

  // A refusal before any stream: its words are already the person's.
  class Refusal extends Error {}

  function where() {
    const endpoint = (config && config.endpoint) || "";
    return /^https?:\/\/(127\.0\.0\.1|localhost)(:|\/|$)/.test(endpoint)
      ? "the Jatayu app on this computer"
      : endpoint || "Jatayu";
  }

  // ----- The chat bar ------------------------------------------------------

  // The box is as tall as what is in it, up to the style sheet's eight lines.
  function grow() {
    const box = $("prompt");
    box.style.height = "auto";
    box.style.height = box.scrollHeight + "px";
  }

  $("composer").addEventListener("submit", async (event) => {
    event.preventDefault();
    // While a reply is running the words wait in the box.
    if (running || !config) return;
    const prompt = $("prompt").value.trim();
    if (!prompt) return;
    $("prompt").value = "";
    grow();
    const sent = await send(prompt, true);
    // Nothing was sent: the message is still the person's to fix. A card
    // that will send it again keeps it.
    const waiting = [...cards.values()].includes(false);
    if (!sent && !waiting && !$("prompt").value) {
      $("prompt").value = prompt;
      grow();
    }
  });

  $("prompt").addEventListener("input", grow);

  $("prompt").addEventListener("keydown", (event) => {
    if (
      event.key === "Enter" &&
      !event.shiftKey &&
      !event.isComposing &&
      !event.ctrlKey &&
      !event.altKey &&
      !event.metaKey
    ) {
      event.preventDefault();
      $("composer").requestSubmit();
    }
  });

  $("stop").addEventListener("click", stop);

  $("include").addEventListener("change", () => {
    showChip();
    showAct();
    haltIfTakenBack();
    void suggest();
  });

  $("act").addEventListener("change", () => {
    actOn = $("act").checked;
    ext.storage.local.set({ act: actOn }).catch(() => {});
    haltIfTakenBack();
    void suggest();
  });

  // A drawer that closes leaves nothing outlined in the page behind it.
  window.addEventListener("pagehide", stop);

  $("new").addEventListener("click", () => {
    stop();
    running = null;
    setRunning(false);
    takeDownCards(true);
    conversationId = null;
    said = [];
    granted = new Set();
    numbers = { last: 0 };
    sessionArea.remove(convKey()).catch(() => {});
    for (const el of [...$("log").children]) {
      if (el.id !== "empty") el.remove();
    }
    $("empty").hidden = false;
    showProblem("");
    void suggest();
    $("prompt").focus();
  });

  $("update-now").addEventListener("click", () => {
    $("update-now").disabled = true;
    // Done, it takes this page with it, so only a no is heard.
    ask("updateNow").catch((e) => {
      $("update-now").disabled = false;
      toast(e.message);
    });
  });

  $("open-options").addEventListener("click", () => {
    ext.runtime.openOptionsPage();
  });

  // ----- The More menu -----------------------------------------------------

  const menuItems = () =>
    [...$("menu").querySelectorAll('[role="menuitem"]')].filter(
      (el) => !el.hidden,
    );

  function openMenu(last) {
    $("menu").hidden = false;
    $("more").setAttribute("aria-expanded", "true");
    const items = menuItems();
    items[last ? items.length - 1 : 0].focus();
  }

  function closeMenu(refocus) {
    if ($("menu").hidden) return;
    $("menu").hidden = true;
    $("more").setAttribute("aria-expanded", "false");
    if (refocus) $("more").focus();
  }

  $("more").addEventListener("click", () => {
    if ($("menu").hidden) openMenu(false);
    else closeMenu(true);
  });

  $("more").addEventListener("keydown", (event) => {
    if (event.key !== "ArrowDown" && event.key !== "ArrowUp") return;
    event.preventDefault();
    openMenu(event.key === "ArrowUp");
  });

  $("menu").addEventListener("keydown", (event) => {
    const items = menuItems();
    const at = items.indexOf(document.activeElement);
    const to = {
      ArrowDown: (at + 1) % items.length,
      ArrowUp: (at - 1 + items.length) % items.length,
      Home: 0,
      End: items.length - 1,
    }[event.key];
    if (to !== undefined) {
      event.preventDefault();
      items[to].focus();
    } else if (event.key === "Escape") {
      event.preventDefault();
      closeMenu(true);
    } else if (event.key === "Tab") {
      closeMenu(false);
    }
  });

  document.addEventListener("click", (event) => {
    if (!$("more-wrap").contains(event.target)) closeMenu(false);
  });

  // Save what is in the tab `on`. Where the browser keeps the extension out
  // of the page, the button to let it in is offered, once.
  async function save(type, wording, on, again) {
    toast("Saving…");
    try {
      const reply = await ask(type, { tabId: on ? on.id : undefined });
      toast(wording(reply));
      return;
    } catch (e) {
      if (again || !on || !needsPermission(e)) {
        toast(e.message);
        return;
      }
    }
    toast("");
    const allowed = await accessCard($("log"), on.url, true);
    // Nothing else was said, so the drawer is as empty as before.
    if ($("log").children.length === 1) {
      $("empty").hidden = false;
      void suggest();
    }
    if (!allowed) return;
    const now = await ext.tabs.get(on.id).catch(() => null);
    if (!now || now.url !== on.url) {
      toast("The page changed, so it was not saved.");
      return;
    }
    await save(type, wording, on, true);
  }

  function saveFromMenu(type, wording) {
    closeMenu(true);
    void save(type, wording, tab && { id: tab.id, url: tab.url });
  }

  $("save-link").addEventListener("click", () =>
    saveFromMenu("saveLink", (r) =>
      r.existed
        ? "Already in your Library: " + r.title
        : "Saved to your Library: " + r.title,
    ),
  );

  $("save-note").addEventListener("click", () =>
    saveFromMenu("saveNote", (r) => "Saved as a note: " + r.title),
  );

  $("menu-options").addEventListener("click", () => {
    closeMenu(true);
    ext.runtime.openOptionsPage();
  });

  // ----- Start -------------------------------------------------------------

  ext.storage.onChanged.addListener((changes, area) => {
    if (area === "local" && changes.config) void loadConfig();
    if (area === "session" && changes[U.READY]) void offerUpdate();
  });

  // Where the browser can close the drawer from its button, the background
  // has to know it is open: the port says so for as long as it is. A worker
  // that was stopped drops the port, so it is made again.
  function announce() {
    if (standalone || windowId === null || !ext.runtime.connect) return;
    try {
      const port = ext.runtime.connect({ name: "drawer:" + windowId });
      port.onDisconnect.addListener(() => setTimeout(announce, 1000));
    } catch (_) {
      // The extension is being reloaded; this page goes with it.
    }
  }

  (async () => {
    if (!standalone) {
      try {
        windowId = (await ext.windows.getCurrent()).id;
      } catch (_) {
        windowId = null;
      }
    }
    announce();
    try {
      const got = await ext.storage.local.get("act");
      actOn = got.act !== false;
    } catch (_) {
      actOn = true;
    }
    showAct();
    try {
      const kept = (await sessionArea.get(convKey()))[convKey()];
      // A drawer from before kept the id alone.
      const id = typeof kept === "string" ? kept : kept && kept.id;
      if (id) {
        conversationId = id;
        said = Array.isArray(kept.said) ? kept.said : [];
        numbers.last = Number(kept.last) || 0;
        addToLog(
          node(
            "p",
            "note",
            "Continuing your earlier conversation in this window. Choose “New conversation” to start fresh.",
          ),
        );
      }
    } catch (_) {
      // A fresh conversation, then.
    }
    await loadConfig();
    void offerUpdate();
    await refreshPage();
    watchTabs();
    if (!$("chat").hidden) $("prompt").focus();
  })();
})();
