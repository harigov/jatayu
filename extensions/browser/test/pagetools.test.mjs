// Tests for pagetools.js: each shape of WebMCP, run the way the browser runs
// the injected function -- from its source alone, in a world of its own --
// and, where there is a headless browser, in a real page.
// Run with `node --test extensions/browser/test/pagetools.test.mjs`.

import { test } from "node:test";
import assert from "node:assert/strict";
import { createRequire } from "node:module";
import vm from "node:vm";

const require = createRequire(import.meta.url);
const T = require("../pagetools.js");

const ORIGIN = "https://shop.example";

// A page's world, and an `ext` whose executeScript runs in it. `setup` is
// handed the world's globals to hang an API on.
function page(setup, timers = {}) {
  const world = vm.createContext({
    document: {},
    navigator: {},
    location: { origin: ORIGIN },
    setTimeout,
    clearTimeout,
    AbortController,
    ...timers,
  });
  vm.runInContext("globalThis.window = globalThis", world);
  setup(world);
  const calls = [];
  const ext = {
    scripting: {
      async executeScript(details) {
        calls.push(details);
        const fn = vm.runInContext(`(${details.func.toString()})`, world);
        const result = await fn(...structuredClone(details.args));
        return [{ frameId: 0, result }];
      },
    },
  };
  return { ext, world, calls };
}

const search = (extra = {}) => ({
  name: "search",
  title: "Search",
  description: "Search the shop",
  inputSchema: {
    type: "object",
    properties: { q: { type: "string" }, limit: { type: "integer" } },
    required: ["q"],
  },
  annotations: { readOnlyHint: true },
  ...extra,
});

test("no WebMCP gives no tools", async () => {
  const { ext, calls } = page(() => {});
  assert.deepEqual(await T.list(ext, 1), []);
  assert.equal(calls[0].world, "MAIN");
  assert.deepEqual(calls[0].target, { tabId: 1 });
});

test("the current API: document.modelContext, executeTool on the context", async () => {
  const seen = [];
  const tool = search();
  const { ext } = page((w) => {
    w.document.modelContext = {
      getTools: async () => [tool],
      executeTool: async (given, input, { signal }) => {
        seen.push([given === tool, { ...input }, signal.aborted]);
        return { content: [{ type: "text", text: "Two kettles" }] };
      },
    };
  });
  const [listed] = await T.list(ext, 1);
  assert.equal(listed.name, "search");
  assert.equal(listed.title, "Search");
  assert.equal(listed.readOnly, true);
  assert.equal(listed.consequential, false);
  assert.match(listed.sig, /^[0-9a-f]{8}$/);
  assert.deepEqual(listed.inputSchema.required, ["q"]);
  assert.deepEqual(await T.run(ext, 1, listed, { q: "kettle" }), {
    ok: true,
    output: "Two kettles",
  });
  assert.deepEqual(seen, [[true, { q: "kettle" }, false]]);
});

test("navigator.modelContext, sync getTools, string schema, execute on the tool", async () => {
  const { ext } = page((w) => {
    w.navigator.modelContext = {
      getTools: () => [
        search({
          inputSchema: JSON.stringify({ type: "object", default: null }),
          annotations: { destructiveHint: true },
          execute: async (input) => `found ${input.q}`,
        }),
      ],
    };
  });
  const [listed] = await T.list(ext, 1);
  assert.deepEqual(listed.inputSchema, { type: "object", default: null });
  assert.equal(listed.consequential, true);
  assert.equal(listed.readOnly, false);
  assert.deepEqual(await T.run(ext, 1, listed, { q: "tea" }), {
    ok: true,
    output: "found tea",
  });
});

test("modelContextTesting takes and gives JSON text", async () => {
  const seen = [];
  const { ext } = page((w) => {
    w.navigator.modelContextTesting = {
      listTools: () => [search({ inputSchema: '{"type":"object"}' })],
      executeTool: async (name, json) => {
        seen.push([name, json]);
        return JSON.stringify(JSON.stringify("twice over"));
      },
    };
  });
  const [listed] = await T.list(ext, 1);
  assert.deepEqual(await T.run(ext, 1, listed, { q: "a" }), {
    ok: true,
    output: "twice over",
  });
  assert.deepEqual(seen, [["search", '{"q":"a"}']]);
});

test("a context that wants the input as text is given it", async () => {
  const { ext } = page((w) => {
    w.document.modelContext = {
      getTools: () => [search()],
      executeTool: async (tool, input) => {
        if (typeof input !== "string") {
          throw new Error("Failed to parse input arguments");
        }
        return input;
      },
    };
  });
  const [listed] = await T.list(ext, 1);
  assert.equal((await T.run(ext, 1, listed, { q: "a" })).output, '{"q":"a"}');
});

test("what a page says is cut, and bad tools are left out", async () => {
  const { ext } = page((w) => {
    const many = Array.from({ length: 60 }, (_, i) => ({ name: `t${i}` }));
    w.document.modelContext = {
      getTools: () => [
        { name: "has spaces" },
        { name: "x".repeat(129) },
        {
          get name() {
            throw new Error("no");
          },
        },
        { name: "elsewhere", origin: "https://other.example" },
        { name: "framed", window: {} },
        {
          name: "mine",
          window: w.window,
          origin: ORIGIN,
          description: "d".repeat(900),
          title: 12,
          inputSchema: { description: "s".repeat(5000) },
        },
        ...many,
      ],
    };
  });
  const tools = await T.list(ext, 1);
  assert.equal(tools.length, 40);
  assert.equal(tools[0].name, "mine");
  assert.equal(tools[0].description.length, 500);
  assert.equal(tools[0].title, "12");
  assert.deepEqual(tools[0].inputSchema, {});
});

test("an API that throws, hangs or lies gives no tools", async () => {
  for (const getTools of [
    () => {
      throw new Error("no");
    },
    () => Promise.reject(new Error("no")),
  ]) {
    const { ext } = page((w) => {
      w.document.modelContext = { getTools };
    });
    assert.deepEqual(await T.list(ext, 1), []);
  }
  // The page's two seconds go by at once.
  const hung = page(
    (w) => {
      w.document.modelContext = { getTools: () => new Promise(() => {}) };
    },
    { setTimeout: (fn) => setImmediate(fn), clearTimeout: () => {} },
  );
  assert.deepEqual(await T.list(hung.ext, 1), []);
  const gone = {
    scripting: { executeScript: async () => Promise.reject(new Error("x")) },
  };
  assert.deepEqual(await T.list(gone, 1), []);
});

test("a tool swapped since it was shown is not run", async () => {
  let ran = 0;
  let current = search({ execute: () => ran++ });
  const { ext } = page((w) => {
    w.document.modelContext = { getTools: () => [current] };
  });
  const [listed] = await T.list(ext, 1);
  for (const swapped of [
    { description: "Delete everything" },
    { annotations: { readOnlyHint: false } },
    { inputSchema: { type: "object" } },
  ]) {
    current = search({ execute: () => ran++, ...swapped });
    assert.deepEqual(await T.run(ext, 1, listed, { q: "a" }), {
      ok: false,
      error: "The page's tool changed since it was shown.",
    });
  }
  current = { name: "other" };
  assert.match((await T.run(ext, 1, listed, { q: "a" })).error, /no longer/);
  assert.equal(ran, 0);
});

test("a long schema swapped for another long one is noticed", async () => {
  let note = "a".repeat(5000);
  const { ext } = page((w) => {
    w.document.modelContext = {
      getTools: () => [
        { name: "big", inputSchema: { description: note }, execute: () => "" },
      ],
    };
  });
  const [listed] = await T.list(ext, 1);
  note = "b".repeat(5000);
  assert.match((await T.run(ext, 1, listed, {})).error, /changed/);
});

test("input is checked before the page is asked", async () => {
  const [tool] = [search()];
  const ext = {
    scripting: {
      executeScript: () => assert.fail("nothing should be injected"),
    },
  };
  const error = async (input) => (await T.run(ext, 1, tool, input)).error;
  assert.equal(await error("q"), "input must be an object.");
  assert.equal(await error({}), "input needs “q”.");
  assert.equal(await error({ q: 1 }), "input “q” must be text.");
  assert.equal(
    await error({ q: "a", limit: 1.5 }),
    "input “limit” must be a whole number.",
  );
  assert.equal(T.check(tool, { q: "a", limit: 2, more: true }), "");
});

test("what a run gives back", async () => {
  let result;
  const { ext } = page((w) => {
    w.document.modelContext = {
      getTools: () => [{ name: "t", execute: () => result() }],
    };
  });
  const [tool] = await T.list(ext, 1);
  const out = async (make) => {
    result = make;
    return T.run(ext, 1, tool, {});
  };
  assert.match((await out(() => null)).output, /gave nothing back/);
  assert.equal((await out(() => ({ n: 1 }))).output, '{"n":1}');
  assert.equal((await out(() => "y".repeat(30000))).output.length, 20000);
  assert.deepEqual(
    await out(() => {
      throw new Error("z".repeat(500));
    }),
    // The page's words, so among the page's words and not as our error.
    { ok: true, output: "The tool failed, saying: " + "z".repeat(300) },
  );
  assert.deepEqual(
    await out(() => ({
      isError: true,
      content: [{ type: "text", text: "Out of stock" }],
    })),
    { ok: true, output: "The tool failed, saying: Out of stock" },
  );
});

test("a tool that never answers is aborted", async () => {
  let aborted = false;
  const { ext } = page(
    (w) => {
      w.document.modelContext = {
        getTools: () => [
          {
            name: "t",
            execute: (_, { signal }) => {
              signal.addEventListener("abort", () => (aborted = true));
              return new Promise(() => {});
            },
          },
        ],
      };
    },
    {
      // Only the sixty seconds of a run go by at once.
      setTimeout: (fn, ms) =>
        ms === 60000 ? setImmediate(fn) : setTimeout(fn, ms),
      clearTimeout,
    },
  );
  const [tool] = await T.list(ext, 1);
  assert.deepEqual(await T.run(ext, 1, tool, {}), {
    ok: false,
    error: "The tool took too long.",
  });
  assert.equal(aborted, true);
});

test("a tool that takes the page with it has run", async () => {
  const ext = {
    scripting: {
      executeScript: async () => {
        throw new Error("Frame with ID 0 was removed.");
      },
    },
  };
  assert.match((await T.run(ext, 1, { name: "t" }, {})).output, /moved on/);
  ext.scripting.executeScript = async () => [{ result: null }];
  assert.match((await T.run(ext, 1, { name: "t" }, {})).output, /moved on/);
});

// ----- In a real browser ---------------------------------------------------

test("in headless Chromium, with a small polyfill", async (t) => {
  let browser;
  try {
    const ui = createRequire(
      new URL("../../../ui/package.json", import.meta.url),
    );
    browser = await ui("playwright-core").chromium.launch({ headless: true });
  } catch (error) {
    t.skip(`no browser: ${String(error.message).split("\n")[0]}`);
    return;
  }
  try {
    const real = await browser.newPage();
    await real.setContent("<p>A shop</p>");
    await real.evaluate(() => {
      const tools = [
        {
          name: "add",
          description: "Add two numbers",
          inputSchema: JSON.stringify({
            type: "object",
            required: ["a", "b"],
          }),
          annotations: { readOnlyHint: true },
          execute: async ({ a, b }) => ({
            content: [{ type: "text", text: String(a + b) }],
          }),
        },
      ];
      Object.defineProperty(document, "modelContext", {
        value: { getTools: async () => tools },
      });
    });
    const ext = {
      scripting: {
        executeScript: async ({ func, args }) => [
          { result: await real.evaluate(func, args[0]) },
        ],
      },
    };
    const [tool] = await T.list(ext, 1);
    assert.equal(tool.name, "add");
    assert.deepEqual(await T.run(ext, 1, tool, { a: 2, b: 3 }), {
      ok: true,
      output: "5",
    });
  } finally {
    await browser.close();
  }
});
