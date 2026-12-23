// Jatayu in the browser: the tools a page offers of its own (WebMCP).
//
// Run in the drawer. `list` and `run` each inject `inPage` into the page's
// own world, because that is where both Chrome's API and the polyfills are.
// Everything that comes back is a stranger's words, written by code that can
// lie about anything, so it is coerced and cut twice: in the page, to keep
// what is carried small, and again here, which the page cannot reach.
//
// Found on `globalThis.JatayuPageTools`, and by the tests under `test/`
// through node's `require`.

(function (root, factory) {
  const lib = factory();
  root.JatayuPageTools = lib;
  if (typeof module === "object" && module && module.exports) {
    module.exports = lib;
  }
})(typeof globalThis !== "undefined" ? globalThis : this, function () {
  "use strict";

  const LIMITS = {
    tools: 40,
    title: 200,
    description: 500,
    schema: 4000,
    output: 20000,
    error: 300,
    listMs: 2000,
    runMs: 60000,
  };
  // How much longer than the page's own timer the drawer waits, for a page
  // that has stopped its timers or never answers.
  const GRACE_MS = 3000;

  const NAME = /^[A-Za-z0-9_.-]{1,128}$/;
  const CHANGED = "The page's tool changed since it was shown.";
  const GONE_ON = "The page moved on while the tool ran. Look at the page.";
  // The only failures that are ours to tell. The script that reports them
  // runs in the page's world, so anything else it says may be the page's.
  const OURS = [
    CHANGED,
    "The page offers no tools now.",
    "The page no longer offers that tool.",
    "The tool took too long.",
  ];

  // ----- In the page -------------------------------------------------------

  // Injected whole with `executeScript`, so it may use nothing from outside
  // itself: every helper is inside, and everything it needs comes as the job:
  // { mode: "list" | "run", limits, tool?, input? }. The job and the answer
  // cross as JSON text, because a browser may reorder keys or drop nulls in
  // the objects it carries, and a tool's definition has to arrive as it was.
  async function inPage(text) {
    const job = JSON.parse(text);
    return JSON.stringify(await work());

    async function work() {
      const limits = job.limits;

      // Keys in order, so that the same value reads the same however it was
      // carried between the page and the drawer.
      function stable(value) {
        if (Array.isArray(value))
          return "[" + value.map(stable).join(",") + "]";
        if (value && typeof value === "object") {
          return (
            "{" +
            Object.keys(value)
              .sort()
              .map((k) => JSON.stringify(k) + ":" + stable(value[k]))
              .join(",") +
            "}"
          );
        }
        return JSON.stringify(value) || "null";
      }

      function hash(text) {
        let h = 0x811c9dc5;
        for (let i = 0; i < text.length; i += 1) {
          h = Math.imul(h ^ text.charCodeAt(i), 0x01000193) >>> 0;
        }
        return h.toString(16);
      }

      function words(value, max) {
        return value === undefined || value === null
          ? ""
          : String(value).slice(0, max);
      }

      function findApi() {
        const places = [
          [() => document.modelContext, "getTools"],
          [() => navigator.modelContext, "getTools"],
          [() => navigator.modelContextTesting, "listTools"],
        ];
        for (const [get, method] of places) {
          const context = get();
          if (context && typeof context[method] === "function") {
            return { context, method, testing: method === "listTools" };
          }
        }
        return null;
      }

      // A tool object cannot be cloned, so its facts are copied out.
      function copy(tool) {
        const source = tool.source ?? tool.window;
        if (source !== undefined && source !== null && source !== window) {
          return null;
        }
        const origin = tool.origin;
        if (origin !== undefined && origin !== null) {
          if (String(origin) !== location.origin) return null;
        }
        const name = String(tool.name);
        if (!/^[A-Za-z0-9_.-]{1,128}$/.test(name)) return null;
        let schema = tool.inputSchema;
        let full = "";
        try {
          if (typeof schema === "string") schema = JSON.parse(schema);
          const json = JSON.stringify(schema);
          schema = json ? JSON.parse(json) : {};
          if (!schema || typeof schema !== "object" || Array.isArray(schema)) {
            schema = {};
          } else if (json.length > limits.schema) {
            // Too long to carry. Its hash still says if it was swapped.
            full = hash(stable(schema));
            schema = {};
          }
        } catch (_) {
          schema = {};
        }
        const notes = tool.annotations || {};
        const copied = {
          name,
          title: words(tool.title, limits.title),
          description: words(tool.description, limits.description),
          inputSchema: schema,
          readOnly: notes.readOnlyHint === true,
          consequential:
            notes.consequentialHint === true || notes.destructiveHint === true,
        };
        if (full) copied.schemaHash = full;
        return copied;
      }

      async function tools(api) {
        const all = await api.context[api.method]();
        const found = [];
        for (const tool of Array.from(all || [])) {
          if (found.length >= limits.tools) break;
          let copied = null;
          try {
            copied = copy(tool);
          } catch (_) {
            // A tool that cannot be read is left out, not the others with it.
          }
          if (copied) found.push({ tool, copied });
        }
        return found;
      }

      function shown(t) {
        return stable([
          t.name,
          t.description,
          t.inputSchema,
          t.schemaHash || "",
          t.readOnly,
          t.consequential,
        ]);
      }

      function timed(promise, ms, onLate) {
        return new Promise((resolve, reject) => {
          const timer = setTimeout(() => {
            if (onLate) onLate();
            reject(new Error("The tool took too long."));
          }, ms);
          promise.then(
            (value) => {
              clearTimeout(timer);
              resolve(value);
            },
            (error) => {
              clearTimeout(timer);
              reject(error);
            },
          );
        });
      }

      function contentText(value) {
        if (!value || typeof value !== "object") return null;
        if (!Array.isArray(value.content)) return null;
        return value.content
          .filter((c) => c && c.type === "text")
          .map((c) => String(c.text))
          .join("\n");
      }

      function answer(value) {
        // Polyfills may hand back JSON, sometimes written out twice.
        for (let i = 0; i < 2 && typeof value === "string"; i += 1) {
          const text = value.trim();
          if (!/^["{]/.test(text)) break;
          let parsed;
          try {
            parsed = JSON.parse(text);
          } catch (_) {
            break;
          }
          if (typeof parsed === "string" || contentText(parsed) !== null) {
            value = parsed;
          } else {
            break;
          }
        }
        let output;
        const content = contentText(value);
        if (value === null || value === undefined) {
          output =
            "The tool gave nothing back. If it submitted a form, look at the page.";
        } else if (typeof value === "string") {
          output = value;
        } else if (content !== null) {
          if (value.isError === true) {
            return { ok: false, error: content.slice(0, limits.error) };
          }
          output = content;
        } else {
          output = String(JSON.stringify(value));
        }
        return { ok: true, output: output.slice(0, limits.output) };
      }

      async function call(api, tool, name, input, signal) {
        const options = { signal };
        if (api.testing) {
          return api.context.executeTool(name, JSON.stringify(input), options);
        }
        if (typeof tool.execute === "function") {
          return tool.execute(input, options);
        }
        try {
          return await api.context.executeTool(tool, input, options);
        } catch (error) {
          const message = String((error && error.message) || error);
          if (!message.startsWith("Failed to parse input")) throw error;
          return api.context.executeTool(tool, JSON.stringify(input), options);
        }
      }

      try {
        const api = findApi();
        if (job.mode === "list") {
          if (!api) return [];
          const found = await timed(tools(api), limits.listMs);
          return found.map((f) => f.copied);
        }
        if (!api) return { ok: false, error: "The page offers no tools now." };
        const found = await timed(tools(api), limits.listMs);
        const match = found.find((f) => f.copied.name === job.tool.name);
        if (!match) {
          return { ok: false, error: "The page no longer offers that tool." };
        }
        if (shown(match.copied) !== shown(job.tool)) {
          return {
            ok: false,
            error: "The page's tool changed since it was shown.",
          };
        }
        const stop = new AbortController();
        const value = await timed(
          call(api, match.tool, match.copied.name, job.input, stop.signal),
          limits.runMs,
          () => stop.abort(),
        );
        return answer(value);
      } catch (error) {
        if (job.mode === "list") return [];
        let message = "The tool failed.";
        try {
          message = String((error && error.message) || error);
        } catch (_) {
          // Even the error is the page's, and may refuse to be read.
        }
        return { ok: false, error: message.slice(0, limits.error) };
      }
    }
  }

  // ----- In the drawer -----------------------------------------------------

  function stable(value) {
    if (Array.isArray(value)) return "[" + value.map(stable).join(",") + "]";
    if (value && typeof value === "object") {
      return (
        "{" +
        Object.keys(value)
          .sort()
          .map((k) => JSON.stringify(k) + ":" + stable(value[k]))
          .join(",") +
        "}"
      );
    }
    return JSON.stringify(value) || "null";
  }

  // Short, to tell one definition from another. It guards nothing by itself:
  // `run` compares the fields themselves.
  function sigOf(tool) {
    const text = stable([
      tool.name,
      tool.description,
      tool.inputSchema,
      tool.schemaHash || "",
      tool.readOnly,
      tool.consequential,
    ]);
    let h = 0x811c9dc5;
    for (let i = 0; i < text.length; i += 1) {
      h = Math.imul(h ^ text.charCodeAt(i), 0x01000193) >>> 0;
    }
    return h.toString(16).padStart(8, "0");
  }

  function words(value, max) {
    return typeof value === "string" ? value.slice(0, max) : "";
  }

  function isObject(value) {
    return !!value && typeof value === "object" && !Array.isArray(value);
  }

  function clean(raw) {
    if (!isObject(raw) || typeof raw.name !== "string") return null;
    if (!NAME.test(raw.name)) return null;
    let schema = isObject(raw.inputSchema) ? raw.inputSchema : {};
    if (JSON.stringify(schema).length > LIMITS.schema) schema = {};
    const tool = {
      name: raw.name,
      title: words(raw.title, LIMITS.title),
      description: words(raw.description, LIMITS.description),
      inputSchema: schema,
      readOnly: raw.readOnly === true,
      consequential: raw.consequential === true,
    };
    if (typeof raw.schemaHash === "string") {
      tool.schemaHash = raw.schemaHash.slice(0, 16);
    }
    tool.sig = sigOf(tool);
    return tool;
  }

  // One call into the page's own world, given up on after `ms`.
  async function inject(ext, tabId, job, ms) {
    let timer;
    const late = new Promise((_, reject) => {
      timer = setTimeout(
        () => reject(new Error("The tool took too long.")),
        ms,
      );
    });
    try {
      const results = await Promise.race([
        ext.scripting.executeScript({
          target: { tabId },
          world: "MAIN",
          func: inPage,
          args: [JSON.stringify(job)],
        }),
        late,
      ]);
      const first = results && results[0];
      if (first && first.error) {
        throw new Error(String(first.error.message || first.error));
      }
      return first && typeof first.result === "string"
        ? JSON.parse(first.result)
        : undefined;
    } finally {
      clearTimeout(timer);
    }
  }

  async function list(ext, tabId) {
    try {
      const found = await inject(
        ext,
        tabId,
        { mode: "list", limits: LIMITS },
        LIMITS.listMs + GRACE_MS,
      );
      if (!Array.isArray(found)) return [];
      return found.slice(0, LIMITS.tools).map(clean).filter(Boolean);
    } catch (_) {
      return [];
    }
  }

  const TYPES = {
    string: [(v) => typeof v === "string", "text"],
    number: [(v) => typeof v === "number", "a number"],
    integer: [(v) => Number.isInteger(v), "a whole number"],
    boolean: [(v) => typeof v === "boolean", "true or false"],
    object: [(v) => isObject(v), "an object"],
    array: [(v) => Array.isArray(v), "a list"],
    null: [(v) => v === null, "null"],
  };

  // "" when `input` will do for the tool, else why not, in words the model
  // can act on. A light check: the page's tool is the judge of the rest.
  function check(tool, input) {
    if (!isObject(input)) return "input must be an object.";
    const schema = (tool && tool.inputSchema) || {};
    const has = (o, k) => Object.prototype.hasOwnProperty.call(o, k);
    const required = Array.isArray(schema.required) ? schema.required : [];
    for (const key of required) {
      if (typeof key === "string" && !has(input, key)) {
        return `input needs “${key}”.`;
      }
    }
    const properties = isObject(schema.properties) ? schema.properties : {};
    for (const key of Object.keys(input)) {
      if (!has(properties, key) || !properties[key]) continue;
      const types = [].concat(properties[key].type || []);
      const known = types.filter((t) => has(TYPES, t));
      if (!known.length || known.length !== types.length) continue;
      if (!known.some((t) => TYPES[t][0](input[key]))) {
        const wanted = known.map((t) => TYPES[t][1]).join(" or ");
        return `input “${key}” must be ${wanted}.`;
      }
    }
    return "";
  }

  async function run(ext, tabId, tool, input) {
    const given = input === undefined ? {} : input;
    const wrong = check(tool, given);
    if (wrong) return { ok: false, error: wrong };
    let result;
    try {
      result = await inject(
        ext,
        tabId,
        { mode: "run", limits: LIMITS, tool, input: given },
        LIMITS.runMs + GRACE_MS,
      );
    } catch (error) {
      const message = String((error && error.message) || error);
      // A tool that submits a form takes its own page away with it.
      if (/frame .*removed|back\/forward cache/i.test(message)) {
        return { ok: true, output: GONE_ON };
      }
      return failed(message);
    }
    if (!isObject(result)) return { ok: true, output: GONE_ON };
    if (result.ok === true) {
      return { ok: true, output: words(result.output, LIMITS.output) };
    }
    return failed(result.error);
  }

  // What a tool says when it fails is the page's words, like what it gives
  // back: it goes where those go, inside the fence, and never as an error of
  // ours, which the model reads as the extension speaking.
  function failed(message) {
    if (OURS.includes(message)) return { ok: false, error: message };
    const said = words(message, LIMITS.error);
    return {
      ok: true,
      output: "The tool failed" + (said ? ", saying: " + said : "."),
    };
  }

  return { list, run, check };
});
