// Check: everything that must pass before a task is done. Prints only what fails, then one line. What doesn't wait for
// each other runs at the same time.
// Usage: pnpm check   (GitHub adds --locked, which refuses a changed Cargo.lock)

import { spawn } from "node:child_process";
import { dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";

// ── Constants ─────────────────────────────
const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const CARGO = process.argv.slice(2);

/** Each line runs one after the other: cargo lets one build run at a time. */
const LINES = [
  [["sizes", "node scripts/check-size.mjs"]],
  [["format", "cargo fmt --all --check"]],
  [["extension types", "pnpm -C extension compile"]],
  [["extension tests", "pnpm exec vitest run --dir extension"]],
  [["biome", "pnpm exec biome check ."]],
  [["signing", "node --test scripts/test-sign-release.mjs"]],
  [
    ["lint", `cargo clippy --workspace --all-targets ${CARGO.join(" ")} -- -D warnings`],
    ["installed build", `cargo clippy -p scrappy --features installed ${CARGO.join(" ")} -- -D warnings`],
    ["tests", `cargo test --workspace --quiet ${CARGO.join(" ")}`],
  ],
];

// ── Private helpers ───────────────────────
/** Runs a command; what it printed when it failed, or nothing. */
function run([name, command]) {
  return new Promise((done) => {
    let output = "";
    const child = spawn(command, { cwd: ROOT, shell: true });
    child.stdout.on("data", (text) => (output += text));
    child.stderr.on("data", (text) => (output += text));
    child.on("close", (code) => done(code === 0 ? null : `── ${name}\n${output.trim()}\n`));
  });
}

async function runLine(line) {
  const failures = [];
  for (const step of line) failures.push(await run(step));
  return failures;
}

// ── Check ─────────────────────────────────
const start = Date.now();
const failures = (await Promise.all(LINES.map(runLine))).flat().filter(Boolean);
for (const failure of failures) console.log(failure);
console.log(`check: ${failures.length ? "failed" : "passed"} in ${Math.round((Date.now() - start) / 1000)} s`);
process.exit(failures.length ? 1 : 0);
