// BLAKE3, as much of it as the proof of who is answering needs (proof.js):
// the hash and the keyed hash, of one chunk (1024 bytes) at most, 32 bytes
// out. No tree and no streaming. Checked against the official test vectors
// in test/blake3.test.mjs.
//
// Found on `globalThis.JatayuBlake3`, and by the tests through node's
// `require`.

(function (root, factory) {
  const lib = factory();
  root.JatayuBlake3 = lib;
  if (typeof module === "object" && module && module.exports) {
    module.exports = lib;
  }
})(typeof globalThis !== "undefined" ? globalThis : this, function () {
  "use strict";

  const IV = Uint32Array.of(
    0x6a09e667,
    0xbb67ae85,
    0x3c6ef372,
    0xa54ff53a,
    0x510e527f,
    0x9b05688c,
    0x1f83d9ab,
    0x5be0cd19,
  );
  // Where each word of a block goes from one round to the next.
  const PERMUTATION = [2, 6, 3, 10, 7, 0, 4, 13, 1, 11, 12, 5, 9, 14, 15, 8];
  const CHUNK_START = 1;
  const CHUNK_END = 2;
  const ROOT = 8;
  const KEYED_HASH = 16;
  const BLOCK = 64;
  const CHUNK = 1024;

  const rotate = (x, n) => (x >>> n) | (x << (32 - n));

  // `s` is a Uint32Array, which keeps every sum to 32 bits.
  function mix(s, a, b, c, d, x, y) {
    s[a] = s[a] + s[b] + x;
    s[d] = rotate(s[d] ^ s[a], 16);
    s[c] = s[c] + s[d];
    s[b] = rotate(s[b] ^ s[c], 12);
    s[a] = s[a] + s[b] + y;
    s[d] = rotate(s[d] ^ s[a], 8);
    s[c] = s[c] + s[d];
    s[b] = rotate(s[b] ^ s[c], 7);
  }

  // One block into the chaining value. The counter is the chunk's number,
  // which here is always the first.
  function compress(cv, block, length, flags) {
    const s = Uint32Array.of(
      ...cv,
      IV[0],
      IV[1],
      IV[2],
      IV[3],
      0,
      0,
      length,
      flags,
    );
    let m = block;
    for (let round = 0; round < 7; round++) {
      mix(s, 0, 4, 8, 12, m[0], m[1]);
      mix(s, 1, 5, 9, 13, m[2], m[3]);
      mix(s, 2, 6, 10, 14, m[4], m[5]);
      mix(s, 3, 7, 11, 15, m[6], m[7]);
      mix(s, 0, 5, 10, 15, m[8], m[9]);
      mix(s, 1, 6, 11, 12, m[10], m[11]);
      mix(s, 2, 7, 8, 13, m[12], m[13]);
      mix(s, 3, 4, 9, 14, m[14], m[15]);
      const last = m;
      m = PERMUTATION.map((i) => last[i]);
    }
    return cv.map((_, i) => s[i] ^ s[i + 8]);
  }

  // Little-endian words of `bytes`, whose length is a multiple of four.
  function words(bytes) {
    const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.length);
    return Uint32Array.from({ length: bytes.length / 4 }, (_, i) =>
      view.getUint32(i * 4, true),
    );
  }

  function digest(key, mode, input) {
    if (input.length > CHUNK) throw new RangeError("too long for one chunk");
    const blocks = Math.max(1, Math.ceil(input.length / BLOCK));
    let cv = key;
    for (let i = 0; i < blocks; i++) {
      const part = input.subarray(i * BLOCK, (i + 1) * BLOCK);
      const padded = new Uint8Array(BLOCK);
      padded.set(part);
      const start = i === 0 ? CHUNK_START : 0;
      const end = i === blocks - 1 ? CHUNK_END | ROOT : 0;
      cv = compress(cv, words(padded), part.length, mode | start | end);
    }
    const out = new Uint8Array(32);
    const view = new DataView(out.buffer);
    cv.forEach((word, i) => view.setUint32(i * 4, word, true));
    return out;
  }

  // The hash of `input` (a Uint8Array).
  const hash = (input) => digest(IV, 0, input);

  // The hash of `input` under `key`, 32 bytes.
  const keyedHash = (key, input) => digest(words(key), KEYED_HASH, input);

  return { hash, keyedHash };
});
