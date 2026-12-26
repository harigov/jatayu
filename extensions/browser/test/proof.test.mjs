// Tests for proof.js: what is asked of an app on this computer before the
// connection's token is sent to it, with a fake `fetch`.
// Run with `node --test extensions/browser/test/proof.test.mjs`.

import { test, beforeEach, after } from "node:test";
import assert from "node:assert/strict";
import { createRequire } from "node:module";

const require = createRequire(import.meta.url);
require("../lib.js");
const B = require("../blake3.js");
const P = require("../proof.js");

const APP = "http://127.0.0.1:7399";
const TOKEN = "the-token-of-this-connection";
const realFetch = globalThis.fetch;

let asked;
let answer;

const utf8 = (text) => new TextEncoder().encode(text);
const hex = (bytes) => Buffer.from(bytes).toString("hex");

// As the app makes it: keyed with blake3 of the token.
const mac = (token, text) =>
  hex(B.keyedHash(B.hash(utf8(token)), utf8(text)));

// An app that holds `token`.
const holds = (token) => (url) => {
  const q = url.searchParams;
  const proof = mac(
    token,
    "jatayu extension hello v1" + q.get("nonce") + q.get("at"),
  );
  return { status: 200, body: { proof } };
};

beforeEach(() => {
  asked = [];
  answer = holds(TOKEN);
  globalThis.fetch = async (address, init) => {
    const url = new URL(address);
    asked.push({ url, init });
    const { status, body } = answer(url);
    return {
      ok: status === 200,
      status,
      json: async () => body,
    };
  };
});

after(() => {
  globalThis.fetch = realFetch;
});

test("the question names the connection and never carries its token", async () => {
  assert.equal(await P.shows({ endpoint: APP, token: TOKEN }), true);
  const [{ url, init }] = asked;
  assert.equal(url.pathname, "/v1/screentime/hello");
  assert.equal(
    url.searchParams.get("id"),
    mac(TOKEN, "jatayu extension id v1"),
  );
  assert.match(url.searchParams.get("nonce"), /^[0-9a-f]{64}$/);
  assert.equal(url.searchParams.get("at"), "127.0.0.1:7399");
  assert.equal(init.headers, undefined);
  assert.equal(String(url).includes(TOKEN), false);
});

test("a proof that is missing or wrong is not one", async () => {
  const config = { endpoint: APP, token: TOKEN };
  const answers = [
    () => ({ status: 401, body: { code: "unauthorized" } }),
    () => ({ status: 200, body: { device: "laptop" } }),
    () => ({ status: 200, body: { proof: "00" } }),
    () => ({ status: 200, body: null }),
    holds("somebody else's"),
  ];
  for (const one of answers) {
    answer = one;
    assert.equal(await P.shows(config), false);
  }
});

test("once an app has shown a proof, nothing is sent without one", async () => {
  answer = () => ({ status: 200, body: {} });
  await assert.rejects(
    P.check({ endpoint: APP, token: TOKEN, proven: true }),
    (e) => e.impostor === true && e.message === P.ELSE,
  );
  answer = holds(TOKEN);
  await P.check({ endpoint: APP, token: TOKEN, proven: true });
});

test("an app that keeps no such connection any more has revoked it", async () => {
  const config = { endpoint: APP, token: TOKEN, proven: true };
  answer = () => ({ status: 401, body: { code: "unauthorized" } });
  await assert.rejects(
    P.check(config),
    (e) => e.revoked === true && !e.impostor && P.says(e),
  );
  // Something else that asks for a sign-in is not the app saying so.
  answer = () => ({ status: 401, body: null });
  await assert.rejects(P.check(config), (e) => e.impostor === true && P.says(e));
  assert.equal(P.says(new Error("offline")), false);
});

test("an older app and a server elsewhere are not asked first", async () => {
  answer = () => ({ status: 401, body: {} });
  await P.check({ endpoint: APP, token: TOKEN });
  await P.check({
    endpoint: "https://home.example",
    token: TOKEN,
    proven: true,
  });
  assert.equal(asked.length, 0);
});
