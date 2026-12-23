// Tests for update.js: the reload into the version the app put in the folder,
// with a fake browser and node's own Web Locks. Run with
// `node --test extensions/browser/test/`.

import { test, beforeEach, afterEach } from "node:test";
import assert from "node:assert/strict";
import { createRequire } from "node:module";

const require = createRequire(import.meta.url);
require("../pagelib.js");
const U = require("../update.js");

const skip = globalThis.navigator?.locks ? false : "no navigator.locks";
const HOME = "chrome-extension://me/";
const OLD = "1.0.0.13-3fa9c2d1";
const NEW = "1.0.0.14-77b0e5aa";
// A version is told by where its background is.
const RUNNING = `${OLD}/background.js`;
const NEWER = `${NEW}/background.js`;

// What `manifest.json` on the disk holds: its text, or null when it is gone.
let disk;
const manifestOf = (worker, version = "1.0.0.14") => ({
  version,
  background: { service_worker: worker },
});
const manifest = (worker, version) =>
  JSON.stringify(manifestOf(worker, version));
const realFetch = globalThis.fetch;

// Where the background that is asking is, as ownFile reads it.
const at = (pathname) => (globalThis.location = { pathname });

beforeEach(() => {
  at(`/${RUNNING}`);
  disk = manifest(NEWER);
  globalThis.fetch = async (url, options) => {
    assert.equal(url, "chrome-extension://me/manifest.json");
    assert.equal(options.cache, "no-store");
    if (disk === null) throw new TypeError("Failed to fetch");
    return { json: async () => JSON.parse(disk) };
  };
});

afterEach(() => {
  delete globalThis.location;
  globalThis.fetch = realFetch;
});

// A storage area. What goes in and out is copied, as a browser does.
function area(initial) {
  const store = structuredClone(initial || {});
  const sets = [];
  return {
    store,
    sets,
    async get(keys) {
      const wanted = keys === null ? Object.keys(store) : [keys].flat();
      const got = {};
      for (const key of wanted) {
        if (key in store) got[key] = structuredClone(store[key]);
      }
      return got;
    },
    async set(what) {
      sets.push(structuredClone(what));
      Object.assign(store, structuredClone(what));
    },
    async remove(keys) {
      for (const key of [keys].flat()) delete store[key];
    },
  };
}

function fake({ local, session } = {}) {
  const seen = {
    reloads: [], // what was in `local` at each
    created: [],
    updated: [],
    contexts: [{ contextType: "BACKGROUND" }],
    tabs: [],
  };
  const ext = {
    runtime: {
      getManifest: () => manifestOf(RUNNING, "1.0.0.13"),
      getURL: (path) => HOME + path,
      getContexts: async () => seen.contexts,
      reload: () => seen.reloads.push(structuredClone(ext.storage.local.store)),
    },
    storage: { local: area(local), session: area(session) },
    tabs: {
      query: async () => structuredClone(seen.tabs),
      create: async (tab) => void seen.created.push(tab),
      update: async (id, change) => {
        seen.updated.push([id, change]);
        Object.assign(
          seen.tabs.find((tab) => tab.id === id),
          change,
        );
      },
    },
  };
  return { ext, seen };
}

const page = (id, extra) => ({
  url: `${HOME}${OLD}/options.html#${id}`,
  windowId: 7,
  index: id,
  pinned: false,
  active: false,
  ...extra,
});

function openTab(seen, id, extra) {
  seen.tabs.push({ id, title: "Jatayu", ...page(id, extra) });
}

test("the version that is running is left running", { skip }, async () => {
  // The folder says which it is, whatever the number says.
  disk = manifest(RUNNING, "1.0.0.99");
  const { ext, seen } = fake();
  await U.check(ext);
  assert.equal(seen.reloads.length, 0);
  assert.deepEqual(ext.storage.local.store, {});
  assert.deepEqual(ext.storage.session.store, {});
});

test("a newer one is reloaded for, once all is noted", { skip }, async () => {
  const { ext, seen } = fake();
  await U.check(ext);
  assert.equal(seen.reloads.length, 1);
  const [before] = seen.reloads;
  assert.equal(before.updateTried, NEWER);
  assert.deepEqual(before.carried.session, {});
  assert.deepEqual(before.carried.tabs, []);
  assert.ok(Date.now() - before.carried.at < 5000);
  assert.deepEqual(ext.storage.session.store, {});
});

test("any other folder counts, whatever its number", { skip }, async () => {
  for (const [folder, number] of [
    ["1.0.0.13-ffffffff", "1.0.0.13"],
    ["1.0.0.2-00000000", "1.0.0.2"],
  ]) {
    disk = manifest(`${folder}/background.js`, number);
    const { ext, seen } = fake();
    await U.check(ext);
    assert.equal(seen.reloads.length, 1, folder);
    assert.equal(seen.reloads[0].updateTried, `${folder}/background.js`);
  }
});

test("a manifest that cannot be read does nothing", { skip }, async () => {
  for (const text of [
    null,
    "",
    '{"background": {"service_wor',
    "{}",
    "null",
    "7",
    '{"version": "1.0.0.14"}',
    '{"background": {}}',
    '{"background": {"service_worker": 7}}',
  ]) {
    disk = text;
    const { ext, seen } = fake();
    await U.check(ext);
    assert.equal(seen.reloads.length, 0, `disk: ${text}`);
    assert.deepEqual(ext.storage.local.store, {});
    assert.deepEqual(ext.storage.session.store, {});
    await assert.rejects(U.updateNow(ext), /no newer version/);
  }
});

test("a copy that lies flat never reloads", { skip }, async () => {
  // From the zip or a checkout; and where there is no telling.
  for (const location of [{ pathname: "/background.js" }, undefined]) {
    globalThis.location = location;
    const { ext, seen } = fake({ session: { updateReady: NEWER } });
    openTab(seen, 1);
    await U.check(ext);
    await assert.rejects(U.updateNow(ext), /no newer version/);
    assert.equal(seen.reloads.length, 0);
    assert.deepEqual(seen.updated, []);
    assert.deepEqual(ext.storage.local.store, {});
    assert.deepEqual(ext.storage.session.sets, []);
  }
});

test("a browser that cannot say what is open", { skip }, async () => {
  const cases = {
    "no getContexts": fake(),
    "no session storage": fake(),
  };
  delete cases["no getContexts"].ext.runtime.getContexts;
  delete cases["no session storage"].ext.storage.session;
  for (const [name, { ext, seen }] of Object.entries(cases)) {
    await U.check(ext);
    await assert.rejects(U.updateNow(ext), /no newer version/, name);
    assert.equal(seen.reloads.length, 0, name);
    assert.deepEqual(ext.storage.local.store, {}, name);
    assert.deepEqual(ext.storage.session?.store ?? {}, {}, name);
  }
});

test("a page in front is waited for, and offered", { skip }, async () => {
  const inFront = {
    drawer: (seen) => seen.contexts.push({ contextType: "SIDE_PANEL" }),
    menu: (seen) => seen.contexts.push({ contextType: "POPUP" }),
    "active tab": (seen) => openTab(seen, 1, { active: true }),
    "something new": (seen) => seen.contexts.push({ contextType: "NEWKIND" }),
  };
  for (const [name, open] of Object.entries(inFront)) {
    const { ext, seen } = fake();
    open(seen);
    await U.check(ext);
    await U.check(ext);
    assert.equal(seen.reloads.length, 0, name);
    assert.deepEqual(ext.storage.session.sets, [{ updateReady: NEWER }], name);
    assert.deepEqual(ext.storage.local.store, {}, name);

    seen.contexts = [{ contextType: "BACKGROUND" }];
    seen.tabs = [];
    await U.check(ext);
    assert.equal(seen.reloads.length, 1, name);
  }
});

test("a newer offer replaces the one before", { skip }, async () => {
  const { ext, seen } = fake();
  seen.contexts.push({ contextType: "SIDE_PANEL" });
  await U.check(ext);
  disk = manifest("1.0.0.15-1/background.js");
  await U.check(ext);
  assert.equal(
    ext.storage.session.store.updateReady,
    "1.0.0.15-1/background.js",
  );
});

test("a tab in the background is carried over", { skip }, async () => {
  const { ext, seen } = fake();
  openTab(seen, 1);
  // Asleep, so that no context speaks for it.
  openTab(seen, 2, { pinned: true, discarded: true });
  // Not this extension's.
  seen.tabs.push(
    { id: 3, url: "https://shop.example/", active: true },
    { id: 4, url: "chrome-extension://other/a.html", active: true },
    { id: 5, active: true },
  );
  seen.contexts.push({ contextType: "TAB", tabId: 1 });
  await U.check(ext);
  assert.equal(seen.reloads.length, 1);
  assert.deepEqual(seen.reloads[0].carried.tabs, [
    page(1),
    page(2, { pinned: true }),
  ]);
});

// Work that goes on until the test says how it ends.
function working() {
  let finish, fail, started;
  const begun = new Promise((resolve) => (started = resolve));
  const done = U.busy(
    () =>
      new Promise((resolve, reject) => {
        finish = resolve;
        fail = reject;
        started();
      }),
  );
  return { begun, done, finish: (v) => finish(v), fail: (e) => fail(e) };
}

test("work under way is not cut short", { skip }, async () => {
  const { ext, seen } = fake();
  const one = working();
  const two = working();
  // Both at once: the lock is shared.
  await Promise.all([one.begun, two.begun]);

  await U.check(ext);
  await assert.rejects(U.updateNow(ext), /still working/);
  assert.equal(seen.reloads.length, 0);
  assert.deepEqual(ext.storage.local.store, {});
  assert.deepEqual(ext.storage.session.store, { updateReady: NEWER });

  one.finish("saved");
  assert.equal(await one.done, "saved");
  await U.check(ext);
  assert.equal(seen.reloads.length, 0);

  two.fail(new Error("the app said no"));
  await assert.rejects(two.done, /the app said no/);
  await U.check(ext);
  assert.equal(seen.reloads.length, 1);
});

test("Update reloads with the drawer open", { skip }, async () => {
  const { ext, seen } = fake({ session: { updateReady: NEWER } });
  seen.contexts.push({ contextType: "SIDE_PANEL" });
  openTab(seen, 1, { active: true });
  assert.deepEqual(await U.updateNow(ext), { ok: true });
  assert.equal(seen.reloads.length, 1);
  assert.equal(seen.reloads[0].updateTried, NEWER);
  assert.equal(seen.reloads[0].carried.tabs.length, 1);
});

test("Update says so when there is nothing newer", { skip }, async () => {
  disk = manifest(RUNNING);
  const { ext, seen } = fake();
  await assert.rejects(U.updateNow(ext), /no newer version/);
  assert.equal(seen.reloads.length, 0);
});

test("a version is tried once", { skip }, async () => {
  const { ext, seen } = fake({
    local: { updateTried: NEWER },
    session: { updateReady: NEWER, state: 1 },
  });
  await U.check(ext);
  assert.equal(seen.reloads.length, 0);
  assert.deepEqual(ext.storage.session.store, { state: 1 });
  // The one after it has its own turn.
  disk = manifest("1.0.0.15-1/background.js");
  await U.check(ext);
  assert.equal(seen.reloads.length, 1);
});

test("an offer is taken away with the newer version", { skip }, async () => {
  disk = manifest(RUNNING);
  const { ext } = fake({ session: { updateReady: NEWER } });
  await U.check(ext);
  assert.deepEqual(ext.storage.session.store, {});
});

const state = { runs: [{ site: "shop.example", seconds: 40 }], sent: null };

test("what is carried leaves out what was typed", { skip }, async () => {
  const { ext, seen } = fake({
    session: {
      state,
      "conversation:7": { id: "c1", said: ["a secret"], last: 4 },
      "conversation:window": { id: "c2", said: [], last: 0 },
      "conversation:8": { id: null, said: ["not sent yet"], last: 0 },
      live: { tab: 1 },
      updateReady: NEWER,
    },
  });
  await U.check(ext);
  assert.deepEqual(seen.reloads[0].carried.session, {
    state,
    "conversation:7": { id: "c1", last: 4 },
    "conversation:window": { id: "c2", last: 0 },
  });
  assert.doesNotMatch(JSON.stringify(seen.reloads[0]), /secret|not sent/);
});

// What the version before left, `age` ago.
const left = (age) => ({
  carried: {
    at: Date.now() - age,
    session: { state, "conversation:7": { id: "c1", last: 4 } },
    tabs: [page(1), page(2)],
  },
});

test("arriving puts back what was carried", { skip }, async () => {
  // The old version carries, and the new one arrives.
  const before = fake({
    session: { state, "conversation:7": { id: "c1", said: ["x"], last: 4 } },
  });
  openTab(before.seen, 1);
  await U.check(before.ext);
  const { ext, seen } = fake({ local: before.seen.reloads[0] });
  at(`/${NEWER}`);
  ext.runtime.getManifest = () => manifestOf(NEWER);
  await U.arrive(ext);
  assert.deepEqual(ext.storage.session.store, {
    state,
    "conversation:7": { id: "c1", last: 4 },
  });
  assert.deepEqual(seen.created, [
    { ...page(1), url: `${HOME}${NEW}/options.html#1` },
  ]);
  assert.deepEqual(ext.storage.local.store, {});
});

// The same tab, in the version these fakes run.
const running = (tab) => ({ ...tab, url: tab.url.replace(OLD, NEW) });
const asNew = () => at(`/${NEWER}`);

test("tabs come back in the running version's folder", { skip }, async () => {
  asNew();
  const query = "?url=https%3A%2F%2Fa.example%2Fx%2Fy&why=limit#top";
  const urls = [
    `${HOME}${OLD}/blocked.html${query}`,
    // From when the files lay flat.
    `${HOME}options.html`,
  ];
  const { ext, seen } = fake({
    local: {
      carried: {
        at: Date.now(),
        session: {},
        tabs: urls.map((url) => ({ ...page(1), url })),
      },
    },
  });
  await U.arrive(ext);
  assert.deepEqual(
    seen.created.map((tab) => tab.url),
    [`${HOME}${NEW}/blocked.html${query}`, `${HOME}${NEW}/options.html`],
  );
});

test("what this start wrote is not written over", { skip }, async () => {
  const { ext } = fake({ local: left(0), session: { state: "newer" } });
  await U.arrive(ext);
  assert.deepEqual(ext.storage.session.store, {
    state: "newer",
    "conversation:7": { id: "c1", last: 4 },
  });
});

test("a tab whose window has gone opens elsewhere", { skip }, async () => {
  const { ext, seen } = fake({ local: left(0) });
  const create = ext.tabs.create;
  ext.tabs.create = async (tab) => {
    if (tab.windowId !== undefined && tab.index === 1) {
      throw new Error("No window with id: 7.");
    }
    return create(tab);
  };
  await U.arrive(ext);
  const url = page(1).url;
  assert.deepEqual(seen.created, [{ url, active: false }, page(2)]);
  assert.ok(!("carried" in ext.storage.local.store));
});

test("a tab that cannot be opened stops nothing", { skip }, async () => {
  const { ext, seen } = fake({ local: left(0) });
  const create = ext.tabs.create;
  ext.tabs.create = async (tab) => {
    if (tab.url.endsWith("#1")) throw new Error("No.");
    return create(tab);
  };
  await U.arrive(ext);
  assert.deepEqual(seen.created, [page(2)]);
  assert.ok(!("carried" in ext.storage.local.store));
});

test("tried is forgotten only by the version it names", { skip }, async () => {
  for (const [updateTried, kept] of [
    [RUNNING, {}],
    [NEWER, { updateTried: NEWER }],
  ]) {
    const { ext } = fake({ local: { ...left(0), updateTried } });
    await U.arrive(ext);
    assert.deepEqual(ext.storage.local.store, kept);
  }
});

test("carried too long, only the counts come back", { skip }, async () => {
  const { ext, seen } = fake({ local: left(2 * 60 * 1000 + 1000) });
  await U.arrive(ext);
  assert.deepEqual(ext.storage.session.store, { state });
  assert.deepEqual(seen.created, []);
  assert.deepEqual(ext.storage.local.store, {});
});

test("an ordinary start takes nothing back", { skip }, async () => {
  const { ext, seen } = fake({ local: { config: { token: "t" } } });
  await U.arrive(ext);
  assert.deepEqual(ext.storage.local.store, { config: { token: "t" } });
  assert.deepEqual(ext.storage.session.sets, []);
  assert.deepEqual(seen.created, []);
});

test("a tab naming another folder is put right", { skip }, async () => {
  disk = manifest(RUNNING);
  const { ext, seen } = fake();
  openTab(seen, 1, { url: `${HOME}1.0.0.12-0123abcd/blocked.html?why=a#b` });
  openTab(seen, 2);
  openTab(seen, 3, { url: `${HOME}options.html`, discarded: true });
  openTab(seen, 6, { url: `${HOME}${OLD}/icons/icon.png` });
  seen.tabs.push({ id: 4, url: "https://shop.example/options.html" });
  seen.tabs.push({ id: 5, url: "chrome-extension://other/1/options.html" });
  await U.check(ext);
  assert.deepEqual(seen.updated, [
    [1, { url: `${HOME}${OLD}/blocked.html?why=a#b` }],
    [3, { url: `${HOME}${OLD}/options.html` }],
  ]);
  await U.check(ext);
  assert.equal(seen.updated.length, 2);
  assert.equal(seen.reloads.length, 0);
});

test("a tab that will not be put right", { skip }, async (t) => {
  t.mock.method(console, "warn", () => {});
  const { ext, seen } = fake();
  openTab(seen, 1, { url: `${HOME}options.html` });
  ext.tabs.update = async () => {
    throw new Error("Tabs cannot be edited right now.");
  };
  await U.check(ext);
  assert.equal(seen.reloads.length, 1);
});

test("without Web Locks it keeps quiet", async () => {
  const real = Object.getOwnPropertyDescriptor(globalThis, "navigator");
  Object.defineProperty(globalThis, "navigator", {
    configurable: true,
    value: {},
  });
  try {
    const { ext, seen } = fake();
    assert.equal(await U.busy(async () => "done"), "done");
    await assert.rejects(
      U.busy(async () => Promise.reject(new Error("no"))),
      /^Error: no$/,
    );
    await U.check(ext);
    await assert.rejects(U.updateNow(ext), /no newer version/);
    assert.equal(seen.reloads.length, 0);
    assert.deepEqual(ext.storage.session.store, {});
  } finally {
    Object.defineProperty(globalThis, "navigator", real);
  }
});
