// Fetches the herdr-core build that Mandor's terminals run on and lays its files out under
// src-tauri/runtime/ (not in git), exactly as the install folder needs them. Run `npm run
// terminal-runtime` on a fresh clone; the Tauri build runs it before bundling. Files that are
// already there with the pinned SHA-256 are kept, so a second run downloads nothing.
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { copyFileSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const VERSION = "0.1.23";
const ZIP_URL = `https://releases.herdr.dev/core/${VERSION}/herdr-core-windows-x86_64.zip`;
const ZIP_SHA256 = "453e31fdb4827b087ae0e8e596e73882fe66be0d6c9e9d27afe4a90f8b31d723";

// [path in the zip, path under src-tauri/runtime/, SHA-256]
const FILES = [
  ["herdr-core.exe", "runtime/herdr-core.exe", "8694237ae5e205e4c625aa1dbb8d3eb232f4d14e8b718ef7015f276c53d0a50a"],
  ["conpty/conpty.dll", "conpty.dll", "39fba2713e2495117b1591ae8c32a3b904bea7aa66069cf7815e2844c76d75d8"],
  ["conpty/x64/OpenConsole.exe", "x64/OpenConsole.exe", "b7fd936c2668b87b9ecf7b3366dc6568afc1c6f981874cba3e955a1c35cf8160"],
  ["LICENSE", "licenses/herdr-core/LICENSE", "1eb85fc97224598dad1852b5d6483bbcf0aa8608790dcc657a5a2a761ae9c8c6"],
  [
    "THIRD-PARTY-NOTICES/herdr-core.txt",
    "licenses/herdr-core/THIRD-PARTY-NOTICES.txt",
    "1a4339a63739a1f8711dfd23b9744f7e6e892edb9d59addeeca8cd8ac2ce40b0",
  ],
  [
    "THIRD-PARTY-NOTICES/Microsoft.Windows.Console.ConPTY-LICENSE.txt",
    "licenses/conpty/LICENSE.txt",
    "5d177f23ecfeb0ea8e050b6a5a16355e1ae9a0b286436ca8f83ed08b3795be6b",
  ],
  [
    "THIRD-PARTY-NOTICES/Microsoft.Windows.Console.ConPTY-NOTICE.md",
    "licenses/conpty/NOTICE.md",
    "e7fbaadee6ab20c28b87730a510ee5f5815d8fb4bd88d1d54d282dc2a74c0726",
  ],
];

const RUNTIME = join(dirname(fileURLToPath(import.meta.url)), "..", "src-tauri", "runtime");

function sha256(buffer) {
  return createHash("sha256").update(buffer).digest("hex");
}

function targetsInPlace() {
  return FILES.every(([, target, hash]) => {
    const path = join(RUNTIME, target);
    return existsSync(path) && sha256(readFileSync(path)) === hash;
  });
}

async function main() {
  if (process.platform !== "win32" || process.arch !== "x64") {
    console.log(`terminal-runtime: skipped, herdr-core ships for Windows x64 only (this is ${process.platform} ${process.arch})`);
    return;
  }
  if (targetsInPlace()) {
    console.log(`terminal-runtime: herdr-core ${VERSION} files are already in place`);
    return;
  }

  const work = mkdtempSync(join(tmpdir(), "herdr-core-"));
  try {
    const response = await fetch(ZIP_URL, { signal: AbortSignal.timeout(120_000) });
    if (!response.ok) throw new Error(`download failed: HTTP ${response.status}`);
    const zip = Buffer.from(await response.arrayBuffer());
    if (sha256(zip) !== ZIP_SHA256) throw new Error("the downloaded zip has the wrong SHA-256; nothing was copied");
    const zipPath = join(work, "herdr-core.zip");
    writeFileSync(zipPath, zip);

    const extracted = join(work, "files");
    mkdirSync(extracted);
    execFileSync(join(process.env.SystemRoot ?? "C:\\Windows", "System32", "tar.exe"), ["-xf", zipPath, "-C", extracted]);

    // Every hash is checked before the first copy, so a bad file leaves the runtime untouched.
    const copies = FILES.map(([entry, target, hash]) => {
      const from = join(extracted, entry);
      if (!existsSync(from) || sha256(readFileSync(from)) !== hash) {
        throw new Error(`${entry} in the zip has the wrong SHA-256; nothing was copied`);
      }
      return [from, join(RUNTIME, target)];
    });
    for (const [from, to] of copies) {
      mkdirSync(dirname(to), { recursive: true });
      copyFileSync(from, to);
    }
    console.log(`terminal-runtime: herdr-core ${VERSION} files written to src-tauri/runtime/`);
  } finally {
    rmSync(work, { recursive: true, force: true });
  }
}

// Imported, the script does nothing; it runs only as `node scripts/terminal-runtime.mjs`.
if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  main().catch((error) => {
    console.error(`terminal-runtime: ${error.message}`);
    process.exitCode = 1;
  });
}
