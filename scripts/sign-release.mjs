// Sign release: writes latest.json, which tells every installed Scrappy where its update is (ADR-0044), with a minisign
// signature of each file by the owner's key. It's the file and the signatures Tauri's tools made up to 1.0.3, so those
// versions update from it too. The release workflow runs it.
// The key comes from SIGNING_KEY, the text of the minisign key file Tauri made, and SIGNING_KEY_PASSWORD, empty for a key
// without one.
// Usage: node scripts/sign-release.mjs <folder with the release's files> [address they're downloaded from]

import { createHash, createPrivateKey, createPublicKey, scryptSync, sign } from "node:crypto";
import { readdirSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { pathToFileURL } from "node:url";

// ── Constants ─────────────────────────────
const ROOT = join(import.meta.dirname, "..");
/** An Ed25519 key in PKCS #8 is these bytes, then its 32-byte seed. */
const PKCS8 = Buffer.from("302e020100300506032b657004220420", "hex");
/** What each file updates, by the names Tauri's updater looks for. */
const PLATFORMS = [
  [/-setup\.exe$/, ["windows-x86_64", "windows-x86_64-nsis"]],
  [/\.app\.tar\.gz$/, ["darwin-aarch64", "darwin-x86_64", "darwin-aarch64-app", "darwin-x86_64-app"]],
  [/\.AppImage$/, ["linux-x86_64", "linux-x86_64-appimage"]],
  [/\.deb$/, ["linux-x86_64-deb"]],
];

// ── Private helpers ───────────────────────
// libsodium's rule for turning a minisign key's two limits into scrypt's settings, with r always 8.
function scryptSettings(ops, mem) {
  const limit = Math.max(32768, ops);
  const small = limit < mem / 32;
  const most = small ? limit / 32 : mem / 1024;
  let log = 1;
  while (log < 63 && 2 ** log <= most / 2) log++;
  const N = 2 ** log;
  return { N, r: 8, p: small ? 1 : Math.floor(Math.min(limit / 4 / N, 0x3fffffff) / 8), maxmem: 256 * 1024 * 1024 };
}

function publicBytes(key) {
  return Buffer.from(createPublicKey(key).export({ format: "jwk" }).x, "base64url");
}

// ── Public API ────────────────────────────
/** The private key in a minisign key file's text, which Tauri wraps in base64 once more, and the key's id. */
export function readKey(text, password = "") {
  const file = text.includes("untrusted comment") ? text : Buffer.from(text, "base64").toString("utf8");
  const bytes = Buffer.from(file.split("\n")[1] ?? "", "base64");
  if (bytes.length !== 158 || bytes.toString("latin1", 0, 2) !== "Ed") throw new Error("this isn't a minisign key");
  // Two bytes each for the signature, the encryption and the checksum; then the salt, its two limits and the keys.
  const keys = Buffer.from(bytes.subarray(54));
  if (bytes.toString("latin1", 2, 4) === "Sc") {
    const settings = scryptSettings(Number(bytes.readBigUInt64LE(38)), Number(bytes.readBigUInt64LE(46)));
    const mask = scryptSync(password, bytes.subarray(6, 38), keys.length, settings);
    for (let i = 0; i < keys.length; i++) keys[i] ^= mask[i];
  }
  const key = createPrivateKey({ key: Buffer.concat([PKCS8, keys.subarray(8, 40)]), format: "der", type: "pkcs8" });
  if (!publicBytes(key).equals(keys.subarray(40, 72))) throw new Error("the key's password is wrong");
  return { id: Buffer.from(keys.subarray(0, 8)), key };
}

/** The public half, as minisign writes it and `scrappy-core::update` keeps it. */
export function publicText({ id, key }) {
  return Buffer.concat([Buffer.from("Ed"), id, publicBytes(key)]).toString("base64");
}

/** The minisign signature of `bytes`, the file `name` of `version`, in base64 once more. */
export function signFile({ id, key }, name, bytes, version, seconds) {
  const signature = sign(null, createHash("blake2b512").update(bytes).digest(), key);
  const comment = `timestamp:${seconds}\tfile:${name}\tversion:${version}`;
  const whole = sign(null, Buffer.concat([signature, Buffer.from(comment)]), key);
  const lines = [
    "untrusted comment: signature from Scrappy's release",
    Buffer.concat([Buffer.from("ED"), id, signature]).toString("base64"),
    `trusted comment: ${comment}`,
    whole.toString("base64"),
  ];
  return Buffer.from(`${lines.join("\n")}\n`).toString("base64");
}

/** The text of latest.json for the files in `folder`, which are downloaded from `address`. */
export function latest(folder, version, address, owner, now = new Date()) {
  const names = readdirSync(folder);
  const platforms = {};
  for (const [ending, systems] of PLATFORMS) {
    const found = names.filter((name) => ending.test(name));
    if (found.length > 1) throw new Error(`more than one file for ${systems[0]}: ${found.join(", ")}`);
    for (const name of found) {
      const seconds = Math.floor(now.getTime() / 1000);
      const signature = signFile(owner, name, readFileSync(join(folder, name)), version, seconds);
      for (const system of systems) platforms[system] = { signature, url: `${address}/${name}` };
    }
  }
  if (Object.keys(platforms).length === 0) throw new Error(`nothing to update to in ${folder}`);
  return `${JSON.stringify({ version, notes: "", pub_date: now.toISOString(), platforms }, null, 2)}\n`;
}

// ── Run ───────────────────────────────────
if (import.meta.url === pathToFileURL(process.argv[1] ?? "").href) {
  const [folder, elsewhere] = process.argv.slice(2);
  const { SIGNING_KEY, SIGNING_KEY_PASSWORD } = process.env;
  if (!folder || !SIGNING_KEY) throw new Error("Usage: SIGNING_KEY=… node scripts/sign-release.mjs <folder>");
  const owner = readKey(SIGNING_KEY, SIGNING_KEY_PASSWORD);
  const [, version] = /^version = "([^"]+)"/m.exec(readFileSync(join(ROOT, "Cargo.toml"), "utf8"));
  if (!elsewhere) {
    const source = readFileSync(join(ROOT, "crates/scrappy-core/src/update/release.rs"), "utf8");
    const [, trusted] = /None => "(RW[^"]+)"/.exec(source);
    // Every copy of the app would refuse a release signed by another key.
    if (publicText(owner) !== trusted) throw new Error("this isn't the key the app trusts (scrappy-core::update)");
    // A system without its file would never hear of the version.
    const names = readdirSync(folder);
    const missing = PLATFORMS.filter(([ending]) => !names.some((name) => ending.test(name)));
    if (missing.length > 0) throw new Error(`no file for ${missing.map(([, systems]) => systems[0]).join(", ")}`);
  }
  const address = elsewhere ?? `https://github.com/nyaridev/scrappy/releases/download/v${version}`;
  writeFileSync(join(folder, "latest.json"), latest(folder, version, address, owner));
  console.log(`Signed ${version} in ${folder}`);
}
