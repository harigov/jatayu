// Tests for blake3.js, with the official test vectors: the input is the bytes
// 0, 1, ... 250, 0, 1, ... and each value is the first 32 bytes of the output.
// Run with `node --test extensions/browser/test/blake3.test.mjs`.

import { test } from "node:test";
import assert from "node:assert/strict";
import { createRequire } from "node:module";

const require = createRequire(import.meta.url);
const B = require("../blake3.js");

const KEY = new TextEncoder().encode("whats the Elvish word for friend");

// length, hash, keyed_hash
const VECTORS = [
  [
    0,
    "af1349b9f5f9a1a6a0404dea36dcc9499bcb25c9adc112b7cc9a93cae41f3262",
    "92b2b75604ed3c761f9d6f62392c8a9227ad0ea3f09573e783f1498a4ed60d26",
  ],
  [
    1,
    "2d3adedff11b61f14c886e35afa036736dcd87a74d27b5c1510225d0f592e213",
    "6d7878dfff2f485635d39013278ae14f1454b8c0a3a2d34bc1ab38228a80c95b",
  ],
  [
    2,
    "7b7015bb92cf0b318037702a6cdd81dee41224f734684c2c122cd6359cb1ee63",
    "5392ddae0e0a69d5f40160462cbd9bd889375082ff224ac9c758802b7a6fd20a",
  ],
  [
    3,
    "e1be4d7a8ab5560aa4199eea339849ba8e293d55ca0a81006726d184519e647f",
    "39e67b76b5a007d4921969779fe666da67b5213b096084ab674742f0d5ec62b9",
  ],
  [
    63,
    "e9bc37a594daad83be9470df7f7b3798297c3d834ce80ba85d6e207627b7db7b",
    "bb1eb5d4afa793c1ebdd9fb08def6c36d10096986ae0cfe148cd101170ce37ae",
  ],
  [
    64,
    "4eed7141ea4a5cd4b788606bd23f46e212af9cacebacdc7d1f4c6dc7f2511b98",
    "ba8ced36f327700d213f120b1a207a3b8c04330528586f414d09f2f7d9ccb7e6",
  ],
  [
    65,
    "de1e5fa0be70df6d2be8fffd0e99ceaa8eb6e8c93a63f2d8d1c30ecb6b263dee",
    "c0a4edefa2d2accb9277c371ac12fcdbb52988a86edc54f0716e1591b4326e72",
  ],
  [
    127,
    "d81293fda863f008c09e92fc382a81f5a0b4a1251cba1634016a0f86a6bd640d",
    "c64200ae7dfaf35577ac5a9521c47863fb71514a3bcad18819218b818de85818",
  ],
  [
    128,
    "f17e570564b26578c33bb7f44643f539624b05df1a76c81f30acd548c44b45ef",
    "b04fe15577457267ff3b6f3c947d93be581e7e3a4b018679125eaf86f6a628ec",
  ],
  [
    129,
    "683aaae9f3c5ba37eaaf072aed0f9e30bac0865137bae68b1fde4ca2aebdcb12",
    "d4a64dae6cdccbac1e5287f54f17c5f985105457c1a2ec1878ebd4b57e20d38f",
  ],
  [
    1023,
    "10108970eeda3eb932baac1428c7a2163b0e924c9a9e25b35bba72b28f70bd11",
    "c951ecdf03288d0fcc96ee3413563d8a6d3589547f2c2fb36d9786470f1b9d6e",
  ],
  [
    1024,
    "42214739f095a406f3fc83deb889744ac00df831c10daa55189b5d121c855af7",
    "75c46f6f3d9eb4f55ecaaee480db732e6c2105546f1e675003687c31719c7ba4",
  ],
];

const hex = (bytes) => Buffer.from(bytes).toString("hex");

test("the hash and the keyed hash give the official vectors", () => {
  for (const [length, hash, keyed] of VECTORS) {
    const input = Uint8Array.from({ length }, (_, i) => i % 251);
    assert.equal(hex(B.hash(input)), hash, `hash of ${length}`);
    assert.equal(hex(B.keyedHash(KEY, input)), keyed, `keyed, ${length}`);
  }
});

test("more than one chunk is refused rather than answered wrongly", () => {
  assert.throws(() => B.hash(new Uint8Array(1025)), RangeError);
});
