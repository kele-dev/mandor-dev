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
  await step("r02-tim", async () => {
    await page.keyboard.press("Escape");
    await page.evaluate((path) => window.__TAURI_INTERNALS__.invoke("open_project", { path }), folder);
    await page.reload(); await page.waitForTimeout(2500); await page.keyboard.press("Escape");
  });
  for (const [name, text] of [["r03-tim", /^(Tim|Team)$/], ["r04-pekerja", /^(Pekerja|Workers)$/], ["r05-pemakaian", /^(Pemakaian|Usage)$/], ["r06-pengaturan", /^(Pengaturan|Settings)$/]])
    await step(name, () => page.locator("nav button").filter({ hasText: text }).first().click({ timeout: 4000 }));
  await step("r07-lompat", () => page.keyboard.press("Control+k"));
  log("errors " + JSON.stringify(err));
  await browser.close();
} catch (e) { log("cdp: " + String(e).slice(0, 600)); }
