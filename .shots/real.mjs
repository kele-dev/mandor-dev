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
  log(await page.locator("body").innerText());
  log("errors " + JSON.stringify(err));
  await browser.close();
} catch (e) { log("cdp: " + String(e).slice(0, 600)); }
