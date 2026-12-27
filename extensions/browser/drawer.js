// Jatayu in the browser: what the toolbar button does. It runs in the
// background.
//
// When this connection may ask the assistant, pressing the button opens the
// drawer beside the page; otherwise, or when Options says so, it opens the
// little menu (popup.html). The browser decides between the two by whether a
// popup is set: with none, the press arrives here as `action.onClicked`.
//
// `onClicked` rather than Chrome's `openPanelOnActionClick`, because a press
// that arrives here also grants `activeTab`: the drawer can read the page the
// button was pressed on without asking for more. The other would open the
// panel and give nothing.
//
// Found on `globalThis.JatayuDrawer`, and by the tests under `test/` through
// node's `require`. `JatayuPage` is looked up when the button is pressed.

(function (root, factory) {
  const lib = factory(root);
  root.JatayuDrawer = lib;
  if (typeof module === "object" && module && module.exports) {
    module.exports = lib;
  }
})(typeof globalThis !== "undefined" ? globalThis : this, function (root) {
  "use strict";

  const PORT = /^drawer:(\d+)$/;

  function opensDrawer(config, button) {
    return (
      !!config &&
      Array.isArray(config.can) &&
      config.can.includes("ask") &&
      !askElsewhere(config) &&
      button !== "menu"
    );
  }

  // The app on this computer is showing another computer's vault, so it has
  // nobody to ask: the drawer would only fail. A sharing server says the
  // same of its vault and does answer, which is why loopback counts.
  function askElsewhere(config) {
    return (
      config.remoteVault === true &&
      root.ScreenTimeLib.isLoopback(config.endpoint)
    );
  }

  // Adds the listeners, which must happen in the background's first run, and
  // sets the button. Answers the promise of that first setting.
  function start(ext) {
    // The windows whose drawer is open, as their ports say.
    const open = new Map();
    let applying = Promise.resolve();

    async function set() {
      const got = await ext.storage.local.get(["config", "button"]);
      const drawer = opensDrawer(got.config, got.button);
      const menu = root.JatayuPage.ownFile("popup.html");
      await ext.action.setPopup({ popup: drawer ? "" : menu });
    }

    // One at a time, so that the last change is the one that stands.
    function apply() {
      applying = applying.then(set).catch((e) => console.warn("button:", e));
      return applying;
    }

    function complain(e) {
      console.warn("button:", e);
    }

    // Nothing is awaited before the browser is asked: it opens a panel only
    // while the press is still the person's.
    function pressed(tab) {
      const windowId = tab ? tab.windowId : undefined;
      const openIt = () =>
        root.JatayuPage.openAssistant(ext, {
          windowId,
          tabId: tab ? tab.id : undefined,
        }).catch(complain);
      // Firefox closes it with the same call.
      if (ext.sidebarAction && ext.sidebarAction.toggle) {
        Promise.resolve(ext.sidebarAction.toggle()).catch(complain);
        return;
      }
      if (ext.sidePanel && ext.sidePanel.close && open.get(windowId)) {
        Promise.resolve(ext.sidePanel.close({ windowId })).catch(complain);
        return;
      }
      void openIt();
    }

    ext.action.onClicked.addListener(pressed);

    if (ext.runtime.onConnect) {
      ext.runtime.onConnect.addListener((port) => {
        const match = PORT.exec(port.name || "");
        const sender = port.sender;
        if (!match || (sender && sender.id && sender.id !== ext.runtime.id)) {
          return;
        }
        const windowId = Number(match[1]);
        open.set(windowId, (open.get(windowId) || 0) + 1);
        port.onDisconnect.addListener(() => {
          const left = (open.get(windowId) || 1) - 1;
          if (left > 0) open.set(windowId, left);
          else open.delete(windowId);
        });
      });
    }

    ext.storage.onChanged.addListener((changes, area) => {
      if (area === "local" && (changes.config || changes.button)) void apply();
    });

    return apply();
  }

  return { start };
});
