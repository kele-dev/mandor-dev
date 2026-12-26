import { test } from "node:test";
import assert from "node:assert/strict";
import { originChanged, originOf } from "../src/lib/origin.ts";

test("the origin is scheme, host and port", () => {
  assert.equal(originOf(" HTTPS://LLM.Example.com:443/v1 "), "https://llm.example.com");
  assert.equal(originOf("http://[::1]:8000/gw"), "http://[::1]:8000");
  assert.equal(originOf("llm.example.com"), null);
  assert.equal(originOf("ftp://llm.example.com"), null);
  assert.equal(originOf(""), null);
});

test("only another scheme, host or port is a changed address", () => {
  const saved = "https://llm.example.com/v1";
  assert.equal(originChanged(saved, "https://LLM.example.com:443/other/"), false);
  assert.equal(originChanged(saved, "http://llm.example.com/v1"), true);
  assert.equal(originChanged(saved, "https://llm.example.com:8443/v1"), true);
  assert.equal(originChanged(saved, "https://llm.example.com.evil.com/v1"), true);
  // Half typed: nothing to say yet.
  assert.equal(originChanged(saved, "https:/"), false);
});
