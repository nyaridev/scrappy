// Tests sign-release.mjs with a public test key. That Scrappy takes what it signs is tested in scrappy-core::update, on
// the files `--write` makes here.
// Usage: node --test scripts/test-sign-release.mjs   (or: node scripts/test-sign-release.mjs --write)

import assert from "node:assert/strict";
import { randomBytes, scryptSync } from "node:crypto";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { latest, publicText, readKey, signFile } from "./sign-release.mjs";

// ── Constants ─────────────────────────────
const TESTING = join(import.meta.dirname, "../crates/scrappy-core/src/update/testing");
/** The first test key of RFC 8032, section 7.1, with a made-up id. */
const SEED = Buffer.from("9d61b19deffd5a60ba844af492ec2cc44449c5697b326919703bac031cae7f60", "hex");
const PUBLIC = Buffer.from("d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a", "hex");
const KEYS = Buffer.concat([Buffer.from("testtest"), SEED, PUBLIC, Buffer.alloc(32)]);

// ── Private helpers ───────────────────────
// A key file as minisign writes it, with limits that keep scrypt quick; without a password it isn't encrypted.
function keyFile(password) {
  const [salt, limits] = [randomBytes(32), Buffer.alloc(16)];
  limits.writeBigUInt64LE(32768n, 0);
  limits.writeBigUInt64LE(1048576n, 8);
  const mask = password === undefined ? Buffer.alloc(104) : scryptSync(password, salt, 104, { N: 1024, r: 8, p: 1 });
  const body = Buffer.from(KEYS.map((byte, i) => byte ^ mask[i]));
  const head = Buffer.from(password === undefined ? "Ed\0\0B2" : "EdScB2", "latin1");
  return `untrusted comment: a test key\n${Buffer.concat([head, salt, limits, body]).toString("base64")}\n`;
}

const signed = () => signFile(readKey(keyFile()), "setup.exe", Buffer.from("an installer"), "9.1.0", 0);

// ── Tests ─────────────────────────────────
if (process.argv.includes("--write")) {
  writeFileSync(join(TESTING, "owner.pub"), `${publicText(readKey(keyFile()))}\n`);
  writeFileSync(join(TESTING, "installer.sig"), `${signed()}\n`);
} else {
  test("reads a key, plain or encrypted, as minisign or Tauri writes it", () => {
    const tauri = Buffer.from(keyFile("secret")).toString("base64");
    for (const key of [readKey(keyFile()), readKey(keyFile("")), readKey(tauri, "secret")])
      assert.equal(publicText(key), readFileSync(join(TESTING, "owner.pub"), "utf8").trim());
    assert.throws(() => readKey(tauri, "wrong"), /password is wrong/);
    assert.throws(() => readKey("nonsense"), /isn't a minisign key/);
  });

  test("signs what scrappy-core's tests check", () => {
    assert.equal(signed(), readFileSync(join(TESTING, "installer.sig"), "utf8").trim());
  });

  test("names each file for the systems that update from it", (t) => {
    const folder = mkdtempSync(join(tmpdir(), "scrappy-sign-"));
    t.after(() => rmSync(folder, { recursive: true }));
    const files = ["Scrappy_9.1.0_x64-setup.exe", "Scrappy_9.1.0_amd64.deb", "Scrappy_universal.dmg"];
    for (const name of files) writeFileSync(join(folder, name), "a file");
    const { version, platforms } = JSON.parse(latest(folder, "9.1.0", "https://example.com", readKey(keyFile())));
    assert.equal(version, "9.1.0");
    assert.deepEqual(Object.keys(platforms), ["windows-x86_64", "windows-x86_64-nsis", "linux-x86_64-deb"]);
    assert.equal(platforms["linux-x86_64-deb"].url, "https://example.com/Scrappy_9.1.0_amd64.deb");
    writeFileSync(join(folder, "Scrappy_9.0.0_x64-setup.exe"), "an old one");
    assert.throws(() => latest(folder, "9.1.0", "", readKey(keyFile())), /more than one file/);
  });
}
