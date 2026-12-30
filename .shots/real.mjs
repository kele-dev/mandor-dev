// Drives the installed window over its debugging port; the pictures are of the whole desktop.
import { execFileSync } from "node:child_process";
import { appendFileSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { chromium } from "playwright-core";
const out = process.argv[2];
const log = (x) => { console.log(x); appendFileSync(join(out, "log.txt"), x + "\n"); };
const screen = (name) => execFileSync("powershell", ["-NoProfile", "-File", ".shots/screen.ps1", join(out, name + ".png")], { stdio: "inherit" });
screen("r01-mulai");
try {
  const browser = await chromium.connectOverCDP("http://127.0.0.1:9222");
  const page = browser.contexts()[0].pages()[0];
  log("page " + page.url() + " " + JSON.stringify(await page.evaluate(() => [innerWidth, innerHeight, devicePixelRatio, navigator.userAgent])));
  const err = []; page.on("pageerror", (e) => err.push(e.message));
  const step = async (name, act) => { try { await act(); } catch (e) { log(name + ": " + String(e).slice(0, 300)); } await page.waitForTimeout(700); screen(name); };
  log(await page.locator("body").innerText());
  const folder = "C:\\contoh\\toko-online"; mkdirSync(folder, { recursive: true });
  writeFileSync(join(folder, "halaman.txt"), "Selamat datang\n"); writeFileSync(join(folder, ".env"), "KUNCI=contoh\n"); mkdirSync(join(folder, "node_modules", "paket"), { recursive: true }); writeFileSync(join(folder, "node_modules", "paket", "a.js"), "1\n");
  const press = (re, where = page) => where.getByRole("button", { name: re }).first().click({ timeout: 4000 });
  const go = (re) => page.locator("nav button").filter({ hasText: new RegExp("^\\s*" + re + "\\s*$") }).first().click({ timeout: 4000 });
  await step("r02-tim", async () => {
    await page.evaluate(async (path) => {
      const { invoke } = window.__TAURI_INTERNALS__;
      const { settings } = await invoke("app_info");
      await invoke("save_settings", { settings: { ...settings, language: "id", first_run_done: true } });
      await invoke("open_project", { path });
      const lists = await invoke("list_teams");
      const team = lists.templates[0].team;
      for (const a of [team.main, ...team.helpers]) { a.auth = "api_key"; a.in_terminal = false; }
      const saved = await invoke("save_team", { team });
      await invoke("set_project_team", { path: (await invoke("list_projects"))[0].path, teamId: saved.id });
    }, folder);
    await page.reload(); await page.waitForTimeout(3000);
  });
  await step("r03-percakapan", async () => {});
  const run = (...a) => { try { return execFileSync("git", ["-C", folder, ...a], { encoding: "utf8" }).trim(); } catch (e) { return String(e.stderr || e).slice(0, 200); } };
  await step("r20-git", async () => { log("line " + JSON.stringify(await page.locator(".git").allInnerTexts()) + " " + run("status", "--short")); });
  await step("r21-git-tanya", async () => { await press(/^Siapkan Git$/); await page.waitForTimeout(500); });
  await step("r22-git-siap", async () => { await page.locator("[data-dialog] button.primary").click(); await page.waitForTimeout(3500); log("ready " + JSON.stringify([await page.locator(".git").count(), await page.locator(".answer").allInnerTexts(), run("ls-tree", "-r", "--name-only", "HEAD"), run("status", "--porcelain"), run("log", "--format=%an <%ae> %s"), run("branch"), readFileSync(join(folder, ".gitignore"), "utf8")])); });
  const wait = async (n) => {
    await page.evaluate(async ([path, n]) => {
      const { invoke } = window.__TAURI_INTERNALS__;
      const project = (await invoke("list_projects"))[0].path;
      const ids = Array.from({ length: n }, (_, i) => "01JG7Q2M8Z3V5W9K4T6R1B0CD" + i);
      localStorage.setItem("mandor.conversation." + project, JSON.stringify(ids.map((task_id, i) => ({ task_id, goal: "contoh tugas " + (i + 1), agent: "penulis", created: Date.now() - 1000 * i, origin: "app" }))));
      window.__fake = { project, ids };
    }, [folder, n]);
    const fake = await page.evaluate(() => window.__fake);
    await page.reload(); await page.waitForTimeout(3000);
    await page.evaluate(async ({ project, ids }) => {
      for (const task_id of ids) await window.__TAURI_INTERNALS__.invoke("plugin:event|emit", { event: "mandor://task", payload: { task_id, origin: "app", project, team_id: "x", agent: "coder", cli: "codex", cli_name: "Codex", auth: "subscription", model: null, effort: null, provider: null, kind: "edit", goal: "contoh tugas", scope: [], phase: "done", earlier: 0, limit_ms: null, result: { task_id, cli: "codex", model: null, auth_mode: "subscription", status: "ok", error: null, summary: "", final_text: "Contoh jawaban.", files_changed: [], warnings: [], usage: {}, duration_ms: 1000, total_cost_usd: null, write: { apply_mode: "manual", state: "pending", held: "manual_mode", scope: [], base: "a", repo_root: project, prefix: "", files: [{ path: "halaman.txt", change: "modified", in_scope: true, additions: 1, deletions: 1 }], accept: null, setup: null, updated_at: null, note: null } } } });
    }, fake);
    await page.waitForTimeout(1500); log("footer " + JSON.stringify(await page.locator("footer").innerText()));
  };
  await step("r23-taskbar-2", () => wait(2));
  await step("r24-taskbar-12", () => wait(12));
  const ps = (code) => execFileSync("powershell", ["-NoProfile", "-Command", code], { encoding: "utf8" }).trim();
  const h = ps("(Get-Process mandor-dev | Where-Object MainWindowTitle | Select-Object -First 1).MainWindowHandle.ToInt64()"); log("handle " + h);
  const U = `Add-Type -Name W -Namespace U -MemberDefinition '[DllImport("user32.dll")] public static extern bool ShowWindow(System.IntPtr h, int n); [DllImport("user32.dll")] public static extern bool SetForegroundWindow(System.IntPtr h); [DllImport("user32.dll")] public static extern System.IntPtr GetForegroundWindow(); [DllImport("user32.dll")] public static extern void keybd_event(byte k, byte s, uint f, System.UIntPtr e);'; $h = [IntPtr]${h};`;
  const top = (cmd) => log("window " + ps(`${U} ${cmd}; Start-Sleep -Milliseconds 400; "front: $([U.W]::GetForegroundWindow() -eq $h)"`));
  await step("r25-taskbar-kecil", async () => { top("[void][U.W]::ShowWindow($h, 6)"); await page.waitForTimeout(1500); });
  top("[void][U.W]::ShowWindow($h, 9)");
  await step("r26-taskbar-0", async () => { await page.evaluate(() => { for (const k of Object.keys(localStorage)) if (k.startsWith("mandor.conversation.")) localStorage.removeItem(k); }); await page.reload(); await page.waitForTimeout(3000); });
  await step("r27-kembali", async () => {
    const say = (i, phase, status) => page.evaluate(async ([i, phase, status]) => {
      const { invoke } = window.__TAURI_INTERNALS__; const project = (await invoke("list_projects"))[0].path; const task_id = "01JG7Q2M8Z3V5W9K4T6R1B0CE" + i;
      await invoke("plugin:event|emit", { event: "mandor://task", payload: { task_id, origin: "mcp", project, team_id: "x", agent: "coder", cli: "codex", cli_name: "Codex", auth: "api_key", model: null, effort: null, provider: null, kind: "research", goal: "contoh tugas " + (i + 1), scope: [], phase, earlier: 0, limit_ms: null, result: phase === "done" ? { task_id, cli: "codex", model: null, auth_mode: "api_key", status, error: status === "ok" ? null : { kind: "worker_exit", message: "contoh" }, summary: "", final_text: "Contoh jawaban.", files_changed: [], warnings: [], usage: {}, duration_ms: 1000, total_cost_usd: null, write: null } : null } });
    }, [i, phase, status]);
    await page.evaluate(() => { window.__seen = []; for (const k of ["focus", "blur"]) addEventListener(k, () => window.__seen.push(k)); });
    for (const i of [0, 1, 2]) await say(i, "running");
    top("[U.W]::keybd_event(0x12,0,0,[UIntPtr]::Zero); [U.W]::keybd_event(0x12,0,2,[UIntPtr]::Zero); [void][U.W]::SetForegroundWindow($h)"); await page.waitForTimeout(800);
    top("[void][U.W]::ShowWindow($h, 6)"); await page.waitForTimeout(1500);
    for (const i of [0, 1, 2]) await say(i, "done", i === 2 ? "failed" : "ok");
    await page.evaluate(() => { const now = Date.now; Date.now = () => now() + 120000; });
    top("[void][U.W]::ShowWindow($h, 9); [void][U.W]::SetForegroundWindow($h)"); await page.waitForTimeout(1500);
    screen("r27-kembali-dekat"); log("back " + JSON.stringify([await page.evaluate(() => window.__seen), await page.locator(".answer.back").allInnerTexts()]));
  });
  await step("r28-simpan", async () => {
    const info = await page.evaluate(() => window.__TAURI_INTERNALS__.invoke("app_info"));
    const id = "01JG7Q2M8Z3V5W9K4T6R1B0CDX"; const dir = join(info.data_dir, "runs", id); mkdirSync(dir, { recursive: true });
    writeFileSync(join(folder, "halaman.txt"), "Selamat datang di toko\n"); writeFileSync(join(folder, "baru.txt"), "baru\n"); run("add", "-A");
    writeFileSync(join(dir, "changes.patch"), execFileSync("git", ["-C", folder, "diff", "--cached", "--no-renames", "--binary"])); run("reset", "-q"); writeFileSync(join(folder, "milikku.txt"), "punyaku\n");
    const f = (path, change) => ({ path, change, in_scope: true, additions: 1, deletions: change === "added" ? 0 : 1 });
    const write = { schema: "mandor.write.v1", apply_mode: "manual", state: "applied", scope: [], base: run("rev-parse", "HEAD"), repo_root: folder.replaceAll("\\", "/"), prefix: "", files: [f("baru.txt", "added"), f("halaman.txt", "modified")] };
    writeFileSync(join(dir, "write.json"), JSON.stringify(write));
    await page.evaluate(async (task_id) => { const project = (await window.__TAURI_INTERNALS__.invoke("list_projects"))[0].path; localStorage.setItem("mandor.conversation." + project, JSON.stringify([{ task_id, goal: "ganti salam di halaman depan", agent: "penulis", created: Date.now(), origin: "app" }])); window.__p = project; }, id);
    const project = await page.evaluate(() => window.__p); await page.reload(); await page.waitForTimeout(3000);
    await page.evaluate(async ([task_id, project, write]) => { await window.__TAURI_INTERNALS__.invoke("plugin:event|emit", { event: "mandor://task", payload: { task_id, origin: "app", project, team_id: "x", agent: "coder", cli: "codex", cli_name: "Codex", auth: "api_key", model: null, effort: null, provider: null, kind: "edit", goal: "ganti salam di halaman depan", scope: [], phase: "done", earlier: 0, limit_ms: null, result: { task_id, cli: "codex", model: null, auth_mode: "api_key", status: "ok", error: null, summary: "", final_text: "Salamnya sudah kuganti.", files_changed: [], warnings: [], usage: {}, duration_ms: 1000, total_cost_usd: null, write } } }); }, [id, project, write]);
    await page.waitForTimeout(1000); await press(/^Simpan ke Git$/); await page.waitForTimeout(1500); log("dialog " + JSON.stringify(await page.locator("[data-dialog]").innerText()));
  });
  await step("r29-tersimpan", async () => { await page.locator("[data-dialog] button.primary").click(); await page.waitForTimeout(2500); log("saved " + JSON.stringify([await page.locator(".card").innerText(), run("log", "-1", "--name-only", "--format=%an|%s"), run("status", "--porcelain"), run("remote")])); });
  await step("r30-urung", async () => { await press(/^Urungkan$/); await page.waitForTimeout(2000); log("undone " + JSON.stringify([await page.locator(".card").innerText(), run("status", "--porcelain")])); });
  await step("r31-urung-simpan", async () => { await press(/^Simpan ke Git$/); await page.waitForTimeout(1500); await page.locator("[data-dialog] button.primary").click(); await page.waitForTimeout(2500); log("back in " + JSON.stringify([run("log", "--format=%s"), run("status", "--porcelain")])); });
  // Every way into a conversation, in the real window: how far its end is below what is in sight.
  const gap = () => page.evaluate(() => { const v = document.querySelector(".transcript")?.closest(".ui-scroll-view"); return v ? [Math.round(v.scrollHeight - v.scrollTop - v.clientHeight), v.scrollHeight] : null; });
  const upward = () => page.evaluate(() => { const v = document.querySelector(".transcript").closest(".ui-scroll-view"); v.scrollTop = v.scrollHeight / 3; });
  await step("r40-panjang", async () => {
    const project = await page.evaluate(async () => (await window.__TAURI_INTERNALS__.invoke("list_projects"))[0].path);
    const answer = "Contoh jawaban.\n\n```ts\n" + Array.from({ length: 30 }, (_, i) => `const baris${i} = hitung(${i});`).join("\n") + "\n```\n";
    const ids = Array.from({ length: 24 }, (_, i) => "01JG7Q2M8Z3V5W9K4T6R1B1" + String(i).padStart(3, "0"));
    await page.evaluate(([project, ids]) => localStorage.setItem("mandor.conversation." + project, JSON.stringify(ids.map((task_id, i) => ({ task_id, goal: "contoh tugas " + (i + 1), agent: "reviewer", created: Date.now() - (24 - i) * 60000, origin: "app" })))), [project, ids]);
    await page.reload(); await page.waitForTimeout(2500);
    await page.evaluate(async ([project, ids, answer]) => { for (const task_id of ids) await window.__TAURI_INTERNALS__.invoke("plugin:event|emit", { event: "mandor://task", payload: { task_id, origin: "app", project, team_id: "x", agent: "reviewer", cli: "codex", cli_name: "Codex", auth: "api_key", model: null, effort: null, provider: null, kind: "review", goal: "contoh", scope: [], phase: "done", earlier: 0, limit_ms: null, result: { task_id, cli: "codex", model: null, auth_mode: "api_key", status: "ok", error: null, summary: "", final_text: answer, files_changed: [], warnings: [], usage: {}, duration_ms: 1000, total_cost_usd: null, write: null } } }); }, [project, ids, answer]);
    await page.waitForTimeout(1500); log("gap after answers grew " + JSON.stringify(await gap()));
  });
  const folder1 = page.locator("aside .pname").first();
  await step("r41-tab", async () => { await page.keyboard.press("Control+Backquote"); await page.waitForTimeout(1500); await page.keyboard.press("Control+Backquote"); await page.waitForTimeout(900); log("gap after Terminal " + JSON.stringify(await gap())); });
  await step("r42-folder", async () => { await upward(); await page.waitForTimeout(400); const a = await gap(); await folder1.click(); await page.waitForTimeout(500); log("gap same folder " + JSON.stringify([a, await gap()])); });
  await step("r43-halaman", async () => { for (const re of ["Tim", "Pemakaian", "Pengaturan"]) { await go(re); await page.waitForTimeout(600); await folder1.click(); await page.waitForTimeout(700); log("gap after " + re + " " + JSON.stringify(await gap())); } });
  await step("r44-terbaru", async () => { await upward(); await page.waitForTimeout(300); await page.locator("aside .task").first().click(); await page.waitForTimeout(500); log("gap newest task " + JSON.stringify(await gap())); });
  await step("r45-cari", async () => { await page.locator("#message").focus(); top("Add-Type -AssemblyName System.Windows.Forms; [void][U.W]::SetForegroundWindow($h); Start-Sleep -Milliseconds 400; [System.Windows.Forms.SendKeys]::SendWait('^f'); Start-Sleep -Milliseconds 600; [System.Windows.Forms.SendKeys]::SendWait('tugas 7')"); await page.waitForTimeout(1500); log("find " + JSON.stringify(await page.evaluate(() => [document.querySelector(".find")?.innerText ?? null, document.querySelector(".find input")?.value ?? null, document.activeElement.tagName]))); });
  await step("r46-tutup", async () => { await page.keyboard.press("Escape"); });
  await step("r47-setelan", async () => { await go("Pengaturan"); await page.waitForTimeout(500); await page.evaluate(() => document.querySelector("[data-about]")?.scrollIntoView()); });
  await step("r48-coba", async () => {
    const id = "01JG7Q2M8Z3V5W9K4T6R1B0CDY"; const info = await page.evaluate(() => window.__TAURI_INTERNALS__.invoke("app_info"));
    const dir = join(info.data_dir, "runs", id); mkdirSync(dir, { recursive: true }); const was = readFileSync(join(folder, "halaman.txt"), "utf8"); writeFileSync(join(folder, "halaman.txt"), was + "Baris dari agen\n");
    writeFileSync(join(dir, "changes.patch"), execFileSync("git", ["-C", folder, "diff", "--no-renames", "--binary", "--", "halaman.txt"])); writeFileSync(join(folder, "halaman.txt"), was);
    const write = { schema: "mandor.write.v1", apply_mode: "manual", state: "pending", held: "manual_mode", scope: [], base: run("rev-parse", "HEAD"), repo_root: folder.replaceAll("\\", "/"), prefix: "", files: [{ path: "halaman.txt", change: "modified", in_scope: true, additions: 1, deletions: 0 }] }; writeFileSync(join(dir, "write.json"), JSON.stringify(write)); writeFileSync(join(dir, "result.json"), "{}");
    writeFileSync(join(folder, "..", "server.mjs"), 'import { createServer } from "node:http"; import { readFileSync } from "node:fs"; createServer((q, r) => r.end(readFileSync("halaman.txt"))).listen(5199, () => console.log("siap di http://localhost:5199/ dari " + process.cwd()));');
    const project = await page.evaluate(async () => (await window.__TAURI_INTERNALS__.invoke("list_projects"))[0].path);
    await page.evaluate(async ([path, task_id]) => { await window.__TAURI_INTERNALS__.invoke("set_project_try_out", { path, tryOut: "node C:\\contoh\\server.mjs" }); localStorage.setItem("mandor.conversation." + path, JSON.stringify([{ task_id, goal: "tambah satu baris", agent: "penulis", created: Date.now(), origin: "app" }])); }, [project, id]);
    await page.reload(); await page.waitForTimeout(2500);
    await page.evaluate(async ([task_id, project, write]) => { await window.__TAURI_INTERNALS__.invoke("plugin:event|emit", { event: "mandor://task", payload: { task_id, origin: "app", project, team_id: "x", agent: "coder", cli: "codex", cli_name: "Codex", auth: "api_key", model: null, effort: null, provider: null, kind: "edit", goal: "tambah satu baris", scope: [], phase: "done", earlier: 0, limit_ms: null, result: { task_id, cli: "codex", model: null, auth_mode: "api_key", status: "ok", error: null, summary: "", final_text: "Barisnya sudah kutambah.", files_changed: [], warnings: [], usage: {}, duration_ms: 1000, total_cost_usd: null, write } } }); }, [id, project, write]);
    await page.waitForTimeout(800); await press(/^Coba$/); await page.waitForTimeout(6000);
    const served = await fetch("http://localhost:5199/").then((r) => r.text(), (e) => String(e)); log("try " + JSON.stringify([await page.locator(".card").innerText(), served, readFileSync(join(folder, "halaman.txt"), "utf8"), await page.locator("footer").innerText()]));
  });
  await step("r49-berhenti", async () => { await press(/^Hentikan$/); await page.waitForTimeout(4000); log("stopped " + JSON.stringify([await page.locator(".card").innerText(), await fetch("http://localhost:5199/").then(() => "still there", () => "gone"), run("worktree", "list"), run("status", "--porcelain"), await page.locator("footer").innerText()])); });
  await step("r50-milik-lain", async () => {
    // The runner's git trusts every folder; a user's git does not.
    for (const where of ["--system", "--global"]) try { log(where + " " + execFileSync("git", ["config", where, "--get-all", "safe.directory"], { encoding: "utf8" })); execFileSync("git", ["config", where, "--unset-all", "safe.directory"]); } catch (e) { log(where + " none " + String(e.message).slice(0, 120)); }
    execFileSync("icacls", [folder, "/setowner", "SYSTEM"], { stdio: "ignore" }); execFileSync("icacls", [join(folder, ".git"), "/setowner", "SYSTEM"], { stdio: "ignore" });
    try { log("git says " + run("status", "--short")); } catch (e) { log("git refuses " + String(e.message).slice(0, 200)); } await folder1.click(); await page.waitForTimeout(1500); log("line " + JSON.stringify(await page.locator(".git").allInnerTexts()));
  });
  await step("r51-percaya", async () => { await press(/^Percayai folder$/); await page.waitForTimeout(500); screen("r51-tanya"); await page.locator("[data-dialog] button.primary").click(); await page.waitForTimeout(1500); log("trusted " + JSON.stringify([await page.locator(".git").count(), run("status", "--short")])); });
  log(await page.locator("body").innerText());
  log("errors " + JSON.stringify(err));
  await browser.close();
} catch (e) { log("cdp: " + String(e).slice(0, 600)); }
