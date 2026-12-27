// `seal` believes what the app believes: a signature by any key it is given,
// and by no other.
//
//   node --test scripts/update-manifest.test.mjs
//
// Reads the signed fixture the app's own tests read.
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, test } from "node:test";
import { fileURLToPath } from "node:url";

const root = fileURLToPath(new URL("..", import.meta.url));
const fixtures = join(root, "crates/jatayu-app/tests/fixtures/updates");
const signer = join(fixtures, "test.pub");
const other = join(fixtures, "other.pub");

const work = mkdtempSync(join(tmpdir(), "update-manifest-"));
after(() => rmSync(work, { recursive: true, force: true }));

const latest = JSON.parse(readFileSync(join(fixtures, "latest.json"), "utf8"));
const manifest = join(work, "manifest");
writeFileSync(manifest, latest.signed);
writeFileSync(`${manifest}.sig`, latest.signature);
const placeholder = join(work, "placeholder.pub");
writeFileSync(placeholder, "SPARE-KEY-GOES-HERE\n");

/** Run `seal` with these keys, and give back what it wrote. */
function seal(...keys) {
  const out = join(work, "latest.json");
  rmSync(out, { force: true });
  execFileSync(
    process.execPath,
    [
      join(root, "scripts/update-manifest.mjs"),
      "seal",
      "--manifest",
      manifest,
      ...keys.flatMap((key) => ["--key", key]),
      "--out",
      out,
    ],
    { stdio: "pipe" },
  );
  return JSON.parse(readFileSync(out, "utf8"));
}

test("a signature by the first key or by the spare is sealed", () => {
  assert.deepEqual(seal(signer), latest);
  assert.deepEqual(seal(signer, other), latest);
  assert.deepEqual(seal(other, signer), latest);
  assert.deepEqual(seal(signer, placeholder), latest);
});

test("a signature by neither key is refused", () => {
  assert.throws(() => seal(other), /was not made with a key/);
  assert.throws(() => seal(other, placeholder), /was not made with a key/);
});

test("the first file has to hold a key", () => {
  assert.throws(() => seal(placeholder, signer), /holds no key/);
});
