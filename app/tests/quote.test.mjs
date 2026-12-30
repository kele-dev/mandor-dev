import assert from "node:assert/strict";
import test from "node:test";
import { parse } from "../src/lib/markdown.ts";
import { findings, fixPoints, pointAt, quoted, withQuote } from "../src/lib/quote.ts";

test("a selection becomes a quote with room to write below it", () => {
  assert.equal(quoted("  Laporan lambat\n\nkarena string  "), "> Laporan lambat\n> karena string");
  assert.equal(quoted(" \n - "), "");
  assert.ok(quoted("a".repeat(5000)).length < 700);
  assert.equal(withQuote("", "> a"), "> a\n\n");
  assert.equal(withQuote("@reviewer lihat ini ", "> a"), "@reviewer lihat ini\n\n> a\n\n");
});

const ANSWER = `Ada 3 hal.

1. **Tinggi:** \`r.ok\` tidak dicek (\`src/masuk.js:3\`).
2. **Sedang:** tanpa Content-Type.
   Server bisa menolaknya.

   Contoh: 415.

3) **Rendah:** tanpa batas waktu.

Aku hanya membaca kodenya.`;

test("the points of a review keep their own words, and nothing of what follows", () => {
  const lines = findings(parse(ANSWER));
  assert.equal(lines.length, 3);
  assert.equal(pointAt(ANSWER, lines[0]), "Tinggi: `r.ok` tidak dicek (`src/masuk.js:3`).");
  assert.equal(pointAt(ANSWER, lines[1]), "Sedang: tanpa Content-Type.\nServer bisa menolaknya.\n\nContoh: 415.");
  assert.equal(pointAt(ANSWER, lines[2]), "Rendah: tanpa batas waktu.");
  assert.equal(fixPoints("Betulkan ini:", ["satu\nlagi", "dua"]), "Betulkan ini:\n\n1. satu\n   lagi\n2. dua");
});

test("bullets are no numbered points", () => {
  assert.deepEqual(findings(parse("- satu\n- dua")), []);
});
