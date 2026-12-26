// Whether what answers on this computer is the app a connection was made
// with, asked before the connection's token is sent there.
//
// The app keeps blake3 of each token and never the token. Asked with a nonce,
// and with an id made from that hash, it answers blake3 keyed with the hash
// over the nonce and the address it was asked at, which only something
// holding the hash can make. Neither the question nor the answer says
// anything about the token.
//
// An app from before this answers no proof, and the connection works as it
// did; nothing is remembered. Once an app has shown one, the connection is
// `proven` (background.js keeps that in the config) and nothing more is sent
// to an address on this computer without a fresh one. An address elsewhere is
// https, which says by itself who is there.
//
// Used by background.js and sidepanel.js. Needs blake3.js and lib.js. Found
// on `globalThis.JatayuProof`, and by the tests through node's `require`.

(function (root, factory) {
  const lib = factory(root);
  root.JatayuProof = lib;
  if (typeof module === "object" && module && module.exports) {
    module.exports = lib;
  }
})(typeof globalThis !== "undefined" ? globalThis : this, function (root) {
  "use strict";

  const ELSE =
    "Something else is answering where Jatayu should be. Open Jatayu, or " +
    "connect again.";
  // The app's own two (crates/jatayu-server/src/screentime.rs).
  const ID = "jatayu extension id v1";
  const HELLO = "jatayu extension hello v1";
  const TIMEOUT_MS = 15 * 1000;

  const utf8 = (text) => new TextEncoder().encode(text);
  const hex = (bytes) =>
    Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join("");

  function keyed(token, text) {
    const blake3 = root.JatayuBlake3;
    return hex(blake3.keyedHash(blake3.hash(utf8(token)), utf8(text)));
  }

  // What names a connection to the app without saying what its token is.
  const connectionId = (token) => keyed(token, ID);

  const proofOf = (token, nonce, at) => keyed(token, HELLO + nonce + at);

  // Asks whether what is at `config.endpoint` holds this connection. True
  // when it shows it does, false when it answers without showing it; throws
  // when nothing answers.
  async function shows(config, timeoutMs) {
    const nonce = hex(root.crypto.getRandomValues(new Uint8Array(32)));
    const at = new URL(config.endpoint).host;
    const query = new URLSearchParams({
      id: connectionId(config.token),
      nonce,
      at,
    });
    const res = await root.fetch(
      config.endpoint + "/v1/screentime/hello?" + query,
      {
        signal: AbortSignal.timeout(timeoutMs || TIMEOUT_MS),
        cache: "no-store",
        credentials: "omit",
        redirect: "manual",
      },
    );
    if (!res.ok) return false;
    const answer = await res.json().catch(() => null);
    return !!answer && answer.proof === proofOf(config.token, nonce, at);
  }

  // The error for an answer that is not the app's.
  function other() {
    const error = new Error(ELSE);
    error.impostor = true;
    return error;
  }

  // Throws unless `config`'s token may be sent to its address.
  async function check(config, timeoutMs) {
    if (!config.proven || !root.ScreenTimeLib.isLoopback(config.endpoint)) {
      return;
    }
    if (!(await shows(config, timeoutMs))) throw other();
  }

  return { ELSE, connectionId, proofOf, shows, check, other };
});
