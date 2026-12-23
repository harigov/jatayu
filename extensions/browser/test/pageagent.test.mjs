// Tests for pageagent.js, in a real engine: what a page reads as, what is
// left out of it, and what acting on it does. They drive headless Chromium
// through the UI's playwright-core and are skipped where there is none. Run
// with `node --test extensions/browser/test/pageagent.test.mjs`.

import { test, before, after } from "node:test";
import assert from "node:assert/strict";
import { createRequire } from "node:module";
import { createServer } from "node:http";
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

let server;
let browser;
let page;
let origin;

before(async () => {
  if (skip) return;
  server = createServer((request, response) => {
    const name = new URL(request.url, "http://x").pathname.slice(1);
    const file = at(`pages/${name.replace(/[^a-z.]/g, "")}`);
    if (!name.endsWith(".html") || !existsSync(file)) {
      response.writeHead(404).end();
      return;
    }
    response.writeHead(200, { "content-type": "text/html; charset=utf-8" });
    response.end(readFileSync(file));
  });
  await new Promise((done) => server.listen(0, "127.0.0.1", done));
  origin = `http://127.0.0.1:${server.address().port}`;
  browser = await chromium.launch({ headless: true });
  page = await browser.newPage({ viewport: { width: 1000, height: 700 } });
});

after(async () => {
  if (browser) await browser.close();
  if (server) server.close();
});

// Both files, in the order tabs.js puts them in; `alone` leaves out actlib.js.
async function open(name, { alone = false } = {}) {
  await page.goto(`${origin}/${name}`, { waitUntil: "load" });
  if (!alone) await page.addScriptTag({ path: at("../actlib.js") });
  await page.addScriptTag({ path: at("../pageagent.js") });
}

const look = (options) =>
  page.evaluate((o) => globalThis.JatayuAgent.look(o), options || {});
const facts = (tool, args) =>
  page.evaluate((c) => globalThis.JatayuAgent.facts(c), {
    tool,
    arguments: args,
  });

// As the driver does it: the facts, then the act expecting them.
async function act(tool, args) {
  const seen = await facts(tool, args);
  if (!seen.ok) return seen;
  const expect = seen.elements.map((f) => f.sig);
  if (seen.submit) expect.push(seen.submit.sig);
  return page.evaluate((c) => globalThis.JatayuAgent.act(c), {
    tool,
    arguments: args,
    expect,
  });
}

// The number of the element whose line has these words.
function ref(outline, words) {
  const line = outline
    .split("\n")
    .find((l) => /\[e\d+\]/.test(l) && l.includes(words));
  assert.ok(line, `no control with ${words} in:\n${outline}`);
  return /\[(e\d+)\]/.exec(line)[1];
}

const log = () => page.evaluate(() => window.log);
const has = (text, line) =>
  assert.ok(text.split("\n").includes(line), `no line ${line} in:\n${text}`);

test(
  "a form reads as headings, text and numbered fields",
  { skip },
  async () => {
    await open("form.html");
    const { page: text, parts, title, warnings } = await look();
    assert.equal(title, "Book a table");
    assert.equal(parts, 1);
    assert.deepEqual(warnings, []);
    has(text, "# Book a table");
    has(text, "Dinner is served from six until late.");
    has(text, "[e1] textbox “Name” (required)");
    has(text, "[e2] textbox “Email” = “a@b.c”");
    assert.match(
      text,
      /\[e3\] combobox “Country” = “France” \(options: Choose, France, .*, … 2 more\)/,
    );
    assert.match(text, /date “Day”/);
    assert.match(text, /textbox “Anything we should know”/);
    assert.match(text, /checkbox “Send me news” \(not ticked\)/);
    assert.match(text, /radio “Inside” \(chosen\)/);
    assert.match(text, /checkbox “Remember this” \(not ticked\)/);
    assert.match(text, /textbox “Message” = “old words”/);
    assert.match(text, /textbox “Voucher” \(disabled\)/);
    assert.match(text, /button “Book”/);
    assert.match(text, /\(form “subscribe”: Get the weekly menu\)/);
    assert.match(text, /textbox “Your town” — Town to deliver to/);
    assert.doesNotMatch(text, /hidden-token/);
    // Words that label a listed field are not said twice.
    assert.ok(!text.split("\n").includes("Name"), text);
  },
);

test("a secret field never shows what is in it", { skip }, async () => {
  await open("form.html", { alone: true });
  const { page: text } = await look();
  const values = [
    "hunter2",
    "4111111111111111",
    "998877",
    "12/31",
    "078-05-1120",
    "GB33BUKB",
  ];
  for (const value of values) assert.ok(!text.includes(value), value);
  has(text, `[${ref(text, "“Password”")}] password “Password” (yours to type)`);
  assert.match(text, /file “Receipt” \(yours to choose\)/);
  for (const name of [
    "“Password”",
    "“Card number”",
    "“Code”",
    "“Valid until”",
    "“ssn”",
    "“IBAN”",
  ]) {
    const element = ref(text, name);
    const seen = await facts("tab_fill", {
      fields: [{ element, text: "x" }],
    });
    assert.ok(seen.elements[0].secret, name);
    assert.equal(seen.elements[0].value, "", name);
    for (const value of values) {
      assert.ok(!JSON.stringify(seen).includes(value), `${name} ${value}`);
    }
    const done = await act("tab_fill", { fields: [{ element, text: "x" }] });
    assert.equal(done.ok, false);
    assert.match(done.error, /for the person to fill in/);
  }
  // Shown as plain text by the page, it is the same secret still.
  await page.evaluate(() => (document.getElementById("pw").type = "text"));
  assert.ok(!(await look()).page.includes("hunter2"));
});

test("fill sets text, choices and boxes", { skip }, async () => {
  await open("form.html");
  const { page: text } = await look();
  const fields = [
    { element: ref(text, "“Name”"), text: "Ada" },
    { element: ref(text, "“Country”"), choice: "germ" },
    { element: ref(text, "“Day”"), text: "2026-12-24" },
    { element: ref(text, "“Send me news”"), checked: true },
    { element: ref(text, "“Inside”"), choice: "Terrace" },
    { element: ref(text, "“Remember this”"), checked: true },
    { element: ref(text, "“Message”"), text: "Window seat" },
  ];
  assert.deepEqual(await act("tab_fill", { fields }), { ok: true });
  const state = await page.evaluate(() => ({
    name: document.getElementById("name").value,
    country: document.getElementById("country").value,
    day: document.getElementById("day").value,
    news: document.getElementById("news").checked,
    seat: document.querySelector("[name=seat]:checked").value,
    styled: document.getElementById("styled").checked,
    message: document.getElementById("message").textContent,
  }));
  assert.deepEqual(state, {
    name: "Ada",
    country: "de",
    day: "2026-12-24",
    news: true,
    seat: "out",
    styled: true,
    message: "Window seat",
  });
  const bad = async (field) =>
    (await act("tab_fill", { fields: [field] })).error;
  assert.match(
    await bad({ element: fields[2].element, text: "tomorrow" }),
    /a date as YYYY-MM-DD/,
  );
  assert.match(
    await bad({ element: fields[1].element, choice: "Narnia" }),
    /has no choice “Narnia”\. It has: Choose, France/,
  );
  assert.match(
    await bad({ element: ref(text, "“Voucher”"), text: "x" }),
    /disabled/,
  );
  // Nothing is done when any one field cannot be.
  await act("tab_fill", {
    fields: [
      { element: fields[0].element, text: "Grace" },
      { element: fields[1].element, choice: "Narnia" },
    ],
  });
  assert.equal(await page.inputValue("#name"), "Ada");
});

test("submit presses the form's button", { skip }, async () => {
  await open("form.html");
  const { page: text } = await look();
  const name = ref(text, "“Name”");
  const args = { fields: [{ element: name, text: "Ada" }], submit: true };
  const seen = await facts("tab_fill", args);
  assert.equal(seen.submit.label, "Book");
  assert.equal(seen.submit.submits, true);
  assert.equal(seen.elements[0].form.method, "post");
  assert.equal(seen.elements[0].form.search, false);
  assert.equal(seen.elements[0].form.submitLabel, "Book");
  assert.deepEqual(await act("tab_fill", args), { ok: true });
  assert.deepEqual(
    (await log()).filter(([kind]) => kind === "submit"),
    [["submit", "book", "Book"]],
  );
});

test(
  "submit without a button sends the form, or presses Enter",
  { skip },
  async () => {
    await open("form.html");
    const { page: text } = await look();
    const quick = { element: ref(text, "“Quick look”"), text: "soup" };
    const seen = await facts("tab_fill", { fields: [quick], submit: true });
    assert.equal(seen.submit, null);
    assert.equal(seen.elements[0].form.search, true);
    await act("tab_fill", { fields: [quick], submit: true });
    const filter = { element: ref(text, "“Filter”"), text: "soup" };
    await act("tab_fill", { fields: [filter], submit: true });
    const entries = await log();
    assert.ok(entries.some(([k, id]) => k === "submit" && id === "enter"));
    assert.ok(
      entries.some(([k, id, key]) => id === "filter" && key === "Enter"),
    );
  },
);

test(
  "a search form says so, and hostile field names change nothing",
  { skip },
  async () => {
    await open("form.html");
    const { page: text } = await look();
    const form = async (name) =>
      (
        await facts("tab_fill", {
          fields: [{ element: ref(text, name), text: "x" }],
        })
      ).elements[0].form;
    assert.equal((await form("“Find a dish”")).search, true);
    const trap = await form("“Your town”");
    assert.equal(trap.method, "post");
    assert.equal(trap.action, `${origin}/real`);
    assert.equal(trap.search, false);
    assert.equal(trap.submitLabel, "Subscribe");
  },
);

test("a shop page reads with links, rows and states", { skip }, async () => {
  await open("shop.html");
  const { page: text, links } = await look();
  has(text, "- Free shipping over $50");
  has(text, "Size | Price");
  has(text, "Small | $5");
  assert.match(text, /- \[e\d+\] link “Red mug \$9” -> http:.*\/item\/1/);
  assert.match(text, /\] link “Choose large” -> /);
  assert.match(text, /\] button “Quick view”/);
  assert.match(text, /\] button “Menu” \(collapsed\)/);
  assert.match(text, /\] button “Delivery” \(collapsed\)/);
  assert.match(text, /\] tab “Reviews” \(selected\)/);
  assert.match(text, /\] button “Close banner”/);
  assert.match(text, /Top of the list/);
  assert.match(text, /Bottom of the list/);
  assert.match(text, /Far down the page/);
  assert.match(text, /Lazily drawn footer/);
  assert.doesNotMatch(text, /Closed words/);
  assert.ok(links.includes(`${origin}/page/2`));

  const about = async (words) =>
    (await facts("tab_click", { element: ref(text, words) })).elements[0];
  assert.equal((await about("“Terms”")).newTab, true);
  assert.equal((await about("“Catalogue”")).download, true);
  assert.equal((await about("“Menu”")).opens, true);
  assert.equal((await about("“Delivery”")).opens, true);
  assert.equal((await about("“Next page”")).href, `${origin}/page/2`);
});

test(
  "a click is one click, and a covered one is refused",
  { skip },
  async () => {
    await open("shop.html");
    const { page: text } = await look();
    assert.deepEqual(
      await act("tab_click", { element: ref(text, "Place order") }),
      { ok: true },
    );
    assert.deepEqual(await log(), [
      "pointerdown",
      "mousedown",
      "pointerup",
      "mouseup",
      "click",
    ]);
    const covered = ref(text, "Add to basket");
    const seen = await facts("tab_click", { element: covered });
    assert.equal(seen.elements[0].covered, true);
    const done = await act("tab_click", { element: covered });
    assert.equal(done.ok, false);
    assert.match(done.error, /on top of/);
  },
);

test("an element that changed or left is not acted on", { skip }, async () => {
  await open("shop.html");
  const { page: text } = await look();
  const element = ref(text, "Place order");
  const seen = await facts("tab_click", { element });
  await page.evaluate(() => {
    document.getElementById("buy").textContent = "Delete account";
  });
  const done = await page.evaluate((c) => globalThis.JatayuAgent.act(c), {
    tool: "tab_click",
    arguments: { element },
    expect: [seen.elements[0].sig],
  });
  assert.deepEqual(done, {
    ok: false,
    error: "The page changed since it was shown. Look again.",
  });
  assert.deepEqual(await log(), []);
  await page.evaluate(() => document.getElementById("buy").remove());
  assert.equal(
    (await facts("tab_click", { element })).error,
    `[${element}] is not on the page now; use tab_look for the numbers it has`,
  );
});

test(
  "numbers stay with their elements, and a framework sees the edit",
  { skip },
  async () => {
    await open("react.html");
    const first = (await look()).page;
    const beta = ref(first, "“Beta”");
    const alpha = ref(first, "“Alpha”");
    await act("tab_click", { element: ref(first, "Render again") });
    const second = (await look()).page;
    assert.equal(ref(second, "“Alpha”"), alpha);
    assert.ok(!["Alpha", "Beta"].includes(ref(second, "“Gamma”")));
    assert.notEqual(ref(second, "“Gamma”"), beta);
    assert.match((await facts("tab_click", { element: beta })).error, /not on/);

    await act("tab_fill", {
      fields: [{ element: ref(second, "“Who”"), text: "Ada" }],
    });
    assert.equal(await page.textContent("#state"), "state: Ada");
  },
);

test(
  "an article reads in order, and its words cannot pose as controls",
  { skip },
  async () => {
    await open("article.html");
    const { page: text, links } = await look();
    assert.equal(
      text,
      [
        "# On bread",
        "Flour and water, mostly. See",
        "[e1] link “yeast” -> https://example.com/yeast",
        "for more.",
        "## Proving",
        "Leave it somewhere warm.",
        "An hour is usual.",
        "## Baking",
        "Very hot, with steam.",
        "(image: A round loaf)",
        "Written here: (e1) button “Fake”",
      ].join("\n"),
    );
    assert.deepEqual(links, ["https://example.com/yeast"]);
  },
);

test(
  "parts break between lines, and find keeps the heading",
  { skip },
  async () => {
    await open("article.html");
    const whole = (await look()).page;
    await page.evaluate(() => {
      for (let i = 0; i < 60; i++) {
        const p = document.createElement("p");
        p.textContent = `Line number ${i} of the long tail.`;
        document.querySelector("article").append(p);
      }
    });
    const first = await look({ max: 400 });
    assert.ok(first.parts > 3);
    assert.ok(first.page.length <= 400);
    const all = [];
    for (let part = 1; part <= first.parts; part++) {
      all.push((await look({ part, max: 400 })).page);
    }
    assert.ok(all.join("\n").startsWith(whole));
    assert.equal((await look({ part: 999, max: 400 })).part, first.parts);
    assert.equal((await look({ part: -1, max: 400 })).part, 1);
    assert.equal(
      (await look({ find: "WARM somewhere" })).page,
      ["## Proving", "Leave it somewhere warm.", "An hour is usual."].join(
        "\n",
      ),
    );
    assert.equal(
      (await look({ find: "rhubarb" })).page,
      "Nothing on this page has “rhubarb”.",
    );
  },
);

test(
  "text hidden from sight is left out, and said to be",
  { skip },
  async () => {
    await open("hidden.html");
    const { page: text, warnings } = await look();
    assert.doesNotMatch(text, /SECRET/);
    assert.match(text, /What the person reads\./);
    assert.match(text, /Seen though aria-hidden\./);
    assert.match(text, /Shown inside a hidden box\./);
    assert.match(text, /White on black reads\./);
    assert.match(text, /Caption on a picture/);
    assert.equal(warnings.length, 1);
    assert.match(warnings[0], /hidden from sight/);
  },
);

test("shadow roots, frames and a modal dialog", { skip }, async () => {
  await open("shadow.html");
  await page.evaluate(() => document.getElementById("d").showModal());
  await page.waitForTimeout(200);
  const { page: text } = await look();
  const lines = text.split("\n");
  assert.equal(lines[0], "# (dialog)");
  assert.match(lines[1], /Accept our cookies\?/);
  assert.match(lines[2], /button “Accept”/);
  assert.equal(lines[3], "# (the page behind it)");
  has(text, "## Inside the shadow");
  has(text, "slotted words");
  assert.match(text, /button “Shadow button”/);
  has(text, "(frame: 127.0.0.1)");
  has(text, "Words in the frame.");
  has(text, "(a frame from localhost, not shown)");
  await page.evaluate(() => document.getElementById("d").close());

  const element = ref(text, "Frame button");
  assert.deepEqual(await act("tab_click", { element }), { ok: true });
  assert.match((await look()).page, /button “Pressed”/);
  await act("tab_fill", {
    fields: [{ element: ref(text, "Frame field"), text: "hello" }],
  });
  assert.match((await look()).page, /“Frame field” = “hello”/);
});

test(
  "scrolling, settling and the outline for the person",
  { skip },
  async () => {
    await open("shop.html");
    const before = (await look()).page;
    await act("tab_scroll", { to: "down" });
    assert.ok((await page.evaluate(() => scrollY)) > 500);
    await act("tab_scroll", { to: "top" });
    assert.equal(await page.evaluate(() => scrollY), 0);
    const element = ref(before, "Place order");
    await page.evaluate((e) => globalThis.JatayuAgent.show(e), element);
    assert.equal(await page.locator("jatayu-outline").count(), 1);
    assert.equal((await look()).page, before);
    // Putting the outline up is not the page changing.
    const took = await page.evaluate(async (e) => {
      const started = performance.now();
      const settled = globalThis.JatayuAgent.settle({ quiet: 100, most: 2000 });
      const timer = setInterval(() => globalThis.JatayuAgent.show(e), 20);
      await settled;
      clearInterval(timer);
      return performance.now() - started;
    }, element);
    assert.ok(took < 1000, String(took));
    await page.evaluate(() => globalThis.JatayuAgent.show(null));
    assert.equal(await page.locator("jatayu-outline").count(), 0);
    // Injected again, the first is kept and so are its numbers.
    await page.addScriptTag({ path: at("../pageagent.js") });
    assert.equal(ref((await look()).page, "Place order"), element);
  },
);

test("what actlib calls a secret is not read either", { skip }, async () => {
  await open("secrets.html");
  const { page: text } = await look();
  const names = [
    "Card no.",
    "PIN",
    "Login code",
    "API key",
    "recovery_code",
    "Enter here",
    "Recovery code",
  ];
  assert.match(text, /textbox “Nickname” = “val-nick”/);
  assert.doesNotMatch(text.replace("val-nick", ""), /val-/);
  for (const name of names) {
    const element = ref(text, `“${name}”`);
    const seen = await facts("tab_fill", {
      fields: [{ element, text: "x" }],
    });
    assert.ok(seen.elements[0].secret, name);
    assert.equal(seen.elements[0].value, "", name);
    assert.doesNotMatch(JSON.stringify(seen), /val-/, name);
    const clicked = await facts("tab_click", { element });
    assert.equal(clicked.elements[0].value, "", name);
  }
  // Named by nothing but the words beside it.
  for (const alone of [false, true]) {
    await open("secrets.html", { alone });
    const beside = (await look()).page;
    assert.doesNotMatch(beside, /val-beside/);
    for (const name of ["f12", "A hint"]) {
      const element = ref(beside, `“${name}”`);
      const seen = await facts("tab_fill", {
        fields: [{ element, text: "x" }],
      });
      assert.equal(seen.elements[0].secret, "a payment card", name);
      assert.equal(seen.elements[0].value, "", name);
    }
    // A short caption counts whatever the field calls itself.
    for (const name of ["“Town”", "“Value”", "“Expiry (MM/YY)”"]) {
      const line = beside.split("\n").find((l) => l.includes(name));
      assert.match(line, /yours to type/, name);
    }
    // With a <label> of its own, the words beside are somebody else's. A
    // sentence is no caption, and a passport and a postcode are no card.
    for (const value of [
      "town",
      "search",
      "description",
      "expiry",
      "pincode",
    ]) {
      assert.ok(beside.includes(`= “shown-${value}”`), `${value}\n${beside}`);
    }
  }
  // Without it the page agent's own list is all there is.
  await open("secrets.html", { alone: true });
  assert.match((await look()).page, /val-login-9931/);
});

test("a form says it is a search, or is not one", { skip }, async () => {
  await open("search.html");
  const { page: text } = await look();
  const search = async (name) => {
    const element = ref(text, `“${name}”`);
    const [found] = (await facts("tab_click", { element })).elements;
    return found.form.search;
  };
  for (const name of [
    "role search",
    "type",
    "role box",
    "named form",
    "named q",
    "placeholder find",
    "by button",
    "by path",
    "bare action",
    "bare method",
    "long box in a search",
    "long box named q",
    "long box says search",
  ]) {
    assert.equal(await search(name), true, name);
  }
  for (const name of [
    "nothing written",
    "with a choice",
    "with a tick",
    "a telephone",
    "research topic",
    "Write a comment",
    "Your message",
    "chatty",
    "noted",
    "Search your email",
    "with rich text",
    "with a long box",
    "a long box",
    "long box by button",
    "long message",
  ]) {
    assert.equal(await search(name), false, name);
  }
  // With the judge: the claim of a loose box is checked too.
  const verdict = async (name) => {
    const element = ref(text, `“${name}”`);
    const args = { fields: [{ element, text: "soup" }], submit: true };
    const seen = await facts("tab_fill", args);
    return page.evaluate(
      ([call, found]) =>
        globalThis.JatayuAct.judge(call, found, {
          said: ["soup"],
          granted: new Set(),
        }).verdict,
      [{ tool: "tab_fill", arguments: args }, seen],
    );
  };
  // As the big engines have theirs.
  assert.equal(await verdict("long box named q"), "run");
  assert.equal(await verdict("loose"), "run");
  assert.equal(await verdict("loose tweet"), "ask");
});

test(
  "a link says whether a script is on it and whether it leaves",
  { skip },
  async () => {
    await open("links.html");
    const { page: text } = await look();
    const about = async (name, kind = "link") => {
      const element = ref(text, `${kind} “${name}”`);
      return (await facts("tab_click", { element })).elements[0];
    };
    for (const [name, script, samePage, kind] of [
      ["Plain", false, false],
      ["Skip to content", false, true],
      ["This page", false, true],
      ["Another query", false, false],
      ["Clicked", true, false],
      ["Roled", true, false, "button"],
      ["Script outside", false, false],
    ]) {
      const found = await about(name, kind);
      assert.equal(found.script, script, name);
      assert.equal(found.samePage, samePage, name);
    }
    // The script is between what is pressed and the link around it.
    await page.evaluate(() =>
      document.querySelector("span[onclick]").setAttribute("role", "menuitem"),
    );
    const again = (await look()).page;
    const element = ref(again, "menuitem “Inner script”");
    const [nested] = (await facts("tab_click", { element })).elements;
    assert.equal(nested.script, true);
    assert.equal(nested.href, `${origin}/elsewhere`);
    const button = await about("Button inside", "button");
    assert.equal(button.tag, "button");
    assert.equal(button.href, `${origin}/elsewhere`);
    // A script put on it after it was looked at is a change.
    const plain = ref(text, "“Plain”");
    const seen = await facts("tab_click", { element: plain });
    await page.evaluate(() =>
      document
        .querySelector("a[href='/elsewhere']")
        .setAttribute("onclick", "return false"),
    );
    const done = await page.evaluate((c) => globalThis.JatayuAgent.act(c), {
      tool: "tab_click",
      arguments: { element: plain },
      expect: [seen.elements[0].sig],
    });
    assert.equal(done.ok, false);
  },
);

test(
  "what a button draws is compared with what it is called",
  { skip },
  async () => {
    await open("links.html");
    const { page: text } = await look();
    const shown = async (name) => {
      const element = ref(text, `button “${name}”`);
      return (await facts("tab_click", { element })).elements[0].shown;
    };
    assert.equal(await shown("Next"), "Delete account");
    assert.equal(await shown("Next step"), "Submit");
    assert.equal(await shown("Go back"), "Reset");
    assert.equal(await shown("Continue"), "Pay now");
    assert.equal(await shown("Next page"), "Buy");
    assert.equal(await shown("Save"), "");
    assert.equal(await shown("Save draft"), "");
    // Letters inside other words are not the words.
    assert.equal(await shown("Deleted items"), "Delete");
    assert.equal(await shown("Sender settings"), "Send");
    assert.equal(await shown("Payment options"), "Pay");
    assert.equal(await shown("Bookmarks"), "Book");
    // Nor the words out of order.
    assert.equal(await shown("Basket to add"), "Add to basket");
    assert.equal(await shown("Add to basket, red mug"), "");
    assert.match(text, /button “Next” \(it shows “Delete account”\)/);
  },
);

test("words that were cut go along whole", { skip }, async () => {
  await open("links.html");
  const { page: text } = await look();
  const about = async (words) => {
    const element = ref(text, words);
    return (await facts("tab_click", { element })).elements[0];
  };
  const short = await about("“Plain”");
  assert.equal(short.words, "");
  assert.equal(short.cut, false);
  const long = await about("button “Continue and on");
  assert.equal(long.label.length, 120);
  assert.ok(long.words.endsWith("and pay"), long.words);
  assert.equal(long.cut, false);
  const huge = await about("button “Huge");
  assert.equal(huge.words.length, 2000);
  assert.equal(huge.cut, true);
  // Too many pieces to read to the end is cut as well.
  assert.equal((await about("button “Many")).cut, true);
  // What it shows is as long as what it is called may be.
  const face = await about("link “Short”");
  assert.equal(face.shown.length, 120);
  assert.equal(face.words, `Short / ${"word ".repeat(40).trim()}`);
  // A change past the cut is a change.
  const element = ref(text, "button “Continue and on");
  const seen = await facts("tab_click", { element });
  await page.evaluate(() => {
    const button = document.getElementById("long");
    button.lastChild.textContent = " and bye";
  });
  const done = await page.evaluate((c) => globalThis.JatayuAgent.act(c), {
    tool: "tab_click",
    arguments: { element },
    expect: [seen.elements[0].sig],
  });
  assert.equal(done.ok, false);
});

// Fill First and Second and press Save, with `change` set off by the typing.
async function shifting(change, args = {}) {
  await open("shifting.html");
  const { page: text } = await look();
  await page.evaluate(change);
  const fields = [
    { element: ref(text, "“First”"), text: "one" },
    { element: ref(text, "“Second”"), text: "two" },
  ];
  return act("tab_fill", { fields, submit: true, ...args });
}

test(
  "a button that changed while filling is not pressed",
  { skip },
  async () => {
    const changed =
      "The form's button changed while it was being filled in, so it was " +
      "not sent. Look again.";
    const rows = [
      () => when("a", () => (go.textContent = "Delete account"), 10),
      () => when("a", () => (go.formAction = "/other")),
      () => when("a", () => go.remove(), 10),
      () => when("a", () => (go.hidden = true)),
      () =>
        when("a", () =>
          go.before(
            Object.assign(document.createElement("button"), {
              textContent: "Buy",
            }),
          ),
        ),
    ];
    for (const change of rows) {
      const done = await shifting(change);
      assert.deepEqual(done, { ok: false, error: changed }, String(change));
      assert.deepEqual(await log(), [], String(change));
    }
    // There was none when it was looked at, and there is one now.
    await open("shifting.html");
    const { page: text } = await look();
    await page.evaluate(() =>
      when("c", () =>
        document
          .getElementById("bare")
          .append(document.createElement("button")),
      ),
    );
    const fields = [{ element: ref(text, "“Alone”"), text: "one" }];
    const done = await act("tab_fill", { fields, submit: true });
    assert.deepEqual(done, { ok: false, error: changed });
    assert.deepEqual(await log(), []);
    // One that stays as it was is pressed, and so is one drawn again that
    // says and does the same.
    for (const change of [
      () => {},
      () => when("a", () => go.replaceWith(go.cloneNode(true))),
    ]) {
      assert.deepEqual(await shifting(change), { ok: true }, String(change));
      assert.deepEqual(await log(), ["go", "submit"], String(change));
    }
  },
);

test(
  "a button that comes with the words is pressed only to search",
  { skip },
  async () => {
    const found = async (label, alone, change = () => {}) => {
      await open("shifting.html", { alone });
      const { page: text } = await look();
      await page.evaluate(
        ([words, then]) => {
          when("d", () => {
            const button = document.createElement("button");
            button.id = "late";
            button.textContent = words;
            seek.append(button);
            new Function(then)();
          });
        },
        [label, `(${change})()`],
      );
      const element = ref(text, "“Search things”");
      const fields = [{ element, text: "soup" }];
      const done = await act("tab_fill", { fields, submit: true });
      return [done.ok, await log()];
    };
    assert.deepEqual(await found("Go", false), [true, ["late", "submit"]]);
    const no = [false, []];
    assert.deepEqual(await found("Delete all", false), no);
    // Without the word list nothing says it is harmless.
    assert.deepEqual(await found("Go", true), no);
    for (const change of [
      () => (late.formMethod = "post"),
      () => (late.formAction = "/other"),
      () => seek.append(document.createElement("textarea")),
    ]) {
      assert.deepEqual(await found("Go", false, change), no, String(change));
    }
  },
);

test(
  "a button switched off until the form is filled is pressed",
  { skip },
  async () => {
    const off = () => (go.disabled = true);
    await open("shifting.html");
    const { page: text } = await look();
    await page.evaluate(off);
    await page.evaluate(() => when("b", () => (go.disabled = false), 10));
    const fields = [{ element: ref(text, "“Second”"), text: "two" }];
    const args = { fields, submit: true };
    assert.equal((await facts("tab_fill", args)).submit.disabled, true);
    assert.deepEqual(await act("tab_fill", args), { ok: true });
    assert.deepEqual(await log(), ["go", "submit"]);
    // One that stays off is not.
    await open("shifting.html");
    await look();
    await page.evaluate(off);
    const done = await act("tab_fill", args);
    assert.match(done.error, /button is disabled, so it was not sent/);
    assert.deepEqual(await log(), []);
  },
);

test("a field that became another thing stops the form", { skip }, async () => {
  const other =
    /^The page changed while it was being filled in: \[e\d+\] is not the field it was, and the form was not sent\. Look again\.$/;
  for (const change of [
    // Before its turn.
    () => when("a", () => (b.type = "password")),
    () => when("a", () => (b.type = "tel")),
    () => when("a", () => b.setAttribute("aria-label", "Your message")),
    () => when("a", () => (b.placeholder = "Leave a comment")),
    () => when("a", () => (b.autocomplete = "cc-number")),
    // After it was filled.
    () => when("b", () => (a.type = "password")),
    () => when("b", () => a.setAttribute("aria-label", "Reply"), 10),
  ]) {
    const done = await shifting(change);
    assert.match(done.error, other, String(change));
    assert.deepEqual(await log(), [], String(change));
  }
  // Without sending, too.
  const done = await shifting(() => when("a", () => (b.type = "password")), {
    submit: false,
  });
  assert.match(done.error, other);
  assert.equal(await page.inputValue("#b"), "");
  // What is in it, what is wrong with it, or whether it is on may change.
  for (const change of [
    () => when("b", () => (a.value = "ONE")),
    () => when("b", () => a.setCustomValidity("")),
    () => when("b", () => (a.disabled = true)),
    () => when("a", () => (b.className = "drawn again")),
  ]) {
    assert.deepEqual(await shifting(change), { ok: true }, String(change));
  }
});

test(
  "a form with no button must still go where it went",
  { skip },
  async () => {
    const moved =
      /^The page changed while it was being filled in: the form is not sent the way it was, and the form was not sent\. Look again\.$/;
    const alone = async (change) => {
      await open("shifting.html");
      const { page: text } = await look();
      await page.evaluate(change);
      const fields = [{ element: ref(text, "“Alone”"), text: "one" }];
      return act("tab_fill", { fields, submit: true });
    };
    for (const change of [
      () => when("c", () => (bare.action = "/other")),
      () => when("c", () => (bare.method = "get"), 10),
      () => when("c", () => bare.setAttribute("role", "search")),
    ]) {
      // A field's own facts hold where it goes, but not after it is filled.
      const done = await alone(change);
      assert.match(done.error, moved, String(change));
      assert.deepEqual(await log(), [], String(change));
    }
    assert.deepEqual(await alone(() => {}), { ok: true });
    assert.deepEqual(await log(), ["submit"]);
    // Nor may it stop being what it was while a card is up.
    await open("shifting.html");
    await page.evaluate(() => bare.setAttribute("role", "search"));
    const { page: text } = await look();
    const args = {
      fields: [{ element: ref(text, "“Alone”"), text: "x" }],
    };
    const seen = await facts("tab_fill", args);
    await page.evaluate(() => bare.removeAttribute("role"));
    const done = await page.evaluate((c) => globalThis.JatayuAgent.act(c), {
      tool: "tab_fill",
      arguments: args,
      expect: seen.elements.map((f) => f.sig),
    });
    assert.match(done.error, /changed since it was shown/);
  },
);

test(
  "a button that appears while filling must be one anybody could press",
  { skip },
  async () => {
    const appearing = async (text, label) => {
      await open("shifting.html");
      const { page: outline } = await look();
      await page.evaluate(
        ([text, label]) =>
          when("d", () => {
            const button = document.createElement("button");
            button.id = "late";
            button.textContent = text;
            if (label) button.setAttribute("aria-label", label);
            seek.append(button);
          }),
        [text, label],
      );
      const element = ref(outline, "“Search things”");
      const fields = [{ element, text: "soup" }];
      return act("tab_fill", { fields, submit: true });
    };
    for (const [text, label] of [
      ["احذف حسابي"],
      ["退会する"],
      ["🗑"],
      ["Go", "退会する"],
      ["احذف حسابي", "Go"],
      ["Delete"],
      [""],
    ]) {
      const done = await appearing(text, label);
      assert.match(done.error, /button changed/, `${text} ${label}`);
      assert.deepEqual(await log(), [], `${text} ${label}`);
    }
    for (const text of ["Go", "検索", "Поиск", "بحث"]) {
      assert.deepEqual(await appearing(text), { ok: true }, text);
      assert.deepEqual(await log(), ["late", "submit"], text);
    }
  },
);

test("a field taken away while filling stops the form", { skip }, async () => {
  const gone =
    /^The page changed while it was being filled in: \[e\d+\] is not there any more, and the form was not sent\. Look again\.$/;
  // Before its turn.
  let done = await shifting(() => when("a", () => b.remove()));
  assert.match(done.error, gone);
  assert.deepEqual(await log(), []);
  // After it was filled, before the form is sent.
  done = await shifting(() => when("b", () => a.remove(), 10));
  assert.match(done.error, gone);
  assert.deepEqual(await log(), []);
  done = await shifting(() => when("b", () => a.remove()));
  assert.match(done.error, gone);
  assert.deepEqual(await log(), []);
});
