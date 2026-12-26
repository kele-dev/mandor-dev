import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";

const repo = join(dirname(fileURLToPath(import.meta.url)), "..", "..");
const script = join(repo, ".github", "scripts", "updater-manifest.mjs");
const pkg = JSON.parse(readFileSync(join(repo, "app", "package.json"), "utf8"));

function run(args) {
  return spawnSync(process.execPath, [script, ...args], { cwd: repo, encoding: "utf8" });
}

/** The outer base64 a Tauri .sig file holds, with the key ID of the trusted pubkey. */
function signatureForPubkey() {
  const conf = JSON.parse(readFileSync(join(repo, "app", "src-tauri", "tauri.conf.json"), "utf8"));
  const pub = Buffer.from(conf.plugins.updater.pubkey, "base64").toString("utf8");
  const line = pub.split(/\r?\n/).find((l) => l && !l.startsWith("untrusted comment:"));
  const keyId = Buffer.from(line, "base64").subarray(2, 10);
  const raw = Buffer.concat([Buffer.from("Ed"), keyId, Buffer.alloc(32)]);
  const sig = `untrusted comment: test signature\n${raw.toString("base64")}\n`;
  return Buffer.from(sig).toString("base64");
}

test("--check-version accepts the current release tag and refuses mismatches", () => {
  assert.equal(run(["--check-version", `v${pkg.version}`]).status, 0);
  for (const tag of ["v0.4.0", "v1.0.0", "v0.1.0", "0.1.1", "v0.1.1/../x"]) {
    const r = run(["--check-version", tag]);
    assert.notEqual(r.status, 0, tag);
    assert.match(r.stderr, /Expected release/);
  }
});

test("a signed manifest names the setup program and embeds the trusted key", () => {
  const dir = mkdtempSync(join(tmpdir(), "mandor-updater-"));
  try {
    const sig = join(dir, "setup.exe.sig");
    const out = join(dir, "latest.json");
    writeFileSync(sig, signatureForPubkey());
    const exe = `mandor-dev_${pkg.version}_x64-setup.exe`;
    const r = run([pkg.version, `v${pkg.version}`, exe, sig, out]);
    assert.equal(r.status, 0, r.stderr);
    const manifest = JSON.parse(readFileSync(out, "utf8"));
    assert.equal(manifest.version, pkg.version);
    assert.match(manifest.pub_date, /^\d{4}-\d\d-\d\dT\d\d:\d\d:\d\dZ$/);
    const entry = manifest.platforms["windows-x86_64-nsis"];
    assert.equal(entry.url, `https://github.com/kele-dev/mandor-dev/releases/download/v${pkg.version}/${exe}`);
    assert.equal(entry.signature, signatureForPubkey());
    assert.deepEqual(manifest.platforms["windows-x86_64"], entry);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});

test("a signature from another key is refused and no manifest is written", () => {
  const dir = mkdtempSync(join(tmpdir(), "mandor-updater-"));
  try {
    const sig = join(dir, "setup.exe.sig");
    const out = join(dir, "latest.json");
    const raw = Buffer.concat([Buffer.from("Ed"), Buffer.alloc(8, 7), Buffer.alloc(32)]);
    const wrong = Buffer.from(`untrusted comment: wrong\n${raw.toString("base64")}\n`).toString("base64");
    writeFileSync(sig, wrong);
    const r = run([pkg.version, `v${pkg.version}`, "setup.exe", sig, out]);
    assert.notEqual(r.status, 0);
    assert.match(r.stderr, /app trusts key/);
    assert.equal(spawnSync(process.execPath, ["-e", `require("node:fs").existsSync(${JSON.stringify(out)}) && process.exit(1)`]).status, 0);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});

test("missing arguments exit with usage", () => {
  const r = run([]);
  assert.equal(r.status, 2);
  assert.match(r.stderr, /usage:/);
});
