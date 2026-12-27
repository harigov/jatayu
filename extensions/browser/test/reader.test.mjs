// Tests for reader.js: the loop that asks the app for pages to read, with a
// fake browser and a fake app. Time is a counter the reader's own `sleep`
// moves on, so nothing waits.
// Run with `node --test extensions/browser/test/reader.test.mjs`.

import { test, beforeEach } from "node:test";
import assert from "node:assert/strict";
import { createRequire } from "node:module";

const require = createRequire(import.meta.url);
require("../lib.js");
require("../pagelib.js");
require("../actlib.js");
require("../blake3.js");
require("../proof.js");
const R = require("../reader.js");

const APP = "http://127.0.0.1:7399";
const HOME = "chrome-extension://me/";
const PAGE = "https://news.example/story";
const WORDS = "The ferry leaves at seven. ".repeat(10);

let b;
let reader;

// A browser and the app behind it. `answers` are what `/wanted` says, in
// turn; past the last the app cannot be reached, which ends the loop.
function browser() {
  const it = {
    time: 1000,
    config: { endpoint: APP, token: "t", can: ["ask", "read"] },
    status: { helloAt: 500 },
    // This computer's own app, showing its own vault.
    own: true,
    local: { readRefusedPages: true },
    session: {},
    permitted: true,
    answers: [],
    calls: [],
    posted: [],
    tabs: new Map(),
    windows: new Map([
      [1, { id: 1, type: "normal", focused: true, incognito: false }],
    ]),
    lastFocused: 1,
    created: [],
    removed: [],
    removedWindows: [],
    updates: [],
    injected: [],
    slept: [],
    pings: 0,
    next: 10,
    listeners: [],
    // What happens to a new tab, and what a look finds.
    arrive: (tab) => Object.assign(tab, { status: "complete", title: "Story" }),
    onSleep: () => {},
    look: async (tab) => ({
      url: tab.url,
      title: tab.title,
      page: WORDS,
      parts: 1,
    }),
    needed: [],
    downloads: [],
    stopped: [],
  };
  const area = (store) => ({
    get: async (key) =>
      key in store ? { [key]: structuredClone(store[key]) } : {},
    set: async (what) => Object.assign(store, structuredClone(what)),
    remove: async (key) => delete store[key],
  });
  const addTab = (props) => {
    const tab = {
      id: it.next++,
      active: false,
      status: "loading",
      title: "",
      ...props,
    };
    it.tabs.set(tab.id, tab);
    return tab;
  };
  it.addTab = addTab;
  const get = (map, id) => {
    const found = map.get(id);
    if (!found) throw new Error("No such thing");
    return found;
  };
  it.ext = {
    runtime: {
      getURL: (path) => HOME + path,
      getPlatformInfo: async () => ++it.pings,
      getManifest: () => ({ optional_permissions: ["downloads"] }),
    },
    permissions: {
      contains: async (needs) => {
        it.needed.push(needs);
        return it.permitted;
      },
    },
    downloads: {
      onCreated: {
        addListener: (f) => it.downloads.push(f),
        removeListener: (f) => it.downloads.splice(it.downloads.indexOf(f), 1),
      },
      cancel: async (id) => it.stopped.push(["cancel", id]),
      removeFile: async () => {
        throw new Error("Download must be complete");
      },
      erase: async ({ id }) => it.stopped.push(["erase", id]),
    },
    storage: {
      local: area(it.local),
      session: area(it.session),
      onChanged: { addListener: (f) => it.listeners.push(f) },
    },
    windows: {
      getLastFocused: async () => ({ ...get(it.windows, it.lastFocused) }),
      getAll: async () => [...it.windows.values()],
      get: async (id) => ({ ...get(it.windows, id) }),
      create: async (what) => {
        const win = { id: 50, type: "normal", focused: false, ...what };
        it.windows.set(win.id, win);
        const tab = addTab({ url: what.url, windowId: win.id, active: true });
        it.created.push({ window: what });
        it.arrive(tab);
        return { ...win, tabs: [{ ...tab }] };
      },
      remove: async (id) => {
        it.removedWindows.push(id);
        it.windows.delete(id);
        for (const tab of it.tabs.values()) {
          if (tab.windowId === id) it.tabs.delete(tab.id);
        }
      },
    },
    tabs: {
      create: async (what) => {
        const tab = addTab({ ...what });
        it.created.push({ tab: what });
        it.arrive(tab);
        return { ...tab };
      },
      get: async (id) => ({ ...get(it.tabs, id) }),
      query: async ({ windowId }) =>
        [...it.tabs.values()].filter((t) => t.windowId === windowId),
      update: async (id, change) => {
        it.updates.push([id, change]);
        get(it.tabs, id);
      },
      remove: async (id) => {
        get(it.tabs, id);
        it.tabs.delete(id);
        it.removed.push(id);
      },
    },
    scripting: {
      executeScript: async (details) => {
        const tab = get(it.tabs, details.target.tabId);
        it.injected.push(details);
        return [{ result: details.func ? await it.look(tab) : null }];
      },
    },
  };
  return it;
}

function make(options) {
  return R.create({
    ext: b.ext,
    now: () => b.time,
    sleep: async (ms) => {
      b.slept.push(ms);
      b.time += ms;
      b.onSleep();
    },
    ...options,
  });
}

beforeEach(() => {
  b = browser();
  globalThis.JatayuBackground = {
    ext: b.ext,
    getConfig: async () => b.config,
    getStatus: async () => b.status,
    ownVault: async () => b.own,
    call: async (config, method, path, body, timeoutMs) => {
      b.calls.push({ path, body, timeoutMs, pings: b.pings });
      if (path === "/v1/extension/page") {
        b.posted.push(body);
        return { ok: true, status: 200, json: async () => ({ taken: true }) };
      }
      const answer = b.answers.shift();
      if (!answer) throw new TypeError("Failed to fetch");
      b.time += answer.after ?? 20000;
      const status = answer.status || 200;
      return {
        ok: status === 200,
        status,
        json: async () => ({ wanted: answer.wanted ?? null }),
      };
    },
  };
  reader = make();
});

const want = (url = PAGE) => ({ wanted: { id: "w1", url } });
const asked = () => b.calls.filter((c) => c.path === "/v1/extension/wanted");

test("nothing is asked unless every condition holds", async () => {
  const cases = [
    () => (b.config = null),
    () => (b.config.can = ["ask"]),
    () => delete b.local.readRefusedPages,
    () => (b.permitted = false),
    () => (b.status.revoked = true),
  ];
  for (const spoil of cases) {
    const fresh = browser();
    Object.assign(b, {
      config: fresh.config,
      status: fresh.status,
      permitted: true,
    });
    b.local.readRefusedPages = true;
    spoil();
    b.answers = [want()];
    await reader.wake();
    assert.equal(asked().length, 0, String(spoil));
  }
});

test("one request at a time, awake before each round", async () => {
  b.answers = [{}, {}];
  const first = reader.wake();
  assert.equal(reader.wake(), first);
  await first;
  assert.deepEqual(
    asked().map((c) => c.pings),
    [1, 2, 3],
  );
  assert.equal(asked()[0].timeoutMs, 35000);
  assert.deepEqual(b.slept, []);
  b.answers = [{}];
  assert.notEqual(reader.wake(), first);
  await reader.wake();
});

test("an answer that comes at once is not asked again at once", async () => {
  b.answers = [{ after: 10 }, { after: 10 }];
  await reader.wake();
  assert.deepEqual(b.slept, [5000, 5000]);
});

test("locked waits for the tick, refused waits for a hello", async () => {
  b.answers = [{ status: 409 }];
  await reader.wake();
  b.answers = [{ status: 403 }];
  await reader.wake();
  assert.equal(asked().length, 2);

  b.answers = [{}];
  await reader.wake();
  assert.equal(asked().length, 2, "still barred");

  b.status.helloAt = b.time + 1;
  await reader.wake();
  assert.equal(asked().length, 4);
});

test("a change to the switch or the connection starts the loop", async () => {
  b.local.readRefusedPages = false;
  reader.listen();
  await reader.wake();
  assert.equal(asked().length, 0);
  b.local.readRefusedPages = true;
  b.listeners[0]({ readRefusedPages: {} }, "local");
  await reader.wake();
  assert.equal(asked().length, 1);
});

test("a page is opened out of the way, read and closed", async () => {
  b.answers = [want()];
  await reader.wake();
  assert.deepEqual(b.created, [
    { tab: { url: PAGE, active: false, windowId: 1 } },
  ]);
  assert.deepEqual(b.updates, [[10, { muted: true }]]);
  assert.deepEqual(b.injected[0].files, ["actlib.js", "pageagent.js"]);
  assert.deepEqual(b.injected[1].args, [30000]);
  assert.deepEqual(b.posted, [
    {
      id: "w1",
      ok: true,
      page: { url: PAGE, title: "Story", page: WORDS, truncated: false },
    },
  ]);
  assert.deepEqual(b.removed, [10]);
  assert.equal(b.session.readerTab, undefined);
});

test("an address of this network or Jatayu's own is never opened", async () => {
  for (const url of [
    "file:///etc/passwd",
    "https://a:b@news.example/",
    "http://localhost/x",
    "http://127.1/",
    "http://10.0.0.2/",
    "http://169.254.169.254/",
    "http://[::1]/",
    "http://[fe80::1]/",
    "http://nas.local/",
    "http://db.internal/",
    "http://router/",
    APP + "/v1/screentime/hello",
  ]) {
    b.answers = [want(url)];
    await reader.wake();
    const answer = b.posted.pop();
    assert.equal(answer.ok, false, url);
    assert.ok(answer.error.endsWith("."), url);
  }
  assert.deepEqual(b.created, []);
});

test("a page that ends up on the network is not read", async () => {
  b.arrive = (tab) =>
    Object.assign(tab, { status: "complete", url: "http://192.168.1.1/" });
  b.answers = [want()];
  await reader.wake();
  assert.equal(b.posted[0].error, R.SAY.private);
  assert.deepEqual(b.injected, []);
  assert.deepEqual(b.removed, [10]);
});

test("a page that goes on to another site is not read, with or without www", async () => {
  const lands = async (url, look) => {
    b.arrive = (tab) => Object.assign(tab, { status: "complete", url });
    if (look)
      b.look = async () => ({ url: look, title: "", page: "x", parts: 1 });
    b.answers = [want("https://www.news.example/story")];
    await reader.wake();
    return b.posted.at(-1);
  };
  const other = await lands("https://login.news.example/?next=/story");
  assert.equal(other.ok, false);
  assert.match(other.error, /login\.news\.example/);
  assert.deepEqual(b.injected, []);
  assert.equal((await lands("https://news.example/story?x=1")).ok, true);
  // Moved between the check and the reading.
  assert.equal(
    (await lands("https://news.example/", "https://evil.example/")).ok,
    false,
  );
});

test("a site under a limit is said to be so", async () => {
  b.arrive = (tab) =>
    Object.assign(tab, {
      status: "complete",
      url: HOME + "blocked.html?limit=1",
    });
  b.answers = [want()];
  await reader.wake();
  assert.equal(b.posted[0].error, R.SAY.limit);
  assert.deepEqual(b.removed, [10]);
});

test("a site's check of the browser is waited out", async () => {
  b.arrive = (tab) =>
    Object.assign(tab, { status: "complete", title: "Just a moment..." });
  const started = b.time + 20000;
  b.onSleep = () => {
    if (b.time - started > 4000) b.tabs.get(10).title = "Story";
  };
  b.answers = [want()];
  await reader.wake();
  assert.equal(b.posted[0].ok, true);
  assert.equal(b.posted[0].page.title, "Story");
});

test("a check that does not pass, and a refusal, are errors", async () => {
  b.arrive = (tab) =>
    Object.assign(tab, { status: "complete", title: "Just a moment..." });
  b.answers = [want()];
  await reader.wake();
  assert.equal(b.posted[0].error, R.SAY.checking);
  const waited = b.slept.reduce((a, ms) => a + ms, 0);
  assert.ok(waited >= 12000 && waited < 14000, String(waited));

  b.arrive = (tab) =>
    Object.assign(tab, {
      status: "complete",
      title: "Attention Required! | Cloudflare",
    });
  b.answers = [want()];
  await reader.wake();
  assert.equal(b.posted[1].error, R.SAY.refused);
  assert.equal(b.removed.length, 2);
});

test("a page still loading is read as it stands", async () => {
  b.arrive = () => {};
  b.answers = [want()];
  await reader.wake();
  assert.equal(b.posted[0].ok, true);
  assert.equal(b.injected[0].injectImmediately, true);
  assert.ok(b.slept.reduce((a, ms) => a + ms, 0) >= 20000);
});

test("the tab is closed when reading fails or hangs", async () => {
  b.look = async () => {
    throw new Error("Cannot access contents of the page");
  };
  b.answers = [want()];
  await reader.wake();
  assert.equal(b.posted[0].error, R.SAY.unreadable);

  reader = make({ deadlineMs: 20 });
  b.look = () => new Promise(() => {});
  b.answers = [want()];
  await reader.wake();
  assert.equal(b.posted[1].error, R.SAY.slow);
  assert.deepEqual(b.removed, [10, 11]);
});

test("a tab the person closed is said to be", async () => {
  b.arrive = () => {};
  b.onSleep = () => b.tabs.delete(10);
  b.answers = [want()];
  await reader.wake();
  assert.equal(b.posted[0].error, R.SAY.closed);
  assert.equal(b.session.readerTab, undefined);
});

test("a tab the person has gone to is left, with its sound", async () => {
  b.arrive = (tab) =>
    Object.assign(tab, { status: "complete", title: "Story", active: true });
  b.answers = [want()];
  await reader.wake();
  assert.equal(b.posted[0].ok, true);
  assert.deepEqual(b.removed, []);
  assert.deepEqual(b.updates.at(-1), [10, { muted: false }]);
  assert.equal(b.session.readerTab, undefined);
});

test("with no ordinary window, a minimized one is made and closed", async () => {
  b.windows.set(1, { id: 1, type: "popup", focused: true });
  b.answers = [want()];
  await reader.wake();
  assert.deepEqual(b.created, [
    { window: { url: PAGE, state: "minimized", focused: false } },
  ]);
  assert.equal(b.posted[0].ok, true);
  assert.deepEqual(b.removedWindows, [50]);
});

test("a private window is not used", async () => {
  b.windows.set(2, { id: 2, type: "normal", incognito: true });
  b.lastFocused = 2;
  b.answers = [want()];
  await reader.wake();
  assert.equal(b.created[0].tab.windowId, 1);
});

test("a tab left by a stopped worker is closed at the next start", async () => {
  const left = b.addTab({ url: PAGE, windowId: 1 });
  b.session.readerTab = { tab: left.id };
  b.local.readRefusedPages = false;
  await reader.wake();
  assert.deepEqual(b.removed, [left.id]);
  assert.equal(b.session.readerTab, undefined);
});

test("a page that fetches its words after loading is given time to", async () => {
  let looks = 0;
  const { look } = b;
  b.look = async (tab) => ({
    ...(await look(tab)),
    page: ++looks < 4 ? "[e1] link “Home”" : WORDS,
  });
  b.answers = [want()];
  await reader.wake();
  assert.equal(b.posted[0].page.page, WORDS);
  assert.equal(looks, 4);

  // One that never has more is read as it is.
  b.look = async (tab) => ({ ...(await look(tab)), page: "Closed today." });
  b.answers = [want()];
  await reader.wake();
  assert.equal(b.posted[1].page.page, "Closed today.");
});

test("an address that is a file leaves nothing in the downloads", async () => {
  b.arrive = (tab) => {
    Object.assign(tab, { status: "complete", url: "about:blank" });
    for (const heard of b.downloads) {
      heard({ id: 4, url: "https://other.example/their-own.zip" });
      heard({ id: 5, url: PAGE, finalUrl: "https://files.example/a.pdf" });
    }
  };
  b.answers = [want()];
  await reader.wake();
  assert.match(b.posted[0].error, /is a file/);
  assert.deepEqual(b.stopped, [
    ["cancel", 5],
    ["erase", 5],
  ]);
  assert.deepEqual(b.downloads, [], "nobody listens once it is read");
});

test("a PDF the browser shows is a file too", async () => {
  const { look } = b;
  b.look = async (tab) => ({ ...(await look(tab)), type: "application/pdf" });
  b.answers = [want()];
  await reader.wake();
  assert.match(b.posted[0].error, /is a file/);
});

test("a file a page starts down is stopped and the page still read", async () => {
  const { look } = b;
  b.look = async (tab) => {
    for (const heard of b.downloads) {
      heard({ id: 6, url: "https://cdn.example/x.exe", referrer: PAGE + "#a" });
    }
    return look(tab);
  };
  b.answers = [want()];
  await reader.wake();
  assert.equal(b.posted[0].ok, true);
  assert.deepEqual(b.stopped[0], ["cancel", 6]);
});

test("a say over downloads is needed only where a browser can give it", async () => {
  await reader.wake();
  assert.deepEqual(b.needed[0].permissions, ["downloads"]);
  b.ext.runtime.getManifest = () => ({});
  delete b.ext.downloads;
  b.answers = [want()];
  await reader.wake();
  assert.equal(b.needed.at(-1).permissions, undefined);
  assert.equal(b.posted[0].ok, true);
});

// ----- A vault that is not this computer's own --------------------------------

// Answers each question in its window as ask.js does, and keeps what each
// one asked.
function answering(yes) {
  const asked = [];
  let seen = 0;
  b.onSleep = () => {
    const windows = b.created.filter((c) => c.window);
    if (windows.length === seen) return;
    seen = windows.length;
    const id = new URL(windows.at(-1).window.url).searchParams.get("id");
    asked.push(reader.handlers.readerQuestion({ id }));
    void reader.handlers.readerAnswer({ id, yes });
  };
  return asked;
}

test("for a vault elsewhere a new site is asked about, once", async () => {
  b.own = false;
  const asked = answering(true);
  b.answers = [want(), want("https://www.news.example/other")];
  await reader.wake();
  assert.deepEqual(await Promise.all(asked), [
    {
      ok: true,
      site: "news.example",
      server: "The vault on another computer that Jatayu is showing",
      url: "",
    },
  ]);
  assert.deepEqual(
    b.posted.map((answer) => answer.ok),
    [true, true],
  );
  assert.deepEqual(b.local.readerSites.sites, ["news.example"]);
});

test("a no, or no answer in time, refuses the page", async () => {
  b.own = false;
  answering(false);
  b.answers = [want()];
  await reader.wake();
  assert.equal(b.posted[0].error, R.SAY.no);

  b.onSleep = () => {};
  b.slept.length = 0;
  b.answers = [want()];
  await reader.wake();
  assert.equal(b.posted[1].error, R.SAY.no);
  assert.ok(b.slept.reduce((a, ms) => a + ms, 0) < 60000);
  assert.ok(
    b.created.every((c) => c.window),
    "the page is never opened",
  );
  assert.equal(b.local.readerSites, undefined);
});

test("an address that may change something is asked about every time", async () => {
  b.own = false;
  const url = "https://news.example/unsubscribe?u=1";
  const asked = answering(true);
  b.answers = [want(url), want(url)];
  await reader.wake();
  assert.deepEqual(
    (await Promise.all(asked)).map((q) => q.url),
    [url, url],
  );
  assert.equal(b.local.readerSites, undefined);
});

test("a yes belongs to the connection it was given for", async () => {
  b.own = false;
  b.local.readerSites = { for: "another", sites: ["news.example"] };
  const asked = answering(true);
  b.answers = [want()];
  await reader.wake();
  assert.equal(asked.length, 1);
  assert.equal(
    b.local.readerSites.for,
    globalThis.JatayuProof.connectionId("t"),
  );
});

test("a notification with buttons asks where the browser has one", async () => {
  b.own = false;
  const notes = [];
  let press;
  b.ext.notifications = {
    create: async (id, options) => notes.push({ id, options }),
    clear: async (id) => notes.push({ cleared: id }),
    onButtonClicked: { addListener: (heard) => (press = heard) },
    onClicked: { addListener: () => {} },
  };
  b.onSleep = () => notes.length && press(notes[0].id, 0);
  b.answers = [want()];
  reader.listen();
  await reader.wake();
  assert.equal(notes[0].options.buttons.length, 2);
  assert.equal(notes.at(-1).cleared, notes[0].id);
  assert.equal(b.posted[0].ok, true);
  assert.ok(
    b.created.every((c) => c.tab),
    "no window is needed",
  );
});
