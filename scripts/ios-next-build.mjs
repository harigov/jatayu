#!/usr/bin/env node
// The next iPhone build number: one more than the highest App Store Connect
// already has for the app, and never less than tauri.conf.json's
// `bundle.iOS.bundleVersion`. Every 1.0.0-alpha.N reaches the store as
// 1.0.0, so each upload needs a number it has not seen; asking the store
// means nobody has to raise it by hand, and builds uploaded from a Mac count.
//
//   APPLE_API_KEY, APPLE_API_ISSUER, APPLE_API_KEY_PATH  the API key
//   node scripts/ios-next-build.mjs [tauri.conf.json]    prints the number
import { readFileSync } from "node:fs";
import { createSign } from "node:crypto";

const confPath = process.argv[2] ?? "crates/jatayu-app/tauri.conf.json";
const conf = JSON.parse(readFileSync(confPath, "utf8"));
const floor = Number(conf.bundle?.iOS?.bundleVersion ?? 1);
const bundleId = conf.identifier;

const {
  APPLE_API_KEY: kid,
  APPLE_API_ISSUER: iss,
  APPLE_API_KEY_PATH: keyPath,
} = process.env;
if (!kid || !iss || !keyPath)
  throw new Error(
    "APPLE_API_KEY, APPLE_API_ISSUER and APPLE_API_KEY_PATH must be set",
  );

const b64 = (v) =>
  Buffer.from(typeof v === "string" ? v : JSON.stringify(v)).toString(
    "base64url",
  );
const now = Math.floor(Date.now() / 1000);
const head = `${b64({ alg: "ES256", kid, typ: "JWT" })}.${b64({ iss, iat: now, exp: now + 600, aud: "appstoreconnect-v1" })}`;
const sig = createSign("SHA256")
  .update(head)
  .sign({ key: readFileSync(keyPath), dsaEncoding: "ieee-p1363" });
const token = `${head}.${sig.toString("base64url")}`;

async function get(path) {
  const res = await fetch(`https://api.appstoreconnect.apple.com${path}`, {
    headers: { Authorization: `Bearer ${token}` },
  });
  if (!res.ok) throw new Error(`${path}: ${res.status} ${await res.text()}`);
  return res.json();
}

const apps = await get(
  `/v1/apps?filter[bundleId]=${encodeURIComponent(bundleId)}&fields[apps]=bundleId`,
);
const app = apps.data.find((a) => a.attributes.bundleId === bundleId);
if (!app) throw new Error(`no app ${bundleId} in App Store Connect`);

let highest = 0;
let next = `/v1/builds?filter[app]=${app.id}&fields[builds]=version&limit=200`;
while (next) {
  const page = await get(next);
  for (const b of page.data) {
    const n = Number(b.attributes.version);
    if (Number.isInteger(n) && n > highest) highest = n;
  }
  next = page.links?.next?.replace("https://api.appstoreconnect.apple.com", "");
}
console.log(Math.max(floor, highest + 1));
