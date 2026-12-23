// Jatayu in the browser: becoming the newer version the app has put in this
// extension's folder (docs/plans/extension-updates.md). It runs in the
// background, and lends the drawer `busy`.
//
// Loaded from a folder, an extension is whatever was in the folder when the
// browser last read it, and `runtime.reload()` makes the browser read it
// again. The app changes `manifest.json` last, so a version on the disk that
// is not the one running means that the rest is there too.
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
  const READY = "updateReady"; // storage.session: `{version, name}` on offer
  const CARRIED = "carried"; // storage.local, for as long as a reload takes
  const TRIED = "updateTried"; // storage.local: the version last reloaded for
  const CONVERSATION = "conversation:"; // sidepanel.js's keys
  // Carried for longer than this, it came through a browser that was closed,
  // whose windows and tabs are not these.
  const STALE_MS = 2 * 60 * 1000;

  const locks = () => root.navigator && root.navigator.locks;

  // Run `work`, which a reload must not cut short.
  function busy(work) {
    return locks() ? locks().request(BUSY, { mode: "shared" }, work) : work();
  }

  const running = (ext) => ext.runtime.getManifest().version;

  // Only a copy loaded from a folder: any other is the browser's to update.
  async function fromFolder(ext) {
    if (!locks() || !ext.runtime.getContexts || !ext.storage.session) {
      return false;
    }
    if (!ext.management || !ext.management.getSelf) return false;
    return (await ext.management.getSelf()).installType === "development";
  }

  // The version in the folder, or null while it is the one that is running.
  async function waiting(ext) {
    let disk;
    try {
      const file = ext.runtime.getURL("manifest.json");
      disk = await (await root.fetch(file, { cache: "no-store" })).json();
    } catch (_) {
      return null; // The folder is gone, or is being changed by hand.
    }
    if (!disk || typeof disk.version !== "string") return null;
    if (disk.version === running(ext)) return null;
    return { version: disk.version, name: disk.version_name || disk.version };
  }

  // This extension's tabs, and whether any of its pages is in front.
  async function pages(ext) {
    const tabs = [];
    let front = false;
    for (const context of await ext.runtime.getContexts({})) {
      if (context.contextType === "BACKGROUND") continue;
      const tab =
        context.contextType === "TAB"
          ? await ext.tabs.get(context.tabId).catch(() => null)
          : null;
      if (tab) tabs.push(tab);
      // The drawer and the menu, and anything there is no word for yet.
      else if (context.contextType !== "TAB") front = true;
      if (tab && tab.active) front = true;
    }
    return { tabs, front };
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
      const { tabs, front } = await pages(ext);
      if (front && !asked) return false;
      await carry(ext, tabs);
      await ext.storage.local.set({ [TRIED]: next.version });
      ext.runtime.reload();
      return true;
    });
  }

  // Look for a newer version and become it, or put it on offer until that can
  // be done. On the background's tick.
  async function check(ext) {
    if (!(await fromFolder(ext))) return;
    const next = await waiting(ext);
    const { [READY]: offered } = await ext.storage.session.get(READY);
    const { [TRIED]: tried } = await ext.storage.local.get(TRIED);
    // The browser came back with the old one. Its next start reads the folder.
    if (!next || tried === next.version) {
      if (offered) await ext.storage.session.remove(READY);
      return;
    }
    if (await reload(ext, next, false)) return;
    if (!offered || offered.version !== next.version) {
      await ext.storage.session.set({ [READY]: next });
    }
  }

  // The drawer's Update button.
  async function updateNow(ext) {
    const next = (await fromFolder(ext)) && (await waiting(ext));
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
      // The window may have closed meanwhile.
      await ext.tabs.create(tab).catch(() => {});
    }
  }

  return { busy, check, updateNow, arrive, READY };
});
