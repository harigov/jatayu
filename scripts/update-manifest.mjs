// `latest.json`, which the desktop app reads to find out about a release --
// see crates/jatayu-app/src/updates/manifest.rs, which is its only reader.
//
//   node scripts/update-manifest.mjs describe --dir dist --version 1.0.0 \
//     --tag v1.0.0 --repo owner/name --out manifest.txt
//   tauri signer sign manifest.txt          # writes manifest.txt.sig
//   node scripts/update-manifest.mjs seal --manifest manifest.txt \
//     --key crates/jatayu-app/updater.pub \
//     --key crates/jatayu-app/updater-spare.pub --out latest.json
//
// `describe` lists the installers in a folder with their sizes and sums.
// `seal` puts that text and its signature in one file, after checking the
// signature against the keys the app has built in, given as one `--key` each:
// a release signed with any other would be refused by every copy of the app,
// in silence. The first has to hold a key; a later one that holds none is
// passed over, as the app passes over it.

import { createHash, createPublicKey, verify } from "node:crypto";
import { readFileSync, readdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { parseArgs } from "node:util";

/** What each installer is called, by what the app calls its own kind. */
const FILES = {
  "linux-x86_64-appimage": /_amd64\.AppImage$/,
  "linux-x86_64-deb": /_amd64\.deb$/,
  "linux-x86_64-rpm": /\.x86_64\.rpm$/,
  "macos-aarch64-app": /_aarch64\.app\.tar\.gz$/,
  "windows-x86_64-msi": /_x64_en-US\.msi$/,
  "windows-x86_64-nsis": /_x64-setup\.exe$/,
};

function describe({ dir, version, tag, repo, out }) {
  const names = readdirSync(dir).sort();
  const files = {};
  for (const [key, pattern] of Object.entries(FILES)) {
    const found = names.filter((name) => pattern.test(name));
    if (found.length === 0) continue;
    if (found.length > 1)
      throw new Error(`more than one file for ${key}: ${found.join(", ")}`);
    const [name] = found;
    // GitHub renames an asset with anything else in its name, and the
    // address written here would then lead nowhere.
    if (!/^[A-Za-z0-9._-]+$/.test(name))
      throw new Error(`${name} would be renamed by GitHub`);
    const bytes = readFileSync(join(dir, name));
    files[key] = {
      name,
      url: `https://github.com/${repo}/releases/download/${tag}/${name}`,
      size: bytes.length,
      sha256: createHash("sha256").update(bytes).digest("hex"),
    };
    console.log(`${key}: ${name}`);
  }
  if (Object.keys(files).length === 0)
    throw new Error(`${dir} has no installers`);
  const manifest = {
    version,
    published: new Date().toISOString(),
    page: `https://github.com/${repo}/releases/tag/${tag}`,
    files,
  };
  writeFileSync(out, JSON.stringify(manifest, null, 2));
}

/** The second line of a minisign file, as bytes. */
const line = (text) => Buffer.from(text.split("\n")[1] ?? "", "base64");
const unwrap = (path) =>
  Buffer.from(readFileSync(path, "utf8").trim(), "base64").toString();

/** The key in a `.pub` file, or nothing when it holds none. */
function publicKeyIn(path) {
  const bytes = line(unwrap(path));
  return bytes.length === 42 ? bytes : undefined;
}

/** Whether `made`, over `signed`, is that key's signature. */
function isSignedBy(publicKey, made, signed) {
  const der = Buffer.concat([
    Buffer.from("302a300506032b6570032100", "hex"),
    publicKey.subarray(10),
  ]);
  return (
    made.subarray(2, 10).equals(publicKey.subarray(2, 10)) &&
    verify(
      null,
      createHash("blake2b512").update(signed).digest(),
      createPublicKey({ key: der, format: "der", type: "spki" }),
      made.subarray(10),
    )
  );
}

function seal({ manifest, key, out }) {
  const signed = readFileSync(manifest, "utf8");
  const signature = readFileSync(`${manifest}.sig`, "utf8").trim();
  // Two letters for the kind, eight bytes naming the key, then the key or
  // the signature itself.
  const keys = key.map(publicKeyIn);
  const made = line(unwrap(`${manifest}.sig`));
  if (!keys[0])
    throw new Error(`${key[0]} holds no key; see scripts/updater-key.sh`);
  if (made.subarray(0, 2).toString() !== "ED")
    throw new Error("not the kind of signature expected");
  const good = keys.some(
    (publicKey) => publicKey && isSignedBy(publicKey, made, signed),
  );
  if (!good)
    throw new Error(
      `the signature was not made with a key whose public half is in ${key.join(" or ")}`,
    );
  writeFileSync(out, JSON.stringify({ signed, signature }) + "\n");
}

const [command, ...rest] = process.argv.slice(2);
const wanted = {
  describe: ["dir", "version", "tag", "repo", "out"],
  seal: ["manifest", "key", "out"],
}[command];
try {
  if (!wanted)
    throw new Error("say describe or seal; see the top of this file");
  const options = Object.fromEntries(
    wanted.map((name) => [name, { type: "string", multiple: name === "key" }]),
  );
  const { values } = parseArgs({ args: rest, options });
  const missing = wanted.filter((name) => !values[name]);
  if (missing.length) throw new Error(`missing --${missing.join(", --")}`);
  ({ describe, seal })[command](values);
} catch (e) {
  console.error(`update-manifest: ${e.message}`);
  process.exit(1);
}
