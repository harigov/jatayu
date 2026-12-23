// Tests for tabs.js, against a fake browser, a fake page agent and a fake
// JatayuAct that answers as each test says. Time is a counter the driver's
// own `sleep` moves on, so nothing waits.
// Run with `node --test extensions/browser/test/tabs.test.mjs`.

import { test, beforeEach } from "node:test";
import assert from "node:assert/strict";
import { createRequire } from "node:module";
import vm from "node:vm";

const require = createRequire(import.meta.url);
const T = require("../tabs.js");

let verdict;
let judged;
let listed;
let ran;

// Where a tab may be read is actlib.js's to say, so the real one says it.
const { landed } = require("../actlib.js");
const APP = "http://127.0.0.1:4000";

beforeEach(() => {
  verdict = () => ({ verdict: "run" });
  judged = [];
  listed = [];
  ran = [];
  globalThis.JatayuAct = {
    landed,
    judge(call, facts, state) {
      judged.push({
        call,
        facts,
        state: { ...state, links: [...state.links] },
      });
      return verdict(call, facts, state);
    },
    done: (call) => `did ${call.tool}`,
    siteOf: (url) => {
      try {
        return new URL(url).host.replace(/^www\./, "");
      } catch (_) {
        return "";
      }
    },
  };
  globalThis.JatayuPageTools = {
    list: async () => listed,
    run: async (ext, tabId, tool, input) => {
      ran.push([tabId, tool.name, input]);
      return { ok: true, output: "done it" };
    },
    check: () => "",
  };
});

const HOME = "https://shop.example/";

const card = (extra) => () => ({
  verdict: "ask",
  card: {
    kind: "click",
    site: "shop.example",
    title: "Click",
    lines: [],
    yes: "Click it",
    grants: false,
    element: "e1",
    warning: "",
    ...extra,
  },
});

// A browser of one or more tabs. Each document is a world of its own, so a
// navigation loses the agent, as it does for real.
function browser({ refuse = () => false } = {}) {
  const b = {
    log: [],
    tabs: new Map(),
    listeners: new Set(),
    time: 0,
    // What the elements say of themselves, and what an act does.
    element: {
      element: "e1",
      sig: "s1",
      href: "",
      newTab: false,
      submits: false,
      download: false,
    },
    onAct: async () => ({ ok: true }),
    injected: [],
    looks: [],
    // What a look says the page is.
    seen: {},
  };

  function load(tab, url) {
    tab.url = url;
    tab.title = `Title of ${new URL(url).pathname}`;
    const world = vm.createContext({ location: { href: url } });
    vm.runInContext("globalThis.window = globalThis", world);
    tab.world = world;
  }
  b.add = (id, url, extra) => {
    const tab = { id, windowId: 7, status: "complete", ...extra };
    load(tab, url);
    b.tabs.set(id, tab);
    return tab;
  };
  // The tab starts going somewhere, and gets there after `ms`.
  b.navigate = (id, url, ms = 300) => {
    const tab = b.tabs.get(id);
    tab.status = "loading";
    load(tab, url);
    tab.ready = b.time + ms;
  };

  const agentFor = (tab) => ({
    look: ({ part, max }) => ({
      url: tab.url,
      title: tab.title,
      selection: "picked",
      page: `# ${tab.title}`,
      part,
      parts: 1,
      links: [`${tab.url}next`],
      warnings: [],
      max,
      ...b.seen,
      ...void b.looks.push([tab.url, max]),
    }),
    facts: ({ tool }) => ({
      ok: true,
      url: tab.url,
      title: tab.title,
      elements: [{ ...b.element }],
      submit: tool === "tab_fill" ? { sig: "button" } : null,
    }),
    act: (request) => {
      b.log.push(["act", request.tool, [...request.expect]]);
      return b.onAct(request, tab);
    },
    settle: () => null,
    show: (element) => void b.log.push(["show", element]),
  });

  const get = (id) => {
    const tab = b.tabs.get(id);
    if (!tab) throw new Error("No tab with id");
    if (tab.status === "loading" && tab.ready <= b.time) {
      tab.status = "complete";
    }
    return tab;
  };

  b.ext = {
    tabs: {
      get: async (id) => {
        const { world, ready, ...rest } = get(id);
        return rest;
      },
      update: async (id, { url }) => {
        b.log.push(["update", id, url]);
        b.navigate(id, url);
      },
      create: async (options) => {
        b.log.push(["create", options]);
        const tab = b.add(99, options.url);
        return { id: tab.id };
      },
      goBack: async (id) => {
        const tab = get(id);
        if (!tab.back) throw new Error("Cannot find a previous page.");
        b.navigate(id, tab.back);
      },
      onCreated: {
        addListener: (fn) => b.listeners.add(fn),
        removeListener: (fn) => b.listeners.delete(fn),
      },
    },
    scripting: {
      executeScript: async ({ target, files, func, args }) => {
        const tab = get(target.tabId);
        const refused = refuse(tab.url);
        if (refused) {
          if (typeof refused === "string") throw new Error(refused);
          throw new Error(
            tab.url.startsWith("chrome:")
              ? "Cannot access a chrome:// URL"
              : "Cannot access contents of the page.",
          );
        }
        if (files) {
          b.injected.push([tab.url, ...files]);
          tab.world.JatayuAgent ??= agentFor(tab);
          return [{ result: null }];
        }
        const fn = vm.runInContext(`(${func.toString()})`, tab.world);
        const result = await fn(...structuredClone(args));
        if (b.lost) {
          b.lost = false;
          throw new Error("Frame with ID 0 was removed.");
        }
        return [{ result: result && structuredClone(result) }];
      },
    },
  };
  b.add(1, HOME);
  return b;
}

function driver(b, extra = {}) {
  const asked = [];
  const movedTo = [];
  const granted = new Set();
  const d = T.create({
    ext: b.ext,
    tabId: 1,
    endpoint: "http://127.0.0.1:4000",
    said: () => ["find a kettle"],
    granted,
    ask: async (c) => {
      asked.push(c);
      return true;
    },
    access: async () => false,
    moved: (id) => movedTo.push(id),
    now: () => b.time,
    sleep: async (ms) => {
      b.time += ms;
    },
    ...extra,
  });
  return { d, asked, movedTo, granted };
}

const acts = (b) => b.log.filter((l) => l[0] === "act");

test("first gives the outline and the page's tools", async () => {
  const b = browser();
  listed = [
    {
      name: "search",
      description: "Search\nthe shop",
      inputSchema: { type: "object" },
      readOnly: true,
    },
  ];
  const first = await driver(b).d.first();
  assert.deepEqual(first, {
    url: HOME,
    title: "Title of /",
    selection: "picked",
    text:
      "# Title of /\n\nTools this page offers (use tab_use_page_tool):\n" +
      '- search (only reads): Search the shop | input: {"type":"object"}',
  });
});

test("first says when the browser will not allow it, without asking", async () => {
  const b = browser({ refuse: () => true });
  let asked = 0;
  const { d } = driver(b, { access: async () => asked++ });
  await assert.rejects(d.first(), (e) => e.needsPermission === true);
  b.add(1, "chrome://settings/");
  await assert.rejects(
    d.first(),
    (e) => !e.needsPermission && /browser's own/.test(e.message),
  );
  assert.equal(asked, 0);
});

test("an unknown tool and a closed tab", async () => {
  const b = browser();
  const { d } = driver(b);
  assert.match((await d.run("tab_eval", {})).error, /no tool called/);
  b.tabs.delete(1);
  assert.deepEqual(await d.run("tab_look", {}), {
    ok: false,
    error: "The tab was closed.",
  });
});

test("a refused site is asked for once, then read", async () => {
  let allowed = false;
  const b = browser({ refuse: () => !allowed });
  const urls = [];
  const no = driver(b, {
    access: async (url) => {
      urls.push(url);
      return false;
    },
  });
  assert.deepEqual(await no.d.run("tab_look", {}), {
    ok: false,
    error: "The browser does not let Jatayu work on this site.",
  });
  assert.deepEqual(urls, [HOME]);

  const yes = driver(b, { access: async () => (allowed = true) });
  const answer = await yes.d.run("tab_look", { part: 2 });
  assert.equal(answer.ok, true);
  assert.equal(answer.result.part, 2);
  assert.equal(answer.result.done, "did tab_look");
  assert.equal(answer.result.site, "shop.example");
  assert.equal(answer.result.tools, undefined);

  allowed = false;
  b.add(1, "chrome://newtab/");
  assert.match((await yes.d.run("tab_look", {})).error, /browser's own/);
});

test("what is judged, and links kept for the conversation", async () => {
  const b = browser();
  const one = driver(b);
  await one.d.run("tab_look", {});
  await one.d.run("tab_click", { element: "e1" });
  const { state, facts } = judged[1];
  assert.equal(facts.elements[0].sig, "s1");
  assert.equal(state.site, "shop.example");
  assert.equal(state.url, HOME);
  assert.equal(state.endpoint, "http://127.0.0.1:4000");
  assert.deepEqual(state.said, ["find a kettle"]);
  assert.deepEqual(state.links, [`${HOME}next`]);
  // The next turn has its own driver and the same `granted`.
  const two = driver(b, { granted: one.granted });
  await two.d.run("tab_look", {});
  assert.deepEqual(judged.at(-1).state.links, [`${HOME}next`]);
});

test("refused, and said no to", async () => {
  const b = browser();
  verdict = () => ({ verdict: "refuse", why: "That is a password." });
  assert.deepEqual(await driver(b).d.run("tab_click", { element: "e1" }), {
    ok: false,
    error: "That is a password.",
  });
  verdict = card({ grants: true });
  const { d, granted } = driver(b, { ask: async () => false });
  assert.match(
    (await d.run("tab_click", { element: "e1" })).error,
    /^The person said no\./,
  );
  assert.equal(granted.size, 0);
  assert.deepEqual(b.log, [
    ["show", "e1"],
    ["show", null],
  ]);
});

test("yes: the act carries the sigs, and a grant is kept", async () => {
  const b = browser();
  verdict = (call, facts, state) =>
    state.granted.has("shop.example")
      ? { verdict: "run" }
      : card({ grants: true })();
  const { d, asked, granted } = driver(b);
  const answer = await d.run("tab_fill", { fields: [] });
  assert.equal(answer.ok, true);
  assert.equal(answer.result.page, "# Title of /");
  await d.run("tab_click", { element: "e1" });
  assert.equal(asked.length, 1);
  assert.deepEqual([...granted], ["shop.example"]);
  assert.deepEqual(acts(b), [
    ["act", "tab_fill", ["s1", "button"]],
    ["act", "tab_click", ["s1"]],
  ]);
});

test("a page that changed while the card was up is left alone", async () => {
  const b = browser();
  verdict = card();
  for (const change of [
    () => b.navigate(1, `${HOME}other`, 0),
    () => b.add(1, HOME), // loaded again: same address, new document
  ]) {
    b.add(1, HOME);
    const { d } = driver(b, {
      ask: async () => {
        change();
        return true;
      },
    });
    assert.match(
      (await d.run("tab_click", { element: "e1" })).error,
      /changed/,
    );
  }
  assert.deepEqual(acts(b), []);
});

test("the agent's refusal is passed on", async () => {
  const b = browser();
  b.onAct = async () => ({ ok: false, error: "the page changed" });
  assert.deepEqual(await driver(b).d.run("tab_click", {}), {
    ok: false,
    error: "the page changed",
  });
});

test("a navigation during the act is a success", async () => {
  // The script's answer is rejected, or is nothing.
  for (const lost of [true, false]) {
    const b = browser();
    b.onAct = async () => {
      b.navigate(1, `${HOME}next`, 2000);
      b.lost = lost;
      return null;
    };
    const done = await driver(b).d.run("tab_click", { element: "e1" });
    assert.equal(done.ok, true, done.error);
    assert.equal(done.result.url, `${HOME}next`);
    assert.ok(b.time >= 2000 && b.time < 15000);
  }
});

test("no answer from a page that stayed is not called a success", async () => {
  const b = browser();
  b.onAct = async () => null;
  assert.match((await driver(b).d.run("tab_click", {})).error, /not known/);
});

test("a page still loading is read after 15 seconds anyway", async () => {
  const b = browser();
  const done = await driver(b).d.run("tab_open", { url: `${HOME}slow` });
  assert.equal(done.ok, true);
  b.onAct = async () => {
    b.navigate(1, `${HOME}slower`, 1e9);
    return { ok: true };
  };
  const slow = await driver(b).d.run("tab_click", {});
  assert.equal(slow.ok, true);
  assert.ok(b.time >= 15000);
});

test("open and back", async () => {
  const b = browser();
  const { d } = driver(b);
  assert.match((await d.run("tab_back", {})).error, /no page to go back/);
  assert.match(
    (await d.run("tab_open", { url: "javascript:1" })).error,
    /web addresses/,
  );
  const opened = await d.run("tab_open", { url: "https://other.example" });
  assert.equal(opened.result.url, "https://other.example/");
  assert.equal(judged.at(-1).facts, null);
  b.tabs.get(1).back = HOME;
  assert.equal((await d.run("tab_back", {})).result.url, HOME);
});

test("done, though the new site cannot be read", async () => {
  const b = browser({ refuse: (url) => url.includes("other.example") });
  const urls = [];
  const { d } = driver(b, {
    access: async (url) => {
      urls.push(url);
      return false;
    },
  });
  const done = await d.run("tab_open", { url: "https://other.example/a" });
  assert.equal(done.ok, true);
  assert.equal(done.result.page, "");
  assert.equal(done.result.url, "https://other.example/a");
  assert.deepEqual(done.result.warnings, ["This site cannot be read yet."]);
  assert.deepEqual(urls, ["https://other.example/a"]);
});

test("a link for a new tab is opened, and the turn goes there", async () => {
  const b = browser();
  b.element.href = "https://shop.example/offer";
  b.element.newTab = true;
  const { d, movedTo } = driver(b);
  const done = await d.run("tab_click", { element: "e1" });
  assert.equal(done.result.url, "https://shop.example/offer");
  assert.deepEqual(b.log[0], [
    "create",
    {
      url: "https://shop.example/offer",
      active: true,
      openerTabId: 1,
      windowId: 7,
    },
  ]);
  assert.deepEqual(acts(b), []);
  assert.deepEqual(movedTo, [99]);
  assert.equal(d.tabId, 99);
});

test("a tab the page opened is followed, another's is not", async () => {
  const b = browser();
  b.onAct = async () => {
    b.add(5, "https://ads.example/");
    b.add(6, "https://shop.example/popup");
    for (const fn of b.listeners) fn({ id: 5, openerTabId: 3 });
    for (const fn of b.listeners) fn({ id: 6, openerTabId: 1 });
    return { ok: true };
  };
  const { d, movedTo } = driver(b);
  const done = await d.run("tab_click", { element: "e1" });
  assert.equal(done.result.url, "https://shop.example/popup");
  assert.deepEqual(movedTo, [6]);
  assert.equal(b.listeners.size, 0);
});

test("a page's tool is run from the last list", async () => {
  const b = browser();
  listed = [
    { name: "add", description: "Add", inputSchema: {}, readOnly: false },
  ];
  const { d } = driver(b);
  assert.match(
    (await d.run("tab_use_page_tool", { name: "add", input: {} })).error,
    /no tool of that name/,
  );
  const look = await d.run("tab_look", {});
  assert.equal(look.result.tools[0].name, "add");
  const done = await d.run("tab_use_page_tool", {
    name: "add",
    input: { n: 1 },
  });
  assert.equal(done.result.output, "done it");
  assert.deepEqual(ran, [[1, "add", { n: 1 }]]);
  assert.equal(judged.at(-1).state.pageTools[0].name, "add");

  // Gone to another site since, or during the card.
  b.navigate(1, "https://other.example/", 0);
  assert.match(
    (await d.run("tab_use_page_tool", { name: "add", input: {} })).error,
    /changed/,
  );
  b.add(1, HOME);
  verdict = card({ element: null });
  const later = driver(b, {
    ask: async () => {
      b.navigate(1, `${HOME}elsewhere`, 0);
      return true;
    },
  });
  verdict = () => ({ verdict: "run" });
  await later.d.run("tab_look", {});
  verdict = card({ element: null });
  assert.match(
    (await later.d.run("tab_use_page_tool", { name: "add", input: {} })).error,
    /changed/,
  );
  assert.equal(ran.length, 1);
});

test("stop while a card is up: no, and nothing after acts", async () => {
  const b = browser();
  verdict = card({ grants: true });
  let up;
  const shown = new Promise((resolve) => (up = resolve));
  const { d, granted } = driver(b, {
    ask: () => {
      up();
      return new Promise(() => {});
    },
  });
  const first = d.run("tab_click", { element: "e1" });
  const second = d.run("tab_open", { url: HOME });
  await shown;
  d.stop();
  const stopped = { ok: false, error: "Stopped." };
  assert.deepEqual(await first, stopped);
  assert.deepEqual(await second, stopped);
  assert.deepEqual(await d.run("tab_look", {}), stopped);
  await new Promise((resolve) => setImmediate(resolve));
  assert.equal(granted.size, 0);
  assert.deepEqual(acts(b), []);
  assert.ok(!b.log.some((l) => l[0] === "update"));
  assert.ok(b.log.some((l) => l[0] === "show" && l[1] === null));
});

test("one at a time, and never a rejection", async () => {
  const b = browser();
  const order = [];
  let finish;
  b.onAct = async (request) => {
    order.push(`start ${request.arguments.n}`);
    if (request.arguments.n === 1) {
      await new Promise((resolve) => (finish = resolve));
    }
    order.push(`end ${request.arguments.n}`);
    return { ok: true };
  };
  const { d } = driver(b);
  const one = d.run("tab_click", { n: 1 });
  const two = d.run("tab_click", { n: 2 });
  while (!finish) await new Promise((resolve) => setImmediate(resolve));
  assert.deepEqual(order, ["start 1"]);
  finish();
  assert.equal((await one).ok, true);
  assert.equal((await two).ok, true);
  assert.deepEqual(order, ["start 1", "end 1", "start 2", "end 2"]);

  globalThis.JatayuAct.judge = () => {
    throw new Error("broke");
  };
  assert.deepEqual(await d.run("tab_click", {}), { ok: false, error: "broke" });
});

test("the page agent goes in after actlib.js", async () => {
  const b = browser();
  await driver(b).d.run("tab_click", { element: "e1" });
  assert.ok(b.injected.length);
  for (const [, ...files] of b.injected) {
    assert.deepEqual(files, ["actlib.js", "pageagent.js"]);
  }
});

const OWN =
  "The tab is on Jatayu's own page, which the assistant does not read. " +
  "Go back or open another address.";
const ROUTER = "http://192.168.1.1/";
const goes = (b, url) => async () => {
  b.navigate(1, url, 0);
  return { ok: true };
};

test("a click that lands on Jatayu's own page reads nothing there", async () => {
  const b = browser();
  listed = [{ name: "t", description: "T", inputSchema: {}, readOnly: true }];
  b.onAct = goes(b, `${APP}/vault`);
  const { d, granted } = driver(b);
  const done = await d.run("tab_click", { element: "e1" });
  assert.equal(done.ok, true, done.error);
  assert.equal(done.result.done, "did tab_click");
  assert.equal(done.result.page, "");
  assert.equal(done.result.title, "");
  assert.equal(done.result.tools, undefined);
  assert.deepEqual(done.result.warnings, [OWN]);
  // Nothing was put in it, looked at, or remembered from it.
  assert.ok(!b.injected.some(([url]) => url.startsWith(APP)));
  assert.ok(!b.looks.some(([url]) => url.startsWith(APP)));

  for (const [name, args] of [
    ["tab_look", {}],
    ["tab_click", { element: "e1" }],
    ["tab_fill", { fields: [] }],
    ["tab_scroll", { to: "down" }],
    ["tab_use_page_tool", { name: "t", input: {} }],
  ]) {
    assert.deepEqual(await d.run(name, args), { ok: false, error: OWN }, name);
  }
  assert.ok(!b.injected.some(([url]) => url.startsWith(APP)));
  const two = driver(b, { granted });
  await two.d.run("tab_open", { url: HOME });
  assert.ok(!judged.at(-1).state.links.some((l) => l.startsWith(APP)));

  b.add(1, `${APP}/x`).back = HOME;
  assert.equal((await d.run("tab_back", {})).result.page, "# Title of /");
});

test("a yes to opening a private address covers reading it", async () => {
  const b = browser();
  const cards = [];
  const { d } = driver(b, {
    ask: async (c) => {
      cards.push(c.title);
      return true;
    },
  });
  await d.first();
  const r = await d.run("tab_open", { url: ROUTER });
  assert.equal(r.ok, true, r.error);
  assert.notEqual(r.result.page, "");
  assert.equal(cards.length, 1, cards.join(" / "));
});

test("a private page nobody pointed at is read only with a yes", async () => {
  const b = browser();
  b.onAct = goes(b, ROUTER);
  let yes = false;
  const cards = [];
  const { d } = driver(b, {
    ask: async (c) => {
      cards.push(c);
      return yes;
    },
  });
  await d.first();
  const no = await d.run("tab_click", { element: "e1" });
  assert.equal(no.ok, true, no.error);
  assert.equal(no.result.page, "");
  assert.equal(no.result.title, "");
  assert.deepEqual(no.result.warnings, [
    "The person did not let this page be read.",
  ]);
  assert.deepEqual(cards, [
    {
      kind: "open",
      site: "192.168.1.1",
      title: "Read a page on your own network",
      lines: [{ label: "Address", value: ROUTER }],
      yes: "Read it",
      grants: false,
      element: null,
      warning: "",
    },
  ]);
  assert.ok(!b.looks.some(([url]) => url === ROUTER));
  // A look there asks again, against the page last read.
  const look = await d.run("tab_look", {});
  assert.equal(look.ok, true, look.error);
  assert.equal(look.result.page, "");
  // Nothing on it is asked about its elements.
  assert.deepEqual(await d.run("tab_click", { element: "e1" }), {
    ok: false,
    error: "The person did not let this page be read.",
  });
  assert.equal(cards.length, 3);

  // Going on from it to the same site is not covered by having been there.
  b.tabs.get(1).back = `${ROUTER}status`;
  const back = await d.run("tab_back", {});
  assert.equal(back.result.page, "");
  assert.equal(cards.length, 4);

  // A yes covers the site for this turn.
  yes = true;
  assert.equal((await d.run("tab_look", {})).result.page, "# Title of /status");
  b.onAct = goes(b, `${ROUTER}wan`);
  await d.run("tab_click", { element: "e1" });
  await d.run("tab_look", {});
  assert.equal(cards.length, 5);
  // Not for the next turn's driver.
  const next = driver(b, {
    ask: async (c) => {
      cards.push(c);
      return false;
    },
  });
  await next.d.run("tab_look", {});
  assert.equal(cards.length, 6);
});

test("the page shared, and one the person typed, are not asked about", async () => {
  const b = browser();
  b.add(1, ROUTER);
  const shared = driver(b);
  await shared.d.first();
  await shared.d.run("tab_look", {});
  await shared.d.run("tab_click", { element: "e1" });
  assert.equal(shared.asked.length, 0);

  b.add(1, HOME);
  const typed = driver(b, { said: () => ["open 192.168.1.1"] });
  await typed.d.run("tab_open", { url: ROUTER });
  assert.equal(typed.asked.length, 0);
});

test("a download's tab closes itself, and the turn goes back", async () => {
  const why = "It opened a tab that closed itself, as a download does.";
  // Opened by the page, and by the extension for a target=_blank link.
  for (const byLink of [false, true]) {
    const b = browser();
    if (byLink) {
      b.element.href = `${HOME}file.zip`;
      b.element.newTab = true;
    } else {
      b.onAct = async () => {
        b.add(5, `${HOME}file.zip`);
        for (const fn of b.listeners) fn({ id: 5, openerTabId: 1 });
        return { ok: true };
      };
    }
    const id = byLink ? 99 : 5;
    const { d, movedTo } = driver(b, {
      sleep: async (ms) => {
        b.time += ms;
        b.tabs.delete(id);
      },
    });
    const done = await d.run("tab_click", { element: "e1" });
    assert.equal(done.ok, true, done.error);
    assert.equal(done.result.url, HOME);
    assert.equal(done.result.page, "# Title of /");
    assert.deepEqual(done.result.warnings, [why]);
    assert.deepEqual(movedTo, [id, 1]);
    assert.equal(d.tabId, 1);
    assert.equal((await d.run("tab_look", {})).ok, true);
  }
});

test("a popup that closes itself when finished with goes back too", async () => {
  const b = browser();
  b.onAct = async () => {
    b.add(5, "https://pay.example/");
    for (const fn of b.listeners) fn({ id: 5, openerTabId: 1 });
    return { ok: true };
  };
  const { d } = driver(b);
  await d.run("tab_click", { element: "e1" });
  assert.equal(d.tabId, 5);
  b.onAct = async () => {
    b.tabs.delete(5);
    b.lost = true;
    return null;
  };
  const done = await d.run("tab_click", { element: "e1" });
  assert.equal(done.ok, true, done.error);
  assert.equal(done.result.url, HOME);
  assert.match(done.result.warnings[0], /closed itself/);
});

test("a new tab is followed only after a press, and only in front", async () => {
  const b = browser();
  let active = true;
  const opens = () => {
    b.add(5, "https://shop.example/popup");
    for (const fn of b.listeners) fn({ id: 5, openerTabId: 1, active });
  };
  b.onAct = async () => {
    opens();
    return { ok: true };
  };
  const { d, movedTo } = driver(b);
  await d.run("tab_scroll", { to: "down" });
  await d.run("tab_fill", { fields: [] });
  const update = b.ext.tabs.update;
  b.ext.tabs.update = async (id, to) => {
    await update(id, to);
    opens();
  };
  await d.run("tab_open", { url: HOME });
  b.ext.tabs.update = update;
  active = false;
  await d.run("tab_click", { element: "e1" });
  assert.deepEqual(movedTo, []);
  active = true;
  await d.run("tab_fill", { fields: [], submit: true });
  assert.deepEqual(movedTo, [5]);
});

test("a long page's first part is a look's, and says there is more", async () => {
  const b = browser();
  const more =
    "\n\n(Part 1 of 3 of this page. Use tab_look with part, or find, for " +
    "the rest.)";
  b.seen = { page: "p".repeat(30000), parts: 3 };
  listed = Array.from({ length: 20 }, (_, n) => ({
    name: `tool${n}`,
    description: "d".repeat(3000),
    inputSchema: { type: "object" },
  }));
  const { d } = driver(b);
  const { text } = await d.first();
  await d.run("tab_look", {});
  assert.deepEqual(
    b.looks.map(([, max]) => max),
    [30000, 30000],
  );
  assert.ok(text.length <= 60000, String(text.length));
  assert.ok(text.endsWith(more));
  const kept = text.match(/^- tool\d+:.*$/gm);
  assert.ok(kept.length > 0 && kept.length < 20);
  // Whole tools only, and the rest counted.
  for (const line of kept) assert.ok(line.endsWith('input: {"type":"object"}'));
  assert.ok(text.includes(`\n(and ${20 - kept.length} more tools)\n\n(Part`));
});

test("a page closed to extensions is not offered a way in", async () => {
  const closed = "The browser keeps this page closed to extensions.";
  for (const [message, held] of [
    ["The extensions gallery cannot be scripted.", false],
    ["Cannot access contents of the page.", true],
  ]) {
    const b = browser({ refuse: () => message });
    const origins = [];
    b.ext.permissions = {
      contains: async (what) => {
        origins.push(...what.origins);
        return held;
      },
    };
    let offered = 0;
    const { d } = driver(b, { access: async () => offered++ });
    await assert.rejects(
      d.first(),
      (e) => !e.needsPermission && e.message === closed,
    );
    assert.deepEqual(await d.run("tab_look", {}), {
      ok: false,
      error: closed,
    });
    assert.equal(offered, 0);
    if (held) assert.equal(origins[0], "https://shop.example/*");
  }
});

test("a page that did not load still sends the question", async () => {
  const b = browser({
    refuse: () => "Frame with ID 0 is showing error page",
  });
  assert.deepEqual(await driver(b).d.first(), {
    url: HOME,
    title: "Title of /",
    text: "The page did not load.",
    selection: "",
  });
});

test("nobody answering is not a no", async () => {
  const b = browser();
  verdict = card({ grants: true });
  const { d, granted } = driver(b, { ask: async () => undefined });
  assert.deepEqual(await d.run("tab_click", { element: "e1" }), {
    ok: false,
    error: "Nobody answered, so it was not done.",
  });
  assert.equal(granted.size, 0);
  assert.deepEqual(acts(b), []);
});

test("stopping does not wait for a first read that hangs", async () => {
  const b = browser();
  b.ext.scripting.executeScript = () => new Promise(() => {});
  const { d } = driver(b);
  const reading = d.first();
  await new Promise((resolve) => setImmediate(resolve));
  d.stop();
  await assert.rejects(reading, /Stopped/);
});
