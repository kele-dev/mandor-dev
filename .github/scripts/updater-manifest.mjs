// Writes latest.json, the file the Mandor app reads to learn about a new version.
//
//   node .github/scripts/updater-manifest.mjs --check-version [tag]
//   node .github/scripts/updater-manifest.mjs <version> <tag> <setup.exe name> <setup.exe.sig path> <out>
//
// The app (tauri-plugin-updater) reads `version`, `notes`, `pub_date` and, for Windows,
// `platforms.windows-x86_64-nsis` (with `windows-x86_64` as a fallback key). `signature`
// is the text of the .sig file that `tauri build` writes when it signs the setup program.
// The notes are the version's section of CHANGELOG.md, without the download lines that
// only make sense on the release page.
import { execFileSync } from "node:child_process";
import { readFileSync, writeFileSync } from "node:fs";

const [requested, tag, exeName, sigPath, out] = process.argv.slice(2);
const checkOnly = requested === "--check-version";
if (!checkOnly && (!requested || !tag || !exeName || !sigPath || !out)) {
  console.error("usage: updater-manifest.mjs <version> <tag> <setup.exe name> <setup.exe.sig path> <out>");
  process.exit(2);
}
const { version } = JSON.parse(readFileSync("app/package.json", "utf8"));
// v0.1.0 already shipped. MSI and Windows file versions use a 16-bit patch.
if (!/^0\.1\.[1-9][0-9]*$/.test(version) || Number(version.slice(4)) > 65535) {
  throw new Error(`Expected a stable Mandor 0.1.x patch (1–65535), got ${version}`);
}
if ((tag && tag !== `v${version}`) || (!checkOnly && requested !== version)) {
  throw new Error(`Expected release v${version}, got tag ${tag} and version ${requested}`);
}
if (checkOnly) {
  const lock = JSON.parse(readFileSync("app/package-lock.json", "utf8"));
  if (lock.version !== version || lock.packages[""].version !== version) {
    throw new Error(`app/package-lock.json must match app/package.json (${version})`);
  }
  const metadata = execFileSync("cargo", ["metadata", "--no-deps", "--locked", "--format-version", "1"], { encoding: "utf8" });
  for (const pkg of JSON.parse(metadata).packages) {
    if (pkg.version !== version) {
      throw new Error(`${pkg.name} ${pkg.version} must match app/package.json (${version})`);
    }
  }
  console.log(`Mandor release version: ${version}`);
  process.exit(0);
}

const repo = process.env.GITHUB_REPOSITORY ?? "kele-dev/mandor-dev";
const signature = readFileSync(sigPath, "utf8").trim();
if (!signature) {
  console.error(`empty signature file: ${sigPath}`);
  process.exit(1);
}

// The key that signed the setup program must be the one the app trusts
// (plugins > updater > pubkey), or every installed copy refuses the update. minisign
// puts the 8-byte key ID right after the 2-byte algorithm name in both the public key
// and the signature.
function keyId(minisignText, what) {
  const line = minisignText.split(/\r?\n/).find((l) => l && !l.startsWith("untrusted comment:") && !l.startsWith("trusted comment:"));
  const raw = Buffer.from(line ?? "", "base64");
  if (raw.length < 10) {
    console.error(`cannot read the key ID of the ${what}`);
    process.exit(1);
  }
  return raw.subarray(2, 10).reverse().toString("hex").toUpperCase();
}
const conf = JSON.parse(readFileSync("app/src-tauri/tauri.conf.json", "utf8"));
const pubkey = conf.plugins?.updater?.pubkey ?? "";
const trusted = keyId(Buffer.from(pubkey, "base64").toString("utf8"), "public key in tauri.conf.json");
const signedWith = keyId(Buffer.from(signature, "base64").toString("utf8"), "signature");
if (trusted !== signedWith) {
  console.error(
    `::error::The setup program is signed with updater key ${signedWith}, but the app trusts key ${trusted}. ` +
      "Put the private key that belongs to the public key in tauri.conf.json into the TAURI_SIGNING_PRIVATE_KEY secret.",
  );
  process.exit(1);
}
console.log(`signed with updater key ${signedWith}, the key the app trusts`);

function changelogNotes(v) {
  let text;
  try {
    text = readFileSync("CHANGELOG.md", "utf8");
  } catch {
    return "";
  }
  const lines = text.split(/\r?\n/);
  const start = lines.findIndex((l) => l.startsWith(`## ${v} `) || l === `## ${v}`);
  if (start < 0) return "";
  const end = lines.findIndex((l, i) => i > start && l.startsWith("## "));
  return lines
    .slice(start + 1, end < 0 ? undefined : end)
    .filter((l) => !/^Unduh app Windows:|^File `mandor-cli-/.test(l))
    .join("\n")
    .trim()
    .slice(0, 4000);
}

const url = `https://github.com/${repo}/releases/download/${encodeURIComponent(tag)}/${encodeURIComponent(exeName)}`;
const entry = { signature, url };
const manifest = {
  version,
  notes: changelogNotes(version),
  pub_date: new Date().toISOString().replace(/\.\d{3}Z$/, "Z"),
  platforms: {
    "windows-x86_64-nsis": entry,
    "windows-x86_64": entry,
  },
};
writeFileSync(out, JSON.stringify(manifest, null, 2) + "\n");
console.log(`wrote ${out} for ${version}: ${url}`);
