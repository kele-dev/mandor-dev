import { test } from "node:test";
import assert from "node:assert/strict";
import { isLockfile } from "../src/lib/diff/lockfiles.ts";

test("lock files of the package managers are known, in any folder", () => {
  for (const p of ["package-lock.json", "app/package-lock.json", "Cargo.lock", "app/src-tauri/Cargo.lock", "pnpm-lock.yaml", "go.sum", "Pipfile.lock"]) assert.equal(isLockfile(p), true, p);
});

test("files that people write are not, tests among them", () => {
  for (const p of ["package.json", "Cargo.toml", "src/lock.ts", "src/keys.test.ts", "yarn.lock/readme.md", "file.lock", ""]) assert.equal(isLockfile(p), false, p);
});
