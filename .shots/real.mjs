// Drives the installed window over its debugging port; the pictures are of the whole desktop.
import { execFileSync } from "node:child_process";
import { appendFileSync, mkdirSync } from "node:fs";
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
  execFileSync("git", ["init", "-q", folder]);
  const press = (re, where = page) => where.getByRole("button", { name: re }).first().click({ timeout: 4000 });
  const go = (re) => page.locator("nav button").filter({ hasText: new RegExp("^\\s*" + re + "\\s*$") }).first().click({ timeout: 4000 });
  await step("r02-tim", async () => {
    await page.evaluate(async (path) => {
      const { invoke } = window.__TAURI_INTERNALS__;
      const { settings } = await invoke("app_info");
      await invoke("save_settings", { settings: { ...settings, language: "id", first_run_done: true } });
      await invoke("open_project", { path });
    }, folder);
    await page.reload(); await page.waitForTimeout(3000);
  });
  await step("r03-percakapan", () => press(/^Pakai Tim ini$/));
  await step("r04-tim", () => go("Tim"));
  await step("r05-ubah-tim", async () => { await go("Percakapan").catch(() => {}); await page.locator(".pname").first().click(); await page.waitForTimeout(300); await press(/^Ubah dulu$/); await page.waitForTimeout(400); await page.locator("fieldset button.agent").nth(1).click({ timeout: 4000 }); });
  await step("r06-pekerja", () => go("Program"));
  await step("r07-pemakaian", () => go("Pemakaian"));
  await step("r08-pengaturan", () => go("Pengaturan"));
  await step("r09-lompat", () => page.keyboard.press("Control+k"));
  await page.keyboard.press("Escape");
  await step("r10-terminal", async () => { await page.keyboard.press("Control+Backquote"); await page.waitForTimeout(1500); });
  await step("r11-besar", async () => { await page.keyboard.press("Control+Backquote"); await go("Pengaturan"); const at = () => page.evaluate(() => [innerWidth, innerHeight, devicePixelRatio]); const r = [await at()]; for (const k of ["Control+=", "Control+=", "Control+0", "Control+=", "Control+="]) { await page.keyboard.press(k); await page.waitForTimeout(500); r.push(await at()); } log("size " + JSON.stringify(r)); });
  await step("r12-besar-percakapan", () => page.locator(".pname").first().click());
  await step("r13-besar-tim", () => go("Tim"));
  await step("r14-alamat", async () => { await page.keyboard.press("Control+0"); await go("Program"); await page.waitForTimeout(500); await page.locator("button.worker").nth(1).click({ timeout: 4000 }); await page.waitForTimeout(400); await press(/^Pasang Codex$/); await page.waitForTimeout(500); await page.locator("[role=dialog] .ui-web").click({ timeout: 4000 }); await page.waitForTimeout(800); });
  const edges = () => execFileSync("powershell", ["-NoProfile", "-Command", "(Get-CimInstance Win32_Process | Where-Object { $_.CommandLine -match 'openai/codex' -and $_.Name -notmatch 'powershell' } | ForEach-Object { $_.Name + ' ' + $_.CommandLine }) -join [Environment]::NewLine"], { encoding: "utf8" }).trim();
  log("browser before the second click: " + JSON.stringify(edges()));
  await step("r15-browser", async () => { await press(/^Buka di browser$/); await page.waitForTimeout(6000); });
  log("browser after it: " + JSON.stringify(edges()) + " " + JSON.stringify(await page.locator("[role=dialog]").allInnerTexts()));
  log("bad address: " + JSON.stringify(await page.evaluate(() => Promise.all(["file:///C:/Windows/System32/calc.exe", "calc.exe", "https://a.example@b.example/"].map((address) => window.__TAURI_INTERNALS__.invoke("open_address", { address }).then(() => "opened", (e) => String(e)))))));
  log(await page.locator("body").innerText());
  log("errors " + JSON.stringify(err));
  await browser.close();
} catch (e) { log("cdp: " + String(e).slice(0, 600)); }
