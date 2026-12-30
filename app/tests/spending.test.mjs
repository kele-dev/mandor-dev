import { test } from "node:test";
import assert from "node:assert/strict";
import { setReader } from "../src/lib/i18n.ts";
import { spendingModes } from "../src/lib/spending.ts";
import { WRITE_MODES } from "../src/lib/api.ts";

test("the choices under the message box have names short enough for a small window", () => {
  try {
    for (const language of ["en", "id"]) {
      setReader(() => language);
      for (const m of [...spendingModes(), ...WRITE_MODES]) {
        const shown = m.short ?? m.label;
        assert.ok(shown.length <= 24, `${language}: ${shown}`);
      }
    }
  } finally {
    setReader(() => "en");
  }
});
