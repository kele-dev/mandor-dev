// Stand-in for Codex in these pictures: sample answers only, it talks to nobody.
import { appendFileSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
const a = process.argv.slice(2);
const wait = (s) => new Promise((r) => setTimeout(r, s * 1000));
const out = (o) => process.stdout.write(JSON.stringify(o) + "\n");
if (a.includes("--version")) { console.log("codex-cli 0.180.0"); process.exit(0); }
const read = (p) => { try { return readFileSync(p, "utf8"); } catch { return ""; } };
async function work(prompt, step) {
  const goal = prompt.split("<<<GOAL").at(-1).split("GOAL>>>")[0].toLowerCase();
  appendFileSync("C:\\contoh\\calls.log", JSON.stringify([process.cwd(), goal.slice(0, 160)]) + "\n");
  await step("git status --short"); await wait(goal.includes("lama") ? 9 : 1);
  if (goal.includes("gagal")) throw new Error("Model gpt-6-codex is not available for this account");
  const page = read("index.html");
  if (page.includes("<<<<<<<")) { writeFileSync("index.html", page.replace(/<<<<<<<[^\n]*\n([\s\S]*?)=======\n[\s\S]*?>>>>>>>[^\n]*\n/g, "<h1>Toko Kopi, buka tiap hari</h1>\n")); return "Judulmu dan judulku kugabung jadi satu."; }
  if (goal.includes("judul") || goal.includes("sapaan")) { writeFileSync("index.html", page.replace(/<h1>.*?<\/h1>/, `<h1>${goal.includes("judul") ? "Toko Kopi" : "Halo, selamat pagi"}</h1>`)); return "Judul halaman depannya sudah kuganti."; }
  if (goal.includes("harga")) { mkdirSync("src", { recursive: true }); writeFileSync("src/harga.js", 'export const harga = (n) => "Rp" + n.toLocaleString("id-ID");\n'); return "Fungsi harga sekarang memakai titik ribuan."; }
  if (goal.includes("kontak")) { writeFileSync("kontak.html", "<h1>Kontak</h1>\n<p>Telepon: 0800</p>\n"); return "Halaman kontak sudah kubuat."; }
  return "Aku sudah membaca foldernya.";
}
const END = "\n\n<mandor-result>\nstatus: done\nsummary: selesai\nfiles: none\nskipped: none\n</mandor-result>";
if (a[0] === "exec") {
  let prompt = ""; for await (const part of process.stdin) prompt += part;
  if (a.includes("-C")) process.chdir(a[a.indexOf("-C") + 1]);
  out({ type: "thread.started", thread_id: "0199a213-81c0-7800-8aa1-bbab2a035a53" }); out({ type: "turn.started" });
  let n = 0;
  const step = async (c) => { const item = { id: "i" + ++n, type: "command_execution", command: c, aggregated_output: "" }; out({ type: "item.started", item: { ...item, exit_code: null, status: "in_progress" } }); await wait(0.5); out({ type: "item.completed", item: { ...item, exit_code: 0, status: "completed" } }); };
  try { const text = await work(prompt, step); out({ type: "item.completed", item: { id: "m", type: "agent_message", text: text + END } }); out({ type: "turn.completed", usage: { input_tokens: 18200, cached_input_tokens: 12000, output_tokens: 640, reasoning_output_tokens: 210 } }); }
  catch (e) { out({ type: "turn.failed", error: { message: e.message } }); process.exitCode = 1; }
} else await wait(1);
