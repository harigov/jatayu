// Tests for sidepanel.js, the drawer, in a real engine: focus, the switches
// and the cards are the browser's own, so a stand-in for the DOM would only
// test itself. The extension API, the app and tabs.js are fakes. Skipped where
// there is no headless Chromium, as pageagent.test.mjs is. Run with
// `node --test extensions/browser/test/sidepanel.test.mjs`.

import { test, before, after } from "node:test";
import assert from "node:assert/strict";
import { createRequire } from "node:module";
import { existsSync, readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";

const at = (path) => fileURLToPath(new URL(path, import.meta.url));

let chromium = null;
let skip = false;
try {
  const require = createRequire(at("../../../ui/package.json"));
  ({ chromium } = require("playwright-core"));
  if (!existsSync(chromium.executablePath())) {
    skip = "playwright's Chromium is not installed";
  }
} catch (_) {
  skip = "playwright-core is not installed in ui/";
}

const ORIGIN = "http://drawer.test";
let browser;

before(async () => {
  if (!skip) browser = await chromium.launch({ headless: true });
});

after(async () => {
  if (browser) await browser.close();
});

// Runs in the drawer's page, before its own scripts.
function fakes() {
  const fake = {
    drivers: [],
    calls: [],
    results: [],
    asks: [],
    sent: [],
    saves: [],
    timers: [],
    waits: [], // how long each of those was set for
    allowed: [],
    // What the app says of each result it is sent, in turn.
    taken: [],
    front: { id: 1, windowId: 7, url: "https://shop.example/", title: "Shop" },
    first: null,
    save: () => ({ ok: true, title: "Shop" }),
    ready: window.readyAtOpen, // storage.session's updateReady
    listeners: [], // of storage.onChanged
  };
  window.fake = fake;

  const later = window.setTimeout.bind(window);
  // A card's wait is minutes long: the test ends it when it likes.
  window.setTimeout = (fn, ms) => {
    if (ms <= 60000) return later(fn, ms);
    fake.waits.push(ms);
    return fake.timers.push(fn);
  };

  const event = () => ({ addListener() {} });
  window.chrome = {
    storage: {
      // Only the offer of an update is told apart from what `local` holds.
      session: {
        get: async (key) =>
          key === "updateReady"
            ? { updateReady: fake.ready }
            : window.chrome.storage.local.get(key),
        set: async (what) => window.chrome.storage.local.set(what),
      },
      local: {
        get: async (key) => ({
          // What a drawer before this one left.
          [key]: window.leftBehind,
          config: {
            endpoint: "http://drawer.test",
            token: "t",
            can: ["ask", "act", "clip"],
          },
        }),
        set: async (what) => void fake.sent.push(["stored", what]),
        remove: async () => {},
      },
      onChanged: { addListener: (fn) => fake.listeners.push(fn) },
    },
    tabs: {
      query: async () => [{ ...fake.front }],
      get: async () => ({ ...fake.front }),
      update: async () => {},
      onActivated: event(),
      onUpdated: {
        addListener: (fn) =>
          (fake.updated = () => fn(1, { title: "" }, { active: true })),
      },
    },
    windows: { getCurrent: async () => ({ id: 7 }) },
    scripting: { executeScript: async () => [{ result: false }] },
    permissions: {
      request: async (what) => (fake.allowed.push(...what.origins), true),
    },
    runtime: {
      sendMessage: async (message) => {
        fake.saves.push(message);
        return fake.save(message);
      },
      openOptionsPage() {},
    },
  };

  window.fetch = async (url, options) => {
    const body = JSON.parse(options.body);
    if (url.endsWith("/result")) {
      fake.results.push(body);
      const reply = fake.taken.length ? fake.taken.shift() : "{}";
      // No answer at all, as when the connection fails.
      if (reply === null) throw new TypeError("Failed to fetch");
      return new Response(reply);
    }
    fake.asks.push(body);
    const encoder = new TextEncoder();
    const stream = new ReadableStream({
      start(controller) {
        fake.line = (line) =>
          controller.enqueue(encoder.encode(JSON.stringify(line) + "\n"));
        fake.end = () => controller.close();
        options.signal.addEventListener("abort", () =>
          controller.error(new DOMException("Aborted", "AbortError")),
        );
      },
    });
    return new Response(stream);
  };
}

// In the place of tabs.js: a driver whose calls the test answers.
const DRIVER = `globalThis.JatayuTab = {
  create(options) {
    let stopped = false;
    let pending = null;
    let refuse;
    const gone = new Promise((_, reject) => (refuse = reject));
    gone.catch(() => {});
    const no = { ok: false, error: "Stopped." };
    const driver = {
      options,
      stopped: () => stopped,
      tabId: options.tabId,
      // As tabs.js does: a stopped first read rejects.
      first: () =>
        Promise.race([
          gone,
          fake.first
            ? fake.first(options)
            : { url: fake.front.url, title: "Shop", text: "x" },
        ]),
      run(tool, args, until, isPrivate) {
        if (stopped) return Promise.resolve(no);
        return new Promise((resolve) => {
          pending = resolve;
          fake.calls.push({ tool, until, isPrivate, options, resolve });
        });
      },
      stop() {
        stopped = true;
        refuse(new Error("Stopped."));
        if (pending) pending(no);
      },
    };
    fake.drivers.push(driver);
    return driver;
  },
};`;

async function drawer(leftBehind, ready) {
  const page = await browser.newPage();
  await page.addInitScript((left) => (window.leftBehind = left), leftBehind);
  await page.addInitScript((offer) => (window.readyAtOpen = offer), ready);
  await page.route(`${ORIGIN}/**`, (route) => {
    const name = new URL(route.request().url()).pathname.slice(1);
    const file = at(`../${name}`);
    if (name === "tabs.js") {
      return route.fulfill({ contentType: "text/javascript", body: DRIVER });
    }
    if (!/^[\w.-]+\.(js|css|html)$/.test(name) || !existsSync(file)) {
      return route.fulfill({ status: 404, body: "" });
    }
    const type = { js: "text/javascript", css: "text/css", html: "text/html" };
    return route.fulfill({
      contentType: type[name.split(".").pop()],
      body: readFileSync(file),
    });
  });
  await page.addInitScript(fakes);
  await page.goto(`${ORIGIN}/sidepanel.html`);
  // A conversation gone on with has something in it, so nothing is suggested.
  await page.waitForSelector(
    leftBehind ? "#include:enabled" : "#suggestions button",
    { state: "attached" },
  );
  return page;
}

async function say(page, words) {
  const asked = await page.evaluate(() => fake.asks.length);
  await page.fill("#prompt", words);
  await page.press("#prompt", "Enter");
  await page.waitForFunction((n) => fake.asks.length > n, asked);
}

// The assistant asks for something to be done.
async function call(page, callId) {
  const calls = await page.evaluate(() => fake.calls.length);
  await page.evaluate(
    (id) => fake.line({ type: "tab", callId: id, tool: "tab_click" }),
    callId,
  );
  await page.waitForFunction((n) => fake.calls.length > n, calls);
}

// The driver puts a card up; what it is answered with lands in `fake.answer`.
const askCard = (page, extra) =>
  page.evaluate(
    (card) => {
      fake.answer = "waiting";
      fake.calls
        .at(-1)
        .options.ask(card)
        .then((answer) => (fake.answer = String(answer)));
    },
    {
      title: "Click “Buy”",
      site: "shop.example",
      lines: [],
      yes: "Click it",
      ...extra,
    },
  );

const answers = (page, n) =>
  page
    .waitForFunction((n) => fake.results.length >= n, n)
    .then(() => page.evaluate(() => fake.results));

const OFF = "The person turned Act off, so nothing more is done in the page.";

test(
  "Act off, or the page unticked, stops the driver mid-reply",
  {
    skip,
  },
  async () => {
    for (const control of ["#act", "#include"]) {
      const page = await drawer();
      await say(page, "buy it");
      await call(page, "one");
      await askCard(page);
      await page.waitForSelector(".card.ask");
      await page.evaluate((c) => document.querySelector(c).click(), control);
      await page.waitForSelector(".card.ask", { state: "detached" });
      assert.ok(await page.evaluate(() => fake.drivers[0].stopped()));
      assert.equal(await page.evaluate(() => fake.answer), "false");
      // Back on again is for the next question.
      await page.evaluate((c) => document.querySelector(c).click(), control);
      await page.evaluate(() =>
        fake.line({ type: "tab", callId: "two", tool: "tab_scroll" }),
      );
      assert.deepEqual(await answers(page, 2), [
        { callId: "one", ok: false, error: OFF },
        { callId: "two", ok: false, error: OFF },
      ]);
      // The reply goes on to its end, not stopped.
      await page.evaluate(() => {
        fake.line({ type: "delta", text: "Here is what I saw." });
        fake.line({ type: "finished" });
        fake.end();
      });
      await page.waitForSelector("#send:not([hidden])");
      assert.match(await page.textContent("#log"), /Here is what I saw/);
      assert.doesNotMatch(await page.textContent("#log"), /Stopped\./);
      await page.close();
    }
  },
);

test(
  "Act off while the page is first read: it is read without",
  {
    skip,
  },
  async () => {
    const page = await drawer();
    await page.evaluate(() => {
      fake.first = () => new Promise(() => {});
      fake.save = () => ({ page: { url: fake.front.url, text: "plain" } });
    });
    await page.fill("#prompt", "what is this");
    await page.press("#prompt", "Enter");
    await page.waitForFunction(() => fake.drivers.length === 1);
    await page.evaluate(() => document.querySelector("#act").click());
    await page.waitForFunction(() => fake.asks.length === 1);
    const [body] = await page.evaluate(() => fake.asks);
    assert.equal(body.act, undefined);
    assert.equal(body.page.text, "plain");
    await page.close();
  },
);

test("a page unticked while it is read is not sent", { skip }, async () => {
  const page = await drawer();
  await page.evaluate(() => {
    fake.first = () => new Promise(() => {});
  });
  await page.fill("#prompt", "what is this");
  await page.press("#prompt", "Enter");
  await page.waitForFunction(() => fake.drivers.length === 1);
  await page.evaluate(() => document.querySelector("#include").click());
  await page.waitForFunction(() => fake.asks.length === 1);
  const [body] = await page.evaluate(() => fake.asks);
  assert.equal(body.page, undefined);
  assert.equal(body.act, undefined);
  await page.close();
});

test("a new conversation gets a new set of sites", { skip }, async () => {
  const page = await drawer();
  await say(page, "one");
  await page.evaluate(() => {
    fake.drivers[0].options.granted.add("shop.example");
    fake.line({ type: "finished" });
    fake.end();
  });
  await page.waitForSelector("#send:not([hidden])");
  await page.click("#new");
  await say(page, "two");
  assert.deepEqual(
    await page.evaluate(() => {
      const [a, b] = fake.drivers.map((d) => d.options.granted);
      return [a === b, b.size];
    }),
    [false, 0],
  );
  await page.close();
});

test("the drawer going takes the driver with it", { skip }, async () => {
  const page = await drawer();
  await say(page, "go");
  await page.evaluate(() => window.dispatchEvent(new Event("pagehide")));
  assert.ok(await page.evaluate(() => fake.drivers[0].stopped()));
  await page.close();
});

test(
  "allowing sends again only about the page it was offered for",
  {
    skip,
  },
  async () => {
    const refuse = () => {
      fake.first = () => {
        fake.first = null;
        return Promise.reject(
          Object.assign(new Error("no"), { needsPermission: true }),
        );
      };
    };
    for (const moved of [null, { id: 2 }, { url: "https://other.example/" }]) {
      const page = await drawer();
      await page.evaluate(refuse);
      await page.fill("#prompt", "sum this up");
      await page.press("#prompt", "Enter");
      await page.waitForSelector(".card.ask");
      await page.evaluate((m) => Object.assign(fake.front, m), moved);
      await page.click(".card-yes");
      if (!moved) {
        await page.waitForFunction(() => fake.asks.length === 1);
      } else {
        await page.waitForSelector("#log .note");
        assert.match(await page.textContent("#log"), /Not sent: .*changed/);
        assert.equal(await page.inputValue("#prompt"), "sum this up");
        assert.equal(await page.evaluate(() => fake.asks.length), 0);
      }
      await page.close();
    }
  },
);

test(
  "saving a note where the browser will not allow it offers the way in",
  {
    skip,
  },
  async () => {
    const page = await drawer();
    await page.evaluate(() => {
      fake.save = () => {
        fake.save = () => ({ ok: true, title: "Shop" });
        return { ok: false, error: "Not yet.", needsPermission: true };
      };
    });
    await page.click("#more");
    await page.click("#save-note");
    await page.waitForSelector(".card.ask");
    await page.click(".card-yes");
    await page.waitForFunction(() =>
      document
        .querySelector("#toast")
        .textContent.startsWith("Saved as a note"),
    );
    assert.deepEqual(await page.evaluate(() => fake.allowed), [
      "https://shop.example/*",
    ]);
    assert.deepEqual(
      await page.evaluate(() => fake.saves.map((m) => [m.type, m.tabId])),
      [
        ["saveNote", 1],
        ["saveNote", 1],
      ],
    );
    assert.ok(await page.isVisible("#empty"));
    await page.close();
  },
);

test(
  "a call after a private read says so, and its card says Yes or No",
  { skip },
  async () => {
    const page = await drawer();
    await say(page, "go");
    await page.evaluate(() =>
      fake.line({
        type: "tab",
        callId: "one",
        tool: "tab_click",
        private: true,
      }),
    );
    await page.waitForFunction(() => fake.calls.length === 1);
    assert.equal(await page.evaluate(() => fake.calls[0].isPrivate), true);
    await askCard(page, { yes: "Yes", no: "No" });
    assert.equal(await page.textContent(".card-no"), "No");
    await page.click(".card-no");
    await page.close();
  },
);

test("a card gives focus back where it was", { skip }, async () => {
  const page = await drawer();
  await say(page, "go");
  await call(page, "one");
  const focused = () => page.evaluate(() => document.activeElement.id);
  for (const [from, to] of [
    ["#act", "act"],
    // Gone by the time the card is: the message box instead.
    ["#gone", "prompt"],
  ]) {
    await page.evaluate((selector) => {
      if (selector === "#gone") {
        const button = document.createElement("button");
        button.id = "gone";
        document.body.appendChild(button);
      }
      document.querySelector(selector).focus();
    }, from);
    await askCard(page);
    await page.evaluate(() => document.querySelector("#gone")?.remove());
    await page.click(".card-no");
    assert.equal(await focused(), to);
  }
  await page.close();
});

test(
  "a card nobody answered says so, and is not a no",
  {
    skip,
  },
  async () => {
    const page = await drawer();
    await say(page, "go");
    await call(page, "one");
    await askCard(page);
    await page.evaluate(() => fake.timers.at(-1)());
    await page.waitForFunction(() => fake.answer !== "waiting");
    assert.equal(await page.evaluate(() => fake.answer), "undefined");
    assert.match(
      await page.textContent("#log"),
      /Not answered, so not done: Click “Buy”/,
    );
    await page.close();
  },
);

test("suggestions that have not changed are left alone", { skip }, async () => {
  const page = await drawer();
  await page.focus("#suggestions button");
  await page.evaluate(() => {
    fake.kept = document.querySelector("#suggestions button");
    fake.updated();
  });
  await page.waitForTimeout(100);
  assert.ok(
    await page.evaluate(
      () => fake.kept.isConnected && document.activeElement === fake.kept,
    ),
  );
  await page.close();
});

test("Act shows off while the page is not shared", { skip }, async () => {
  const page = await drawer();
  const act = () =>
    page.evaluate(() => {
      const el = document.querySelector("#act");
      return [el.checked, el.disabled, el.parentElement.title];
    });
  const [, , title] = await act();
  await page.evaluate(() => document.querySelector("#include").click());
  assert.deepEqual(await act(), [
    false,
    true,
    "Share the page to let Jatayu act in it",
  ]);
  await page.evaluate(() => document.querySelector("#include").click());
  assert.deepEqual(await act(), [true, false, title]);
  assert.deepEqual(await page.evaluate(() => fake.sent), []);
  await page.close();
});

test("Act can be taken back whatever page is in front", { skip }, async () => {
  const page = await drawer();
  await say(page, "go");
  await call(page, "one");
  const act = () =>
    page.evaluate(() => {
      const el = document.querySelector("#act");
      return [el.checked, el.disabled];
    });
  await page.evaluate(() => {
    fake.front.url = "https://other.example/?q=" + "x".repeat(3000);
    fake.updated();
  });
  await page.waitForFunction(() =>
    document.querySelector("#page").textContent.includes("can’t be shared"),
  );
  assert.deepEqual(await act(), [true, false]);
  await page.evaluate(() => document.querySelector("#act").click());
  assert.ok(await page.evaluate(() => fake.drivers[0].stopped()));
  const [result] = await answers(page, 1);
  assert.equal(result.error, OFF);
  // Nothing acts now, and nothing could here.
  await page.evaluate(() => document.querySelector("#act").click());
  await page.evaluate(() => fake.updated());
  await page.waitForFunction(() => document.querySelector("#act").disabled);
  await page.close();
});

test("a drawer opened again goes on counting elements", { skip }, async () => {
  const page = await drawer();
  const kept = () =>
    page.evaluate(() => {
      const saved = fake.sent.map(([, what]) => Object.entries(what)[0]);
      return saved.filter(([key]) => key !== "act").at(-1)[1];
    });
  await page.evaluate(() => {
    fake.first = (options) => {
      options.numbers.last = 12;
      return { url: fake.front.url, title: "Shop", text: "x" };
    };
  });
  await say(page, "go");
  assert.equal((await kept()).last, 12);
  await page.evaluate(() => fake.line({ type: "conversation", id: "c1" }));
  await call(page, "one");
  await page.evaluate(() => {
    fake.drivers[0].options.numbers.last = 40;
    fake.calls[0].resolve({ ok: true, result: { done: "Did it." } });
  });
  await answers(page, 1);
  const left = await kept();
  assert.deepEqual([left.id, left.last], ["c1", 40]);
  await page.close();

  const again = await drawer(left);
  const from = () =>
    again.evaluate(() => fake.drivers.at(-1).options.numbers.last);
  await say(again, "and then");
  assert.equal(await from(), 40);
  assert.equal(await again.evaluate(() => fake.asks[0].conversationId), "c1");
  await again.evaluate(() => document.querySelector("#new").click());
  await say(again, "something else");
  assert.equal(await from(), 0);
  await again.close();
});

test("a card shows the new value, then what it was", { skip }, async () => {
  const page = await drawer();
  await say(page, "go");
  await call(page, "one");
  await askCard(page, {
    lines: [{ label: "Name", value: "New", was: "old ".repeat(500) }],
  });
  const value = page.locator(".ask dd");
  assert.match(await value.innerText(), /^New\nwas old/);
  assert.equal(await value.getAttribute("tabindex"), "0");
  await page.close();
});

test(
  "a call has one deadline, from when it arrives",
  {
    skip,
  },
  async () => {
    const page = await drawer();
    await say(page, "go");
    await call(page, "one");
    // The second waits behind the first, and its time runs meanwhile.
    const before = await page.evaluate(() => {
      const at = Date.now();
      fake.line({ type: "tab", callId: "two", tool: "tab_click" });
      return at;
    });
    await page.waitForTimeout(1500);
    await page.evaluate(() => fake.calls[0].resolve({ ok: false, error: "x" }));
    await page.waitForFunction(() => fake.calls.length === 2);
    const until = await page.evaluate(() => fake.calls[1].until);
    const whole = 9.5 * 60 * 1000;
    assert.ok(until >= before + whole, String(until - before));
    assert.ok(until < before + whole + 1000, String(until - before));

    // A card gets what the driver says is left, and one given nothing the
    // whole.
    for (const [ms, wait] of [
      [90000, 90000],
      [undefined, whole],
    ]) {
      await page.evaluate(
        (ms) => void fake.calls.at(-1).options.ask({ title: "T" }, ms),
        ms,
      );
      assert.equal(await page.evaluate(() => fake.waits.at(-1)), wait);
      await page.click(".card-no");
    }
    await page.evaluate(
      () => void fake.calls.at(-1).options.access(fake.front.url, 80000),
    );
    assert.equal(await page.evaluate(() => fake.waits.at(-1)), 80000);
    await page.close();
  },
);

test(
  "a call the app gave up ends the turn",
  {
    skip,
  },
  async () => {
    const no = '{"taken":false}';
    for (const [replies, ended] of [
      [[no], true],
      // The first may have arrived and its answer been lost.
      [[null, no], false],
      [["not json"], false],
      [['{"taken":true}'], false],
    ]) {
      const page = await drawer();
      await page.evaluate((r) => (fake.taken = r), replies);
      await say(page, "go");
      await call(page, "one");
      await page.evaluate(() =>
        fake.calls[0].resolve({ ok: true, result: { done: "Clicked." } }),
      );
      await answers(page, replies.length);
      await page.waitForTimeout(100);
      assert.equal(
        await page.evaluate(() => fake.drivers[0].stopped()),
        ended,
        JSON.stringify(replies),
      );
      if (ended) {
        await page.waitForSelector("#send:not([hidden])");
        assert.match(
          await page.textContent("#log"),
          /The connection dropped\./,
        );
        assert.equal(await page.evaluate(() => fake.results.length), 1);
      }
      await page.close();
    }
  },
);

test(
  "a web page that cannot be shared is not one to act in",
  {
    skip,
  },
  async () => {
    for (const [url, drivers, chip] of [
      // Too long an address.
      ["https://shop.example/?q=" + "x".repeat(3000), 0, "can’t be shared"],
      ["chrome://newtab/", 1, "can’t be shared"],
    ]) {
      const page = await drawer();
      await page.evaluate((u) => {
        fake.front.url = u;
        fake.save = () => ({ page: { url: u, text: "plain" } });
        fake.updated();
      }, url);
      await page.waitForFunction(
        (words) => document.querySelector("#page").textContent.includes(words),
        chip,
      );
      const act = await page.evaluate(() => {
        const el = document.querySelector("#act");
        return [el.checked, el.disabled];
      });
      assert.deepEqual(act, drivers ? [true, false] : [false, true]);
      await say(page, "go");
      assert.equal(await page.evaluate(() => fake.drivers.length), drivers);
      const [body] = await page.evaluate(() => fake.asks);
      assert.equal(body.act, drivers ? true : undefined);
      assert.equal(body.page, undefined);
      await page.close();
    }
  },
);

const NEWER = "1.0.0.14-77b0e5aa/background.js";

// What the background writes to storage.session, and the drawer hears of it.
const offerChanges = (page, offer) =>
  page.evaluate((offer) => {
    fake.ready = offer;
    for (const fn of fake.listeners) fn({ updateReady: {} }, "session");
  }, offer);

test("a newer version waiting is offered", { skip }, async () => {
  const page = await drawer(undefined, NEWER);
  await page.waitForSelector("#update", { state: "visible" });
  await page.close();
});

test("an offer that comes and goes is followed", { skip }, async () => {
  const page = await drawer();
  assert.ok(await page.isHidden("#update"));
  await offerChanges(page, NEWER);
  await page.waitForSelector("#update", { state: "visible" });
  await offerChanges(page, null);
  await page.waitForSelector("#update", { state: "hidden" });
  await page.close();
});

test("Update is not offered while a reply runs", { skip }, async () => {
  const page = await drawer(undefined, NEWER);
  await page.waitForSelector("#update", { state: "visible" });
  await say(page, "go");
  await page.waitForSelector("#update", { state: "hidden" });
  // Nor when the offer is written again meanwhile.
  await offerChanges(page, NEWER);
  await page.waitForTimeout(100);
  assert.ok(await page.isHidden("#update"));
  await page.evaluate(() => {
    fake.line({ type: "finished" });
    fake.end();
  });
  await page.waitForSelector("#update", { state: "visible" });
  await page.close();
});

test("Update asks for it, and a no is said", { skip }, async () => {
  const page = await drawer(undefined, NEWER);
  await page.evaluate(() => {
    fake.save = () =>
      new Promise((resolve) => {
        fake.refuse = () =>
          resolve({ ok: false, error: "Jatayu is still working." });
      });
  });
  await page.click("#update-now");
  await page.waitForFunction(() => fake.refuse);
  assert.deepEqual(await page.evaluate(() => fake.saves), [
    { type: "updateNow" },
  ]);
  assert.ok(await page.isDisabled("#update-now"));
  await page.evaluate(() => fake.refuse());
  await page.waitForSelector("#toast", { state: "visible" });
  assert.equal(await page.textContent("#toast"), "Jatayu is still working.");
  assert.ok(await page.isEnabled("#update-now"));
  assert.ok(await page.isVisible("#update"));
  await page.close();
});
