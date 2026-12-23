// Jatayu in the browser: becoming the newer version the app has put in this
// extension's folder (docs/plans/extension-updates.md). It runs in the
// background, and lends the drawer `busy`.
//
// The app keeps each version in a folder of its own, beside a `manifest.json`
// that says which one is current: what is running reads its own files, whatever
// else has been put there. `runtime.reload()` makes the browser read the
// manifest again. A copy whose files lie next to the manifest (from the
// release's zip, or a checkout) is not the app's to change, and stays as it is.
//
// A reload closes the extension's own pages and empties `storage.session`, so
// it waits until none of them is in front of anybody, never comes while a
// reply runs or something is being saved (`busy`), and carries over what the
// next version needs (`arrive`).
//
// Found on `globalThis.JatayuUpdate`, and by the tests under `test/` through
// node's `require`.

(function (root, factory) {
  const lib = factory(root);
  root.JatayuUpdate = lib;
  if (typeof module === "object" && module && module.exports) {
    module.exports = lib;
  }
})(typeof globalThis !== "undefined" ? globalThis : this, function (root) {
  "use strict";

  const BUSY = "jatayu-busy"; // a Web Lock: the work shares it
  // A version is told by where its background is: `<folder>/background.js`.
  const READY = "updateReady"; // storage.session: the one on offer
  const CARRIED = "carried"; // storage.local, for as long as a reload takes
  const TRIED = "updateTried"; // storage.local: the one last reloaded for
  const CONVERSATION = "conversation:"; // sidepanel.js's keys
  // Carried for longer than this, it came through a browser that was closed,
  // whose windows and tabs are not these.
  const STALE_MS = 2 * 60 * 1000;

  const locks = () => root.navigator && root.navigator.locks;
  const own = (name) => root.JatayuPage.ownFile(name);

  // Run `work`, which a reload must not cut short.
  function busy(work) {
    return locks() ? locks().request(BUSY, { mode: "shared" }, work) : work();
  }

  const background = (manifest) =>
    manifest && manifest.background && manifest.background.service_worker;

  const running = (ext) => background(ext.runtime.getManifest());

  // Whether this copy is in the app's folder, in a browser that can say what
  // is open.
  const kept = (ext) =>
    own("") !== "" &&
    !!(locks() && ext.runtime.getContexts && ext.storage.session);

  // The version the folder has now, or null while it is the one running.
  async function waiting(ext) {
    try {
      const file = ext.runtime.getURL("manifest.json");
      const disk = await (await root.fetch(file, { cache: "no-store" })).json();
      const next = background(disk);
      return typeof next === "string" && next !== running(ext) ? next : null;
    } catch (_) {
      return null; // The folder is gone, or is being changed by hand.
    }
  }

  // Tabs with a page of this extension, asleep or not.
  async function ownTabs(ext) {
    const home = ext.runtime.getURL("");
    const tabs = await ext.tabs.query({});
    return tabs.filter((tab) => String(tab.url || "").startsWith(home));
  }

  // The same page in the version that is running.
  function here(ext, url) {
    const { pathname, search, hash } = new URL(url);
    const name = pathname.replace(/^\/([\d.]+-[\da-f]{8}\/)?/, "");
    return ext.runtime.getURL(own(name)) + search + hash;
  }

  // A tab the browser brought back, or a bookmark, can name a version that
  // has gone since.
  async function straighten(ext) {
    for (const tab of await ownTabs(ext)) {
      const url = here(ext, tab.url);
      if (url !== tab.url) await ext.tabs.update(tab.id, { url });
    }
  }

  // Whether a page of this extension is in front of somebody.
  async function inFront(ext, tabs) {
    if (tabs.some((tab) => tab.active)) return true;
    // The drawer and the menu, and anything there is no word for yet.
    return (await ext.runtime.getContexts({})).some(
      ({ contextType: type }) => type !== "BACKGROUND" && type !== "TAB",
    );
  }

  async function carry(ext, tabs) {
    const session = {};
    for (const [key, value] of Object.entries(
      await ext.storage.session.get(null),
    )) {
      if (key === "state") session[key] = value;
      // Without what was typed, which is kept off the disk.
      else if (key.startsWith(CONVERSATION) && value && value.id) {
        session[key] = { id: value.id, last: value.last };
      }
    }
    await ext.storage.local.set({
      [CARRIED]: {
        at: Date.now(),
        session,
        tabs: tabs.map(({ url, windowId, index, pinned, active }) => ({
          url,
          windowId,
          index,
          pinned,
          active,
        })),
      },
    });
  }

  // Reload for `next`; false when it is not the moment. `asked` when the
  // person pressed Update, who then expects the drawer to close.
  function reload(ext, next, asked) {
    return locks().request(BUSY, { ifAvailable: true }, async (lock) => {
      if (!lock) return false;
      const tabs = await ownTabs(ext);
      if (!asked && (await inFront(ext, tabs))) return false;
      await carry(ext, tabs);
      await ext.storage.local.set({ [TRIED]: next });
      ext.runtime.reload();
      return true;
    });
  }

  // Look for a newer version and become it, or put it on offer until that can
  // be done. On the background's tick.
  async function check(ext) {
    if (!kept(ext)) return;
    await straighten(ext).catch((e) => console.warn("update:", e));
    const next = await waiting(ext);
    const { [READY]: offered } = await ext.storage.session.get(READY);
    const { [TRIED]: tried } = await ext.storage.local.get(TRIED);
    // The browser came back with the old one. Its next start reads the folder.
    if (!next || tried === next) {
      if (offered) await ext.storage.session.remove(READY);
      return;
    }
    if (await reload(ext, next, false)) return;
    if (offered !== next) await ext.storage.session.set({ [READY]: next });
  }

  // The drawer's Update button.
  async function updateNow(ext) {
    const next = kept(ext) && (await waiting(ext));
    if (!next) throw new Error("There is no newer version any more.");
    if (!(await reload(ext, next, true))) {
      throw new Error("Jatayu is still working. Try again when it is done.");
    }
    return { ok: true };
  }

  // Take back what the last version carried. Before anything reads the runs.
  async function arrive(ext) {
    const got = await ext.storage.local.get([CARRIED, TRIED]);
    if (got[TRIED] === running(ext)) await ext.storage.local.remove(TRIED);
    const carried = got[CARRIED];
    if (!carried) return;
    await ext.storage.local.remove(CARRIED);
    const session = { ...carried.session };
    const fresh = Date.now() - carried.at < STALE_MS;
    if (!fresh) {
      for (const key of Object.keys(session)) {
        if (key.startsWith(CONVERSATION)) delete session[key];
      }
    }
    // What this start has written already is newer.
    const now = await ext.storage.session.get(null);
    for (const key of Object.keys(session)) if (key in now) delete session[key];
    await ext.storage.session.set(session);
    if (!fresh) return;
    for (const tab of carried.tabs || []) {
      const url = here(ext, tab.url);
      // The window may have closed meanwhile.
      await ext.tabs
        .create({ ...tab, url })
        .catch(() => ext.tabs.create({ url, active: false }))
        .catch(() => {});
    }
  }

  return { busy, check, updateNow, arrive, READY };
});
