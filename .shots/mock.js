// Stand-in for the Tauri core: enough answers to show every page with believable data.
(() => {
  const S = window.__SCENE__ || {};
  const P = "D:\\Proyek\\toko-online", P2 = "D:\\Proyek\\api-gudang", P3 = "D:\\Proyek\\situs-kopi";
  const now = Date.now(), min = 60000;
  // A drawn page, so that no real picture is needed.
  const pic = async (name) => { const c = new OffscreenCanvas(320, 200), g = c.getContext("2d"), h = [...name].reduce((n, x) => n + x.charCodeAt(0), 0) * 37 % 360; g.fillStyle = `hsl(${h} 30% 88%)`; g.fillRect(0, 0, 320, 200); g.fillStyle = `hsl(${h} 45% 45%)`; g.fillRect(0, 0, 320, 34); g.fillRect(200, 140, 96, 34); g.fillStyle = "#fff"; g.fillRect(24, 60, 150, 14); g.fillRect(24, 86, 110, 10); return (await c.convertToBlob()).arrayBuffer(); };
  const usage = (i, o, c) => ({ input_tokens: i, output_tokens: o, cache_read_tokens: 12000, cache_write_tokens: null, reasoning_tokens: null, cost_usd: c, cost_source: "catalog" });
  const files = [
    { path: "src/keranjang/hitung.ts", change: "modified", in_scope: true, additions: 24, deletions: 9 },
    { path: "src/keranjang/diskon.ts", change: "added", in_scope: true, additions: 41, deletions: 0 },
    { path: "tests/keranjang.test.ts", change: "modified", in_scope: true, additions: 18, deletions: 2 },
  ];
  const acc = { command: "npm test", passed: true, exit_code: 0, timed_out: false, duration_ms: 8400, output_tail: "Test Files  12 passed (12)\n     Tests  86 passed (86)\n  Duration  7.91s" };
  const write = (state, held) => ({ apply_mode: "manual", state, held: held || null, scope: ["src/keranjang", "tests"], base: "a1b2c3", repo_root: P, prefix: "", files, accept: acc, setup: null, updated_at: null, note: null });
  const res = (id, cli, o = {}) => ({ task_id: id, cli, model: o.model ?? null, auth_mode: o.auth ?? "subscription", status: o.status ?? "ok", error: o.error ?? null, summary: "", final_text: o.text ?? null, files_changed: [], warnings: [], usage: usage(18240, 2310, o.cost ?? null), duration_ms: o.ms ?? 134000, write: o.write ?? null, total_cost_usd: null });
  const review = "Diskon dihitung **dua kali** kalau keranjang berisi barang promo dan voucher sekaligus.\n\n### Temuan\n\n1. `hitung.ts` memotong harga barang promo, lalu `voucher.ts` memotong totalnya lagi.\n2. Pembulatan dilakukan per barang, jadi totalnya bisa selisih Rp1 sampai Rp3.\n3. Belum ada tes untuk keranjang kosong.\n\n```ts\nconst total = barang.reduce((n, b) => n + b.harga * b.jumlah, 0);\nreturn Math.max(0, total - potongan(voucher, total));\n```\n\n| File | Baris | Tingkat |\n|---|---|---|\n| `hitung.ts` | 42 | tinggi |\n| `voucher.ts` | 17 | sedang |\n\nSaranku: pindahkan semua potongan ke satu fungsi, lalu bulatkan sekali di akhir.";
  const T = {
    t1: { agent: "reviewer", goal: "cek perhitungan diskon di keranjang", min: 190, cli: "codex", model: "gpt-6-codex", text: review },
    t2: { agent: "penulis", goal: "@src/keranjang pindahkan semua potongan harga ke satu fungsi dan bulatkan sekali di akhir", min: 42, cli: "codex", model: "gpt-6-codex", write: write("pending", "manual_mode"), text: "Semua potongan sekarang dihitung di `diskon.ts`. Pembulatan hanya terjadi sekali, di akhir. Tes untuk keranjang kosong sudah ditambahkan." },
    t3: { agent: "penguji", goal: "jalankan tes checkout dari awal sampai pembayaran", min: 30, cli: "opencode", auth: "api_key", model: "openrouter/qwen3-coder", status: "failed", cost: 0.0412, error: { kind: "worker_failed", message: "Server lokal tidak menjawab di port 5173" } },
  };
  if (S.fails) { delete T.t2; Object.assign(T, {
    f1: { ...T.t3, goal: "@src/checkout cari kenapa halaman bayar lambat", min: 28, error: { kind: "cli_not_found", message: "program not found: opencode (looked on PATH and in the npm folder)" } },
    f2: { ...T.t3, goal: "periksa ulang diskon", agent: "reviewer", min: 24, error: { kind: "auth_missing", message: "OPENROUTER_API_KEY is not set for this login mode" } },
    f3: { ...T.t3, goal: "rapikan nama kolom", agent: "penulis", cli: "codex", min: 12, error: { kind: "limit_reached", message: "usage limit reached, try again later", resets_unix: Math.round(now / 1000) + 5400 } },
    f4: { ...T.t3, goal: "tulis tes keranjang", agent: "penulis", cli: "codex", min: 8, status: "cancelled", error: { kind: "cancelled", message: "cancelled" } } }); }
  const entries = Object.entries(T).map(([id, x]) => ({ task_id: id, goal: x.goal, agent: x.agent, created: now - x.min * min, origin: "app" }));
  const live = { task_id: "t4", origin: "app", project: P, team_id: "team1", agent: "penulis", cli: "codex", cli_name: "Codex", auth: "subscription", model: "gpt-6-codex", effort: "high", provider: null, kind: "edit", goal: "@src/checkout perbaiki tombol Bayar yang bisa ditekan dua kali", scope: ["src/checkout"], phase: "running", result: null, earlier: 2 };
  const agy = { ...live, task_id: "t5", agent: "peneliti", cli: "agy", cli_name: "Antigravity", model: "Gemini 3 Pro (High)", effort: null, kind: "research", goal: "cari cara termudah menambah QRIS di halaman checkout", earlier: 0 };
  const steps = [
    { type: "started", session_id: "s", model: "gpt-6-codex" },
    { type: "reasoning", text: "Tombolnya tetap aktif selama permintaan pembayaran berjalan." },
    { type: "tool_call", name: "read", detail: "src/checkout/TombolBayar.svelte", call_id: "1" },
    { type: "tool_result", ok: true, call_id: "1", output: { text: "", lines: 84 } },
    { type: "tool_call", name: "shell", detail: "rg -n \"bayar\\(\" src/checkout", call_id: "2" },
    { type: "tool_result", ok: true, call_id: "2", output: { text: "TombolBayar.svelte:31:  onclick={() => bayar()}", lines: 1 } },
    { type: "message", text: "Aku tambahkan status sedang mengirim, lalu tombolnya dikunci sampai jawabannya datang." },
    { type: "file_change", path: "src/checkout/TombolBayar.svelte", change: "modified", diff: "@@ -29,3 +29,4 @@\n-  onclick={() => bayar()}\n+  disabled={mengirim}\n+  onclick={() => bayar()}" },
    { type: "tool_call", name: "shell", detail: "npm test -- checkout", call_id: "3" },
  ];
  const ask = { type: "approval_request", approval_id: "a1", kind: "command", command: "npm install --save-dev @testing-library/svelte", cwd: P, reason: "Dibutuhkan untuk menguji klik ganda pada tombol Bayar" };
  const team = { schema: "mandor.team/v0", id: "team1", name: "Tim Toko", main: { cli: "claude", auth: "subscription", model: null }, helpers: [
    { role: "coder", cli: "codex", auth: "subscription", model: "gpt-6-codex", effort: "high", in_terminal: !!S.taskterm },
    { role: "reviewer", cli: "opencode", auth: "api_key", model: "openrouter/qwen3-coder" },
    { role: "researcher", cli: "agy", auth: "subscription", model: "Gemini 3 Pro (High)" } ] };
  const ROLES = ["reviewer", "researcher", "tester", "planner", "designer", "coder"];
  if (S.roles) team.helpers = ROLES.map((role, i) => ({ role, cli: ["opencode", "agy", "codex", "claude", "omp", "codex"][i], auth: i === 0 ? "api_key" : "subscription", model: null }));
  const tpl = (id, name, description) => ({ id, name, description, team: { ...team, id, name } });
  const teams = { teams: S.noteam ? [] : [team, { ...team, id: "team2", name: "Tim Riset", helpers: [{ role: "researcher", cli: "omp", auth: "api_key", model: "deepseek/deepseek-v4" }] }], templates: [
    tpl("claude-codex", "Claude Code + Codex", "Claude Code memimpin, Codex menulis dan memeriksa"), tpl("hemat", "Hemat biaya", "Peneliti di Antigravity, penulis di Codex"), tpl("periksa", "Pemeriksa saja", "Dua agen yang hanya membaca")],
    mentions: [["team1", S.roles ? ["reviewer", "peneliti", "penguji", "perencana", "desainer", "penulis"] : ["penulis", "reviewer", "peneliti"]], ["team2", ["peneliti"]]],
    roles: [{ id: "coder", steps: ["Baca file yang disebut", "Ubah seperlunya", "Jalankan cek", "Ringkas perubahannya"] }, { id: "reviewer", steps: ["Baca diff", "Cari bug", "Urutkan temuan"] }] };
  const proj = (path, x = {}) => ({ path, notes: x.notes || [], team_id: S.noteam ? null : "team1", last_opened_unix: 1, write_mode: "approve", spending: "automatic", topic_unix: 1, accept: "npm test", setup: "npm ci", picture: null, limit_minutes: 60, budget_usd: null, rounds: null });
  const projects = S.empty ? [] : [proj(P, { notes: [{ id: 1, text: "Pakai bahasa Indonesia untuk teks di layar.", by: "user", at_unix: now / 1000 - 90000 }, { id: 2, text: "Harga disimpan dalam rupiah tanpa desimal.", by: "main", at_unix: now / 1000 - 4000 }] }), proj(P2), proj(P3)];
  let settings = { first_run_done: !S.first, keep_in_tray: true, experimental: ["opencode", "omp"], codex_app_server: true, mute_notifications: false, hide_notification_text: false, language: S.lang || "id" };
  const names = { claude: "Claude Code", codex: "Codex", agy: "Antigravity", opencode: "OpenCode", omp: "omp" };
  const worker = (cli, inst, act, tk) => ({ cli, name: names[cli], program: cli, installed: inst, path: inst ? `C:\\Users\\kamu\\AppData\\Local\\Programs\\${cli}.exe` : null, supported: true, experimental: cli === "opencode" || cli === "omp", enabled: true, modes: [{ auth: "api_key", usable: true, reason: null }, { auth: "subscription", usable: cli === "codex" || cli === "agy" || cli === "claude", reason: cli === "opencode" || cli === "omp" ? "Langganan tidak diizinkan untuk CLI ini" : null }], active: act, tokens_today: tk ? { runs: 4, input_tokens: tk, output_tokens: tk / 8, cost_usd: null } : null });
  const report = { schema: "", version: "0.1.1", policy_checked_on: "2026-12-20", in_ci: false, inside_worker: false, workers: [worker("claude", true, 0, 210000), worker("codex", true, 1, 482000), worker("agy", true, 1, 64000), worker("opencode", true, 0, 31000), worker("omp", false, 0, 0)] };
  if (S.bare) report.workers.forEach((w) => { w.installed = false; w.path = null; });
  const detection = { report, clis: ["claude", "codex", "agy", "opencode", "omp"].map((cli) => ({ cli, version: { claude: "3.2.1", codex: "0.180.0", agy: "1.14.0", opencode: "2.8.3" }[cli] || null, saved_login: cli === "codex" && S.login ? false : cli !== "omp", modes: cli === "omp" ? [] : [{ auth: "subscription", usable: cli !== "opencode", text: cli === "opencode" ? "langganan tidak diizinkan untuk CLI ini" : "login ditemukan" }, { auth: "api_key", usable: cli === "opencode" || cli === "codex", text: cli === "opencode" || cli === "codex" ? "key ditemukan" : "key belum ada" }] })) };
  const sum = (n, c) => ({ runs: Math.max(1, Math.round(n / 40000)), runs_without_tokens: 0, total_tokens: n, input_tokens: Math.round(n * 0.6), cache_read_tokens: Math.round(n * 0.3), cache_write_tokens: null, output_tokens: Math.round(n * 0.1), reasoning_tokens: null, cost_usd: c, runs_without_cost: 0 });
  const day = (i) => { const d = new Date(now - i * 864e5); return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`; };
  const usageReport = (d) => { const n = d || 28; return { schema: "", since: day(n - 1), until: day(0), total: sum(n === 1 ? 787000 : 4_812_300, 3.42),
    models: [["codex", "gpt-6-codex", "subscription", 2_610_000, null], ["claude", "claude-model", "subscription", 1_340_000, null], ["agy", "Gemini 3 Pro", "subscription", 512_000, null], ["opencode", "openrouter/qwen3-coder", "api_key", 350_300, 3.42]].map(([cli, model, auth_mode, x, c]) => ({ ...sum(x, c), cli, name: names[cli], model, auth_mode })),
    scorecard: [["codex", 18, 16, 12, 10], ["opencode", 9, 7, 0, 0], ["agy", 6, 6, 0, 0]].map(([cli, tasks, succeeded, patches, accepted]) => ({ cli, models: ["-"], auth_mode: cli === "opencode" ? "api_key" : "subscription", tasks, succeeded, write_tasks: patches, missing_records: 0, patches, accepted, auto_applied: 0, undone: 1, discarded: 1, pending: 0, write_cost_usd: null, cost_per_accepted_usd: null })),
    clis: [["codex", 2_610_000], ["claude", 1_340_000], ["agy", 512_000], ["opencode", 350_300]].map(([cli, x]) => ({ ...sum(x, null), cli, name: names[cli], auth_mode: "subscription" })),
    days: Array.from({ length: Math.min(n, 28) }, (_, i) => { const x = [310, 0, 420, 180, 610, 90, 240][i % 7] * 1000; return { ...sum(x, null), day: day(Math.min(n, 28) - 1 - i), clis: [{ cli: "codex", total_tokens: x * 0.6 }, { cli: "claude", total_tokens: x * 0.3 }, { cli: "agy", total_tokens: x * 0.1 }] }; }),
    tasks: entries.map((e, i) => ({ ...sum(120000 - i * 30000, null), task_id: e.task_id, cli: T[e.task_id].cli, name: names[T[e.task_id].cli], models: [T[e.task_id].model], auth_mode: "subscription", day: day(0), kind: "edit", goal: e.goal, cwd: P, state: T[e.task_id].status || "ok" })) }; };
  const patch = files.map((f) => f.path === "src/keranjang/hitung.ts" ? `diff --git a/${f.path} b/${f.path}\n--- a/${f.path}\n+++ b/${f.path}\n@@ -38,9 +38,7 @@ export function hitung(barang: Barang[], voucher?: Voucher) {\n   if (!barang.length) return 0;\n-  let total = 0;\n-  for (const b of barang) {\n-    total += Math.round(b.harga * b.jumlah * (1 - b.promo));\n-  }\n-  return total - potongan(voucher, total);\n+  const kotor = barang.reduce((n, b) => n + b.harga * b.jumlah, 0);\n+  const potong = semuaPotongan(barang, voucher);\n+  return Math.max(0, Math.round(kotor - potong));\n }\n \n export const kosong = (barang: Barang[]) => barang.length === 0;\n` : `diff --git a/${f.path} b/${f.path}\n${f.change === "added" ? "new file mode 100644\n--- /dev/null" : `--- a/${f.path}`}\n+++ b/${f.path}\n@@ -${f.change === "added" ? "0,0" : "1,2"} +1,4 @@\n${f.change === "added" ? "" : " import { hitung } from \"./hitung\";\n \n"}+import type { Barang, Voucher } from \"./tipe\";\n+export function semuaPotongan(barang: Barang[], voucher?: Voucher) {\n${f.change === "added" ? "+  return barang.reduce((n, b) => n + b.harga * b.jumlah * b.promo, 0);\n+}\n" : ""}`).join("");
  if (S.long) for (let i = 0; i < 196; i++) { const id = "L" + i; T[id] = { ...T.t1, min: 5000 - i, goal: `tugas lama nomor ${i + 1}: periksa modul ${i % 17}` }; entries.splice(i, 0, { task_id: id, goal: T[id].goal, agent: "reviewer", created: now - T[id].min * min, origin: "app" }); }
  const waits = { ...live, task_id: "t6", agent: "penulis", goal: '@"src/profil" rapikan halaman profil', scope: ["src/profil"], phase: "queued", earlier: 0 };
  const liveNow = S.quiet || S.starters || S.noteam || S.empty ? [] : S.queue ? [live, agy, waits] : [live, agy];
  const all = S.starters || S.noteam ? [] : [...entries, ...liveNow.map((t, i) => ({ task_id: t.task_id, goal: t.goal, agent: t.agent, created: now - (6 - i) * min, origin: "app" }))];
  localStorage.clear();
  localStorage.setItem("mandor.conversation." + P, JSON.stringify(all));
  localStorage.setItem("mandor.conversation." + P2, JSON.stringify([{ task_id: "g1", goal: "tambah kolom stok minimum", agent: "penulis", created: now - 1500 * min, origin: "app" }, { task_id: "g2", goal: "jelaskan alur retur barang", agent: "peneliti", created: now - 1400 * min, origin: "mcp" }]));
  if (S.unseen) localStorage.setItem("mandor.unseen", JSON.stringify(S.unseen));
  if (S.oldfail) localStorage.setItem("mandor.conversation." + P, JSON.stringify([...Array.from({ length: 8 }, (_, i) => { const id = "o" + i; T[id] = { ...T.t1, min: 100 + i * 60, goal: `periksa bagian ${i + 1} halaman checkout` }; if (i === 4 || i === 6) T[id] = { ...T.t3, min: 100 + i * 60, goal: `tes bagian ${i + 1} halaman checkout` }; if (i === 1) T[id] = { ...T[id], status: "cancelled", text: null, error: { kind: "cancelled", message: "cancelled" } }; return { task_id: id, goal: T[id].goal, agent: T[id].agent, created: now - T[id].min * min, origin: "app" }; }), ...all]));
  if (S.badcheck) { T.t2.write.accept = { ...acc, passed: false, exit_code: 1, output_tail: "FAIL tests/keranjang.test.ts > diskon berlaku sekali\nAssertionError: expected 95000 to be 90000\n Tests  1 failed | 85 passed (86)" }; T.t2.write.held = "accept_failed"; }
  if (S.ui) localStorage.setItem("mandor.ui", JSON.stringify(S.ui));
  const snap = (id) => T[id] ? { task_id: id, state: T[id].status || "ok", result: res(id, T[id].cli, T[id]) } : id[0] === "g" ? { task_id: id, state: "ok", result: res(id, id === "g1" ? "codex" : "agy", { text: "Selesai." }) } : { task_id: id, state: "running", result: null };
  const E = "\u001b[", term = (cli) => cli === "claude"
    ? `${E}1m>${E}0m Tolong rapikan alur checkout, lalu minta @reviewer memeriksanya.\r\n\r\n${E}32m*${E}0m Aku baca dulu alur checkout yang sekarang.\r\n\r\n  ${E}2mRead${E}0m src/checkout/TombolBayar.svelte ${E}2m(84 baris)${E}0m\r\n  ${E}2mRead${E}0m src/checkout/kirim.ts ${E}2m(120 baris)${E}0m\r\n\r\n${E}32m*${E}0m Ada dua masalah: tombolnya bisa ditekan dua kali, dan galat\r\n  dari server tidak ditampilkan. Aku kirim yang pertama ke @penulis.\r\n\r\n  ${E}36mmandor${E}0m start_task penulis ${E}2m"perbaiki tombol Bayar"${E}0m\r\n\r\n${E}1m>${E}0m `
    : `${E}1mCodex${E}0m  gpt-6-codex high\r\n\r\n${E}2m•${E}0m Membaca TombolBayar.svelte\r\n${E}2m•${E}0m Mengubah TombolBayar.svelte ${E}32m+2${E}0m ${E}31m-1${E}0m\r\n${E}2m•${E}0m npm test -- checkout\r\n`;
  const wait = (ms) => new Promise((r) => setTimeout(r, ms));
  const cbs = new Map(); let cb = 0; const listeners = {};
  const emit = (event, payload) => (listeners[event] || []).forEach((id) => cbs.get(id)?.({ event, id, payload }));
  window.__emit = emit;
  const chan = (c, msg) => { const id = typeof c === "string" ? +c.replace("__CHANNEL__:", "") : c?.id; const f = cbs.get(id); chan.n = chan.n || {}; f?.({ index: (chan.n[id] = (chan.n[id] ?? -1) + 1), message: msg }); };
  const H = {
    app_info: () => ({ version: "0.1.1", data_dir: null, policy_checked_on: "2026-12-20", warnings: [], settings, key_store: true }),
    save_settings: (a) => (settings = a.settings), list_teams: () => teams, check_team: () => [], save_team: (a) => { (window.__teams ||= []).push(a.team); teams.teams = teams.teams.map((t) => (t.id === a.team.id ? a.team : t)); return a.team; }, list_projects: () => projects, open_project: () => projects[0],
    list_providers: () => [{ id: "lokal", name: "Server kantor", api: "openai_chat", base_url: "https://ai.contoh.id/v1", key_var: "MANDOR_LOKAL", local: false, in_env: false, stored: true, clis: ["omp"], teams: [] }],
    counts: () => ({ running: liveNow.length, queued: 0, paused: false }), live_tasks: () => liveNow, detect: () => detection, workers_report: () => report,
    usage_report: (a) => usageReport(a.days), task_snapshots: async (a) => { if (S.slow) await wait(S.slow); return a.taskIds.map(snap); }, topic_tasks: () => 2, project_file_suggestion: () => null,
    attach_files: async (a) => { (window.__dropped ??= []).push(a.paths); return a.paths.map((p) => { const name = p.split("\\").pop(), inside = p.startsWith(P + "\\"); if (name === ".env") return { name, path: null, image: null, why: "ignored" }; const pic = /\.png$/.test(name); return { name, path: inside ? p.slice(P.length + 1).replaceAll("\\", "/") : null, image: pic ? `K${name}` : null, why: inside || pic ? null : "outside" }; }); },
    attach_image: async (a) => { (window.__pasted ??= []).push([a.constructor.name, a.length]); return "Kpaste.png"; },
    attached_image: async (a) => pic(a.name), task_image: async (a) => pic(`K${a.index}`), attach_images_of: async () => ["Kagain.png"],
    project_files: () => ["src/checkout/", "src/checkout/TombolBayar.svelte", "src/keranjang/"], search_answers: async (a) => { await wait(100); return Object.entries(T).filter(([id, x]) => a.taskIds.includes(id) && (x.text || "").toLowerCase().includes(a.query.toLowerCase())).map(([id, x]) => ({ task_id: id, line: x.text.split("\n").find((l) => l.toLowerCase().includes(a.query.toLowerCase())) })); }, start_task: (a) => { (window.__sent ||= []).push(a); if (a.replaces && S.late) throw "Tugas ini sudah mulai atau selesai, jadi pesannya tidak bisa diubah lagi. Kirim sebagai tugas baru"; return { ...live, task_id: "n" + window.__sent.length, phase: "queued", agent: "penulis", goal: a.goal, project: a.project, scope: a.scope }; }, terminal_list: () => [], task_terminals: () => [], key_statuses: () => [{ var: "OPENROUTER_API_KEY", used_by: ["OpenCode", "omp"], in_env: false, stored: true }, { var: "OPENAI_API_KEY", used_by: ["Codex"], in_env: true, stored: false }, { var: "ANTHROPIC_API_KEY", used_by: ["Claude Code"], in_env: false, stored: false }],
    experimental_clis: () => [["opencode", "OpenCode"], ["omp", "omp"]], list_models: () => [{ id: "gpt-6-codex", name: "GPT-6 Codex" }, { id: "gpt-6-mini", name: "GPT-6 mini" }, { id: "Gemini 3 Pro (High)", name: "Gemini 3 Pro (High)" }],
    task_changes: () => ({ task_id: "t2", write: T.t2.write, patch, patch_cut: false }), changes_for: (a) => a.taskIds.filter((i) => i === "t2").map((i) => [i, { ...T.t2.write, state: "applied" }]), task_picture: () => new ArrayBuffer(0),
    prove_changes: async () => { await wait(1500); return { check: { ...acc }, unneeded: ["src/keranjang/diskon.ts"], needed: ["src/keranjang/hitung.ts"], unknown: ["tests/keranjang.test.ts"], warnings: [] }; }, update_check: () => ({ state: "up_to_date", current: "0.1.1" }), set_project_topic: (a) => projects.find((p) => p.path === a.path), set_project_write: (a) => projects.find((p) => p.path === a.path), change_action: (a) => { (window.__acts ??= []).push(a); const w = T.t2.write, all = write("pending").files; if (a.action === "undo") Object.assign(w, { state: "undone", files: all, left_out: [] }); else { const on = all.filter((f) => !a.files || a.files.includes(f.path)); Object.assign(w, { state: "applied", held: null, files: on, left_out: all.filter((f) => !on.includes(f)) }); } return w; },
    terminal_open: (a) => { setTimeout(() => chan(a.onEvent, { type: "output", data: term(a.agent === "utama" ? "claude" : "codex") }), 60); return { id: 1, project: a.project, agent: a.agent, cli: a.agent === "utama" ? "claude" : "codex", cli_name: a.agent === "utama" ? "Claude Code" : "Codex", auth: "subscription", login: false, cols: a.cols, rows: a.rows, survives: true, note: null }; },
    "plugin:event|listen": (a) => { (listeners[a.event] ||= []).push(a.handler); return a.handler; },
  };
  window.__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener() {} };
  window.__TAURI_INTERNALS__ = {
    metadata: { currentWindow: { label: "main" }, currentWebview: { label: "main", windowLabel: "main" } },
    transformCallback(f, once) { const id = ++cb; cbs.set(id, (x) => { if (once) cbs.delete(id); f(x); }); return id; },
    unregisterCallback(id) { cbs.delete(id); },
    async invoke(cmd, args = {}) { (window.__calls ||= []).push([cmd, args]); await wait(0); const h = H[cmd]; if (!h) { (window.__missing ||= []).push(cmd); return null; } const r = await h(args); return r instanceof ArrayBuffer ? r : JSON.parse(JSON.stringify(r ?? null)); },
  };
  if (H.task_picture) { const inv = window.__TAURI_INTERNALS__.invoke; window.__TAURI_INTERNALS__.invoke = (c, a) => (c === "task_picture" ? Promise.resolve(new ArrayBuffer(0)) : inv(c, a)); }
  // The steps of the running tasks come a moment after the window has started.
  window.__waits = waits;
  window.__step = (event) => emit("mandor://step", { task_id: "t4", event });
  // A task of another folder ends while the window shows this one.
  window.__finish = (status = "ok") => { const info = { ...agy, task_id: "g3", project: P2, agent: "penulis", cli: "codex", origin: "mcp", goal: "@src/stok hitung ulang stok gudang", phase: "running" }; emit("mandor://task", info); emit("mandor://task", { ...info, phase: "done", result: res("g3", "codex", { status, text: "Stok dihitung ulang." }) }); };
  window.__feed = () => { for (const s of steps) emit("mandor://step", { task_id: "t4", event: s }); if (S.ask) emit("mandor://step", { task_id: "t4", event: ask }); if (liveNow.length) { emit("mandor://step", { task_id: "t5", event: { type: "started", session_id: "x", model: "Gemini 3 Pro (High)" } }); emit("mandor://step", { task_id: "t5", event: { type: "tool_call", name: "web_search", detail: "QRIS dinamis API payment gateway Indonesia", call_id: "9" } }); } };
})();
