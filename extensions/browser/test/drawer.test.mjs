// Tests for drawer.js: what the toolbar button does, with a fake browser.
// Run with `node --test extensions/browser/test/`.

import { test } from "node:test";
import assert from "node:assert/strict";
import { createRequire } from "node:module";

const require = createRequire(import.meta.url);
require("../lib.js");
require("../pagelib.js");
const D = require("../drawer.js");

function event() {
  const listeners = [];
  return {
    addListener: (fn) => listeners.push(fn),
    fire: (...args) => listeners.map((fn) => fn(...args)),
    count: () => listeners.length,
  };
}

function fake(stored, extra) {
  const calls = [];
  const store = { ...stored };
  const ext = {
    action: {
      setPopup: async (a) => calls.push(["popup", a.popup]),
      onClicked: event(),
    },
    storage: {
      local: { get: async () => ({ ...store }) },
      onChanged: event(),
    },
    runtime: { id: "me", onConnect: event() },
    ...extra,
  };
  return { ext, calls, store };
}

const asks = { config: { can: ["heartbeats", "ask"] } };
const tick = () => new Promise((done) => setTimeout(done, 0));

test("the button opens the drawer only when asking is allowed", async () => {
  for (const [stored, popup] of [
    [asks, ""],
    [{ ...asks, button: "drawer" }, ""],
    [{ ...asks, button: "menu" }, "popup.html"],
    [{ config: { can: ["heartbeats", "clip"] } }, "popup.html"],
    [{}, "popup.html"],
    // The app here shows another computer's vault: nobody to ask.
    [
      {
        config: {
          can: ["ask"],
          remoteVault: true,
          endpoint: "http://127.0.0.1:4766",
        },
      },
      "popup.html",
    ],
    // A sharing server says the same of its vault, and does answer.
    [
      {
        config: {
          can: ["ask"],
          remoteVault: true,
          endpoint: "https://vault.example.net",
        },
      },
      "",
    ],
  ]) {
    const { ext, calls } = fake(stored);
    await D.start(ext);
    assert.deepEqual(calls, [["popup", popup]]);
  }
});

test("a copy in a folder sets that folder's menu", async (t) => {
  t.after(() => delete globalThis.location);
  globalThis.location = { pathname: "/1.0.0.13-3fa9c2d1/background.js" };
  const { ext, calls } = fake({});
  await D.start(ext);
  assert.deepEqual(calls, [["popup", "1.0.0.13-3fa9c2d1/popup.html"]]);
});

test("the click listener is there at once, and changes are followed", async () => {
  const { ext, calls, store } = fake(asks);
  const ready = D.start(ext);
  assert.equal(ext.action.onClicked.count(), 1);
  await ready;
  store.button = "menu";
  ext.storage.onChanged.fire({ button: {} }, "local");
  ext.storage.onChanged.fire({ status: {} }, "local");
  ext.storage.onChanged.fire({ button: {} }, "session");
  await tick();
  assert.deepEqual(calls, [
    ["popup", ""],
    ["popup", "popup.html"],
  ]);
});

test("Chrome opens in the click, and closes what a port says is open", () => {
  const panel = [];
  const { ext } = fake(asks, {
    sidePanel: {
      open: async (a) => panel.push(["open", a]),
      close: async (a) => panel.push(["close", a]),
    },
  });
  D.start(ext);
  const tab = { id: 3, windowId: 7 };
  ext.action.onClicked.fire(tab);
  // Nothing was awaited between the click and the call.
  assert.deepEqual(panel, [["open", { windowId: 7 }]]);

  const port = {
    name: "drawer:7",
    sender: { id: "me" },
    onDisconnect: event(),
  };
  ext.runtime.onConnect.fire(port);
  ext.action.onClicked.fire(tab);
  assert.deepEqual(panel[1], ["close", { windowId: 7 }]);
  // Another window's drawer is not this one's.
  ext.action.onClicked.fire({ id: 4, windowId: 8 });
  assert.deepEqual(panel[2], ["open", { windowId: 8 }]);

  port.onDisconnect.fire();
  ext.action.onClicked.fire(tab);
  assert.deepEqual(panel[3], ["open", { windowId: 7 }]);
});

test("a port from elsewhere is not believed", () => {
  const panel = [];
  const { ext } = fake(asks, {
    sidePanel: {
      open: async () => panel.push("open"),
      close: async () => panel.push("close"),
    },
  });
  D.start(ext);
  ext.runtime.onConnect.fire({
    name: "drawer:7",
    sender: { id: "other" },
    onDisconnect: event(),
  });
  ext.action.onClicked.fire({ id: 1, windowId: 7 });
  assert.deepEqual(panel, ["open"]);
});

test("Firefox toggles its sidebar", () => {
  const calls = [];
  const { ext } = fake(asks, {
    sidebarAction: {
      toggle: async () => calls.push("toggle"),
      open: async () => calls.push("open"),
    },
  });
  D.start(ext);
  ext.action.onClicked.fire({ id: 1, windowId: 1 });
  assert.deepEqual(calls, ["toggle"]);
});

test("without a side panel it is a window of its own", () => {
  const made = [];
  const { ext } = fake(asks);
  ext.runtime.getURL = (p) => "ext://" + p;
  ext.windows = { create: async (a) => made.push(a.url) };
  D.start(ext);
  ext.action.onClicked.fire({ id: 1, windowId: 1 });
  assert.deepEqual(made, ["ext://sidepanel.html?window=1"]);
});
