// Jatayu in the browser: drives one tab for one turn of the assistant.
//
// Run in the drawer. Each thing the assistant asks for goes through here:
// the page agent (pageagent.js) is put in the page, the element's facts are
// read, actlib.js decides, the person is asked where it says so, the act is
// done, and the page as it is then is read back. This file decides nothing
// about what is allowed; it only makes sure that what was judged and shown
// is what is done. The one question of its own: when the app says something
// of the person's own has been read for this question (`private`), they are
// asked before anything but a look acts on a site.
//
// Found on `globalThis.JatayuTab`, and by the tests under `test/` through
// node's `require`. `JatayuAct` and `JatayuPageTools` are looked up when a
// call is made, and `ext` is handed in, so a test can hand it fakes.

(function (root, factory) {
  const lib = factory(root);
  root.JatayuTab = lib;
  if (typeof module === "object" && module && module.exports) {
    module.exports = lib;
  }
})(typeof globalThis !== "undefined" ? globalThis : this, function (root) {
  "use strict";

  const TOOLS = [
    "tab_look",
    "tab_open",
    "tab_click",
    "tab_fill",
    "tab_scroll",
    "tab_back",
    "tab_use_page_tool",
  ];
  const READS_ELEMENTS = ["tab_click", "tab_fill", "tab_scroll"];

  const LOOK_CHARS = 30000;
  const FIRST_CHARS = 60000;
  const MAX_LINKS = 5000;
  // Long enough for a click to start a navigation that will be seen.
  const BEAT_MS = 150;
  const POLL_MS = 100;
  const LOAD_MS = 15000;

  const CLOSED = "The tab was closed.";
  const STOPPED = "Stopped.";
  const SAID_NO =
    "The person said no. Do not try to do this another way; ask them what " +
    "they would like instead.";
  const BLOCKED = "The browser does not let Jatayu work on this site.";
  const OWN_PAGE =
    "This is a page of the browser's own; nothing can be done here.";
  const OWN_APP =
    "The tab is on Jatayu's own page, which the assistant does not read. " +
    "Go back or open another address.";
  const KEPT_CLOSED = "The browser keeps this page closed to extensions.";
  const NOT_LET = "The person did not let this page be read.";
  const UNANSWERED = "Nobody answered, so it was not done.";
  const NOT_LOADED = "The page did not load.";
  const CLOSED_ITSELF =
    "It opened a tab that closed itself, as a download does.";
  const WENT_BACK =
    "The tab closed itself, so this is the page it was opened from.";
  const PAGE_CHANGED = "The page changed, so this was not done. Look again.";
  const NOT_KNOWN =
    "The page did not answer, so it is not known whether this was done. " +
    "Look at it again.";

  // The addresses seen as links belong to the conversation, like the sites
  // said yes to, and a driver lasts one turn. So they are kept against the
  // drawer's `granted` set, which lasts exactly as long.
  const linksByConversation = new WeakMap();
  // The sites they let it go on in after it had read something of theirs,
  // kept the same way.
  const agreedByConversation = new WeakMap();
  // The calls of the page agent that give or go by element numbers.
  const NUMBERED = ["look", "facts", "act"];

  // ----- Small helpers -----------------------------------------------------

  // An error whose words are meant for the model as they are.
  function fail(message) {
    const error = new Error(message);
    error.plain = true;
    return error;
  }

  function messageOf(error) {
    return String((error && error.message) || error);
  }

  function isRefused(error) {
    return /cannot access|missing host permission|cannot be scripted|chrome:\/\/|cannot script/i.test(
      messageOf(error),
    );
  }

  function isWeb(url) {
    return /^https?:\/\//i.test(String(url || ""));
  }

  // Whether a new tab is at one of the browser's or an extension's pages, as
  // one the person opens themselves is.
  function isBrowsersOwn(tab) {
    const url = tab.pendingUrl || tab.url || "";
    return !!url && url !== "about:blank" && !/^(https?|blob):/i.test(url);
  }

  // An error that says why a page is not to be read.
  function held(message) {
    const error = fail(message);
    error.held = true;
    return error;
  }

  // The sites a call reaches: the one it acts on, and the one a link or a
  // form in it sends the tab to.
  function reached(call, facts, here) {
    const { siteOf } = root.JatayuAct;
    if (call.tool === "tab_open") {
      return [siteOf(String(call.arguments.url || "").trim())].filter(Boolean);
    }
    const element = facts && facts.elements[0];
    const sites = [here];
    if (call.tool === "tab_click" && element) {
      const to =
        element.submits && element.form ? element.form.action : element.href;
      if (to) sites.push(siteOf(to));
    }
    if (call.tool === "tab_fill" && call.arguments.submit && facts) {
      const pressed = facts.submit || element;
      const to = pressed && pressed.form && pressed.form.action;
      if (to) sites.push(siteOf(to));
    }
    return [...new Set(sites.filter(Boolean))];
  }

  // What they are asked then.
  const privateCard = (site) => ({
    kind: "private",
    site,
    title: "Jatayu has read your own notes or mail for this question.",
    lines: [],
    warning:
      `Let it go on in ${site}? What it types or opens there can be seen ` +
      "by the site.",
    yes: "Yes",
    no: "No",
    said: `Go on in ${site}`,
    grants: false,
    element: null,
  });

  function originOf(url) {
    try {
      return new URL(url).origin;
    } catch (_) {
      return "";
    }
  }

  function toolLine(t) {
    const flat = (text) => String(text).replace(/\s+/g, " ").trim();
    return (
      `- ${t.name}${t.readOnly ? " (only reads)" : ""}: ` +
      `${flat(t.description)} | input: ${JSON.stringify(t.inputSchema)}`
    );
  }

  // The tools, in `room` characters. Whole tools are left off the end: half
  // of one would be a description or a schema that says something else.
  function toolSection(tools, room) {
    if (!tools.length) return "";
    const lines = tools.map(toolLine);
    const first = (n) =>
      [
        "\n\nTools this page offers (use tab_use_page_tool):",
        ...lines.slice(0, n),
        ...(n < lines.length ? [`(and ${lines.length - n} more tools)`] : []),
      ].join("\n");
    let n = lines.length;
    while (n > 0 && first(n).length > room) n -= 1;
    return first(n);
  }

  // ----- In the page -------------------------------------------------------

  // Each is injected whole, so it uses nothing from outside itself.

  function callAgent(method, argument) {
    const agent = globalThis.JatayuAgent;
    if (!agent) return { missing: true };
    return new Promise((resolve) => resolve(agent[method](argument))).then(
      (value) => ({ value: value === undefined ? null : value }),
      (error) => ({ threw: String((error && error.message) || error) }),
    );
  }

  // The address of this document, if it is still one the agent was put in.
  function probeAgent() {
    return globalThis.JatayuAgent ? location.href : null;
  }

  // Whether the page is still where it was at `url`, and has the agent. A
  // table of contents moves the #fragment as the page is scrolled, from the
  // name of one thing in it to another's. An app that keeps its pages in the
  // fragment names nothing there, and has gone to another page.
  function probePlace(url) {
    const [was, now] = [url, location.href].map((address) => {
      // Words to find in the page (`:~:text=`) are kept from its scripts.
      const [, page, fragment] = /^([^#]*)#?(.*?)(:~:.*)?$/s.exec(address);
      return [page, fragment];
    });
    const inPage = (fragment) => {
      if (!fragment) return true;
      const names = [fragment];
      try {
        names.push(decodeURIComponent(fragment));
      } catch (_) {
        // As it is written, then.
      }
      const { getElementById, getElementsByName } = Document.prototype;
      return names.some(
        (name) =>
          !!getElementById.call(document, name) ||
          // Some sites put this before the names their writers gave.
          !!getElementById.call(document, `user-content-${name}`) ||
          getElementsByName.call(document, name).length > 0,
      );
    };
    return {
      agent: !!globalThis.JatayuAgent,
      same:
        was[0] === now[0] &&
        (was[1] === now[1] || (inPage(was[1]) && inPage(now[1]))),
    };
  }

  // ----- The driver --------------------------------------------------------

  function create(options) {
    const { ext, endpoint, said, granted, ask, access, moved } = options;
    // The highest element number given in this conversation, in whatever page:
    // the model remembers numbers from earlier ones, which must not name
    // anything on a later one. The drawer keeps it with the conversation.
    const numbers = options.numbers || { last: 0 };
    const now = options.now || (() => Date.now());
    const sleep =
      options.sleep || ((ms) => new Promise((done) => setTimeout(done, ms)));
    let tabId = options.tabId;
    let stopped = false;
    let release;
    const whenStopped = new Promise((resolve) => (release = resolve));
    let chain = Promise.resolve();
    // When the call being worked on is given up by the app.
    let deadline = Infinity;
    let tools = [];
    let toolsFrom = "";
    // The address last read, and the private sites the person let this turn
    // read.
    let lastRead = "";
    const allowed = new Set();
    // A tab moved into, and the one it was opened from.
    const openers = new Map();

    if (!linksByConversation.has(granted)) {
      linksByConversation.set(granted, new Set());
    }
    const links = linksByConversation.get(granted);
    if (!agreedByConversation.has(granted)) {
      agreedByConversation.set(granted, new Set());
    }
    const agreedSites = agreedByConversation.get(granted);

    function counted(value) {
      if (value && value.last > numbers.last) numbers.last = value.last;
    }

    function remember(found) {
      for (const link of Array.isArray(found) ? found : []) {
        links.delete(link);
        links.add(link);
      }
      for (const oldest of links) {
        if (links.size <= MAX_LINKS) break;
        links.delete(oldest);
      }
    }

    function goOn() {
      if (stopped) throw fail(STOPPED);
    }

    // Nothing is started, or asked, once the app has stopped waiting: it has
    // told the model that the act was not done.
    function inTime() {
      if (now() >= deadline) throw fail(UNANSWERED);
    }

    // A question to the person, who has what is left of the call's time.
    // Stopping answers it with no. `undefined` is nobody answering, which the
    // model is told apart from a no.
    async function yes(question) {
      if (stopped) return false;
      const left = deadline - now();
      if (left <= 0) return undefined;
      try {
        const answer = await Promise.race([
          question(left === Infinity ? undefined : left),
          whenStopped.then(() => false),
        ]);
        if (stopped) return false;
        return answer === undefined ? undefined : answer === true;
      } catch (_) {
        return false;
      }
    }

    async function getTab() {
      try {
        const tab = await ext.tabs.get(tabId);
        if (tab) return tab;
      } catch (_) {
        // Gone.
      }
      throw fail(CLOSED);
    }

    function moveInto(id) {
      openers.set(id, tabId);
      moveTo(id);
    }

    function moveTo(id) {
      tabId = id;
      tools = [];
      toolsFrom = "";
      if (moved) moved(id);
    }

    async function exec(details) {
      const results = await ext.scripting.executeScript({
        target: { tabId },
        ...details,
      });
      const first = results && results[0];
      if (first && first.error) throw new Error(messageOf(first.error));
      return first ? first.result : undefined;
    }

    // actlib.js first: the page agent asks it what is a secret field.
    function inject() {
      const { ownFile } = root.JatayuPage;
      return exec({ files: ["actlib.js", "pageagent.js"].map(ownFile) });
    }

    // Whether the page at `url`, come to from `from`, is not to be read: ""
    // when it may be, else "own" or "private".
    function barred(url, from) {
      const where = root.JatayuAct.landed(url, {
        endpoint,
        said: said(),
        from,
      });
      if (where === "private" && allowed.has(root.JatayuAct.siteOf(url))) {
        return "";
      }
      return where;
    }

    // Throws unless the page in the tab may be read. One on this machine or
    // network, which nobody pointed at, is asked about first. A redirect or a
    // link gets there without any of the checks an address is opened with.
    async function mayRead(from) {
      for (;;) {
        const url = (await getTab()).url || "";
        const where = barred(url, from);
        if (!where) return;
        if (where === "own") throw held(OWN_APP);
        const site = root.JatayuAct.siteOf(url);
        goOn();
        const card = {
          kind: "open",
          site,
          title: "Read a page on your own network",
          lines: [{ label: "Address", value: url }],
          yes: "Read it",
          grants: false,
          element: null,
          warning: "",
        };
        const agreed = await yes((ms) => ask(card, ms));
        goOn();
        if (!agreed) throw held(agreed === undefined ? UNANSWERED : NOT_LET);
        allowed.add(site);
        // Round again: the tab may have moved while the card was up.
      }
    }

    // Closed to every extension: no permission would open it, so none is
    // asked for.
    async function keptClosed(url, error) {
      if (/cannot be scripted/i.test(messageOf(error))) return true;
      try {
        const { protocol, hostname } = new URL(url);
        const origins = [`${protocol}//${hostname}/*`];
        return (await ext.permissions.contains({ origins })) === true;
      } catch (_) {
        return false;
      }
    }

    async function agent(method, argument) {
      if (NUMBERED.includes(method)) {
        argument = { ...argument, after: numbers.last };
      }
      const result = await exec({ func: callAgent, args: [method, argument] });
      if (!result || result.missing) throw fail(PAGE_CHANGED);
      if (result.threw) throw new Error(result.threw);
      counted(result.value);
      return result.value;
    }

    // For what is only for show, or may be cut short by the page leaving.
    async function quietly(method, argument) {
      try {
        await agent(method, argument);
        return true;
      } catch (_) {
        return false;
      }
    }

    // The page agent, in the page. Where the browser keeps the extension
    // out of a site, the person is offered the button once.
    async function ensureAgent() {
      try {
        await inject();
        return;
      } catch (error) {
        const tab = await getTab();
        if (/showing error page/i.test(messageOf(error))) {
          throw fail(NOT_LOADED);
        }
        if (!isRefused(error)) throw error;
        if (!isWeb(tab.url)) throw fail(OWN_PAGE);
        if (await keptClosed(tab.url, error)) throw fail(KEPT_CLOSED);
        inTime();
        const agreed = await yes((ms) => access(tab.url, ms));
        if (!agreed) throw fail(agreed === undefined ? UNANSWERED : BLOCKED);
        goOn();
      }
      try {
        await inject();
      } catch (error) {
        if (!isRefused(error)) throw error;
        throw fail(BLOCKED);
      }
    }

    async function waitLoaded() {
      const start = now();
      let tab = await getTab();
      while (tab.status === "loading" && now() - start < LOAD_MS && !stopped) {
        await sleep(POLL_MS);
        tab = await getTab();
      }
      return tab;
    }

    async function pageTools() {
      try {
        return (await root.JatayuPageTools.list(ext, tabId)) || [];
      } catch (_) {
        return [];
      }
    }

    // The page as it is: the outline, its links and its tools.
    async function readPage(part, find, from) {
      await mayRead(from);
      await ensureAgent();
      const seen = await agent("look", { part, max: LOOK_CHARS, find });
      // It may have moved since it was checked: what came back is too.
      if (barred(seen.url, from)) throw fail(PAGE_CHANGED);
      remember(seen.links);
      tools = await pageTools();
      toolsFrom = seen.url;
      lastRead = seen.url;
      return seen;
    }

    // What the act's result says. `from` is the address it started on.
    async function answer(call, facts, extra, from) {
      const args = call.arguments;
      const warnings = [...(extra.warnings || [])];
      let seen = null;
      let failure = null;
      const read = () =>
        readPage(Number(args.part) || 1, String(args.find || ""), from);
      const looking = call.tool === "tab_look";
      // A part and some words asked for belong to a look, not to what
      // follows an act.
      const readAfter = looking ? read : () => readPage(1, "", from);
      try {
        seen = await readAfter();
      } catch (error) {
        failure = error;
        if (!error.plain || error.message === PAGE_CHANGED) {
          // It may have been on its way somewhere else: once more.
          await sleep(BEAT_MS);
          await waitLoaded();
          try {
            seen = await readAfter();
          } catch (again) {
            failure = again;
          }
        }
      }
      goOn();
      const tab = await getTab();
      const url = (seen && seen.url) || tab.url || "";
      // The title is the page's own words: none of a page that was not let
      // be read.
      const title =
        (seen && seen.title) ||
        (failure && failure.held ? "" : tab.title) ||
        "";
      if (!seen) {
        // A no to reading it is an answer to a look; anything else is not.
        const saidNo = failure.held && failure.message !== OWN_APP;
        if (looking && !saidNo) throw failure;
        // The act was done, and saying otherwise would have it done twice.
        tools = [];
        toolsFrom = "";
        if (failure.message === BLOCKED) {
          warnings.push("This site cannot be read yet.");
        } else if (failure.message === UNANSWERED && !looking) {
          // "Not done" would be taken to mean the act.
          warnings.push("Nobody answered, so this page was not read.");
        } else if (
          failure.held ||
          failure.message === OWN_PAGE ||
          failure.message === KEPT_CLOSED
        ) {
          warnings.push(failure.message);
        } else {
          warnings.push("The page could not be read. Look at it again.");
        }
      }
      const site = root.JatayuAct.siteOf(url);
      const result = {
        done: root.JatayuAct.done(call, facts, {
          url,
          site,
          title,
          ...extra,
        }),
        url,
        site,
        title,
        page: seen ? seen.page : "",
        part: seen ? seen.part : 1,
        parts: seen ? seen.parts : 1,
        warnings: warnings.concat((seen && seen.warnings) || []),
      };
      if (seen && tools.length) {
        result.tools = tools.map((t) => ({
          name: t.name,
          description: t.description,
          inputSchema: t.inputSchema,
          readOnly: t.readOnly,
        }));
      }
      if (extra.output !== undefined) result.output = extra.output;
      return result;
    }

    // Only what presses something on the page can be meant to open a tab.
    function mayOpenTabs(call) {
      return (
        call.tool === "tab_click" ||
        call.tool === "tab_use_page_tool" ||
        (call.tool === "tab_fill" && !!call.arguments.submit)
      );
    }

    // Tabs this one opens, in front, while it is being acted in. One opened
    // behind is not where the person is looking.
    function watchNewTabs(call) {
      const opener = tabId;
      let opened = null;
      const listener = (tab) => {
        if (
          tab.openerTabId === opener &&
          tab.active !== false &&
          !isBrowsersOwn(tab)
        ) {
          opened = tab.id;
        }
      };
      const events = mayOpenTabs(call) ? ext.tabs.onCreated : null;
      if (events) events.addListener(listener);
      return {
        follow() {
          if (opened === null || opened === tabId) return false;
          moveInto(opened);
          return true;
        },
        end() {
          if (events) events.removeListener(listener);
        },
      };
    }

    // Let the page finish what the act began.
    async function settle(watch, from) {
      await sleep(BEAT_MS);
      watch.follow();
      for (let i = 0; i < 2; i += 1) {
        await waitLoaded();
        goOn();
        // Nothing is put in a page that is not to be read.
        let quiet = !!barred((await getTab()).url || "", from);
        if (!quiet) {
          try {
            await inject();
            quiet = await quietly("settle", {});
          } catch (_) {
            // The look that follows says what is wrong.
            quiet = true;
          }
        }
        if (!watch.follow() && quiet) return;
      }
      await waitLoaded();
    }

    // The act in the page. A navigation takes the script's answer with it,
    // so no answer from a page that has left is a success.
    async function actInPage(call, facts) {
      const before = await getTab();
      const expect = facts.elements.map((f) => f.sig);
      if (facts.submit) expect.push(facts.submit.sig);
      const argument = {
        tool: call.tool,
        arguments: call.arguments,
        expect,
        after: numbers.last,
      };
      goOn();
      inTime();
      let result = null;
      try {
        result = await exec({ func: callAgent, args: ["act", argument] });
      } catch (_) {
        result = null;
      }
      if (result && result.value) {
        counted(result.value);
        if (result.value.ok) return;
        throw fail(result.value.error || PAGE_CHANGED);
      }
      if (result && result.missing) throw fail(PAGE_CHANGED);
      if (result && result.threw) throw fail(result.threw.slice(0, 300));
      await sleep(BEAT_MS);
      let after = null;
      try {
        after = await getTab();
      } catch (error) {
        // The press closed a tab that was opened for it.
        if (openers.has(tabId)) return;
        throw error;
      }
      if (after.status === "loading" || after.url !== before.url) return;
      let here = null;
      try {
        here = await exec({ func: probeAgent, args: [] });
      } catch (_) {
        here = null;
      }
      // The same address, but a new document: it was loaded again.
      if (here) throw fail(NOT_KNOWN);
    }

    // Throws unless the tab is still on the page that was at `url`; with
    // `agent`, in the document the agent was put in.
    async function stillAt(url, agent) {
      let place = null;
      try {
        place = await exec({ func: probePlace, args: [url] });
      } catch (_) {
        place = null;
      }
      if (!place || !place.same || (agent && !place.agent)) {
        throw fail(PAGE_CHANGED);
      }
    }

    // A link that opens elsewhere is opened by the extension: the popup a
    // scripted click asks for is blocked.
    function opensTab(call, facts) {
      if (call.tool !== "tab_click") return "";
      const element = facts.elements[0];
      if (!element || element.submits || element.download) return "";
      return element.newTab && isWeb(element.href) ? element.href : "";
    }

    async function perform(call, facts, tool, asked) {
      const args = call.arguments;
      if (facts) {
        await stillAt(facts.url, true);
        const url = opensTab(call, facts);
        if (url) {
          const again = await agent("facts", call);
          const element = again.ok && again.elements[0];
          if (
            !element ||
            element.sig !== facts.elements[0].sig ||
            element.href !== url
          ) {
            throw fail(PAGE_CHANGED);
          }
          const tab = await getTab();
          goOn();
          inTime();
          const made = await ext.tabs.create({
            url,
            active: true,
            openerTabId: tabId,
            windowId: tab.windowId,
          });
          moveInto(made.id);
          return { newTab: true };
        }
        await actInPage(call, facts);
        return {};
      }
      if (call.tool === "tab_open") {
        let url = "";
        try {
          url = new URL(String(args.url)).href;
        } catch (_) {
          url = "";
        }
        if (!isWeb(url)) throw fail("Only web addresses can be opened.");
        goOn();
        inTime();
        await ext.tabs.update(tabId, { url });
        return {};
      }
      if (call.tool === "tab_back") {
        goOn();
        inTime();
        try {
          await ext.tabs.goBack(tabId);
        } catch (_) {
          await getTab();
          throw fail("There is no page to go back to.");
        }
        return {};
      }
      // A page tool. The card was about this site's tool, so it must still
      // be this page's.
      await getTab();
      await stillAt(asked, false);
      goOn();
      inTime();
      const ran = await root.JatayuPageTools.run(ext, tabId, tool, args.input);
      if (!ran.ok) throw fail(ran.error);
      return { output: ran.output };
    }

    // Before anything but a look, once something of theirs has been read:
    // a yes for each site the call reaches, once a conversation. The tab may
    // move while a card is up, so it must still be where it was.
    async function letGoOn(call, facts, here) {
      let asked = false;
      for (const site of reached(call, facts, here)) {
        if (agreedSites.has(site)) continue;
        goOn();
        inTime();
        asked = true;
        const card = privateCard(site);
        const agreed = await yes((ms) => ask(card, ms));
        goOn();
        if (!agreed) {
          throw fail(agreed === undefined ? UNANSWERED : SAID_NO);
        }
        agreedSites.add(site);
      }
      if (asked && call.tool !== "tab_open") {
        const now = (await getTab()).url || "";
        if (root.JatayuAct.siteOf(now) !== here) throw fail(PAGE_CHANGED);
      }
    }

    async function one(name, args, isPrivate) {
      goOn();
      if (!TOOLS.includes(name)) throw fail(`There is no tool called ${name}.`);
      const call = { tool: name, arguments: args || {} };
      const tab = await getTab();
      const url = tab.url || "";
      // Before anything is asked of the page: it may not be the one last
      // read. A look checks as it reads.
      if (READS_ELEMENTS.includes(name) || name === "tab_use_page_tool") {
        await mayRead(lastRead);
      }

      let facts = null;
      if (READS_ELEMENTS.includes(name)) {
        await ensureAgent();
        facts = await agent("facts", call);
        if (!facts.ok) throw fail(facts.error);
      }

      let tool = null;
      if (name === "tab_use_page_tool") {
        tool = tools.find((t) => t.name === call.arguments.name) || null;
        if (tool && originOf(toolsFrom) !== originOf(url)) {
          throw fail(
            "The page changed since its tools were listed. Look again.",
          );
        }
        // Before the card, so nobody is asked about a call that cannot run.
        const check = root.JatayuPageTools.check;
        const input = call.arguments.input;
        const wrong =
          tool && check ? check(tool, input === undefined ? {} : input) : "";
        if (wrong) throw fail(wrong);
      }

      const verdict = root.JatayuAct.judge(call, facts, {
        site: root.JatayuAct.siteOf((facts && facts.url) || url),
        url: (facts && facts.url) || url,
        endpoint,
        said: said(),
        granted,
        links,
        pageTools: tools,
      });
      if (verdict.verdict === "refuse") throw fail(verdict.why);
      if (isPrivate && name !== "tab_look") {
        const here = root.JatayuAct.siteOf((facts && facts.url) || url);
        await letGoOn(call, facts, here);
      }
      if (verdict.verdict === "ask") {
        const card = verdict.card;
        goOn();
        inTime();
        if (card.element) await quietly("show", card.element);
        const agreed = await yes((ms) => ask(card, ms));
        if (card.element) await quietly("show", null);
        goOn();
        if (!agreed) {
          throw fail(agreed === undefined ? UNANSWERED : SAID_NO);
        }
        if (card.grants) granted.add(card.site);
        // The card said where it goes, so arriving is not asked about again.
        const to =
          name === "tab_open"
            ? call.arguments.url
            : name === "tab_click" && facts.elements[0].href;
        if (to) allowed.add(root.JatayuAct.siteOf(to));
      } else if (verdict.verdict !== "run") {
        throw fail("This was not done.");
      }
      if (name === "tab_use_page_tool" && !tool) {
        throw fail("This page offers no tool of that name. Look again.");
      }

      if (name === "tab_look") {
        await waitLoaded();
        return answer(call, facts, {}, lastRead);
      }

      // Where the act starts from. A page that was not let be read does not
      // vouch for the others on its site.
      const from = barred(url, lastRead) ? lastRead : url;
      const startedIn = tabId;
      const watch = watchNewTabs(call);
      try {
        const extra = await perform(call, facts, tool, url);
        try {
          await settle(watch, from);
          if (tabId !== startedIn) extra.newTab = true;
          goOn();
          return await answer(call, facts, extra, from);
        } catch (error) {
          if (error.message !== CLOSED || !openers.has(tabId)) throw error;
          // A download's tab, or a popup that was finished with: back to
          // where it came from, with the act done.
          const why = tabId === startedIn ? WENT_BACK : CLOSED_ITSELF;
          moveTo(openers.get(tabId));
          goOn();
          await waitLoaded();
          const back = { output: extra.output, warnings: [why] };
          return await answer(call, facts, back, from);
        }
      } finally {
        watch.end();
      }
    }

    function queue(work) {
      const next = chain.then(work);
      chain = next.catch(() => {});
      return next;
    }

    // `until`, by `now`, is when the app gives the call up. `isPrivate`, the
    // app's `private`, when something of theirs has been read.
    function run(name, args, until, isPrivate) {
      const stoppedAnswer = { ok: false, error: STOPPED };
      if (stopped) return Promise.resolve(stoppedAnswer);
      const done = queue(() => {
        deadline = until === undefined ? Infinity : until;
        return one(name, args, isPrivate === true);
      }).then(
        (result) => (stopped ? stoppedAnswer : { ok: true, result }),
        (error) => ({
          ok: false,
          error: stopped ? STOPPED : messageOf(error).slice(0, 500),
        }),
      );
      // Stopping answers at once, even over a page that never does.
      return Promise.race([done, whenStopped.then(() => stoppedAnswer)]);
    }

    function first() {
      // Not checked against `mayRead`: the person chose to share the page
      // they are on.
      const reading = queue(async () => {
        deadline = Infinity;
        goOn();
        let tab = await waitLoaded();
        try {
          await inject();
        } catch (error) {
          tab = await getTab();
          if (/showing error page/i.test(messageOf(error))) {
            lastRead = tab.url || "";
            return {
              url: lastRead,
              title: tab.title || "",
              text: NOT_LOADED,
              selection: "",
            };
          }
          if (!isRefused(error)) throw error;
          const web = isWeb(tab.url);
          const closed = web && (await keptClosed(tab.url, error));
          const refused = fail(
            !web ? OWN_PAGE : closed ? KEPT_CLOSED : BLOCKED,
          );
          refused.needsPermission = web && !closed;
          throw refused;
        }
        // The same size as a look, so that the part numbers agree.
        const seen = await agent("look", {
          part: 1,
          max: LOOK_CHARS,
          find: "",
        });
        remember(seen.links);
        tools = await pageTools();
        toolsFrom = seen.url;
        lastRead = seen.url;
        const more =
          seen.parts > 1
            ? `\n\n(Part 1 of ${seen.parts} of this page. Use tab_look with ` +
              "part, or find, for the rest.)"
            : "";
        const room = FIRST_CHARS - seen.page.length - more.length;
        return {
          url: seen.url,
          title: seen.title,
          text: seen.page + toolSection(tools, room) + more,
          selection: seen.selection || "",
        };
      });
      // Stopping does not wait for a page that never answers.
      return Promise.race([
        reading,
        whenStopped.then(() => {
          throw fail(STOPPED);
        }),
      ]);
    }

    function stop() {
      if (stopped) return;
      stopped = true;
      release();
      quietly("show", null);
    }

    return {
      first,
      run,
      stop,
      get tabId() {
        return tabId;
      },
    };
  }

  return { create };
});
