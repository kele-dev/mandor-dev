// Web addresses in an answer: what may open, and where one ends in a text.
import assert from "node:assert/strict";
import { readFileSync, readdirSync } from "node:fs";
import test from "node:test";
import { webAddress, webParts } from "../src/lib/web.ts";

test("only a plain web page has an address, and it shows where it goes", () => {
  assert.equal(webAddress("https://example.com/a?b=c#d"), "https://example.com/a?b=c#d");
  assert.equal(webAddress("HTTP://Example.com"), "http://example.com/");
  // Cyrillic letters that look like "paypal".
  assert.equal(webAddress("https://раураl.example/"), "https://xn--l-7sba6dbr.example/");
  for (const bad of ["", "example.com", "file:///C:/a.exe", "javascript:alert(1)", "mandor://open-task", "//a.example", "https://bank.example@evil.example/", "https://", `https://a.example/${"a".repeat(2000)}`]) {
    assert.equal(webAddress(bad), null, bad);
  }
});

test("an address in a text ends before the full stop and the bracket round it", () => {
  const shown = (text) => webParts(text).map((p) => (typeof p === "string" ? p : [p.shown]));
  assert.deepEqual(shown("See https://a.example/b."), ["See ", ["https://a.example/b"], "."]);
  assert.deepEqual(shown("(https://a.example/b), or https://a.example/c_(d)"), ["(", ["https://a.example/b"], "), or ", ["https://a.example/c_(d)"]]);
  assert.deepEqual(shown("no address, not even www.a.example"), ["no address, not even www.a.example"]);
  assert.deepEqual(shown("https://a.example"), [["https://a.example"]]);
  assert.deepEqual(shown("https://u:p@a.example/x"), ["https://u:p@a.example/x"]);
  assert.deepEqual(shown(""), []);
});

test("only the second button of the window with the address opens it", () => {
  const src = new URL("../src/", import.meta.url);
  const users = readdirSync(src, { recursive: true, encoding: "utf8" })
    .filter((f) => /\.(svelte|ts)$/.test(f) && /openAddress\b|open_address/.test(readFileSync(new URL(f.replaceAll("\\", "/"), src), "utf8")))
    .map((f) => f.replaceAll("\\", "/"))
    .sort();
  assert.deepEqual(users, ["lib/api.ts", "lib/ui/OpenAddress.svelte"]);
  const all = readdirSync(src, { recursive: true, encoding: "utf8" }).filter((f) => f.endsWith(".svelte"));
  for (const f of all) assert.doesNotMatch(readFileSync(new URL(f.replaceAll("\\", "/"), src), "utf8"), /<a[\s>]|window\.open/, f);
});
