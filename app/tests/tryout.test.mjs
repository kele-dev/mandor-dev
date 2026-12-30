import { test } from "node:test";
import assert from "node:assert/strict";
import { localAddress, plainOutput } from "../src/lib/tryout.ts";

test("the address of a development server is found, and only one of this computer", () => {
  assert.equal(localAddress("  Local:   http://localhost:5173/"), "http://localhost:5173/");
  assert.equal(localAddress("ready on http://127.0.0.1:3000."), "http://127.0.0.1:3000");
  assert.equal(localAddress("https://localhost:8443/app?x=1 (secure)"), "https://localhost:8443/app?x=1");
  assert.equal(localAddress("Network: http://192.168.1.4:5173/"), null);
  assert.equal(localAddress("see https://example.com/localhost"), null);
  assert.equal(localAddress("http://localhost.example.com:80/")?.includes("example") ?? false, false);
});

test("colors and cursor moves of a terminal are left out", () => {
  assert.equal(plainOutput("\u001b[32m➜\u001b[39m  \u001b[1mLocal\u001b[22m: ok\r"), "➜  Local: ok");
  assert.equal(plainOutput("\u001b]0;title\u0007text"), "text");
  assert.equal(plainOutput("a\tb"), "a\tb");
});
