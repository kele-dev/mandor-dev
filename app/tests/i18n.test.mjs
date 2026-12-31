import { test } from "node:test";
import assert from "node:assert/strict";
import { readdirSync, readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { parse } from "svelte/compiler";
import { counted, date, mentionId, mentionLabel, number, setReader, t } from "../src/lib/i18n.ts";
import { helperLabel, helperWrites, ROLES, taskAgentLabel } from "../src/lib/api.ts";
import { customMention } from "../src/lib/roles.ts";
import { commandId, commandName, historyLines, isRemoveWord, parseBudget, parseLine, scopeOf } from "../src/lib/recipient.ts";
import { ago, clockDuration, receiptIds, resetTime, shortDuration, taskStatus } from "../src/lib/tasks.ts";
import { formatCost, formatDay, formatRate, PERIODS } from "../src/lib/usage.ts";
import { tileLines } from "../src/lib/tiles.ts";

let language = "en";
setReader(() => language);
const both = (f) => ["en", "id"].map((l) => ((language = l), f()));

const TEAM = ["peneliti", "penulis", "penulis2", "penguji", "reviewer"];

test("agent names are shown in the language and typed in either", () => {
  const stored = [...TEAM, "utama"];
  const [en, id] = both(() => stored.map(mentionLabel));
  assert.deepStrictEqual(en, ["researcher", "coder", "coder2", "tester", "reviewer", "main"]);
  assert.deepStrictEqual(id, stored);
  assert.deepStrictEqual(en.map(mentionId), stored);
  assert.deepStrictEqual(id.map(mentionId), stored);
  assert.equal(mentionLabel("codex"), "codex");
  assert.equal(mentionId("Codex"), "codex");
});

test("a line typed with a name of either language goes to the stored agent", () => {
  for (const l of ["en", "id"]) {
    language = l;
    for (const [typed, agent] of [["coder", "penulis"], ["Coder2", "penulis2"], ["penulis", "penulis"], ["tester", "penguji"], ["researcher", "peneliti"], ["main", "utama"], ["utama", "utama"]]) {
      assert.equal(parseLine(`@${typed} go`, TEAM).agent, agent, `${l} ${typed}`);
    }
    // A folder or file of that name still needs a "/" or ".".
    assert.equal(parseLine("@coder/ go", TEAM).agent, null);
    assert.deepStrictEqual(scopeOf("@coder @main @coder/x", TEAM), ["coder/x"]);
    assert.equal(parseLine("@coder go", ["reviewer"]).unknown, "coder");
  }
});

test("the new roles have labels and typed names in both languages", () => {
  const added = ["planner", "designer", "debugger", "security"].map((id) => ROLES.find((r) => r.id === id));
  assert.deepStrictEqual(both(() => added.map((r) => helperLabel({ role: r.id }))), [
    ["Planner", "UI designer", "Debugger", "Security auditor"],
    ["Perencana", "Desainer UI", "Debugger", "Auditor keamanan"],
  ]);
  const stored = added.map((r) => r.mention);
  assert.deepStrictEqual(both(() => stored.map(mentionLabel)), [["planner", "designer", "debugger", "auditor"], stored]);
  for (const [typed, agent] of [["planner", "perencana"], ["Designer2", "desainer2"], ["debugger", "debugger"], ["auditor", "auditor"], ["perencana", "perencana"]]) {
    assert.equal(parseLine(`@${typed} go`, [...stored, "desainer2"]).agent, agent, typed);
  }
  assert.deepStrictEqual(ROLES.map((r) => r.id), ["planner", "researcher", "designer", "coder", "debugger", "tester", "reviewer", "security"]);
});

test("a custom role is shown by its name and writes when the user said so", () => {
  const h = { role: "custom", custom: { name: " Release manager ", writes: true, procedure: "Check" } };
  assert.deepStrictEqual(both(() => helperLabel(h)), ["Release manager", "Release manager"]);
  assert.deepStrictEqual(both(() => helperLabel({ role: "custom" })), ["Custom", "Kustom"]);
  assert.ok(helperWrites(h) && !helperWrites({ role: "custom" }) && !helperWrites({ role: "security" }));
  assert.equal(customMention("  Release  manager "), "release-manager");
  assert.equal(parseLine("@release-manager go", ["release-manager"]).agent, "release-manager");
});

test("an agent of a task from MCP has an @ unless it is a CLI", () => {
  const shown = () => ["codex", "penulis2", "release-manager", "Claude Code"].map((agent) => taskAgentLabel({ agent, origin: "mcp" }));
  assert.deepStrictEqual(both(shown), [
    ["codex from the main agent", "@coder2 from the main agent", "@release-manager from the main agent", "Claude Code from the main agent"],
    ["codex dari agen utama", "@penulis2 dari agen utama", "@release-manager dari agen utama", "Claude Code dari agen utama"],
  ]);
});

test("both names of a command work; the list shows the chosen one", () => {
  const pairs = [["use", "pakai"], ["new", "baru"], ["limit", "batas"], ["budget", "anggaran"], ["rounds", "putaran"], ["team", "tim"], ["check", "cek"], ["picture", "gambar"], ["permissions", "izin"], ["tasks", "tugas"], ["cancel", "hentikan"], ["config", "pengaturan"], ["clear", "kosongkan"], ["undo", "urungkan"], ["setup", "persiapan"], ["usage", "pemakaian"], ["help", "bantuan"]];
  for (const [en, id] of pairs) {
    assert.deepStrictEqual(both(() => [commandId(en), commandId(id)]), [[en, en], [en, en]]);
    assert.deepStrictEqual(both(() => commandName(en)), [en, id]);
  }
  assert.equal(commandId("help"), "help");
  assert.equal(commandId("nope"), null);
  assert.ok(isRemoveWord("remove") && isRemoveWord("Hapus") && !isRemoveWord("90"));
});

test("a task commit kept after undo is distinct from the commit recorded at completion", () => {
  const receipt = { task_id: "T1", mandor_version: "0.1.1", committed_id: "abc123" };
  const write = { state: "undone", committed: { id: "def456" } };
  const [en, id] = both(() => Object.fromEntries(receiptIds(receipt, write)));
  assert.equal(en["Commit at completion"], "abc123");
  assert.equal(en["Task commit"], "def456");
  assert.equal(id["Commit saat tugas selesai"], "abc123");
  assert.equal(id["Commit tugas"], "def456");
});

test("durations, numbers and dates follow the language", () => {
  const times = () => [shortDuration(45_000), shortDuration(3 * 3_600_000), shortDuration(4 * 86_400_000), clockDuration(134_000), clockDuration(3_900_000), ago(0, 5 * 60_000), ago(0, 1000)];
  assert.deepStrictEqual(both(times), [
    ["45s", "3h", "4d", "2m 14s", "1h 5m", "5m ago", "just now"],
    ["45 dtk", "3 jam", "4 hari", "2 mnt 14 dtk", "1 jam 5 mnt", "5 mnt lalu", "baru saja"],
  ]);
  assert.deepStrictEqual(both(() => number(12345.5)), ["12,345.5", "12.345,5"]);
  assert.match(both(() => formatCost(0.02)).join("|"), /0\.0200\|.*0,0200/);
  const [en, id] = both(() => [formatDay("2026-08-01", true), date(new Date("2026-05-02T00:00:00Z"), { month: "long", timeZone: "UTC" })]);
  assert.deepStrictEqual(en, ["Aug 1, 2026", "May"]);
  assert.deepStrictEqual(id, ["1 Agu 2026", "Mei"]);
  assert.equal(((language = "en"), counted(1, "file", "files")), "1 file");
  assert.equal(counted(2, "file", "files"), "2 files");
});

test("scorecard distinguishes no patches from zero acceptances and shows localized sample sizes", () => {
  assert.deepStrictEqual(both(() => formatRate(0, 0)), ["-", "-"]);
  assert.deepStrictEqual(both(() => formatRate(0, 2)), ["0% (0/2)", "0% (0/2)"]);
  assert.deepStrictEqual(both(() => formatRate(1, 3)), ["33.3% (1/3)", "33,3% (1/3)"]);
  assert.deepStrictEqual(both(() => formatCost(null)), ["-", "-"]);
});

test("a change of language shows in the next call, also in tables", () => {
  assert.deepStrictEqual(both(() => t("Cancel", "Batalkan")), ["Cancel", "Batalkan"]);
  assert.deepStrictEqual(both(() => PERIODS[0].label), ["Today", "Hari ini"]);
  assert.deepStrictEqual(both(() => taskStatus("ok", null).label), ["Done", "Selesai"]);
  const tasks = [{ id: "a", goal: "g", steps: [{ type: "tool_result", ok: false, output: { lines: 3, text: "x" } }], phase: "done", status: "failed", durationMs: 1000 }];
  const texts = () => tileLines(tasks, clockDuration).map((l) => l.text);
  assert.deepStrictEqual(both(texts), [
    ["> g", "3 lines", "failed", "Failed · 1s"],
    ["> g", "3 baris", "gagal", "Gagal · 1 dtk"],
  ]);
});

// Words that only Indonesian has. A text with one of them must be the second argument of t().
const WORDS = new Set(
  `agen aktif akan anggaran angka antre antrean apa atas ada atau baca bagian baris baru batal batalkan batas bawah belum
  berjalan berkas bisa biaya bentrok buang buka bukan butuh cari cek coba dan dari dengan di diikuti dipakai ditolak dtk
  folderku gagal ganti hanya hapus hari ini itu izin izinkan jadi jalan jalankan jendela juga kalau kamu ke kembali keluar
  keluaran ketik kirim kosong lagi lalu langganan langkah lebar lewat lihat lipat masuk memakai memeriksa memuat mengirim
  menit menulis menunggu menyimpan mulai nanti pakai pekerja pembantu peneliti pemakaian penguji pengaturan penulis perintah
  percakapan percobaan perlu periksa persetujuan persiapan perubahan pesan peran pilih pilihan proyek ringkas sampai saja
  saran sebelum sedang selesai semua sendiri setelah simpan sudah susun tambah tampilan tampilkan tanpa tanggal tekan
  terapkan tersedia tersimpan terpasang tidak tim tolak tugas tulis tutup ubah untuk utama versi yang`.split(/\s+/),
);
/** Stored names, the Indonesian command names and the language's own name. */
const NAMES = new Set(["peneliti", "penguji", "penulis", "utama", "pakai", "baru", "batas", "anggaran", "tim", "cek", "izin", "hapus", "ini", "Language / Bahasa", "Bahasa Indonesia"]);

const indonesian = (text) =>
  !NAMES.has(text.trim()) &&
  (text.toLowerCase().match(/(?<![\w./-])[a-z]+(?![\w/-]|\.\w)/g) ?? []).some((w) => WORDS.has(w));

function bareButtonText(code) {
  const found = [];
  const walk = (node, inButton) => {
    if (Array.isArray(node)) return node.forEach((n) => walk(n, inButton));
    if (!node || typeof node.type !== "string") return;
    if (node.type === "StyleSheet" || node.type === "Attribute") return;
    const button = inButton || (node.type === "RegularElement" && node.name === "button") || (node.type === "Component" && node.name === "Button");
    if (node.type === "Text" && button) {
      const text = node.data.trim();
      if (text && /[A-Za-z]/.test(text)) found.push(text);
    }
    for (const [key, value] of Object.entries(node)) {
      if (key !== "parent" && key !== "attributes" && typeof value === "object") walk(value, button);
    }
  };
  const ast = parse(code, { modern: true });
  walk([ast.instance?.content, ast.module?.content, ast.fragment], false);
  return found;
}

/** The Indonesian texts of a component that are not the second argument of t(). */
function findSvelte(code) {
  const found = [];
  const walk = (node) => {
    if (Array.isArray(node)) return node.forEach(walk);
    if (!node || typeof node.type !== "string") return;
    if (node.type === "StyleSheet" || node.type === "ImportDeclaration" || node.type.startsWith("TS")) {
      if (!node.expression) return;
    }
    if (node.type === "CallExpression" && node.callee.name === "t" && node.arguments.length === 2) return walk(node.arguments[0]);
    const text = node.type === "Text" ? node.data : node.type === "Literal" ? node.value : node.type === "TemplateElement" ? node.value.cooked : null;
    if (typeof text === "string" && indonesian(text)) found.push(text.trim());
    for (const [key, value] of Object.entries(node)) {
      if (key !== "parent" && typeof value === "object") walk(value);
    }
  };
  const ast = parse(code, { modern: true });
  walk([ast.instance?.content, ast.module?.content, ast.fragment]);
  return found;
}

/** The same for a .ts file, which Svelte's parser reads as the script of a component. */
const findTs = (code) => findSvelte(`<script lang="ts">${code}</script>`);

test("the check finds Indonesian outside the second argument of t", () => {
  assert.deepStrictEqual(findTs('t("Cancel", "Batalkan"); const a = "Batalkan"; t(`x ${n}`, `${n} tugas`);'), ["Batalkan"]);
  assert.deepStrictEqual(findSvelte('<script lang="ts">const a: string = t("x", "dan y");</script><b title="Buang">{n} baris</b>{t("File", "Berkas")}'), ["Buang", "baris"]);
});

test("button labels go through t() instead of bare English text", () => {
  assert.deepStrictEqual(bareButtonText("<button>Undo</button><button>{t('Save', 'Simpan')}</button>"), ["Undo"]);
  assert.deepStrictEqual(bareButtonText("<Button>Undo</Button><Button>{t('Save', 'Simpan')}</Button>"), ["Undo"]);
  const src = fileURLToPath(new URL("../src", import.meta.url));
  const files = readdirSync(src, { recursive: true }).filter((f) => f.endsWith(".svelte"));
  const found = [];
  for (const f of files) {
    for (const text of bareButtonText(readFileSync(`${src}/${f}`, "utf8"))) found.push(`${f}: ${text}`);
  }
  assert.deepStrictEqual(found, []);
});

test("no Indonesian text outside the second argument of t, and no em dash", () => {
  const src = fileURLToPath(new URL("../src", import.meta.url));
  const files = readdirSync(src, { recursive: true }).filter((f) => /\.(ts|svelte)$/.test(f));
  assert.ok(files.length > 30);
  const found = [];
  for (const f of files) {
    const code = readFileSync(`${src}/${f}`, "utf8");
    for (const text of f.endsWith(".ts") ? findTs(code) : findSvelte(code)) {
      // The names of the commands stand in a table of their own.
      if (!f.endsWith("recipient.ts") || !commandId(text)) found.push(`${f}: ${text}`);
    }
    if (code.includes("\u2014")) found.push(`${f}: em dash`);
  }
  assert.deepStrictEqual(found, []);
});

test("texts use the words of DESIGN.md, not those of the code", () => {
  const src = fileURLToPath(new URL("../src", import.meta.url));
  const pair = /\bt\(\s*(`(?:[^`\\]|\\.)*`|"(?:[^"\\]|\\.)*")\s*,\s*(`(?:[^`\\]|\\.)*`|"(?:[^"\\]|\\.)*")/g;
  const en = /\b(worktrees?|workers?|helpers?|scope|patch(es)?|tray|ToS|MCP|effort|cancel(led)?)\b/i;
  const id = /\b(worktree|worker|pekerja|(agen )?pembantu|scope|cakupan|patch|tray|ToS|MCP|effort|provider|(di-?|meng-?)?undo|batal(kan)?|dibatalkan)\b/i;
  const found = [];
  let seen = 0;
  // A word of the code in a label that is put together without t().
  const raw = /· (effort|scope|worktree|worker|helper|patch|MCP)\b/;
  for (const f of readdirSync(src, { recursive: true }).filter((f) => /\.(ts|svelte)$/.test(f))) {
    for (const line of readFileSync(`${src}/${f}`, "utf8").split("\n")) if (raw.test(line)) found.push(`${f}: ${line.trim()}`);
    // What stands in a template's ${} is code.
    for (const [, a, b] of readFileSync(`${src}/${f}`, "utf8").replace(/\$\{[^}]*\}/g, "").matchAll(pair)) {
      seen += 1;
      if (en.test(a) || id.test(b)) found.push(`${f}: ${a} | ${b}`);
    }
  }
  assert.ok(seen > 700, `${seen}`);
  assert.deepStrictEqual(found, []);
});

test("a reset time shows the clock, and the day too when it is not the same local day", () => {
  const at = new Date(2026, 5, 10, 9, 5);
  const unix = at.getTime() / 1000;
  assert.equal(resetTime(unix, new Date(2026, 5, 10, 1, 0).getTime()), "9:05");
  assert.equal(resetTime(unix, new Date(2026, 5, 3, 1, 0).getTime()), `${date(at, { day: "numeric", month: "short" })} 9:05`);
});

test("a budget with what could be a thousands separator is refused", () => {
  for (const l of ["en", "id"]) {
    language = l;
    for (const bad of ["1,000", "1.000", "1,000.50", "10.000", "1000,125", " 2.500 "]) assert.equal(parseBudget(bad), null, bad);
    assert.deepStrictEqual(["1000", "0.5", "0,125", "0.125", "2,5", "1.2345"].map(parseBudget), [1000, 0.5, 0.125, 0.125, 2.5, 1.2345]);
  }
});

test("history: agent names in the chosen language, then the newest of equal lines", () => {
  const stored = ["@penulis fix", "@reviewer look", "@coder fix", "@penguji2, run", "@coder/ fix", "@coder.rs fix", "@codex fix", "say @penulis", "/help"];
  const [en, id] = both(() => historyLines(stored));
  assert.deepStrictEqual(en, ["@reviewer look", "@coder fix", "@tester2, run", "@coder/ fix", "@coder.rs fix", "@codex fix", "say @penulis", "/help"]);
  assert.deepStrictEqual(id, ["@reviewer look", "@penulis fix", "@penguji2, run", "@coder/ fix", "@coder.rs fix", "@codex fix", "say @penulis", "/help"]);
});
