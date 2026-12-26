// Jatayu in the browser: reading a page the app asks for, because the site
// refused Jatayu's own request and the person said it may be read here.
//
// The background holds one request open (`POST /v1/extension/wanted`). When
// an address comes back it is opened in a background tab, muted, read once
// with the page agent, and the tab is closed. Nothing is clicked, typed or
// scrolled, and nothing is disguised: it is the person's own browser, and the
// page sees them as it would if they had opened it.
//
// The loop runs only while all of this holds: there is a connection, the app
// says it can ask (`"read"` in `can`), the person has turned on the switch in
// Options, and the browser lets the extension into every site.
//
// Asking the person about each site is the app's job, before it asks here,
// when the app is this computer's own and shows its own vault. For any other
// connection this browser asks too, the first time for each site, and keeps
// the sites they said yes to: a notification with two buttons where the
// browser has them, else a small window (ask.html).
//
// Chrome stops a service worker that has made no extension call for thirty
// seconds, so there is one before every round, the waiting on a page is done
// by asking about its tab, and the background's tick starts the loop again if
// it has died.
//
// Uses `globalThis.JatayuBackground` (the config and the call), `ScreenTimeLib`
// (lib.js: what the browser must allow), `JatayuAct` (actlib.js: where an
// address leads), `JatayuPage` (our own files), `JatayuProof` (which connection
// this is) and `JatayuUpdate` (no reload while a page is open). Found on
// `globalThis.JatayuReader`, and by the tests through node's `require`.

(function (root, factory) {
  const lib = factory(root);
  root.JatayuReader = lib;
  if (typeof module === "object" && module && module.exports) {
    module.exports = lib;
  }
})(typeof globalThis !== "undefined" ? globalThis : this, function (root) {
  "use strict";

  const SWITCH = "readRefusedPages"; // storage.local, off unless true
  const HELD = "readerTab"; // storage.session: {tab, window} we opened
  const REFUSED = "readerRefused"; // storage.session: when the app said no
  // storage.local: {for: a connection's id, sites}, the yeses given here.
  const AGREED = "readerSites";
  // The app gives a page sixty seconds, so a no reaches it inside them.
  const ASK_MS = 50 * 1000;
  const ASK_POLL_MS = 500;

  // The app answers after twenty seconds with nothing wanted.
  const WANTED_MS = 35 * 1000;
  const QUICK_MS = 1000;
  const PAUSE_MS = 5 * 1000;
  const POLL_MS = 200;
  const LOAD_MS = 20 * 1000;
  const SETTLE_MS = 500;
  const CHECK_MS = 12 * 1000;
  // A page with less on it than this may still be fetching its words, and is
  // looked at again for a while.
  const SHORT_CHARS = 200;
  const DRAW_MS = 8 * 1000;
  const AGAIN_MS = 1000;
  // The app gives a page sixty seconds. A page that hangs the reading is
  // given up, and its tab closed, inside that.
  const DEADLINE_MS = 45 * 1000;
  // What tabs.js reads at a time.
  const LOOK_CHARS = 30000;

  // Titles of a site's own check of the browser, which passes by itself. A
  // refusal is not one of these: nothing comes after it.
  const CHECKING = [
    /^just a moment(\.\.\.|…)?$/i,
    /^one moment, please(\.\.\.|…)?$/i,
    /^please hold a moment(\.\.\.|…)?$/i,
    /^checking your browser\b/i,
  ];
  const REFUSAL = /^attention required! \| cloudflare$/i;

  const SAY = {
    notWeb: "That isn’t a web address.",
    password: "An address with a user name or password in it isn’t opened.",
    private:
      "That address is on this computer or your own network, so it wasn’t opened.",
    own: "That address is Jatayu’s own, so it wasn’t opened.",
    off: "Reading pages is off in this browser.",
    noTab: "The browser couldn’t open a tab for the page.",
    closed: "The tab was closed before the page was read.",
    noLoad: "The page didn’t load.",
    file: "That address is a file, not a page, so it wasn’t read.",
    limit: "Your website limit is on for this site, so it wasn’t opened.",
    checking: "The site is still checking the browser, so it wasn’t read.",
    refused: "The site refused to show this page.",
    slow: "The page took too long to read.",
    unreadable: "The browser couldn’t read this page.",
    no: "They didn’t allow their browser to open that page, so it wasn’t read.",
  };

  function fail(message) {
    const error = new Error(message);
    error.plain = true;
    return error;
  }

  const checking = (title) =>
    CHECKING.some((pattern) => pattern.test(String(title || "").trim()));

  // Why `url` is not opened or read, or "". The same judgement of where an
  // address leads as acting in a page makes (actlib.js `landed`), with
  // nothing the person typed to excuse one on their own network.
  function barred(url, endpoint) {
    let u;
    try {
      u = new URL(url);
    } catch (_) {
      return SAY.notWeb;
    }
    if (u.protocol !== "http:" && u.protocol !== "https:") return SAY.notWeb;
    if (u.username || u.password) return SAY.password;
    const where = root.JatayuAct.landed(u.href, { endpoint });
    if (where === "own") return SAY.own;
    return where ? SAY.private : "";
  }

  // The site an address is on, as the person was asked about it.
  function siteOf(url) {
    return new URL(url).hostname
      .toLowerCase()
      .replace(/\.$/, "")
      .replace(/^www\./, "");
  }

  // Why a page asked for at `asked` and found at `url` is not read, or "":
  // the person said yes to one site, and it sent the tab to another.
  function strayed(asked, url) {
    const site = siteOf(url);
    if (site === siteOf(asked)) return "";
    return `The page went on to ${site}, which you weren’t asked about.`;
  }

  function create(env) {
    const options = env || {};
    const B = () => root.JatayuBackground;
    const ext = () => options.ext || B().ext;
    const now = options.now || (() => Date.now());
    const sleep =
      options.sleep || ((ms) => new Promise((done) => setTimeout(done, ms)));
    const deadlineMs = options.deadlineMs || DEADLINE_MS;

    let running = null;
    let swept = null;
    // The question put to the person now, and how many there have been.
    let question = null;
    let questions = 0;

    // ----- Whether to ask at all ------------------------------------------

    // The connection to ask with, or null when any condition fails.
    async function ready() {
      const config = await B().getConfig();
      if (!config || !(config.can || []).includes("read")) return null;
      const local = await ext().storage.local.get(SWITCH);
      if (local[SWITCH] !== true) return null;
      const needs = root.ScreenTimeLib.readNeeds(ext());
      if (!(await ext().permissions.contains(needs))) return null;
      const status = await B().getStatus();
      if (status.revoked) return null;
      // Refused since the last hello: wait for one that says "read" again.
      const session = await ext().storage.session.get(REFUSED);
      if (session[REFUSED] && !(status.helloAt > session[REFUSED])) return null;
      return config;
    }

    // ----- Asking here ----------------------------------------------------

    function answered(id, yes) {
      if (question && question.id === id && question.yes === undefined) {
        question.yes = yes === true;
      }
    }

    // A notification with the two answers; false where the browser has none,
    // or has them turned off.
    async function notify(asked) {
      const api = ext().notifications;
      if (!api) return false;
      try {
        if (
          api.getPermissionLevel &&
          (await api.getPermissionLevel()) !== "granted"
        ) {
          return false;
        }
        const icon = root.JatayuPage.ownFile("icons/icon-128.png");
        await api.create(asked.id, {
          type: "basic",
          iconUrl: ext().runtime.getURL(icon),
          title: `Read ${asked.site} for Jatayu?`,
          message:
            `${asked.server} wants to open a page on ${asked.site} in this ` +
            "browser, signed in as you, and read it." +
            (asked.url
              ? ` The address may change something: ${asked.url}`
              : ""),
          buttons: [{ title: "Allow" }, { title: "Don’t allow" }],
          requireInteraction: true,
        });
        asked.note = true;
        return true;
      } catch (_) {
        return false; // A browser whose notifications take no buttons.
      }
    }

    // The same question in a small window of its own.
    async function openQuestion(asked) {
      if (asked.window !== undefined) return;
      const page = ext().runtime.getURL(root.JatayuPage.ownFile("ask.html"));
      const wanted = {
        url: `${page}?id=${encodeURIComponent(asked.id)}`,
        type: "popup",
        width: 420,
        height: 360,
      };
      let made;
      try {
        made = await ext().windows.create({ ...wanted, focused: true });
      } catch (_) {
        // Firefox does not take `focused`.
        made = await ext().windows.create(wanted);
      }
      asked.window = made.id;
    }

    async function takeDown(asked) {
      try {
        if (asked.note) await ext().notifications.clear(asked.id);
      } catch (_) {
        // Gone already.
      }
      try {
        if (asked.window !== undefined) {
          await ext().windows.remove(asked.window);
        }
      } catch (_) {
        // Closed already.
      }
    }

    // True for a yes within ASK_MS.
    async function askHere(config, url, site, acting) {
      const server = root.ScreenTimeLib.isLoopback(config.endpoint)
        ? "The vault on another computer that Jatayu is showing"
        : new URL(config.endpoint).host;
      questions += 1;
      const asked = {
        id: `jatayu-read-${now()}-${questions}`,
        site,
        server,
        url: acting ? url : "",
        yes: undefined,
      };
      question = asked;
      try {
        if (!(await notify(asked))) await openQuestion(asked);
        const end = now() + ASK_MS;
        while (asked.yes === undefined && now() < end) {
          try {
            await ext().runtime.getPlatformInfo();
          } catch (_) {
            // Only there to keep the worker awake.
          }
          await sleep(ASK_POLL_MS);
        }
        return asked.yes === true;
      } finally {
        question = null;
        await takeDown(asked);
      }
    }

    // Throws unless `url` may be opened for this connection. This computer's
    // own app has asked the person already. For any other vault the sites
    // they agreed to are kept here, a new one is asked about, and an address
    // that may change something is asked about every time.
    async function agreed(config, url) {
      const why = barred(url, config.endpoint);
      if (why) throw fail(why);
      if (await B().ownVault(config)) return;
      const site = siteOf(url);
      const connection = root.JatayuProof.connectionId(config.token);
      const sites = async () => {
        const kept = (await ext().storage.local.get(AGREED))[AGREED];
        return kept && kept.for === connection ? kept.sites : [];
      };
      const acting = root.JatayuAct.actsAddress(url);
      if (!acting && (await sites()).includes(site)) return;
      if (!(await askHere(config, url, site, acting))) throw fail(SAY.no);
      // A yes to an address that changes something is for that one time.
      if (acting) return;
      const kept = await sites();
      await ext().storage.local.set({
        [AGREED]: { for: connection, sites: [...kept, site] },
      });
    }

    // What ask.html asks of the background, and tells it.
    const handlers = {
      async readerQuestion(msg) {
        if (!question || question.id !== msg.id) {
          return { ok: false, error: "That question has passed." };
        }
        const { site, server, url } = question;
        return { ok: true, site, server, url };
      },
      async readerAnswer(msg) {
        answered(msg.id, msg.yes);
        return { ok: true };
      },
    };

    // ----- The tab --------------------------------------------------------

    // The ordinary window used last, or null when there is none.
    async function usualWindow() {
      const usual = (w) => !!w && w.type === "normal" && !w.incognito;
      try {
        const last = await ext().windows.getLastFocused({
          windowTypes: ["normal"],
        });
        if (usual(last)) return last;
      } catch (_) {
        // No window, or a browser that does not take the filter.
      }
      const all = (await ext().windows.getAll()).filter(usual);
      return all.find((w) => w.state !== "minimized") || all[0] || null;
    }

    // Open `url` out of the person's way. What is opened is written down
    // first thing, so a worker stopped halfway still closes it.
    async function open(url) {
      let held;
      try {
        const win = await usualWindow();
        if (win) {
          const tab = await ext().tabs.create({
            url,
            active: false,
            windowId: win.id,
          });
          held = { tab: tab.id };
        } else {
          const wanted = { url, state: "minimized" };
          let made;
          try {
            made = await ext().windows.create({ ...wanted, focused: false });
          } catch (_) {
            // Firefox does not take `focused`.
            made = await ext().windows.create(wanted);
          }
          const tabs =
            made.tabs || (await ext().tabs.query({ windowId: made.id }));
          held = { tab: tabs[0].id, window: made.id };
        }
      } catch (_) {
        throw fail(SAY.noTab);
      }
      await ext().storage.session.set({ [HELD]: held });
      try {
        await ext().tabs.update(held.tab, { muted: true });
      } catch (_) {
        // Gone already, or a browser that cannot mute.
      }
      return held;
    }

    // Close what was opened, unless the person has gone to it: then it is
    // theirs, with its sound back.
    async function close(held) {
      try {
        const tab = await ext().tabs.get(held.tab);
        let theirs = false;
        if (tab.active) {
          theirs = !!(await ext().windows.get(tab.windowId)).focused;
        }
        if (theirs) {
          await ext().tabs.update(held.tab, { muted: false });
        } else {
          let alone = false;
          if (held.window !== undefined) {
            const tabs = await ext().tabs.query({ windowId: held.window });
            alone = tabs.length === 1 && tabs[0].id === held.tab;
          }
          if (alone) await ext().windows.remove(held.window);
          else await ext().tabs.remove(held.tab);
        }
      } catch (_) {
        // Closed already.
      }
      await ext().storage.session.remove(HELD);
    }

    // A tab a stopped worker left open.
    async function closeLeftover() {
      const got = await ext().storage.session.get(HELD);
      if (got[HELD]) await close(got[HELD]);
    }

    // ----- Files ----------------------------------------------------------

    // An address may turn out to be a file, and a page may start one down.
    // While a page is read, what it or its address sends to the person's
    // downloads is stopped and taken off the list again. Only what comes from
    // the very page: they may be downloading something themselves.
    function guardDownloads(url) {
      const api = ext().downloads;
      const pages = new Set();
      const bare = (address) => String(address || "").split("#")[0];
      const from = (address) => pages.add(bare(address));
      from(url);
      let met = false;
      const discard = async (id) => {
        for (const step of [
          () => api.cancel(id),
          // Refused for one that was stopped in time.
          () => api.removeFile(id),
          () => api.erase({ id }),
        ]) {
          try {
            await step();
          } catch (_) {
            // Gone already.
          }
        }
      };
      const onCreated = (item) => {
        const whence = [item.url, item.finalUrl, item.referrer];
        if (!whence.some((address) => pages.has(bare(address)))) return;
        met = true;
        void discard(item.id);
      };
      // Safari has no such list, and asks the person before each site's first.
      const can = !!(api && api.onCreated);
      if (can) api.onCreated.addListener(onCreated);
      return {
        from,
        met: () => met,
        stop: () => can && api.onCreated.removeListener(onCreated),
      };
    }

    // ----- Reading --------------------------------------------------------

    async function getTab(id) {
      try {
        const tab = await ext().tabs.get(id);
        if (tab) return tab;
      } catch (_) {
        // Gone.
      }
      throw fail(SAY.closed);
    }

    // Firefox calls a tab complete while it still shows the blank page it
    // starts on.
    const loaded = (tab) =>
      tab.status === "complete" && !!tab.url && tab.url !== "about:blank";

    // Wait for the page, and for a site's check of the browser to pass. The
    // asking about the tab is also what keeps the worker alive meanwhile.
    async function settle(id, files) {
      const until = async (ms, done) => {
        const end = now() + ms;
        let tab = await getTab(id);
        while (!done(tab) && now() < end) {
          await sleep(POLL_MS);
          tab = await getTab(id);
        }
        return tab;
      };
      await until(LOAD_MS, (tab) => loaded(tab) || files.met());
      await sleep(SETTLE_MS);
      let tab = await getTab(id);
      if (checking(tab.title)) {
        tab = await until(CHECK_MS, (t) => loaded(t) && !checking(t.title));
        if (checking(tab.title)) throw fail(SAY.checking);
        await sleep(SETTLE_MS);
        tab = await getTab(id);
      }
      return tab;
    }

    // Throws unless what is in the tab, opened for `asked`, may be read.
    function mayRead(tab, asked, endpoint) {
      const url = tab.url || "";
      const ours = ext().runtime.getURL("");
      if (url.startsWith(ours)) {
        // The limits send a blocked site to their own page (enforce.js).
        throw fail(url.includes("blocked.html") ? SAY.limit : SAY.noLoad);
      }
      if (!/^https?:/i.test(url)) throw fail(SAY.noLoad);
      const why = barred(url, endpoint) || strayed(asked, url);
      if (why) throw fail(why);
    }

    async function read(id, asked, endpoint, files) {
      let tab = await settle(id, files);
      mayRead(tab, asked, endpoint);
      files.from(tab.url);
      if (REFUSAL.test(String(tab.title || "").trim())) throw fail(SAY.refused);
      const until = now() + DRAW_MS;
      for (;;) {
        const seen = await look(tab);
        // It may have moved since it was checked: both are checked again.
        tab = await getTab(id);
        mayRead(tab, asked, endpoint);
        mayRead({ url: seen.url }, asked, endpoint);
        const page = seen.page || "";
        if (page.trim().length >= SHORT_CHARS || now() >= until) {
          return {
            url: tab.url,
            title: seen.title || tab.title || "",
            page,
            truncated: seen.parts > 1,
          };
        }
        await sleep(AGAIN_MS);
        tab = await getTab(id);
        mayRead(tab, asked, endpoint);
      }
    }

    // What the page agent sees in the tab now.
    async function look(tab) {
      const { ownFile } = root.JatayuPage;
      // A page still loading after all that is read as it stands: without
      // this the browser would wait for it to finish.
      const at = loaded(tab) ? {} : { injectImmediately: true };
      const run = async (details) => {
        const results = await ext().scripting.executeScript({
          target: { tabId: tab.id },
          ...at,
          ...details,
        });
        const first = results && results[0];
        if (first && first.error) throw new Error(String(first.error));
        return first && first.result;
      };
      let seen;
      try {
        await run({ files: ["actlib.js", "pageagent.js"].map(ownFile) });
        seen = await run({
          func: (max) => ({
            ...globalThis.JatayuAgent.look({ part: 1, max }),
            type: document.contentType,
          }),
          args: [LOOK_CHARS],
        });
      } catch (error) {
        await getTab(tab.id);
        const broken = /showing error page/i.test(
          String(error && error.message),
        );
        throw fail(broken ? SAY.noLoad : SAY.unreadable);
      }
      if (!seen) throw fail(SAY.unreadable);
      // A PDF or a picture, which the browser shows and nobody can look at.
      if (!/^(text\/|$)|xml$/.test(seen.type || "")) throw fail(SAY.file);
      return seen;
    }

    async function readPage(url, endpoint) {
      const why = barred(url, endpoint);
      if (why) throw fail(why);
      const files = guardDownloads(url);
      let held;
      let timer;
      try {
        held = await open(url);
        return await Promise.race([
          read(held.tab, url, endpoint, files),
          new Promise((_, reject) => {
            timer = setTimeout(() => reject(fail(SAY.slow)), deadlineMs);
          }),
        ]);
      } catch (error) {
        // A browser leaves such a tab empty, or closes it.
        throw files.met() ? fail(SAY.file) : error;
      } finally {
        clearTimeout(timer);
        files.stop();
        if (held) await close(held);
      }
    }

    // Read what was asked for and say how it went.
    async function serve(config, wanted) {
      const answer = { id: wanted.id };
      try {
        // The switch may have gone off while the request was waiting.
        if (!(await ready())) throw fail(SAY.off);
        await agreed(config, wanted.url);
        // And again after a question, as may the connection.
        const still = await ready();
        if (!still || still.token !== config.token) throw fail(SAY.off);
        answer.page = await readPage(wanted.url, config.endpoint);
        answer.ok = true;
      } catch (error) {
        answer.ok = false;
        answer.error = error && error.plain ? error.message : SAY.unreadable;
        if (!(error && error.plain)) console.warn("reader:", error);
      }
      await B().call(config, "POST", "/v1/extension/page", answer);
    }

    // ----- The loop -------------------------------------------------------

    async function loop() {
      for (;;) {
        const config = await ready();
        if (!config) return;
        try {
          await ext().runtime.getPlatformInfo();
        } catch (_) {
          // Only there to keep the worker awake.
        }
        const asked = now();
        let res;
        let wanted;
        try {
          res = await B().call(
            config,
            "POST",
            "/v1/extension/wanted",
            {},
            WANTED_MS,
          );
          if (res.ok) wanted = (await res.json()).wanted;
        } catch (_) {
          return; // Out of reach: the tick tries again.
        }
        if (!res.ok) {
          if ([401, 403, 404].includes(res.status)) {
            await ext().storage.session.set({ [REFUSED]: now() });
          }
          return;
        }
        if (wanted && wanted.id && wanted.url) {
          // An update waits until the tab is closed and the answer is sent.
          const work = () => serve(config, wanted);
          try {
            await (root.JatayuUpdate ? root.JatayuUpdate.busy(work) : work());
          } catch (_) {
            return;
          }
        } else if (now() - asked < QUICK_MS) {
          await sleep(PAUSE_MS);
        }
      }
    }

    // Start the loop if it is not running. Never two: the one running is kept.
    function wake() {
      if (!running) {
        if (!swept) {
          swept = closeLeftover().catch((e) => console.warn("reader:", e));
        }
        running = swept
          .then(loop)
          .catch((e) => console.warn("reader:", e))
          .finally(() => {
            running = null;
          });
      }
      return running;
    }

    // Called once at the top level. A hello rewrites `config`, and Options
    // the switch.
    function listen() {
      ext().storage.onChanged.addListener((changes, area) => {
        if (area === "local" && (changes[SWITCH] || changes.config)) wake();
      });
      const notes = ext().notifications;
      if (notes && notes.onButtonClicked) {
        notes.onButtonClicked.addListener((id, button) =>
          answered(id, button === 0),
        );
        // Pressed beside its buttons: the question in full. One put aside is
        // left to run out.
        notes.onClicked.addListener((id) => {
          if (question && question.id === id) {
            openQuestion(question).catch((e) => console.warn("reader:", e));
          }
        });
      }
      const closed = ext().windows && ext().windows.onRemoved;
      if (closed) {
        closed.addListener((id) => {
          if (question && question.window === id) answered(question.id, false);
        });
      }
      wake();
    }

    return { wake, listen, handlers };
  }

  return { ...create(), create, barred, checking, SWITCH, SAY };
});
