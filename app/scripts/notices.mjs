// Writes public/THIRD_PARTY_NOTICES.txt: the license of every npm package that the window
// ships (the "dependencies" of package.json and theirs), and the logos of other products
// in public/marks (scripts/marks.txt). Run `npm run notices` after
// changing dependencies; `npm run notices:check` verifies the committed file in CI.
// The file is served inside the app at /THIRD_PARTY_NOTICES.txt.
import { execFileSync } from "node:child_process";
import { existsSync, readdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const lock = JSON.parse(readFileSync(join(root, "package-lock.json"), "utf8"));
const packages = lock.packages ?? {};

/** The lock entry of `name` as seen from the package at `from` (node resolution). */
function resolve(name, from) {
  let dir = from;
  for (;;) {
    const key = `${dir ? `${dir}/` : ""}node_modules/${name}`;
    if (packages[key]) return key;
    if (!dir) return null;
    const i = dir.lastIndexOf("/node_modules/");
    dir = i < 0 ? "" : dir.slice(0, i);
  }
}

// Build-time packages whose runtime code still ends up in the window.
const BUNDLED_DEV = ["svelte", "esm-env"];

const seen = new Map();
const queue = [...Object.keys(packages[""].dependencies ?? {}), ...BUNDLED_DEV].map((n) => resolve(n, ""));
while (queue.length) {
  const key = queue.shift();
  if (!key || seen.has(key)) continue;
  const entry = packages[key];
  const top = BUNDLED_DEV.some((n) => key === `node_modules/${n}`);
  if (entry.dev && !top) continue;
  seen.set(key, entry);
  if (top) continue;
  for (const dep of Object.keys({ ...entry.dependencies, ...entry.optionalDependencies })) {
    queue.push(resolve(dep, key));
  }
}

const LICENSE_FILE = /^(licen[sc]e|copying|notice)(\.(md|txt|markdown))?$/i;
const blocks = [];
// Codepoint order, not localeCompare: the CI check must agree on every runner.
for (const [key, entry] of [...seen].sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0))) {
  const dir = join(root, key);
  const name = key.slice(key.lastIndexOf("node_modules/") + "node_modules/".length);
  const texts = existsSync(dir)
    ? readdirSync(dir)
        .filter((f) => LICENSE_FILE.test(f))
        .sort()
        .map((f) => readFileSync(join(dir, f), "utf8").trim())
    : [];
  blocks.push(
    [
      `${name} ${entry.version ?? ""}`.trim(),
      `License: ${entry.license ?? "see package"}`,
      "",
      texts.length ? texts.join("\n\n") : "(The package ships no license file; see its license field above.)",
    ].join("\n"),
  );
}

// The Rust crates reached from the workspace binaries, without dev-only crates. Cargo
// metadata knows each crate's license and where its manifest (and license files) live.
const cargo = JSON.parse(
  execFileSync("cargo", ["metadata", "--locked", "--format-version", "1"], {
    cwd: join(root, ".."),
    encoding: "utf8",
    maxBuffer: 64 * 1024 * 1024,
  }),
);
const workspace = new Set(cargo.workspace_members);
const packagesById = new Map(cargo.packages.map((p) => [p.id, p]));
const nodesById = new Map(cargo.resolve.nodes.map((n) => [n.id, n]));
const reached = new Set();
const pending = [...workspace];
while (pending.length) {
  const id = pending.pop();
  if (reached.has(id)) continue;
  reached.add(id);
  for (const dep of nodesById.get(id)?.deps ?? []) {
    if (dep.dep_kinds.some((k) => k.kind !== "dev")) pending.push(dep.pkg);
  }
}
const crates = [...reached]
  .filter((id) => !workspace.has(id))
  .map((id) => packagesById.get(id))
  .filter(Boolean)
  .sort((a, b) => (a.name === b.name ? (a.version < b.version ? -1 : 1) : a.name < b.name ? -1 : 1));
const rustBlocks = crates.map((pkg) => {
  const dir = dirname(pkg.manifest_path);
  const texts = existsSync(dir)
    ? readdirSync(dir)
        .filter((f) => LICENSE_FILE.test(f))
        .sort()
        .map((f) => readFileSync(join(dir, f), "utf8").trim())
    : [];
  return [
    `${pkg.name} ${pkg.version}`.trim(),
    `License: ${pkg.license ?? "see crate"}`,
    "",
    texts.length ? texts.join("\n\n") : "(The crate ships no license file; see its license field above.)",
  ].join("\n");
});

const marks = readFileSync(join(root, "scripts", "marks.txt"), "utf8").trim();

const out = [
  "Third-party software in Mandor",
  "",
  "Mandor includes the npm packages below in its desktop window and the Rust crates below in",
  "its binaries. Each is used under its own license, reproduced here. Mandor itself is",
  "MIT OR Apache-2.0 (see LICENSE-MIT and LICENSE-APACHE).",
  "",
  "=== Logos of other products in the desktop window ===",
  "",
  `${"=".repeat(78)}\n${marks}\n`,
  "",
  "=== npm packages in the desktop window ===",
  "",
  ...blocks.map((b) => `${"=".repeat(78)}\n${b}\n`),
  "",
  "=== Rust crates in the Mandor binaries ===",
  "",
  ...rustBlocks.map((b) => `${"=".repeat(78)}\n${b}\n`),
].join("\n").replace(/\r\n/g, "\n");
const target = join(root, "public", "THIRD_PARTY_NOTICES.txt");
if (process.argv.includes("--check")) {
  const current = existsSync(target) ? readFileSync(target, "utf8").replace(/\r\n/g, "\n") : "";
  if (current !== out) {
    console.error("public/THIRD_PARTY_NOTICES.txt is out of date; run `npm run notices` in app/.");
    process.exit(1);
  }
  console.log(`public/THIRD_PARTY_NOTICES.txt is up to date (${seen.size} npm packages, ${crates.length} Rust crates)`);
} else {
  writeFileSync(target, out);
  console.log(`Wrote public/THIRD_PARTY_NOTICES.txt (${seen.size} npm packages, ${crates.length} Rust crates)`);
}
