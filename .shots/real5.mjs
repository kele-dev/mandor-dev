// The ten points of the fifth audit in the installed window, with a stand-in agent and the real engine.
import { execFileSync, spawn } from "node:child_process";
import { appendFileSync, mkdirSync, readFileSync, renameSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { chromium } from "playwright-core";
const [, , out, exe] = process.argv;
const log = (n, x) => { const s = n + ": " + (typeof x === "string" ? x : JSON.stringify(x)); console.log(s); appendFileSync(join(out, "log.txt"), s + "\n"); };
const ps = (code) => { try { return execFileSync("powershell", ["-NoProfile", "-Command", code], { encoding: "utf8" }).trim(); } catch (e) { return "ps: " + String(e).slice(0, 200); } };
const desktop = (name) => execFileSync("powershell", ["-NoProfile", "-File", ".shots/screen.ps1", join(out, name + ".png")], { stdio: "inherit" });
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
let toko = "C:\\contoh\\toko";
const git = (...a) => { try { return execFileSync("git", ["-C", toko, "-c", "user.name=Contoh", "-c", "user.email=contoh@example.com", ...a], { encoding: "utf8" }).trim(); } catch (e) { return "git: " + String(e.stderr || e).slice(0, 200); } };
let browser, page; const errors = [];
async function connect() {
  for (let i = 0; i < 30; i++) try { browser = await chromium.connectOverCDP("http://127.0.0.1:9222"); page = browser.contexts()[0]?.pages()[0]; if (page) break; } catch { await sleep(1000); }
  page.on("pageerror", (e) => errors.push(e.message)); await page.waitForTimeout(3000);
}
const start = () => spawn(exe, [], { detached: true, stdio: "ignore" }).unref();
const inv = (cmd, args) => page.evaluate(([cmd, args]) => window.__TAURI_INTERNALS__.invoke(cmd, args).then((ok) => ({ ok }), (err) => ({ err: String(err) })), [cmd, args]);
const shot = async (n) => { await page.waitForTimeout(350); await page.screenshot({ path: join(out, n + ".png") }); };
const text = async (q) => (await page.locator(q).allInnerTexts()).join("\n");
const foot = async () => (await text("footer")).replaceAll("\n", " | ");
const focus = async () => { await page.evaluate(() => { dispatchEvent(new Event("blur")); dispatchEvent(new Event("focus")); }); await page.waitForTimeout(1500); };
const press = (re, n = -1) => (n < 0 ? page.getByRole("button", { name: re }).last() : page.getByRole("button", { name: re }).nth(n)).click({ timeout: 4000 });
const send = async (t) => { await page.locator("#message").fill(t); await page.waitForTimeout(250); await page.locator("#message").press("Enter"); await page.waitForTimeout(700); };
const idle = async (s = 40) => { for (let i = 0; i < s * 2; i++) { const c = (await inv("counts")).ok; if (c && !c.running && !c.queued) break; await sleep(500); } await page.waitForTimeout(900); };
const last = () => page.locator("[data-task]").last();
const step = async (n, f) => { try { await f(); } catch (e) { log(n + " FAILED", String(e).slice(0, 400)); await shot(n + "-gagal").catch(() => {}); } };

mkdirSync(join(toko, "src"), { recursive: true });
writeFileSync(join(toko, "index.html"), "<!doctype html>\n<html>\n<body>\n<h1>Toko</h1>\n<p>Selamat datang</p>\n</body>\n</html>\n"); writeFileSync(join(toko, "src", "harga.js"), 'export const harga = (n) => "Rp " + n;\n');
git("init", "-q", "-b", "main"); git("config", "core.autocrlf", "false"); git("add", "-A"); git("commit", "-qm", "Awal");
await connect();
log("window", await page.evaluate(() => [innerWidth, innerHeight, devicePixelRatio]));
await step("00", async () => {
  const st = (await inv("app_info")).ok.settings;
  await inv("save_settings", { settings: { ...st, language: "id", first_run_done: true, keep_in_tray: false } }); log("open", await inv("open_project", { path: toko }));
  const lists = (await inv("list_teams")).ok, team = lists.templates[0].team;
  const coder = lists.templates.flatMap((t) => t.team.helpers).find((h) => h.role === "coder") ?? { ...team.helpers[0], role: "coder" };
  team.helpers = [{ ...coder, cli: "codex", auth: "api_key", model: null, in_terminal: false }, ...team.helpers.filter((h) => h.role !== "coder").slice(0, 1).map((h) => ({ ...h, cli: "codex", auth: "api_key", model: null, in_terminal: false }))];
  team.main = { ...team.main, auth: "api_key", in_terminal: false };
  const saved = await inv("save_team", { team }); log("team", saved.err ?? saved.ok.helpers.map((h) => h.role)); log("give", await inv("set_project_team", { path: (await inv("list_projects")).ok[0].path, teamId: saved.ok?.id }));
  await page.reload(); await page.waitForTimeout(3000); await shot("00-mulai");
});
await step("01", async () => {
  await send("@penulis ganti judul halaman depan"); await idle(); log("1 applied", await foot());
  git("add", "-A"); git("commit", "-qm", "Judul baru, kucommit sendiri"); await focus(); log("1 after a commit by hand", [await foot(), (await text("[data-task] .card")).split("\n").slice(0, 4)]);
  await send("@penulis ganti sapaan di halaman depan"); await idle(); await shot("01-setelah-tugas-kedua"); log("1 second task", await foot());
  await page.locator("footer button").filter({ hasText: "belum disimpan" }).click(); await page.waitForTimeout(1200); await shot("01-dialog"); log("1 dialog", await text("[data-dialog]"));
  await page.locator("[data-dialog] button.primary").click(); await page.waitForTimeout(4000); await shot("01-tersimpan"); log("1 commits", git("log", "--format=%s|%an", "--name-only")); log("1 foot", await foot()); await page.keyboard.press("Escape"); await page.waitForTimeout(400);
});
await step("05", async () => { await send("@penulis tugas yang gagal"); await idle(); await last().scrollIntoViewIfNeeded(); await shot("05-gagal"); log("5", await last().innerText()); });
await step("03", async () => {
  await send("@penulis lama: ganti judul di halaman depan"); await sleep(4000);
  writeFileSync(join(toko, "index.html"), readFileSync(join(toko, "index.html"), "utf8").replace(/<h1>.*<\/h1>/, "<h1>Toko Kopi buka tiap hari</h1>")); git("commit", "-qam", "Judulku sendiri");
  await idle(); await shot("06-bentrok"); log("6", await last().innerText());
  await press(/menyesuaikan/); await sleep(2500); await shot("10-permintaan-jalan"); await idle(); await shot("03-disesuaikan"); log("3", await text("[data-task]:nth-last-child(-n+2)")); log("3 waits", await foot());
  const made = page.locator(".made > button").last(); if (await made.count()) { await made.click(); await shot("10-permintaan-terbuka"); await made.click(); }
  await press(/^Terapkan$/).catch(() => {}); await page.waitForTimeout(1500); log("3 applied", [readFileSync(join(toko, "index.html"), "utf8"), await foot()]); git("commit", "-qam", "Gabungan"); await focus();
});
await step("08", async () => { log("8 before", await foot()); git("checkout", "-q", "-b", "fitur-harga"); await focus(); log("8 after", await foot()); await shot("08-branch"); });
await step("02", async () => {
  await send("@penulis lama: buat halaman kontak"); await sleep(2500); await send("@penulis rapikan harga lagi"); await send("@penulis ganti judul lagi"); await page.waitForTimeout(800); await shot("02-sebelum-mati"); log("2 running", await foot());
  await browser.close().catch(() => {}); log("2 kill", ps("Stop-Process -Name mandor-dev -Force; 'ended'")); await sleep(4000); start(); await sleep(6000); await connect(); await shot("02-dibuka-lagi"); log("2 again", [(await text("[data-task]:nth-last-child(-n+3)")), await text(".composer"), await foot()]);
  log("7 nothing runs by itself", (await inv("counts")).ok);
  const go = page.getByRole("button", { name: /^Lanjutkan$/ }); if (!(await go.count())) return log("7", "no button");
  await go.click(); await page.waitForTimeout(1500); await shot("07-dilanjutkan"); log("7 pressed", await foot()); await idle(); await shot("07-selesai"); log("7 done", [await text("[data-task]:nth-last-child(-n+3)"), await text(".composer"), await foot()]);
});
await step("09", async () => {
  const data = (await inv("app_info")).ok.data_dir;
  const told = () => { try { return /"told_tray":\s*true/.test(readFileSync(join(data, "app.json"), "utf8")); } catch (e) { return String(e.code); } };
  await send("@penulis lama: cek halaman kontak"); await sleep(1500);
  const close = () => ps("(Get-Process mandor-dev | Where-Object MainWindowTitle | Select-Object -First 1).CloseMainWindow()"); log("9 close", close()); await sleep(1200); desktop("09-pemberitahuan"); await sleep(1200); desktop("09-pemberitahuan-2"); log("9 told", told()); log("9 toast", ps(`[void][Windows.UI.Notifications.ToastNotificationManager,Windows.UI.Notifications,ContentType=WindowsRuntime]; [Windows.UI.Notifications.ToastNotificationManager]::History.GetHistory('dev.kele.mandor') | ForEach-Object { $_.Content.InnerText + ' -> ' + $_.Content.DocumentElement.GetAttribute('launch') }`)); ps(`Add-Type -Name K -Namespace U -MemberDefinition '[DllImport("user32.dll")] public static extern void keybd_event(byte k, byte s, uint f, System.UIntPtr e);'; [U.K]::keybd_event(0x5B,0,0,[UIntPtr]::Zero); [U.K]::keybd_event(0x4E,0,0,[UIntPtr]::Zero); [U.K]::keybd_event(0x4E,0,2,[UIntPtr]::Zero); [U.K]::keybd_event(0x5B,0,2,[UIntPtr]::Zero)`); await sleep(2500); desktop("09-pusat-pemberitahuan"); ps("Add-Type -AssemblyName System.Windows.Forms; [System.Windows.Forms.SendKeys]::SendWait('{ESC}')"); log("9 window", ps("(Get-Process mandor-dev | Where-Object MainWindowTitle | Measure-Object).Count"));
  start(); await sleep(2500); await send("@penulis lama: cek halaman kontak lagi").catch((e) => log("9 again", String(e).slice(0, 100))); await sleep(8000); close(); await sleep(1500); desktop("09-kali-kedua"); start(); await sleep(2500); await idle();
});
await step("04", async () => {
  await send("@penulis ganti sapaan sekali lagi"); await idle(); const dir = "C:\\contoh\\toko-kopi"; renameSync(toko, dir); await focus(); await shot("04-folder-hilang"); log("4 gone", await text(".composer"));
  await send("@penulis ganti judul"); await page.waitForTimeout(1500); await shot("04-dikirim"); log("4 sent anyway", [(await last().innerText()).slice(0, 300), await text(".composer")]); await page.locator("#message").fill("");
  const find = page.getByRole("button", { name: /^Tunjukkan foldernya$/ }); if (!(await find.count())) return log("4", "no button");
  const keys = (k) => ps(`Add-Type -AssemblyName System.Windows.Forms; ${k}; 'ok'`), go = "[System.Windows.Forms.SendKeys]::SendWait('{ENTER}')";
  // First the folder that the dialog opens with, which is another one.
  await find.click(); await sleep(2500); desktop("04-pilih-folder"); keys(go); await sleep(1500); await shot("04-folder-lain"); log("4 another folder", await text("[data-dialog]")); await page.locator("[data-dialog] button").filter({ hasText: "Kembali" }).click().catch((e) => log("4 back", String(e).slice(0, 100))); await page.waitForTimeout(600);
  await find.click(); await sleep(2500); log("4 typed", keys(`Set-Clipboard '${dir}'; [System.Windows.Forms.SendKeys]::SendWait('^a'); [System.Windows.Forms.SendKeys]::SendWait('^v'); Start-Sleep -Milliseconds 800`)); desktop("04-pilih-folder-2"); keys(go); await sleep(1500); let ask = await text("[data-dialog]"); if (!ask) { desktop("04-pilih-folder-3"); keys(go); await sleep(1500); ask = await text("[data-dialog]"); }
  await shot("04-tanya"); log("4 asks", ask); await page.locator("[data-dialog] button.primary").click(); await page.waitForTimeout(2500); toko = dir; await shot("04-pindah"); log("4 moved", [await text("header"), await page.locator("[data-task]").count(), (await inv("list_projects")).ok.map((p) => [p.path, !!p.team_id]), await foot(), await text(".composer")]);
  await press(/^Urungkan$/).catch((e) => log("4 undo", String(e).slice(0, 200))); await page.waitForTimeout(2000); log("4 undone in the new place", [git("status", "--short"), (await last().innerText()).slice(0, 300)]); await send("@penulis ganti judul"); await idle(); log("4 a new task there", [(await last().innerText()).slice(0, 300), await foot()]); await page.reload(); await page.waitForTimeout(3000); log("4 after a restart of the window", [await page.locator("[data-task]").count(), await text("aside .pname")]);
});
log("calls", readFileSync("C:\\contoh\\calls.log", "utf8"));
log("errors", errors);
await browser.close().catch(() => {});
