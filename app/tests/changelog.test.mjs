import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";
import { newest, notesOf } from "../src/lib/changelog.ts";

const repo = join(dirname(fileURLToPath(import.meta.url)), "..", "..");
const pkg = JSON.parse(readFileSync(join(repo, "app", "package.json"), "utf8"));

const sample = [
  "# Changelog",
  "",
  "## 0.2.0 - 2026-01-02",
  "",
  "- two",
  "",
  "## 0.1.0 - 2025-12-01",
  "",
  "- one",
  "",
].join("\n");

test("gives the section of the version only, with its date", () => {
  assert.deepEqual(notesOf(sample, "0.2.0"), { date: "2026-01-02", text: "- two" });
});

test("no section of the version gives Unreleased with date null", () => {
  const md = sample + "\n## Unreleased\n\n- next\n";
  assert.deepEqual(notesOf(md, "9.9.9"), { date: null, text: "- next" });
});

test("0.1.1 does not match a section 0.1.10", () => {
  const md = "## 0.1.10 - 2026-01-01\n\n- ten\n";
  assert.equal(notesOf(md, "0.1.1"), null);
});

test("wrapped bullets are joined, headings, blank lines and nested bullets stay", () => {
  const md = [
    "## 1.0.0 - 2026-01-01",
    "",
    "# Heading",
    "",
    "- first item that",
    "  wraps here",
    "  - nested one",
    "- second",
    "",
    "Para line one",
    "continues.",
    "",
    "## 0.9.0",
    "",
  ].join("\n");
  assert.equal(
    notesOf(md, "1.0.0").text,
    "# Heading\n\n- first item that wraps here\n  - nested one\n- second\n\nPara line one continues.",
  );
});

test("the two download lines are left out", () => {
  const md = [
    "## 1.0.0 - 2026-01-01",
    "",
    "Unduh app Windows: **`mandor-dev_1.0.0_x64-setup.exe`** (di bagian **Assets**).",
    "File `mandor-cli-*.msi` adalah perintah `mandor` untuk terminal, bukan app-nya.",
    "",
    "- kept",
    "",
  ].join("\n");
  assert.equal(notesOf(md, "1.0.0").text, "- kept");
});

test("CRLF input gives the same as LF", () => {
  assert.deepEqual(notesOf(sample.replace(/\n/g, "\r\n"), "0.2.0"), notesOf(sample, "0.2.0"));
});

test("null for no section and for an empty section", () => {
  assert.equal(notesOf("## 1.0.0\n\n- x\n", "2.0.0"), null);
  assert.equal(notesOf("## 1.0.0 - 2026-01-01\n\n## 0.9.0\n- y\n", "1.0.0"), null);
});

test("the real CHANGELOG.md has notes for the version in package.json with a ### line", () => {
  const changelog = readFileSync(join(repo, "CHANGELOG.md"), "utf8");
  const notes = notesOf(changelog, pkg.version);
  assert.ok(notes, `no notes for ${pkg.version}`);
  assert.ok(notes.text.split("\n").some((l) => l.startsWith("### ")));
});

test("the newest things are the added ones first, each in its first sentence", () => {
  const text = "### Changed\n\n- **One** word, e.g. this. More of it.\n\n### Added\n\n- **Two** things. The rest.\n  - a detail\n- three";
  assert.equal(newest(text, 2), "- **Two** things.\n- three");
  assert.equal(newest(text, 9), "- **Two** things.\n- three\n- **One** word, e.g. this.");
  assert.equal(newest("Only words.", 5), "");
});
