// node shoot.mjs <dist> <out>: opens the built window in Edge with stand-in data and saves pictures.
import { createServer } from "node:http";
import { readFile, mkdir, writeFile } from "node:fs/promises";
import { extname, join, dirname, normalize } from "node:path";
import { fileURLToPath } from "node:url";
import { chromium } from "playwright-core";

const [dist, out] = process.argv.slice(2);
const only = process.env.ONLY ? process.env.ONLY.split(",") : null;
const mock = await readFile(join(dirname(fileURLToPath(import.meta.url)), "mock.js"), "utf8");
await mkdir(out, { recursive: true });
const TYPES = { ".html": "text/html", ".js": "text/javascript", ".css": "text/css", ".svg": "image/svg+xml", ".txt": "text/plain", ".wasm": "application/wasm", ".json": "application/json" };
const server = createServer(async (q, r) => {
  const p = normalize(decodeURIComponent(new URL(q.url, "http://x").pathname)).replace(/^([/\\])+/, "") || "index.html";
  try {
    const body = await readFile(join(dist, p));
    r.writeHead(200, { "content-type": TYPES[extname(p)] ?? "application/octet-stream" });
    r.end(body);
  } catch { r.writeHead(404); r.end(); }
}).listen(0);
await new Promise((r) => server.once("listening", r));
const url = `http://localhost:${server.address().port}/`;
const browser = await chromium.launch({ channel: "msedge" });
const log = [];

const nav = (name) => async (p) => { await p.locator("nav button", { hasText: name }).or(p.locator(`nav button[aria-label="Tentang"], nav button[aria-label="About"]`).filter({ visible: String(name).includes("About") })).first().click(); };
const tab = async (p) => { await p.keyboard.press("Control+Backquote"); await p.waitForTimeout(1200); };
// Every worker as a card, also those in the row below.
const openAll = async (p) => { for (const who of ["penguji", "perencana", "desainer", "penulis"]) { await p.locator(".termarea button, main button, .content button").filter({ hasText: "@" + who }).last().click({ timeout: 3000 }).catch(() => {}); await p.waitForTimeout(150); } };
// Presses the comment button of a line in the n-th file, and types.
const note = async (p, n, line, text) => { const row = p.locator("[data-slot]").nth(n - 1).locator(`[data-additions] [data-line="${line}"], [data-unified] [data-line="${line}"][data-line-type*="addition"]`).first(); await row.hover(); await p.waitForTimeout(150); await p.locator("[data-slot]").nth(n - 1).locator("[data-utility-button]").first().click(); await p.waitForTimeout(250); await p.keyboard.type(text); await p.waitForTimeout(100); };
const D = [1280, 800], M = [760, 520];
const SCENES = [
  ["01-percakapan", D, { ask: 1 }],
  ["02-percakapan-atas", D, {}, async (p) => { await p.locator('[data-task="t1"]').evaluate((e) => e.scrollIntoView()); }],
  ["03-langkah", D, {}, async (p) => { await p.locator('[data-task="t4"] button.fold').click(); await p.waitForTimeout(300); }],
  ["04-diff", [1440, 860], { quiet: 1, ui: { sidebar: true, panel: true, tab: "diff", width: 560 } }, async (p) => { await p.waitForTimeout(1500); }],
  ["05-panel-pekerja", D, { ui: { sidebar: true, panel: true, tab: "workers", width: 420 } }],
  ["06-panel-catatan", D, { ui: { sidebar: true, panel: true, tab: "notes", width: 420 } }],
  ["07-terminal", [1440, 860], {}, tab],
  ["08-terminal-diam", D, { quiet: 1 }, tab],
  ["09-mulai", D, { starters: 1 }],
  ["10-tanpa-tim", D, { noteam: 1 }],
  ["11-kosong", D, { empty: 1 }],
  ["12-pertama", D, { first: 1 }],
  ["13-tim", D, {}, nav(/Tim|Team/)],
  ["14-ubah-tim", D, {}, async (p) => { await nav(/Tim|Team/)(p); await p.getByRole("button", { name: /^(Ubah|Edit)$/ }).first().click(); await p.waitForTimeout(400); }],
  ["15-pekerja", D, {}, nav(/Program|Programs/)],
  ["16-pemakaian", D, {}, nav(/Pemakaian|Usage/)],
  ["17-pengaturan", D, {}, nav(/Pengaturan|Settings/)],
  ["18-tentang", D, {}, nav(/Tentang|About/)],
  ["19-dialog", D, { quiet: 1 }, async (p) => { await p.locator('[data-task="t2"] button.danger').click(); await p.waitForTimeout(300); }],
  ["20-daftar", D, { quiet: 1 }, async (p) => { await p.locator(".choices .ui-select").nth(1).click(); await p.waitForTimeout(300); }],
  ["21-saran", D, { quiet: 1 }, async (p) => { await p.locator("#message").fill("/"); await p.waitForTimeout(300); }],
  ["22-menu-kanan", D, { quiet: 1 }, async (p) => { await p.locator("aside .task").first().click({ button: "right" }); await p.waitForTimeout(300); }],
  ["23-muat", D, { slow: 4000, quiet: 1 }],
  ["31-kecil", M, { ask: 1 }],
  ["32-kecil-terminal", M, {}, tab],
  ["33-kecil-tim", M, {}, async (p) => { await nav(/Tim|Team/)(p); await p.getByRole("button", { name: /^(Ubah|Edit)$/ }).first().click(); await p.waitForTimeout(400); }],
  ["34-kecil-pengaturan", M, {}, nav(/Pengaturan|Settings/)],
  ["35-kecil-pertama", M, { first: 1 }],
  ["24-tunggu", [1600, 1000], { quiet: 1, roles: 1 }, async (p) => { await tab(p); await openAll(p); }],
  ["25-rincian", D, { quiet: 1 }, async (p) => { await p.locator('[data-task="t2"]').hover(); await p.locator('[data-task="t2"] button.quiet').click(); await p.waitForTimeout(300); }],
  ["26-lompat", D, { quiet: 1 }, async (p) => { await p.keyboard.press("Control+k"); await p.waitForTimeout(400); }],
  ["27-lompat-cari", D, { quiet: 1 }, async (p) => { await p.keyboard.press("Control+k"); await p.keyboard.type("ker"); await p.waitForTimeout(400); }],
  ["28-lompat-kecil", M, { lang: "en" }, async (p) => { await p.keyboard.press("Control+k"); await p.keyboard.type("/"); await p.waitForTimeout(400); }],
  ["41-urungkan", D, { quiet: 1 }, async (p) => { await p.locator("#message").fill("/undo"); await p.keyboard.press("Escape"); await p.keyboard.press("Enter"); await p.waitForTimeout(500); }],
  ["42-catatan-ubah", D, { ui: { sidebar: true, panel: true, tab: "notes", width: 420 } }, async (p) => { await p.locator("[data-edit]").first().click(); await p.waitForTimeout(200); await p.locator(".entries li").nth(1).hover(); }],
  ["43-gagal", D, { quiet: 1, fails: 1 }],
  ["44-tim-buka", D, {}, async (p) => { await nav(/Tim|Team/)(p); await p.getByRole("button", { name: /^(Ubah|Edit)$/ }).first().click(); await p.waitForTimeout(300); await p.locator("fieldset button.agent").nth(1).click(); await p.waitForTimeout(400); }],
  ["45-menu-diff", [1440, 860], { quiet: 1, ui: { sidebar: true, panel: true, tab: "diff", width: 560 } }, async (p) => { await p.waitForTimeout(900); await p.locator(".tools .icon-btn").last().click(); await p.waitForTimeout(300); }],
  ["46-turun", D, { quiet: 1 }, async (p) => { await p.locator('[data-task="t1"]').hover(); await p.mouse.wheel(0, -900); await p.waitForTimeout(500); }],
  ["47-pertama-kurang", D, { first: 1, login: 1 }],
  ["48-pekerja-buka", D, {}, async (p) => { await nav(/Program|Programs/)(p); await p.locator("button.worker").first().click(); await p.locator("button.worker").last().click(); await p.waitForTimeout(300); }],
  ["49-pemakaian-bawah", D, {}, async (p) => { await nav(/Pemakaian|Usage/)(p); await p.waitForTimeout(400); await p.locator("#scorecard").evaluate((e) => e.scrollIntoView()); await p.waitForTimeout(200); }],
  ["51-en-tim", M, { lang: "en" }, async (p) => { await nav(/Tim|Team/)(p); await p.getByRole("button", { name: /^(Ubah|Edit)$/ }).first().click(); await p.waitForTimeout(300); await p.locator("fieldset button.agent").nth(1).click(); await p.waitForTimeout(400); }],
  ["52-en-gagal", M, { quiet: 1, fails: 1, lang: "en" }],
  ["53-en-pemakaian", M, { lang: "en" }, nav(/Pemakaian|Usage/)],
  ["54-en-catatan", M, { lang: "en", quiet: 1, ui: { sidebar: false, panel: true, tab: "notes", width: 380 } }],
  ["55-en-pekerja", M, { lang: "en" }, nav(/Program|Programs/)],
  ["56-cek-jalan", [1440, 860], { quiet: 1, ui: { sidebar: true, panel: true, tab: "diff", width: 560 } }, async (p) => { await p.waitForTimeout(700); await p.locator(".tools .icon-btn").last().click(); await p.locator(".ui-list .ui-item").nth(2).click(); await p.waitForTimeout(100); }],
  ["57-cek-hasil", [1440, 860], { quiet: 1, ui: { sidebar: true, panel: true, tab: "diff", width: 560 } }, async (p) => { await p.waitForTimeout(700); await p.locator(".tools .icon-btn").last().click(); await p.locator(".ui-list .ui-item").nth(2).click(); await p.waitForTimeout(1800); }],
  ["58-tanpa-cli", D, { noteam: 1, bare: 1 }],
  ["59-pertama-tanpa-cli", D, { first: 1, bare: 1, empty: 1 }],
  ["61-belum-dilihat", D, {}, async (p) => { await p.evaluate(() => window.__finish()); await p.waitForTimeout(300); }],
  ["62-ganti-model", D, { quiet: 1 }, async (p) => { await p.locator("button.to").click(); await p.waitForTimeout(400); }],
  ["63-cari-jawaban", D, { quiet: 1 }, async (p) => { await p.keyboard.press("Control+k"); await p.keyboard.type("pembulatan"); await p.waitForTimeout(700); }],
  ["64-ubah-antre", D, { queue: 1 }, async (p) => { await p.locator('[data-task="t6"] .head button').first().click(); await p.waitForTimeout(300); }],
  ["65-komentar", [1440, 860], { quiet: 1, ui: { sidebar: true, panel: true, tab: "diff", width: 600 } }, async (p) => { await p.waitForTimeout(900); await note(p, 1, 40, "Namanya kurang jelas, pakai totalPotongan"); await p.keyboard.press("Enter"); await note(p, 2, 2, "Tambahkan catatan singkat di atas fungsi ini"); await p.waitForTimeout(300); await p.locator('[data-path="src/keranjang/hitung.ts"] [data-line="38"]').first().hover(); await p.waitForTimeout(200); }],
  ["36-inggris", D, { ask: 1, lang: "en" }],
];

const queue = SCENES.filter(([name]) => !only || only.some((o) => name.startsWith(o)));
async function shoot([name, [width, height], scene, act]) {
  const page = await browser.newPage({ viewport: { width, height }, deviceScaleFactor: 1.5 });
  page.on("pageerror", (e) => log.push(`${name}: ${e.message}`));
  page.on("console", (m) => m.type() === "error" && log.push(`${name}: console ${m.text().slice(0, 300)}`));
  try {
    await page.addInitScript(`window.__SCENE__ = ${JSON.stringify(scene)};\n${mock}`);
    await page.goto(url);
    await page.waitForTimeout(700);
    await page.evaluate(() => window.__feed());
    await page.waitForTimeout(300);
    if (act) await act(page);
    await page.waitForTimeout(350);
    await page.screenshot({ path: join(out, `${name}.png`) });
    const facts = await page.evaluate(() => {
      const seen = {};
      for (const b of document.querySelectorAll("button, input, textarea")) {
        const r = b.getBoundingClientRect();
        if (r.width && r.height) { const k = `${Math.round(r.height)}`; seen[k] = (seen[k] ?? 0) + 1; }
      }
      const small = [...document.querySelectorAll("button")].filter((b) => { const r = b.getBoundingClientRect(); return r.width && (r.height < 23.5 || r.width < 23.5); }).map((b) => (b.getAttribute("aria-label") || b.textContent || "").trim().slice(0, 40) + " " + b.className);
      const de = document.documentElement;
      const wide = [...document.querySelectorAll("body *")].filter((e) => e.scrollWidth > e.clientWidth + 1 && getComputedStyle(e).overflowX === "visible" && e.clientWidth).slice(0, 5).map((e) => e.tagName + "." + (e.getAttribute("class") || ""));
      return { heights: seen, small: [...new Set(small)], side: de.scrollWidth > de.clientWidth, wide, missing: [...new Set(window.__missing ?? [])] };
    });
    log.push(`${name}: ${JSON.stringify(facts)}`);
  } catch (e) { log.push(`${name}: FAILED ${String(e).slice(0, 400)}`); await page.screenshot({ path: join(out, `${name}.png`) }).catch(() => {}); }
  await page.close();
}
await Promise.all(Array.from({ length: 4 }, async () => { while (queue.length) await shoot(queue.shift()); }));
log.sort();

// The view menu, drafts, the way down, and a failed task put back in the box.
if (!only || only.includes("doit")) {
  const say = (name, x) => log.push(`doit ${name}: ${JSON.stringify(x)}`);
  const open = async (scene) => { const page = await browser.newPage({ viewport: { width: 1440, height: 860 } }); page.setDefaultTimeout(4000); page.on("pageerror", (e) => say("ERROR", e.message)); await page.addInitScript(`window.__SCENE__ = ${JSON.stringify(scene)};\n${mock}`); await page.goto(url); await page.waitForTimeout(1200); return page; };
  let page = await open({ quiet: 1, ui: { sidebar: true, panel: true, tab: "diff", width: 560 } });
  const more = page.locator(".tools .icon-btn").last(), items = page.locator(".ui-list .ui-item");
  await more.click(); await page.waitForTimeout(200); say("menu", await items.evaluateAll((a) => a.map((e) => [e.innerText.split("\n")[0], e.getAttribute("role"), e.getAttribute("aria-checked")])));
  await items.nth(1).click(); await page.waitForTimeout(300); await more.click(); await page.waitForTimeout(200); say("wrap on", await items.nth(1).getAttribute("aria-checked"));
  await items.nth(2).click(); await page.waitForTimeout(500); say("prove", await page.locator(".proof").first().innerText().catch(String));
  await page.locator('[data-task="t1"]').evaluate((e) => e.scrollIntoView()); await page.waitForTimeout(400); say("down there", await page.locator(".newest button").count());
  await page.locator(".newest button").click(); await page.waitForTimeout(900); say("down gone, focus", [await page.locator(".newest button").count(), await page.evaluate(() => document.activeElement.id)]);
  await page.locator("#message").fill("belum dikirim"); await page.waitForTimeout(600); say("draft kept", await page.evaluate(() => Object.entries(localStorage).filter(([k]) => k.includes("draft"))));
  await page.locator("#message").fill(""); await page.evaluate(() => window.dispatchEvent(new Event("pagehide"))); say("empty draft removed", await page.evaluate(() => Object.keys(localStorage).filter((k) => k.includes("draft"))));
  await page.close();
  page = await open({ ask: 1 });
  await page.evaluate(() => window.__feed()); await page.waitForTimeout(200);
  const focus = () => page.evaluate(() => document.querySelector("aside .task.on")?.innerText.split("\n")[0] ?? null);
  const walk = []; for (let i = 0; i < 3; i++) { await page.keyboard.press("F8"); await page.waitForTimeout(400); walk.push(await focus()); } say("F8 goes round", [await page.locator("footer .next").innerText(), walk]);
  await page.evaluate(() => window.__finish("cancelled")); await page.waitForTimeout(150); say("cancelled leaves no mark", await page.locator("aside .news").count());
  await page.close();
  page = await open({ ask: 1 });
  await page.evaluate(() => window.__finish()); await page.waitForTimeout(200); say("mark", [await page.locator("aside .news").count(), await page.locator("aside .goal.fresh").allInnerTexts(), await page.evaluate(() => localStorage.getItem("mandor.unseen"))]);
  await page.locator(".pname").nth(1).click(); await page.waitForTimeout(500); say("mark gone after a look", [await page.locator("aside .news").count(), await page.evaluate(() => localStorage.getItem("mandor.unseen"))]);
  await page.locator(".pname").nth(0).click(); await page.waitForTimeout(500);
  await page.locator("#message").fill("@penulis rapikan tombol"); await page.waitForTimeout(100); say("hint", await page.locator(".scope").innerText()); await page.keyboard.press("Enter"); await page.waitForTimeout(400);
  say("whole folder sent without a question", [await page.locator(".modal").count(), await page.evaluate(() => (window.__sent ?? []).map((a) => [a.goal, a.scope]))]);
  await page.locator("#message").fill("@penulis rapikan @My File.txt"); await page.keyboard.press("Enter"); await page.waitForTimeout(300); say("doubtful path asks", await page.locator(".modal h2").allInnerTexts()); await page.keyboard.press("Escape"); await page.waitForTimeout(200);
  await page.locator("#message").fill("@reviewer cek"); await page.waitForTimeout(100); await page.locator("button.to").click(); await page.waitForTimeout(400);
  say("model dialog", await page.locator(".modal").innerText()); await page.locator(".modal .ui-select").first().click(); await page.waitForTimeout(200); await page.locator(".ui-list .ui-item").last().click(); await page.waitForTimeout(200); await page.locator("#message-other").fill("openrouter/lain"); await page.keyboard.press("Tab"); await page.waitForTimeout(400);
  say("saved: only the model", await page.evaluate(() => (window.__teams ?? []).map((t) => t.helpers[1]))); await page.keyboard.press("Escape"); await page.waitForTimeout(300); say("draft stays, button shows it", [await page.locator("#message").inputValue(), await page.locator("button.to").innerText()]);
  await page.close();
  page = await open({ quiet: 1, fails: 1 });
  await page.locator('[data-task="f1"] .problem button').last().click(); await page.waitForTimeout(300); say("again", await page.locator("#message").inputValue());
  await page.locator('[data-task="f2"] .problem button').first().click(); await page.waitForTimeout(400); say("settings", await page.locator("h1").innerText());
  await page.close();
}

if (!only || only.includes("files")) {
  const say = (name, x) => log.push(`files ${name}: ${JSON.stringify(x)}`);
  const P = "D:\\Proyek\\toko-online\\";
  const page = await browser.newPage({ viewport: { width: 1280, height: 800 } }); page.on("pageerror", (e) => say("ERROR", e.message));
  await page.addInitScript(`window.__SCENE__ = {"quiet":1};\n${mock}`); await page.goto(url); await page.waitForTimeout(1100);
  const box = () => page.locator("#message").inputValue(), bad = () => page.locator(".conv .bad").allInnerTexts();
  const drop = async (...paths) => { await page.evaluate((p) => window.__emit("tauri://drag-drop", { paths: p }), paths); await page.waitForTimeout(400); };
  try {
    await page.locator("#message").fill("@penulis samakan halaman ini dengan"); await page.evaluate(() => window.__emit("tauri://drag-enter", {})); await page.waitForTimeout(200);
    say("over the window", await page.locator(".box.dropping .editing").innerText()); await page.screenshot({ path: join(out, "66-seret-file.png") });
    await drop(P + "src\\keranjang\\hitung.ts", "C:\\Users\\kamu\\Desktop\\contoh.png", P + ".env", "C:\\Users\\kamu\\kunci.txt");
    say("dropped", [await box(), await page.locator(".thumb").count(), await bad(), await page.locator(".dropping").count()]);
    await page.evaluate(() => { const d = new DataTransfer(); d.items.add(new File([new Uint8Array([1, 2, 3])], "image.png", { type: "image/png" })); document.querySelector("#message").dispatchEvent(new ClipboardEvent("paste", { clipboardData: d, bubbles: true, cancelable: true })); }); await page.waitForTimeout(400);
    say("pasted", [await page.evaluate(() => window.__pasted), await page.locator(".thumb").count()]); await page.screenshot({ path: join(out, "67-gambar-di-pesan.png") });
    await page.locator(".thumb .icon-btn").last().click(); await page.waitForTimeout(150); say("removed", await page.locator(".thumb").count());
    await page.locator(".thumb .open").first().click(); await page.waitForTimeout(300); await page.screenshot({ path: join(out, "68-gambar-besar.png") }); say("opened", await page.locator("[data-dialog] img").evaluate((e) => [e.naturalWidth, e.clientWidth])); await page.keyboard.press("Escape"); await page.waitForTimeout(200);
    const text = await box(); await page.locator("#message").fill(text.replace("@penulis", "@peneliti")); await page.waitForTimeout(150); say("agent without pictures", await page.locator(".composer .bad").allInnerTexts());
    await page.locator("#message").fill(text); await page.keyboard.press("Enter"); await page.waitForTimeout(300); if (await page.locator("[data-dialog]").count()) { say("asks", await page.locator("[data-dialog]").innerText()); await page.keyboard.press("Tab"); await page.keyboard.press("Enter"); await page.waitForTimeout(400); }
    say("sent", await page.evaluate(() => (window.__sent ?? []).map((a) => [a.mention, a.scope, a.images, a.goal]))); say("box after", [await box(), await page.locator(".box .thumb").count(), await page.locator(".you .thumb").count()]); await page.screenshot({ path: join(out, "69-terkirim.png") });
  } catch (e) { say("FAILED", String(e).slice(0, 500)); await page.screenshot({ path: join(out, "files-failed.png") }); }
  await page.close();
}
if (!only || only.includes("install")) {
  const say = (name, x) => log.push(`install ${name}: ${JSON.stringify(x)}`);
  const open = async (scene) => { const page = await browser.newPage({ viewport: { width: 1280, height: 800 } }); page.setDefaultTimeout(4000); page.on("pageerror", (e) => say("ERROR", e.message)); await page.addInitScript(`window.__SCENE__ = ${JSON.stringify(scene)};\n${mock}`); await page.goto(url); await page.waitForTimeout(1700); return page; };
  const shot = (p, name) => p.screenshot({ path: join(out, `${name}.png`) });
  const calls = (p) => p.evaluate(() => (window.__calls || []).filter(([c]) => /^(install_open|terminal_close|terminal_open)$/.test(c)).map(([c, a]) => [c, a.cli ?? a.id ?? a.agent]));
  const dialog = async (p) => (await p.locator("[data-dialog]").last().innerText()).split("\n").filter(Boolean);
  const run = async (name, scene, f) => { const p = await open(scene); try { say(name, await f(p)); } catch (e) { say(`${name} FAILED`, String(e).slice(0, 300)); await shot(p, `${name}-gagal`); } await p.close(); };
  await run("18-pertama", { first: 1, bare: 1, empty: 1 }, async (p) => {
    await shot(p, "18-pertama"); const first = await dialog(p); await p.getByRole("button", { name: "Pasang Claude Code" }).click(); await p.waitForTimeout(400); await shot(p, "18-perintah"); const cmd = await dialog(p), before = await calls(p);
    await p.getByRole("button", { name: "Pasang", exact: true }).click(); await p.waitForTimeout(1000); await shot(p, "18-memasang"); const busy = await dialog(p); await p.keyboard.press("Escape"); await p.waitForTimeout(100); const still = await p.locator("[data-dialog] .screen").count();
    await p.waitForTimeout(1500); await shot(p, "18-selesai"); const done = await dialog(p), focus = await p.evaluate(() => document.activeElement?.innerText); await p.keyboard.press("Enter"); await p.waitForTimeout(500); await shot(p, "18-kembali");
    return { first, cmd, before, busy, still, done, focus, back: await dialog(p), calls: await calls(p) }; });
  await run("18-gagal", { quiet: 1, bare: 1, badinstall: 1 }, async (p) => { await p.locator("nav button", { hasText: "Program" }).click(); await p.waitForTimeout(300); await p.locator("button.worker").nth(1).click(); await p.waitForTimeout(300); await shot(p, "18-program"); await p.getByRole("button", { name: "Pasang Codex" }).click(); await p.getByRole("button", { name: "Pasang", exact: true }).click(); await p.waitForTimeout(2300); await shot(p, "18-belum"); const w = await dialog(p); await p.getByRole("button", { name: "Kembali" }).click(); await p.waitForTimeout(300); return { w, open: await p.locator("[data-dialog]").count(), calls: await calls(p) }; });
  await run("18-keluar", { quiet: 1, bare: 1 }, async (p) => { await p.locator("#message").fill("@penulis halo"); await p.waitForTimeout(500); await shot(p, "18-kotak"); await p.locator(".composer .need button").click(); await p.locator("[data-dialog]").getByRole("button", { name: "Pasang", exact: true }).click(); await p.waitForTimeout(300); await p.evaluate(() => window.__emit("mandor://confirm-quit", [{ running: 0, queued: 0, paused: false }, 1])); await p.waitForTimeout(300); await shot(p, "18-keluar"); const two = await p.locator("[data-dialog]").count(), w = await dialog(p); await p.keyboard.press("Escape"); await p.waitForTimeout(300); return { two, w, left: await p.locator("[data-dialog]").count(), calls: await calls(p) }; });
  await run("18-hentikan", { quiet: 1, bare: 1 }, async (p) => { await p.locator("#message").fill("@penulis halo"); await p.waitForTimeout(500); await p.locator(".composer .need button").click(); await p.locator("[data-dialog]").getByRole("button", { name: "Pasang", exact: true }).click(); await p.waitForTimeout(400); await p.getByRole("button", { name: "Hentikan" }).last().click(); await p.waitForTimeout(300); const w = await dialog(p); await p.keyboard.press("Escape"); await p.waitForTimeout(200); return { w, left: await p.locator("[data-dialog]").count(), calls: await calls(p) }; });
  // Every tooltip stays in the window, also at its edges.
  for (const [w, h, ui] of [[1280, 800, { sidebar: true, panel: true, tab: "diff", width: 420 }], [760, 520, { sidebar: false, panel: false }]]) {
    const p = await open({ quiet: 1, ui }); await p.setViewportSize({ width: w, height: h }); await p.waitForTimeout(400); const bad = [], seen = new Set();
    for (const el of await p.locator("button:visible").all()) { try { await el.hover({ timeout: 300 }); await p.waitForTimeout(620); } catch { continue; } const r = await p.evaluate(() => { const t = [...document.querySelectorAll(".ui-tip")].at(-1); if (!t) return null; const b = t.getBoundingClientRect(); return [t.innerText, Math.round(b.left), Math.round(b.right), Math.round(b.top), Math.round(b.bottom)]; }); if (!r || seen.has(r[0])) continue; seen.add(r[0]); if (r[1] < 0 || r[2] > w || r[3] < 0 || r[4] > h) bad.push(r); if (seen.size > 40) break; }
    say(`tips ${w}`, { checked: seen.size, bad }); await p.close();
  }
}
if (!only || only.includes("audit6")) {
  const say = (name, x) => log.push(`audit6 ${name}: ${JSON.stringify(x)}`);
  const open = async (scene, [width, height] = [1280, 800]) => { const page = await browser.newPage({ viewport: { width, height } }); page.setDefaultTimeout(4000); page.on("pageerror", (e) => say("ERROR", e.message)); await page.addInitScript(`window.__SCENE__ = ${JSON.stringify(scene)};\n${mock}`); await page.goto(url); await page.waitForTimeout(1900); return page; };
  const shot = (p, name) => p.screenshot({ path: join(out, `${name}.png`) });
  const run = async (name, scene, size, f) => { const p = await open(scene, size); try { say(name, await f(p)); } catch (e) { say(`${name} FAILED`, String(e).slice(0, 400)); await shot(p, `${name}-gagal`); } await p.close(); };
  const box = (p) => p.locator("#message");
  const cmd = async (p, text) => { await box(p).fill(text); await p.keyboard.press("Escape"); await p.keyboard.press("Enter"); await p.waitForTimeout(350); };
  const wide = { quiet: 1, ui: { sidebar: true, panel: true, tab: "diff", width: 600 } };
  const card = (p) => p.locator('[data-task="t2"] .card');
  const head = (p) => card(p).evaluate((e) => e.innerText.split("\n").filter(Boolean));
  const foot = (p) => p.locator("footer").innerText().catch(() => "");
  const white = (p, at = "body") => p.locator(`${at} button.primary`).evaluateAll((a) => a.filter((e) => e.checkVisibility() && !e.disabled).map((e) => e.innerText));
  const row = (p) => p.locator("aside .task").filter({ hasText: "potongan harga" }).allInnerTexts();
  const sent = (p) => p.evaluate(() => (window.__sent || []).map((a) => [a.replyTo, a.goal.slice(0, 40)]));
  const rect = (l) => l.evaluate((e) => { const b = e.getBoundingClientRect(); return [b.left, b.top, b.right, b.bottom].map(Math.round); });
  const gaps = (p) => p.evaluate(() => { window.__gaps = []; let last = performance.now(); const f = () => { const t = performance.now(); window.__gaps.push(Math.round(t - last)); last = t; requestAnimationFrame(f); }; requestAnimationFrame(f); });
  const worst = (p) => p.evaluate(() => { const g = window.__gaps.filter((x) => x > 50); window.__gaps = []; return g; });
  const colors = (p) => p.locator("[data-slot] [data-line] span[style]").count();
  for (const [n, big] of [["76-besar", 1], ["76-kecil", 0]]) await run(n, { quiet: 1, big }, [1440, 860], async (p) => { await gaps(p); await p.waitForTimeout(300); await worst(p); await card(p).getByRole("button", { name: "Buka diff" }).click(); await p.locator("[data-slot] [data-line]").first().waitFor({ timeout: 8000 }); await shot(p, n + "-awal"); const r = { warnaAwal: await colors(p) }; await p.waitForTimeout(3000); r.jeda = await worst(p); r.warna = await colors(p); await shot(p, n); const view = p.locator('[role=region][aria-label="Diff"]'); await view.hover(); for (let i = 0; i < 12; i++) { await p.mouse.wheel(0, 900); await p.waitForTimeout(120); } await p.waitForTimeout(600); r.gulir = await worst(p); await shot(p, n + "-gulir"); r.warnaGulir = await colors(p); await p.keyboard.press("Control+j"); await p.waitForTimeout(300); await worst(p); await p.keyboard.press("Control+j"); await p.waitForTimeout(1500); r.lagi = await worst(p); r.salah = await p.evaluate(() => window.__errors ?? null); return r; });
  const wideD = { quiet: 1, lock: 1, ui: { sidebar: true, panel: true, tab: "diff", width: 600 } };
  const mineTop = (p) => p.evaluate(() => { const v = document.querySelector(".transcript").closest(".ui-scroll-view"); const t = v.getBoundingClientRect().top; return [Math.round(v.scrollTop), [...v.querySelectorAll("[data-task] > .you")].map((e) => [e.parentElement.dataset.task, Math.round(e.getBoundingClientRect().top - t)]).filter(([, y]) => y > -5 && y < 60).map((x) => x.join(":")).join()]; });
  const key = async (p, k, n = 700) => { await p.keyboard.press(k); await p.waitForTimeout(n); };
  await run("81-lompat", { quiet: 1, long: 1 }, undefined, async (p) => { await p.waitForTimeout(1500); await box(p).focus(); const r = [await mineTop(p)]; for (const k of ["Control+ArrowUp", "Control+ArrowUp", "Control+ArrowUp"]) { await key(p, k); r.push(await mineTop(p)); } await shot(p, "81-lompat"); await key(p, "Control+ArrowDown"); r.push(await mineTop(p)); await key(p, "PageUp"); r.push(await mineTop(p)); await key(p, "PageDown"); r.push(await mineTop(p)); for (let i = 0; i < 8; i++) await key(p, "Control+ArrowDown", 500); r.push(await mineTop(p), await box(p).inputValue(), await p.evaluate(() => document.activeElement.id)); await box(p).fill("a\nb"); await key(p, "ArrowUp", 100); r.push(await box(p).inputValue()); return r; });
  await run("82-ketik", { quiet: 1 }, undefined, async (p) => { const where = () => p.evaluate(() => [document.activeElement.tagName, document.activeElement.id || document.activeElement.className.toString().slice(0, 40), document.querySelector("#message").value]); await p.mouse.click(300, 300); await p.waitForTimeout(100); const r = [await where()]; await p.keyboard.type("halo 1"); r.push(await where()); await shot(p, "82-ketik"); await box(p).fill(""); await p.locator('[data-task="t2"] .card').getByRole("button", { name: "Pilih file" }).click(); await p.waitForTimeout(200); await p.keyboard.type("x"); r.push(await where()); await box(p).fill(""); await key(p, "Shift+Tab", 100); r.push(await where()); await p.keyboard.type("y"); r.push(await where()); await p.locator("aside .search").click(); await p.waitForTimeout(300); await p.keyboard.type("keranjang"); r.push([await p.locator("[role=dialog] input").inputValue(), await box(p).inputValue()]); await key(p, "Escape", 300); await p.locator("aside .task").first().click({ button: "right" }); await p.waitForTimeout(300); await p.keyboard.type("s"); r.push(await where()); return r; });
  await run("83-panel", { other: 1, ui: { sidebar: true, panel: true, tab: "workers", width: 420 } }, undefined, async (p) => { await shot(p, "83-panel"); const r = [await p.locator("[role=tab]").allInnerTexts(), await p.locator("nav").innerText(), await p.locator(".other").allInnerTexts()]; await p.locator("aside .task").first().click({ button: "right" }); await p.waitForTimeout(300); await shot(p, "83-hentikan"); r.push(await p.locator("[role=menuitem]").allInnerTexts()); await key(p, "Escape", 200); if (r[2].length) { await p.locator(".other button").click(); await p.waitForTimeout(200); r.push(await p.evaluate(() => window.__cancelled ?? null)); } return r; });
  for (const [n, size] of [["84-setelan", [1280, 900]], ["84-kecil", [760, 520]]]) await run(n, { quiet: 1 }, size, async (p) => { await p.locator("nav button", { hasText: "Pengaturan" }).click(); await p.waitForTimeout(700); await shot(p, n); const r = [await p.locator("main h2, .page h2").allInnerTexts()]; await p.locator(".ui-scroll-view").last().evaluate((e) => (e.scrollTop = 600)); await p.keyboard.press("Control+k"); await p.keyboard.type("program"); await p.waitForTimeout(300); r.push((await p.locator("[role=dialog] .ui-suggestion").allInnerTexts()).slice(0, 3)); await key(p, "Enter", 600); r.push(await p.locator("[data-programs]").evaluate((e) => Math.round(e.getBoundingClientRect().top)).catch(() => null)); return r; });
  for (const [n, size, lang] of [["85-bantuan", undefined, "id"], ["85-kecil", [760, 520], "id"], ["85-inggris", undefined, "en"]]) await run(n, { quiet: 1, lang }, size, async (p) => { await box(p).fill(lang === "en" ? "/help" : "/bantuan"); await p.keyboard.press("Escape"); await key(p, "Enter", 500); await shot(p, n); const d = p.locator("[data-dialog]"); const r = [await d.count(), await p.evaluate(() => document.activeElement.innerText)]; if (!r[0]) return r; await key(p, "Escape", 300); r.push(await d.count(), await p.evaluate(() => document.activeElement.id)); await key(p, "Control+/", 300); r.push(await d.count()); await key(p, "Control+/", 300); r.push(await d.count()); return r; });
  await run("86-kunci", wideD, [1440, 860], async (p) => { await p.waitForTimeout(2000); await shot(p, "86-kunci"); const tall = () => p.locator("[data-slot]").evaluateAll((a) => a.map((e) => Math.round(e.getBoundingClientRect().height))); const r = [await tall(), await colors(p)]; const b = p.getByRole("button", { name: /Tampilkan file kunci/ }); if (!(await b.count())) return r; await b.click(); await p.waitForTimeout(600); r.push(await tall()); await shot(p, "86-terbuka"); await p.getByRole("button", { name: /Lipat file kunci/ }).click(); await p.waitForTimeout(500); r.push(await tall()); return r; });
}
if (!only || only.includes("audit7")) {
  const say = (name, x) => log.push(`audit7 ${name}: ${JSON.stringify(x)}`);
  const open = async (scene, [width, height] = [1280, 800]) => { const page = await browser.newPage({ viewport: { width, height } }); page.setDefaultTimeout(4000); page.on("pageerror", (e) => say("ERROR", e.message)); await page.addInitScript(`window.__SCENE__ = ${JSON.stringify(scene)};\n${mock}`); await page.goto(url); await page.waitForTimeout(1900); return page; };
  const shot = (p, name) => p.screenshot({ path: join(out, `${name}.png`) });
  const run = async (name, scene, size, f) => { const p = await open(scene, size); try { say(name, await f(p)); } catch (e) { say(`${name} FAILED`, String(e).slice(0, 400)); await shot(p, `${name}-gagal`); } await p.close(); };
  const box = (p) => p.locator("#message");
  const cmd = async (p, text) => { await box(p).fill(text); await p.keyboard.press("Escape"); await p.keyboard.press("Enter"); await p.waitForTimeout(350); };
  const wide = { quiet: 1, ui: { sidebar: true, panel: true, tab: "diff", width: 600 } };
  const card = (p) => p.locator('[data-task="t2"] .card');
  const head = (p) => card(p).evaluate((e) => e.innerText.split("\n").filter(Boolean));
  const foot = (p) => p.locator("footer").innerText().catch(() => "");
  const white = (p, at = "body") => p.locator(`${at} button.primary`).evaluateAll((a) => a.filter((e) => e.checkVisibility() && !e.disabled).map((e) => e.innerText));
  const row = (p) => p.locator("aside .task").filter({ hasText: "potongan harga" }).allInnerTexts();
  const sent = (p) => p.evaluate(() => (window.__sent || []).map((a) => [a.replyTo, a.goal.slice(0, 40)]));
  const rect = (l) => l.evaluate((e) => { const b = e.getBoundingClientRect(); return [b.left, b.top, b.right, b.bottom].map(Math.round); });
  const gaps = (p) => p.evaluate(() => { window.__gaps = []; let last = performance.now(); const f = () => { const t = performance.now(); window.__gaps.push(Math.round(t - last)); last = t; requestAnimationFrame(f); }; requestAnimationFrame(f); });
  const worst = (p) => p.evaluate(() => { const g = window.__gaps.filter((x) => x > 50); window.__gaps = []; return g; });
  const colors = (p) => p.locator("[data-slot] [data-line] span[style]").count();
  const key = async (p, k, n = 500) => { await p.keyboard.press(k); await p.waitForTimeout(n); };
  const tall = (p) => p.evaluate(() => { const v = document.querySelector(".transcript").closest(".ui-scroll-view"); return [v.scrollHeight, Math.round(v.scrollHeight / v.clientHeight), v.querySelectorAll(".old").length, v.querySelectorAll("[data-task]").length, [...v.querySelectorAll(".day")].map((e) => e.innerText)]; });
  for (const [n, size] of [["87-lama", undefined], ["87-kecil", [760, 520]]]) await run(n, { quiet: 1, long: 1, days: 1 }, size, async (p) => { await p.waitForTimeout(2000); const r = [await tall(p)]; if (!r[0][2]) { await p.evaluate(() => { const v = document.querySelector(".transcript").closest(".ui-scroll-view"); v.scrollTop = v.scrollHeight * 0.6; }); await p.waitForTimeout(500); await shot(p, n); return r; } await p.locator(".day").last().evaluate((e) => e.scrollIntoView({ block: "center" })); await p.waitForTimeout(400); await shot(p, n); const o = p.locator(".old").last(); await o.click(); await p.waitForTimeout(400); await shot(p, n + "-buka"); r.push(await p.locator(".old").last().innerText(), (await tall(p))[3]); await p.locator(".old").last().click(); await p.waitForTimeout(300); r.push((await tall(p))[3]); await p.keyboard.press("Control+k"); await p.keyboard.type("nomor 40:"); await p.waitForTimeout(400); await key(p, "Enter", 1200); await shot(p, n + "-cari"); r.push(await p.evaluate(() => { const e = document.querySelector(".focused"); const v = e?.closest(".ui-scroll-view"); return e && [e.dataset.task, Math.round(e.getBoundingClientRect().top - v.getBoundingClientRect().top)]; })); await box(p).focus(); await key(p, "Control+ArrowDown", 700); await key(p, "Control+ArrowUp", 700); return r; });
  await run("87-terapkan", { quiet: 1, yesterday: 1 }, undefined, async (p) => { const r = [await tall(p)]; await card(p).getByRole("button", { name: "Terapkan", exact: true }).click(); await p.waitForTimeout(800); r.push(await tall(p), await card(p).innerText()); await shot(p, "87-terapkan"); return r; });
  const gone = async (p, act) => { await p.evaluate(() => { window.__now = Date.now; dispatchEvent(new Event("blur")); }); await act(); await p.evaluate(() => { const n = window.__now; Date.now = () => n() + 120000; dispatchEvent(new Event("focus")); }); await p.waitForTimeout(400); };
  const back = (p) => p.locator(".answer.back").allInnerTexts();
  await run("88-kembali", { queue: 1 }, undefined, async (p) => {
    const end = (i, status) => p.evaluate(([i, status]) => { const t = window.__live[i]; window.__emitTask({ ...t, phase: "done", result: { task_id: t.task_id, cli: t.cli, model: t.model, auth_mode: t.auth, status, error: status === "ok" ? null : { kind: "worker_exit", message: "contoh" }, summary: "", final_text: "Contoh jawaban.", files_changed: [], warnings: [], usage: {}, duration_ms: 1000, total_cost_usd: null, write: i ? null : { apply_mode: "manual", state: "pending", held: "manual_mode", scope: [], base: "a", repo_root: t.project, prefix: "", files: [{ path: "src/checkout/TombolBayar.svelte", change: "modified", in_scope: true, additions: 4, deletions: 1 }], accept: null, setup: null, updated_at: null, note: null } } }); }, [i, status]);
    await gone(p, async () => {}); const r = [await back(p)];
    await gone(p, async () => { await end(0, "ok"); await end(1, "ok"); await end(2, "failed"); }); r.push(await back(p)); await shot(p, "88-kembali"); if (!r[1].length) return r;
    await p.locator(".answer.back button").first().click(); await p.waitForTimeout(900); await shot(p, "88-buka"); r.push(await back(p), await p.evaluate(() => document.querySelector(".focused")?.dataset.task)); return r; });
}
if (!only || only.includes("audit10")) {
  const say = (name, x) => log.push(`audit10 ${name}: ${JSON.stringify(x)}`);
  const open = async (scene, [width, height] = [1280, 800]) => { const page = await browser.newPage({ viewport: { width, height } }); page.setDefaultTimeout(4000); page.on("pageerror", (e) => say("ERROR", e.message)); await page.addInitScript(`window.__SCENE__ = ${JSON.stringify(scene)};\n${mock}`); await page.goto(url); await page.waitForTimeout(1900); return page; };
  const shot = (p, name) => p.screenshot({ path: join(out, `${name}.png`) });
  const run = async (name, scene, size, f) => { const p = await open(scene, size); try { say(name, await f(p)); } catch (e) { say(`${name} FAILED`, String(e).slice(0, 400)); await shot(p, `${name}-gagal`); } await p.close(); };
  const box = (p) => p.locator("#message");
  const cmd = async (p, text) => { await box(p).fill(text); await p.keyboard.press("Escape"); await p.keyboard.press("Enter"); await p.waitForTimeout(350); };
  const wide = { quiet: 1, ui: { sidebar: true, panel: true, tab: "diff", width: 600 } };
  const card = (p) => p.locator('[data-task="t2"] .card');
  const head = (p) => card(p).evaluate((e) => e.innerText.split("\n").filter(Boolean));
  const foot = (p) => p.locator("footer").innerText().catch(() => "");
  const white = (p, at = "body") => p.locator(`${at} button.primary`).evaluateAll((a) => a.filter((e) => e.checkVisibility() && !e.disabled).map((e) => e.innerText));
  const row = (p) => p.locator("aside .task").filter({ hasText: "potongan harga" }).allInnerTexts();
  const sent = (p) => p.evaluate(() => (window.__sent || []).map((a) => [a.replyTo, a.goal.slice(0, 40)]));
  const rect = (l) => l.evaluate((e) => { const b = e.getBoundingClientRect(); return [b.left, b.top, b.right, b.bottom].map(Math.round); });
  const gaps = (p) => p.evaluate(() => { window.__gaps = []; let last = performance.now(); const f = () => { const t = performance.now(); window.__gaps.push(Math.round(t - last)); last = t; requestAnimationFrame(f); }; requestAnimationFrame(f); });
  const worst = (p) => p.evaluate(() => { const g = window.__gaps.filter((x) => x > 50); window.__gaps = []; return g; });
  const colors = (p) => p.locator("[data-slot] [data-line] span[style]").count();
  const key = async (p, k, n = 500) => { await p.keyboard.press(k); await p.waitForTimeout(n); };
  const tall = (p) => p.evaluate(() => { const v = document.querySelector(".transcript").closest(".ui-scroll-view"); return [v.scrollHeight, Math.round(v.scrollHeight / v.clientHeight), v.querySelectorAll(".old").length, v.querySelectorAll("[data-task]").length, [...v.querySelectorAll(".day")].map((e) => e.innerText)]; });
  const d = (p) => p.locator("[data-dialog]");


  const folderBack = async (p) => { await p.locator("aside .pname").first().click(); await p.waitForTimeout(500); };
  for (const [n, scene, size] of [["100-kirim", {}], ["100-kecil", {}, [760, 520]], ["100-baru", { firstpush: 1 }], ["100-lebih-baru", { newer: 1 }], ["100-bentrok", { newer: 2 }], ["100-login", { refuse: 1 }], ["100-putus", { offline: 1 }]]) await run(n, { quiet: 1, committed: 1, ...scene }, size, async (p) => { await card(p).scrollIntoViewIfNeeded(); await p.waitForTimeout(300); await shot(p, n + "-kartu"); const r = [await head(p), await p.evaluate(() => window.__asked ?? 0)]; const b = card(p).getByRole("button", { name: "Kirim ke GitHub" }); if (!(await b.count())) return r; await b.click(); await p.waitForTimeout(900); await shot(p, n); r.push(await d(p).innerText(), await p.evaluate(() => [document.activeElement.innerText, window.__sentTo ?? null])); const go = d(p).locator("button.primary"); if (!(await go.count())) return r; await go.click(); await p.waitForTimeout(300); await shot(p, n + "-jalan"); await p.waitForTimeout(1900); await shot(p, n + "-sesudah"); r.push(await d(p).count() ? await d(p).innerText() : 0, await head(p), await p.evaluate(() => window.__sentTo ?? null)); return r; });
  await run("100-tanpa", { quiet: 1, committed: 1, norepo: 1 }, undefined, async (p) => [await head(p)]);
  for (const [n, scene, size] of [["101-coba", {}], ["101-kecil", {}, [760, 520]], ["101-gagal", { trybad: 1 }]]) await run(n, { quiet: 1, tryout: 1, ...scene }, size, async (p) => { await card(p).scrollIntoViewIfNeeded(); await p.waitForTimeout(200); await shot(p, n + "-kartu"); const r = [await head(p)]; const b = card(p).getByRole("button", { name: "Coba", exact: true }); if (!(await b.count())) return r; await b.click(); await p.waitForTimeout(400); r.push((await head(p)).slice(-4)); await p.waitForTimeout(1300); await card(p).scrollIntoViewIfNeeded(); await shot(p, n); r.push((await head(p)).slice(-6), await foot(p)); if (scene.trybad) return r; await card(p).getByRole("button", { name: /Buka localhost/ }).click(); await p.waitForTimeout(300); r.push(await p.locator(".ui-address").innerText()); await p.keyboard.press("Escape"); await p.waitForTimeout(200); await card(p).getByText("Keluarannya").click(); await p.waitForTimeout(400); await shot(p, n + "-keluaran"); r.push(await card(p).locator("pre").last().innerText()); await card(p).getByRole("button", { name: "Hentikan" }).click(); await p.waitForTimeout(900); r.push((await head(p)).slice(-6), await foot(p)); return r; });
  await run("101-tanpa", { quiet: 1 }, undefined, async (p) => [await head(p)]);
  await run("101-setelan", { quiet: 1 }, undefined, async (p) => { await p.locator("header .name").click(); await p.waitForTimeout(400); const f = p.locator("#folder-try"); await shot(p, "101-setelan"); if (!(await f.count())) return 0; await f.fill("npm run dev"); await f.press("Enter"); await p.waitForTimeout(400); await shot(p, "101-setelan-isi"); await p.locator("header .name").click(); await p.waitForTimeout(500); return [await card(p).getByRole("button", { name: "Coba", exact: true }).count()]; });
  for (const [n, scene, size] of [["102-pemakaian", {}], ["102-hampir", { used: 92 }], ["102-kecil", { used: 92 }, [760, 520]], ["102-tanpa-angka", { nofigure: 1 }]]) await run(n, { quiet: 1, ...scene }, size, async (p) => { await p.locator("nav button", { hasText: "Pemakaian" }).click(); await p.waitForTimeout(1200); await shot(p, n); const l = p.locator(".limits"); const r = [await l.count() ? await l.innerText() : 0]; await folderBack(p); await box(p).fill("@penulis rapikan halaman profil"); await p.waitForTimeout(400); await shot(p, n + "-kotak"); r.push(await p.locator(".composer .small").allInnerTexts()); await box(p).fill("@reviewer cek halaman profil"); await p.waitForTimeout(200); r.push(await p.locator(".composer .small").allInnerTexts()); return r; });
}
if (!only || only.includes("audit9")) {
  const say = (name, x) => log.push(`audit9 ${name}: ${JSON.stringify(x)}`);
  const open = async (scene, [width, height] = [1280, 800]) => { const page = await browser.newPage({ viewport: { width, height } }); page.setDefaultTimeout(4000); page.on("pageerror", (e) => say("ERROR", e.message)); await page.addInitScript(`window.__SCENE__ = ${JSON.stringify(scene)};\n${mock}`); await page.goto(url); await page.waitForTimeout(1900); return page; };
  const shot = (p, name) => p.screenshot({ path: join(out, `${name}.png`) });
  const run = async (name, scene, size, f) => { const p = await open(scene, size); try { say(name, await f(p)); } catch (e) { say(`${name} FAILED`, String(e).slice(0, 400)); await shot(p, `${name}-gagal`); } await p.close(); };
  const box = (p) => p.locator("#message");
  const cmd = async (p, text) => { await box(p).fill(text); await p.keyboard.press("Escape"); await p.keyboard.press("Enter"); await p.waitForTimeout(350); };
  const wide = { quiet: 1, ui: { sidebar: true, panel: true, tab: "diff", width: 600 } };
  const card = (p) => p.locator('[data-task="t2"] .card');
  const head = (p) => card(p).evaluate((e) => e.innerText.split("\n").filter(Boolean));
  const foot = (p) => p.locator("footer").innerText().catch(() => "");
  const white = (p, at = "body") => p.locator(`${at} button.primary`).evaluateAll((a) => a.filter((e) => e.checkVisibility() && !e.disabled).map((e) => e.innerText));
  const row = (p) => p.locator("aside .task").filter({ hasText: "potongan harga" }).allInnerTexts();
  const sent = (p) => p.evaluate(() => (window.__sent || []).map((a) => [a.replyTo, a.goal.slice(0, 40)]));
  const rect = (l) => l.evaluate((e) => { const b = e.getBoundingClientRect(); return [b.left, b.top, b.right, b.bottom].map(Math.round); });
  const gaps = (p) => p.evaluate(() => { window.__gaps = []; let last = performance.now(); const f = () => { const t = performance.now(); window.__gaps.push(Math.round(t - last)); last = t; requestAnimationFrame(f); }; requestAnimationFrame(f); });
  const worst = (p) => p.evaluate(() => { const g = window.__gaps.filter((x) => x > 50); window.__gaps = []; return g; });
  const colors = (p) => p.locator("[data-slot] [data-line] span[style]").count();
  const key = async (p, k, n = 500) => { await p.keyboard.press(k); await p.waitForTimeout(n); };
  const tall = (p) => p.evaluate(() => { const v = document.querySelector(".transcript").closest(".ui-scroll-view"); return [v.scrollHeight, Math.round(v.scrollHeight / v.clientHeight), v.querySelectorAll(".old").length, v.querySelectorAll("[data-task]").length, [...v.querySelectorAll(".day")].map((e) => e.innerText)]; });
  const d = (p) => p.locator("[data-dialog]");

  // How far the end of the conversation is below what is in sight, in every painted frame after `act`.
  const watch = async (p, act, ms = 1600) => { await p.evaluate(() => { window.__path = []; window.__go = true; const f = () => { if (!window.__go) return; const t = document.querySelector(".transcript"); const v = t?.closest(".ui-scroll-view"); if (v && v.querySelector("[data-task]")) window.__path.push(Math.round(v.scrollHeight - v.scrollTop - v.clientHeight)); requestAnimationFrame(f); }; requestAnimationFrame(f); }); await act(); await p.waitForTimeout(ms); return p.evaluate(() => { window.__go = false; const a = window.__path; return { akhir: a.at(-1), terjauh: Math.max(...a), gambarMeleset: a.filter((x) => x > 40).length }; }); };
  // Answers that grow after they are drawn, as pictures and the colors of code do.
  const late = (p) => p.evaluate(() => setTimeout(() => { const s = document.createElement("style"); s.textContent = ".final{padding-bottom:90px}"; document.head.append(s); }, 700));
  const upward = async (p) => { await p.locator(".transcript").hover(); for (let i = 0; i < 6; i++) await p.mouse.wheel(0, -700); await p.waitForTimeout(400); };
  const folder = (p, name) => p.locator("aside .pname").filter({ hasText: name });
  for (const [n, scene] of [["90-biasa", { quiet: 1 }], ["90-panjang", { quiet: 1, long: 1 }], ["90-lipat", { quiet: 1, long: 1, days: 1 }], ["90-jalan", {}]]) await run(n, scene, undefined, async (p) => {
    const r = {}; const start = await browser.newPage({ viewport: { width: 1280, height: 800 } });
    await start.addInitScript(`window.__SCENE__ = ${JSON.stringify(scene)};\n${mock}`); await start.goto(url); r.bukaAplikasi = await watch(start, () => late(start), 2500); await start.close();
    r.folderLain = await watch(p, async () => { await folder(p, "gudang").click(); await p.waitForTimeout(500); await late(p); await folder(p, "toko-online").click(); }); await shot(p, n + "-folder");
    await upward(p); r.folderSama = await watch(p, () => folder(p, "toko-online").click()); await shot(p, n + "-sama");
    await tab(p); r.tabPercakapan = await watch(p, async () => { await late(p); await p.getByRole("tab", { name: "Percakapan" }).click(); }); await shot(p, n + "-tab");
    for (const [k, page] of [["dariTim", "Tim"], ["dariPemakaian", "Pemakaian"], ["dariPengaturan", "Pengaturan"]]) { await p.locator("nav button", { hasText: page }).click(); await p.waitForTimeout(400); r[k] = await watch(p, async () => { await late(p); await folder(p, "toko-online").click(); }); }
    await upward(p); r.tugasTerbaru = await watch(p, () => p.locator("aside .task").filter({ hasText: scene.quiet ? "tes checkout" : "tombol bayar" }).first().click()); await shot(p, n + "-terbaru");
    r.tugasLama = await watch(p, () => p.locator("aside .task").filter({ hasText: "potongan harga" }).first().click()); await shot(p, n + "-lama");
    const top = () => p.evaluate(() => { const e = document.querySelector(".focused"); const v = e.closest(".ui-scroll-view"); return Math.round(e.getBoundingClientRect().top - v.getBoundingClientRect().top); }); r.tugasLamaDiAtas = await top();
    await folder(p, "toko-online").click(); await p.waitForTimeout(400); const det = p.locator('[data-task="t3"]'); await det.hover(); const before = await det.evaluate((e) => e.getBoundingClientRect().top); await det.locator("button.quiet").first().click(); await p.waitForTimeout(700); r.rincianBergeser = Math.round((await det.evaluate((e) => e.getBoundingClientRect().top)) - before);
    return r; });
  const D9 = undefined;
  for (const [n, g, size] of [["91-milik-lain", "not_trusted"], ["91-kecil", "not_trusted", [760, 520]], ["91-branch", { state: "empty_branch", branch: "coba" }], ["91-lain", { state: "other", why: "fatal: bad config line 3 in file .git/config" }]]) await run(n, { quiet: 1, git: g }, size, async (p) => { await shot(p, n); const l = p.locator(".git"); const r = [await l.allInnerTexts()]; if (!r[0].length || typeof g !== "string") return r; await l.locator("button").click(); await p.waitForTimeout(400); await shot(p, n + "-tanya"); r.push(await d(p).innerText(), await p.evaluate(() => window.__trusted ?? 0)); await d(p).locator("button.primary").click(); await p.waitForTimeout(900); r.push(await l.count(), await p.evaluate(() => [window.__trusted, document.activeElement.id])); return r; });
  await run("92-belum", { quiet: 1, applied: 1, yesterday: 1, many: 1 }, D9, async (p) => { await shot(p, "92-belum"); const r = [await p.locator(".old").allInnerTexts(), await p.locator("aside .task").allInnerTexts(), await foot(p)]; const b = p.locator("footer .save"); if (!(await b.count())) return r; await b.click(); await p.waitForTimeout(1600); await shot(p, "92-simpan"); r.push(await d(p).innerText()); await d(p).locator(".ui-checkbox").nth(1).click(); await p.waitForTimeout(200); await d(p).locator("button.primary").click(); await p.waitForTimeout(500); await shot(p, "92-jalan"); await p.waitForTimeout(3500); await shot(p, "92-sesudah"); r.push(await d(p).count(), await p.evaluate(() => window.__commits), await foot(p)); return r; });
  await run("92-ditolak", { quiet: 1, applied: 1, many: 1, badhook: 1 }, [760, 520], async (p) => { const b = p.locator("footer .save"); if (!(await b.count())) return 0; await b.click(); await p.waitForTimeout(1600); await d(p).locator("button.primary").click(); await p.waitForTimeout(1200); await shot(p, "92-ditolak"); return [await d(p).innerText(), await p.evaluate(() => window.__commits.length)]; });
  for (const [n, size] of [["93-log", undefined], ["93-kecil", [760, 520]]]) await run(n, { quiet: 1, log: 1 }, size, async (p) => { const b = p.locator('[data-task="t1"] .bubble').first(); await b.evaluate((e) => e.scrollIntoView({ block: "start" })); await p.waitForTimeout(300); await shot(p, n); const h = () => b.evaluate((e) => Math.round(e.getBoundingClientRect().height)); const r = [await h()]; const m = b.locator("button"); if (!(await m.count())) return r; r.push(await m.innerText()); await m.click(); await p.waitForTimeout(500); r.push(await h(), await m.innerText()); return r; });
  await run("94-urung", { quiet: 1, undone: 1 }, D9, async (p) => { await card(p).scrollIntoViewIfNeeded(); await p.waitForTimeout(300); await shot(p, "94-urung"); return [await head(p), await white(p, '[data-task="t2"]')]; });
  await run("95-sebab", { quiet: 1, kinds: [["worker_error", "The model gpt-6-codex-max does not exist or you do not have access to it."], ["worker_exit", "codex exited with code 3: stream disconnected before completion"], ["auth_missing", "OPENROUTER_API_KEY is not set for this login mode"], ["internal", Array.from({ length: 9 }, (_, i) => `baris ${i + 1} dari pesan yang panjang`).join("\n")]] }, [1280, 900], async (p) => { await shot(p, "95-sebab"); return p.locator("[data-task] .task").allInnerTexts(); });
  await run("96-cari", { quiet: 1, long: 1, days: 1, log: 1 }, D9, async (p) => { await box(p).focus(); await key(p, "Control+f", 400); const f = p.locator(".find"); if (!(await f.count())) { await shot(p, "96-cari"); return 0; } await p.keyboard.type("diskon"); await p.waitForTimeout(900); await shot(p, "96-cari"); const at = () => p.evaluate(() => [document.querySelector(".find .count").innerText, ...["found", "found-now"].map((k) => CSS.highlights.get(k)?.size ?? 0), document.activeElement.tagName, (() => { const x = [...(CSS.highlights.get("found-now") ?? [])][0]; if (!x) return null; const b = x.getBoundingClientRect(), v = document.querySelector(".transcript").closest(".ui-scroll-view").getBoundingClientRect(); return b.top >= v.top && b.bottom <= v.bottom; })()]); const r = [await at()]; for (let i = 0; i < 3; i++) { await key(p, "Enter", 500); r.push(await at()); } await shot(p, "96-berikut"); await key(p, "Shift+Enter", 500); r.push(await at()); await key(p, "Control+f", 200); await p.keyboard.type("nomor 40:"); await p.waitForTimeout(900); await shot(p, "96-lama"); r.push(await at()); await key(p, "Control+f", 200); await p.keyboard.type("modul 118 dari"); await p.waitForTimeout(900); await shot(p, "96-log"); r.push(await at()); await key(p, "Control+f", 200); await p.keyboard.type("tidakada"); await p.waitForTimeout(700); r.push(await at()); await key(p, "Escape", 300); r.push(await f.count(), await p.evaluate(() => [document.activeElement.id, CSS.highlights.size])); return r; });
  await run("96-kecil", { quiet: 1 }, [760, 520], async (p) => { await key(p, "Control+f", 300); await p.keyboard.type("tes"); await p.waitForTimeout(700); await shot(p, "96-kecil"); await key(p, "Escape", 200); await p.locator("nav button", { hasText: "Pemakaian" }).click(); await key(p, "Control+f", 400); return [await d(p).count()]; });
  await run("97-atas", { quiet: 1 }, D9, async (p) => { await shot(p, "97-atas"); const r = [await p.locator("header button").evaluateAll((a) => a.map((e) => e.getAttribute("aria-label") || e.innerText)), await p.locator("nav button").allInnerTexts()]; await key(p, "Control+k", 300); await p.keyboard.type("verif"); await p.waitForTimeout(300); await shot(p, "97-lompat"); await key(p, "Enter", 500); await shot(p, "97-verifikasi"); r.push(await p.locator(".verification").count()); return r; });
  for (const [n, size, ui] of [["98-tentang", undefined], ["98-kecil", [760, 520]], ["98-sempit", undefined, { sidebar: true, panel: false, sidebarWidth: 220 }]]) await run(n, { quiet: 1, ...(ui ? { ui } : {}) }, size, async (p) => { const r = [await p.locator("nav").evaluate((e) => [e.offsetHeight, [...e.children].map((c) => [c.scrollWidth > c.clientWidth, c.innerText])])]; await p.locator("nav button", { hasText: "Pengaturan" }).click(); await p.waitForTimeout(500); const a = p.locator("[data-about]"); if (!(await a.count())) { await p.locator("nav button", { hasText: "Tentang" }).click(); await p.waitForTimeout(400); await shot(p, n); return r; } await a.evaluate((e) => e.scrollIntoView()); await p.waitForTimeout(300); await shot(p, n); return r; });
  await run("99-gagal-lama", { quiet: 1, yesterday: 1, oldfail: 1, unseen: ["o6"] }, D9, async (p) => { await p.waitForTimeout(500); await shot(p, "99-gagal-lama"); const r = [await tall(p), await p.locator(".old").allInnerTexts(), await p.locator(".problem").count()]; const o = p.locator(".old").filter({ hasText: "Server lokal" }).first(); if (await o.count()) { await o.click(); await p.waitForTimeout(500); await shot(p, "99-buka"); } return r; });
}
if (only && only.includes("audit8")) {
  const say = (name, x) => log.push(`audit8 ${name}: ${JSON.stringify(x)}`);
  const open = async (scene, [width, height] = [1280, 800]) => { const page = await browser.newPage({ viewport: { width, height } }); page.setDefaultTimeout(4000); page.on("pageerror", (e) => say("ERROR", e.message)); await page.addInitScript(`window.__SCENE__ = ${JSON.stringify(scene)};\n${mock}`); await page.goto(url); await page.waitForTimeout(1900); return page; };
  const shot = (p, name) => p.screenshot({ path: join(out, `${name}.png`) });
  const run = async (name, scene, size, f) => { const p = await open(scene, size); try { say(name, await f(p)); } catch (e) { say(`${name} FAILED`, String(e).slice(0, 400)); await shot(p, `${name}-gagal`); } await p.close(); };
  const box = (p) => p.locator("#message");
  const cmd = async (p, text) => { await box(p).fill(text); await p.keyboard.press("Escape"); await p.keyboard.press("Enter"); await p.waitForTimeout(350); };
  const wide = { quiet: 1, ui: { sidebar: true, panel: true, tab: "diff", width: 600 } };
  const card = (p) => p.locator('[data-task="t2"] .card');
  const head = (p) => card(p).evaluate((e) => e.innerText.split("\n").filter(Boolean));
  const foot = (p) => p.locator("footer").innerText().catch(() => "");
  const white = (p, at = "body") => p.locator(`${at} button.primary`).evaluateAll((a) => a.filter((e) => e.checkVisibility() && !e.disabled).map((e) => e.innerText));
  const row = (p) => p.locator("aside .task").filter({ hasText: "potongan harga" }).allInnerTexts();
  const sent = (p) => p.evaluate(() => (window.__sent || []).map((a) => [a.replyTo, a.goal.slice(0, 40)]));
  const rect = (l) => l.evaluate((e) => { const b = e.getBoundingClientRect(); return [b.left, b.top, b.right, b.bottom].map(Math.round); });
  const gaps = (p) => p.evaluate(() => { window.__gaps = []; let last = performance.now(); const f = () => { const t = performance.now(); window.__gaps.push(Math.round(t - last)); last = t; requestAnimationFrame(f); }; requestAnimationFrame(f); });
  const worst = (p) => p.evaluate(() => { const g = window.__gaps.filter((x) => x > 50); window.__gaps = []; return g; });
  const colors = (p) => p.locator("[data-slot] [data-line] span[style]").count();
  const key = async (p, k, n = 500) => { await p.keyboard.press(k); await p.waitForTimeout(n); };
  const tall = (p) => p.evaluate(() => { const v = document.querySelector(".transcript").closest(".ui-scroll-view"); return [v.scrollHeight, Math.round(v.scrollHeight / v.clientHeight), v.querySelectorAll(".old").length, v.querySelectorAll("[data-task]").length, [...v.querySelectorAll(".day")].map((e) => e.innerText)]; });
  const d = (p) => p.locator("[data-dialog]");
  const save = (p) => card(p).getByRole("button", { name: "Simpan ke Git" });
  for (const [n, size, o] of [["89-simpan", undefined, {}], ["89-kecil", [760, 520], { mixed: 1 }], ["89-campur", undefined, { mixed: 1 }], ["89-ditolak", undefined, { badhook: 1 }], ["89-merge", undefined, { badcommit: 1 }]]) await run(n, { quiet: 1, applied: 1, ...o }, size, async (p) => {
    await card(p).scrollIntoViewIfNeeded(); await p.waitForTimeout(300); await shot(p, n + "-kartu"); const r = [await head(p)]; if (!(await save(p).count())) return r;
    await save(p).click(); await p.waitForTimeout(600); await shot(p, n); r.push(await d(p).innerText(), await p.evaluate(() => [document.activeElement.tagName, document.activeElement.value])); if (o.badcommit) return r;
    await p.keyboard.press("Control+Enter"); await p.waitForTimeout(250); r.push(await d(p).locator("button.primary").innerText()); await p.waitForTimeout(1000); await shot(p, n + "-sesudah"); r.push(await d(p).count(), o.badhook ? await d(p).locator("[role=alert]").innerText() : await head(p), await p.evaluate(() => window.__commits)); if (o.badhook || o.mixed) return r;
    await card(p).getByRole("button", { name: "Urungkan" }).click(); await p.waitForTimeout(900); await shot(p, n + "-urung"); r.push(await head(p)); await save(p).click(); await p.waitForTimeout(500); await d(p).getByRole("button", { name: "Simpan" }).click(); await p.waitForTimeout(1200); r.push(await head(p), await p.evaluate(() => window.__commits)); return r; });
  for (const [n, size] of [["87-lama", undefined], ["87-kecil", [760, 520]]]) await run(n, { quiet: 1, long: 1, days: 1 }, size, async (p) => { await p.waitForTimeout(2000); if (await p.locator(".day").count()) await p.locator(".day").last().evaluate((e) => e.scrollIntoView({ block: "center" })); else await p.evaluate(() => { const v = document.querySelector(".transcript").closest(".ui-scroll-view"); v.scrollTop = v.scrollHeight * 0.6; }); await p.waitForTimeout(500); await shot(p, n); if (await p.locator(".old").count()) { await p.locator(".old").last().click(); await p.waitForTimeout(400); await shot(p, n + "-buka"); } return true; });
  const gone = async (p, act) => { await p.evaluate(() => { window.__now = Date.now; dispatchEvent(new Event("blur")); }); await act(); await p.evaluate(() => { const n = window.__now; Date.now = () => n() + 120000; dispatchEvent(new Event("focus")); }); await p.waitForTimeout(400); };
  const back = (p) => p.locator(".answer.back").allInnerTexts();
  await run("88-kembali", { queue: 1 }, undefined, async (p) => {
    const end = (i, status) => p.evaluate(([i, status]) => { const t = window.__live[i]; window.__emitTask({ ...t, phase: "done", result: { task_id: t.task_id, cli: t.cli, model: t.model, auth_mode: t.auth, status, error: status === "ok" ? null : { kind: "worker_exit", message: "contoh" }, summary: "", final_text: "Contoh jawaban.", files_changed: [], warnings: [], usage: {}, duration_ms: 1000, total_cost_usd: null, write: i ? null : { apply_mode: "manual", state: "pending", held: "manual_mode", scope: [], base: "a", repo_root: t.project, prefix: "", files: [{ path: "src/checkout/TombolBayar.svelte", change: "modified", in_scope: true, additions: 4, deletions: 1 }], accept: null, setup: null, updated_at: null, note: null } } }); }, [i, status]);
    await gone(p, async () => {}); const r = [await back(p)];
    await gone(p, async () => { await end(0, "ok"); await end(1, "ok"); await end(2, "failed"); }); r.push(await back(p)); await shot(p, "88-kembali"); if (!r[1].length) return r;
    await p.locator(".answer.back button").first().click(); await p.waitForTimeout(900); await shot(p, "88-buka"); r.push(await back(p), await p.evaluate(() => document.querySelector(".focused")?.dataset.task)); return r; });
}
if (!only || only.includes("audit5")) {
  const say = (name, x) => log.push(`audit5 ${name}: ${JSON.stringify(x)}`);
  const open = async (scene, [width, height] = [1280, 800]) => { const page = await browser.newPage({ viewport: { width, height } }); page.setDefaultTimeout(4000); page.on("pageerror", (e) => say("ERROR", e.message)); await page.addInitScript(`window.__SCENE__ = ${JSON.stringify(scene)};\n${mock}`); await page.goto(url); await page.waitForTimeout(1900); return page; };
  const shot = (p, name) => p.screenshot({ path: join(out, `${name}.png`) });
  const run = async (name, scene, size, f) => { const p = await open(scene, size); try { say(name, await f(p)); } catch (e) { say(`${name} FAILED`, String(e).slice(0, 400)); await shot(p, `${name}-gagal`); } await p.close(); };
  const box = (p) => p.locator("#message");
  const cmd = async (p, text) => { await box(p).fill(text); await p.keyboard.press("Escape"); await p.keyboard.press("Enter"); await p.waitForTimeout(350); };
  const wide = { quiet: 1, ui: { sidebar: true, panel: true, tab: "diff", width: 600 } };
  const card = (p) => p.locator('[data-task="t2"] .card');
  const head = (p) => card(p).evaluate((e) => e.innerText.split("\n").filter(Boolean));
  const foot = (p) => p.locator("footer").innerText().catch(() => "");
  const white = (p, at = "body") => p.locator(`${at} button.primary`).evaluateAll((a) => a.filter((e) => e.checkVisibility() && !e.disabled).map((e) => e.innerText));
  const row = (p) => p.locator("aside .task").filter({ hasText: "potongan harga" }).allInnerTexts();
  const sent = (p) => p.evaluate(() => (window.__sent || []).map((a) => [a.replyTo, a.goal.slice(0, 40)]));
  await run("71-git", { quiet: 1, git: "no_repo", mode: "auto" }, undefined, async (p) => { await shot(p, "71-git"); const r = [await p.locator(".git").allInnerTexts()]; await box(p).fill("@penulis rapikan halaman profil"); await p.keyboard.press("Enter"); await p.waitForTimeout(300); r.push(await sent(p), await p.evaluate(() => document.activeElement.innerText)); if (!r[0].length) return r; await p.keyboard.press("Enter"); await p.waitForTimeout(400); await shot(p, "71-git-tanya"); r.push(await p.locator("[data-dialog]").innerText(), await p.evaluate(() => window.__prepared ?? null)); await p.locator("[data-dialog] button.primary").click(); await p.waitForTimeout(300); r.push(await p.locator(".git").innerText()); await p.waitForTimeout(1200); await shot(p, "71-git-siap"); r.push(await p.locator(".git").count(), await p.locator(".answer").innerText(), await box(p).inputValue(), await p.evaluate(() => document.activeElement.id)); await p.keyboard.press("Enter"); await p.waitForTimeout(400); r.push(await sent(p)); return r; });
  await run("71-gagal", { quiet: 1, git: "no_commit", gitfails: 1 }, [760, 520], async (p) => { await shot(p, "71-kecil"); if (!(await p.locator(".git").count())) return 0; await p.locator(".git button").click(); await p.waitForTimeout(300); await shot(p, "71-kecil-tanya"); await p.locator("[data-dialog] button.primary").click(); await p.waitForTimeout(1300); await shot(p, "71-gagal"); return [await p.locator(".answer").innerText(), await p.locator(".git").innerText()]; });
  await run("71-tanpa", { quiet: 1, git: "no_git" }, undefined, async (p) => { await shot(p, "71-tanpa"); if (!(await p.locator(".git").count())) return 0; await p.locator(".git button").click(); await p.waitForTimeout(400); return [await p.locator(".git").innerText(), await p.locator(".ui-address").innerText()]; });
  await run("72-baca", { quiet: 1, mode: "read_only", git: "no_repo" }, undefined, async (p) => { await box(p).fill("@penulis rapikan halaman profil"); await p.waitForTimeout(300); const r = [await p.locator(".composer .small").allInnerTexts()]; await shot(p, "72-baca"); await p.keyboard.press("Enter"); await p.waitForTimeout(400); await shot(p, "72-baca-enter"); r.push(await p.locator("[data-dialog]").allInnerTexts(), await sent(p), await p.evaluate(() => document.activeElement.innerText), await p.locator(".git").count()); if (await p.locator("[data-dialog]").count()) return r; await p.keyboard.press("Enter"); await p.waitForTimeout(500); await shot(p, "72-ganti"); r.push(await p.locator(".choices").innerText(), await box(p).inputValue(), await p.evaluate(() => document.activeElement.id), await p.locator(".composer .small").allInnerTexts(), await p.locator(".git").count()); await box(p).fill("@reviewer cek halaman profil"); await p.waitForTimeout(200); r.push(await p.locator(".composer .small").allInnerTexts()); return r; });
  await run("73-otomatis", { quiet: 1, mode: "auto" }, undefined, async (p) => { await box(p).fill("@penulis rapikan halaman profil"); await p.waitForTimeout(300); const r = [await p.locator(".composer .small").allInnerTexts()]; await p.keyboard.press("Enter"); await p.waitForTimeout(500); await shot(p, "73-otomatis"); r.push(await p.locator("[data-dialog]").allInnerTexts(), await sent(p)); await p.keyboard.press("Escape"); await box(p).fill("@penulis rapikan @My File.txt"); await p.keyboard.press("Enter"); await p.waitForTimeout(300); r.push(await p.locator("[data-dialog] h2").allInnerTexts()); return r; });
  const rect = (l) => l.evaluate((e) => { const b = e.getBoundingClientRect(); return [b.left, b.top, b.right, b.bottom].map(Math.round); });
  for (const [n, size] of [["74-login", undefined], ["74-kecil", [760, 520]]]) await run(n, { noteam: 1, login: 1 }, size, async (p) => { await shot(p, n); const b = p.locator(".agents").getByRole("button", { name: "Masuk", exact: true }); const r = [await p.locator(".agents").innerText(), await b.count()]; if (!r[1]) return r; await b.first().click(); await p.waitForTimeout(700); await shot(p, n + "-jalan"); r.push((await p.locator("[data-dialog]").innerText()).split("\n").filter(Boolean)); await p.keyboard.press("Escape"); await p.waitForTimeout(100); r.push(await p.locator("[data-dialog]").count()); await p.waitForTimeout(1900); await shot(p, n + "-selesai"); r.push((await p.locator("[data-dialog]").innerText()).split("\n").filter(Boolean), await p.evaluate(() => document.activeElement.innerText)); await p.keyboard.press("Enter"); await p.waitForTimeout(400); r.push(await p.locator("[data-dialog]").count(), await b.count(), await p.evaluate(() => window.__calls.filter(([c]) => /program_open|install_open|terminal_open/.test(c)).map(([c, a]) => [c, a.cli, a.login]))); return r; });
  await run("74-batal", { noteam: 1, login: 1, badlogin: 1 }, undefined, async (p) => { const b = p.locator(".agents").getByRole("button", { name: "Masuk", exact: true }); if (!(await b.count())) return 0; await b.first().click(); await p.waitForTimeout(400); await p.locator("[data-dialog]").getByRole("button", { name: "Hentikan" }).click(); await p.waitForTimeout(300); const r = [(await p.locator("[data-dialog]").innerText()).split("\n").filter(Boolean)]; await p.locator("[data-dialog] button.primary").click(); await p.waitForTimeout(2600); r.push((await p.locator("[data-dialog]").innerText()).split("\n").filter(Boolean)); return r; });
  await run("75-alasan", { quiet: 1, kinds: [["worker_exit", "codex exited with code 3: stream disconnected before completion"], ["empty_output", "the worker exited without a final answer"], ["orphaned", "the process that owned the task died before the task ended"], ["tos_denied", "claude with subscription is not allowed for workers"], ["io", "cannot write events.jsonl: There is not enough space on the disk. (os error 112)"]] }, [1280, 900], async (p) => { await shot(p, "75-alasan"); return p.locator(".problem").evaluateAll((a) => a.map((e) => e.innerText)); });
  const gaps = (p) => p.evaluate(() => { window.__gaps = []; let last = performance.now(); const f = () => { const t = performance.now(); window.__gaps.push(Math.round(t - last)); last = t; requestAnimationFrame(f); }; requestAnimationFrame(f); });
  const worst = (p) => p.evaluate(() => { const g = window.__gaps.filter((x) => x > 50); window.__gaps = []; return g; });
  const colors = (p) => p.locator("[data-slot] [data-line] span[style]").count();
  for (const [n, big] of [["76-besar", 1], ["76-kecil", 0]]) await run(n, { quiet: 1, big }, [1440, 860], async (p) => { await gaps(p); await p.waitForTimeout(300); await worst(p); await card(p).getByRole("button", { name: "Buka diff" }).click(); await p.locator("[data-slot] [data-line]").first().waitFor({ timeout: 8000 }); await shot(p, n + "-awal"); const r = { warnaAwal: await colors(p) }; await p.waitForTimeout(3000); r.jeda = await worst(p); r.warna = await colors(p); await shot(p, n); const view = p.locator('[role=region][aria-label="Diff"]'); await view.hover(); for (let i = 0; i < 12; i++) { await p.mouse.wheel(0, 900); await p.waitForTimeout(120); } await p.waitForTimeout(600); r.gulir = await worst(p); await shot(p, n + "-gulir"); r.warnaGulir = await colors(p); await p.keyboard.press("Control+j"); await p.waitForTimeout(300); await worst(p); await p.keyboard.press("Control+j"); await p.waitForTimeout(1500); r.lagi = await worst(p); r.salah = await p.evaluate(() => window.__errors ?? null); return r; });
  await run("77-pilih", { quiet: 1, big: 1 }, undefined, async (p) => { await card(p).getByRole("button", { name: "Pilih file" }).click(); await p.waitForTimeout(400); await card(p).evaluate((e) => e.scrollIntoView({ block: "start" })); await p.waitForTimeout(400); await shot(p, "77-pilih"); const at = async () => [await rect(card(p).locator(".actions button").first()), await rect(p.locator(".inputwrap"))]; const r = [await at()]; await card(p).locator(".tree .ui-checkbox").nth(1).click(); await p.waitForTimeout(200); r.push(await card(p).locator(".actions button").first().innerText()); await card(p).evaluate((e) => e.scrollIntoView({ block: "end" })); await p.waitForTimeout(300); await shot(p, "77-bawah"); r.push(await at()); return r; });
  for (const [n, size, scene] of [["78-f8", [760, 520], {}], ["78-izin", [760, 520], { ask: 1 }], ["78-biasa", [1280, 800], {}]]) await run(n, { quiet: scene.ask ? 0 : 1, ...scene }, size, async (p) => { if (scene.ask) { await p.evaluate(() => window.__feed()); await p.waitForTimeout(300); } await p.locator('[data-task="t1"]').evaluate((e) => e.scrollIntoView()); await p.waitForTimeout(300); await box(p).focus(); await p.keyboard.press("F8"); await p.waitForTimeout(1000); await shot(p, n); const b = p.locator(".focused [data-answer] button"); return [await p.evaluate(() => document.querySelector(".focused")?.dataset.task), await rect(b.first()), await rect(b.last()), await rect(p.locator(".inputwrap"))]; });
  for (const [n, size] of [["79-panah", [1280, 800]], ["79-panah-kecil", [760, 520]], ["79-panah-lebar", [1600, 900]]]) await run(n, { quiet: 1 }, size, async (p) => { const el = p.locator('[data-task="t2"] .actions'); await el.evaluate((e) => e.scrollIntoView({ block: "end" })); await p.waitForTimeout(200); await p.mouse.move(size[0] / 2 + 100, 200); await p.mouse.wheel(0, 30); await p.waitForTimeout(400); await shot(p, n); const a = await rect(p.locator(".newest button")); return [a, await rect(p.locator(".composer")), await p.evaluate(([l, t, r, b]) => [...document.querySelectorAll(".transcript button")].filter((e) => { const x = e.getBoundingClientRect(); return x.width && x.left < r && x.right > l && x.top < b && x.bottom > t; }).map((e) => e.innerText), a)]; });
  await run("80-angka", { ask: 1 }, undefined, async (p) => { await p.evaluate(() => window.__feed()); await p.waitForTimeout(500); const r = [await foot(p), await p.evaluate(() => [window.__overlay, (window.__badges || []).map((b) => b.slice(0, 2))])]; if (!r[1][0]) return r; await p.evaluate(() => { document.body.innerHTML = ""; document.body.style.background = "#444"; for (const [w, h, d] of window.__badges.slice(-1)) { const c = document.createElement("canvas"); c.width = w; c.height = h; c.getContext("2d").putImageData(new ImageData(new Uint8ClampedArray(d), w, h), 0, 0); c.style.cssText = "width:" + w * 10 + "px;image-rendering:pixelated;margin:20px"; document.body.append(c); } }); await shot(p, "80-angka"); return r; });
}
if (!only || only.includes("audit4")) {
  const say = (name, x) => log.push(`audit4 ${name}: ${JSON.stringify(x)}`);
  const open = async (scene, [width, height] = [1280, 800]) => { const page = await browser.newPage({ viewport: { width, height } }); page.setDefaultTimeout(4000); page.on("pageerror", (e) => say("ERROR", e.message)); await page.addInitScript(`window.__SCENE__ = ${JSON.stringify(scene)};\n${mock}`); await page.goto(url); await page.waitForTimeout(1900); return page; };
  const shot = (p, name) => p.screenshot({ path: join(out, `${name}.png`) });
  const run = async (name, scene, size, f) => { const p = await open(scene, size); try { say(name, await f(p)); } catch (e) { say(`${name} FAILED`, String(e).slice(0, 400)); await shot(p, `${name}-gagal`); } await p.close(); };
  const box = (p) => p.locator("#message");
  const cmd = async (p, text) => { await box(p).fill(text); await p.keyboard.press("Escape"); await p.keyboard.press("Enter"); await p.waitForTimeout(350); };
  const wide = { quiet: 1, ui: { sidebar: true, panel: true, tab: "diff", width: 600 } };
  const card = (p) => p.locator('[data-task="t2"] .card');
  const head = (p) => card(p).evaluate((e) => e.innerText.split("\n").filter(Boolean));
  const foot = (p) => p.locator("footer").innerText().catch(() => "");
  const white = (p, at = "body") => p.locator(`${at} button.primary`).evaluateAll((a) => a.filter((e) => e.checkVisibility() && !e.disabled).map((e) => e.innerText));
  const row = (p) => p.locator("aside .task").filter({ hasText: "potongan harga" }).allInnerTexts();
  const sent = (p) => p.evaluate(() => (window.__sent || []).map((a) => [a.replyTo, a.goal.slice(0, 40)]));
  await run("51-perbaiki", { quiet: 1, badcheck: 1 }, undefined, async (p) => {
    const r = { awal: [await head(p), await foot(p)] };
    const fix = card(p).getByRole("button", { name: "Minta diperbaiki" }); await fix.dblclick(); await p.waitForTimeout(700); await p.evaluate(() => window.__run()); await p.waitForTimeout(400);
    await card(p).scrollIntoViewIfNeeded(); await p.waitForTimeout(300); await shot(p, "51-perbaiki"); r.sent = await sent(p); r.selama = [await head(p), await foot(p), await white(p, '[data-task="t2"]'), await row(p)];
    await box(p).focus(); await p.keyboard.press("F8"); await p.waitForTimeout(600); r.f8 = await p.evaluate(() => document.querySelector(".block.focused")?.dataset.task ?? null);
    await p.evaluate(() => window.__end("failed")); await p.waitForTimeout(500); await card(p).scrollIntoViewIfNeeded(); await p.waitForTimeout(300); await shot(p, "51-gagal-lagi"); r.gagal = [await head(p), await foot(p), await white(p, '[data-task="t2"]')];
    return r; });
  await run("51-sesuaikan", { quiet: 1, clash: 1 }, undefined, async (p) => { await card(p).getByRole("button", { name: /menyesuaikan/ }).dblclick(); await p.waitForTimeout(500); await p.evaluate(() => window.__run()); await p.waitForTimeout(300); const r = [await sent(p), await head(p)]; await p.evaluate(() => window.__end("cancelled")); await p.waitForTimeout(400); r.push(await head(p)); return r; });
  await run("52-jawaban", { quiet: 1 }, undefined, async (p) => { await cmd(p, "/bantuan"); await cmd(p, "/batas"); await p.evaluate(() => window.__emit("tauri://drag-drop", { paths: ["D:\\Proyek\\toko-online\\.env"] })); await p.waitForTimeout(500); await shot(p, "52-env"); const say = () => p.locator(".note, .answer").allInnerTexts(); const r = [(await say()).map((x) => x.slice(0, 60))]; await box(p).fill("@penulis rapikan halaman profil"); await p.waitForTimeout(300); r.push((await say()).length); await box(p).fill(""); await cmd(p, "/bantuan"); await shot(p, "52-bantuan"); r.push((await say()).length); await box(p).fill("@reviewer cek halaman profil"); await p.waitForTimeout(200); r.push((await say()).length); await p.keyboard.press("Enter"); await p.waitForTimeout(700); await shot(p, "52-tugas"); r.push((await say()).length); await cmd(p, "/batas"); const x = p.locator(".answer button"); if (await x.count()) { await x.click(); await p.waitForTimeout(200); r.push((await say()).length, await p.evaluate(() => document.activeElement.id)); } return r; });
  await run("53-komentar", wide, [1440, 860], async (p) => { await note(p, 1, 40, "Namanya kurang jelas"); await p.keyboard.press("Enter"); await p.waitForTimeout(300); await shot(p, "53-panel"); const r = { putih: await white(p) }; await p.keyboard.press("Control+j"); await p.waitForTimeout(500); await card(p).scrollIntoViewIfNeeded(); await p.waitForTimeout(200); await shot(p, "53-kartu"); r.kartu = [await head(p), await white(p, '[data-task="t2"]')]; const u = card(p).getByRole("button", { name: /belum dikirim/ }); if (!(await u.count())) return r; await u.click(); await p.waitForTimeout(700); r.terbuka = await p.locator("div.send").innerText(); await note(p, 2, 2, "Lebih singkat"); await p.keyboard.press("Control+Enter"); await p.waitForTimeout(700); await p.evaluate(() => window.__run()); await p.waitForTimeout(300); await shot(p, "53-terkirim"); r.sent = await p.evaluate(() => window.__sent.map((a) => [a.replyTo, a.goal])); r.sesudah = [await head(p), await p.locator("div.send").count(), await p.locator("[data-changes]").innerText(), await p.locator(".head .about").first().innerText()]; return r; });
  await run("54-judul", { quiet: 1, badcheck: 1 }, undefined, async (p) => { await card(p).getByRole("button", { name: "Minta diperbaiki" }).click(); await p.waitForTimeout(500); await p.evaluate(() => window.__run()); await p.waitForTimeout(400); await shot(p, "54-judul"); const list = () => p.locator("aside .task .goal").allInnerTexts(); const r = [await list()]; await p.locator("aside .task").first().click({ button: "right" }); await p.waitForTimeout(300); await shot(p, "54-menu"); r.push(await p.locator("[role=menuitem]").allInnerTexts()); const n = p.locator("[role=menuitem]", { hasText: "Ganti nama" }); if (!(await n.count())) return r; await n.click(); await p.waitForTimeout(400); await shot(p, "54-ganti"); r.push(await p.evaluate(() => [document.activeElement.tagName, document.activeElement.value, getSelection().toString().length > 0])); await p.keyboard.type("Diskon sekali saja"); await p.keyboard.press("Enter"); await p.waitForTimeout(400); r.push(await list()); await p.locator("aside .task").last().focus(); await p.keyboard.press("F2"); await p.waitForTimeout(300); r.push(await p.locator("[role=dialog]").count()); await p.keyboard.press("Escape"); await p.waitForTimeout(200); r.push(await p.locator("[role=dialog]").count()); return r; });
  await run("55-dobel", { ...wide, badcheck: 1 }, [1440, 860], async (p) => { await card(p).scrollIntoViewIfNeeded(); await p.waitForTimeout(400); await shot(p, "55-dobel"); const r = [await head(p), await white(p), Math.round((await card(p).boundingBox()).height)]; await box(p).focus(); await p.keyboard.press("F8"); await p.waitForTimeout(900); await p.keyboard.press("Tab"); r.push(await p.evaluate(() => document.activeElement.innerText)); await p.keyboard.press("Control+j"); await p.waitForTimeout(400); r.push((await head(p)).length); return r; });
  await run("56-setelan", { quiet: 1 }, undefined, async (p) => { await p.locator("h1 button, header button.name").first().click(); await p.waitForTimeout(500); await p.locator("#folder-limit").fill("0"); await p.locator("#folder-budget").fill("banyak"); await p.locator("#folder-rounds").fill("25"); await p.locator("#folder-check").focus(); await p.waitForTimeout(400); await p.locator("#folder-rounds").scrollIntoViewIfNeeded(); await shot(p, "56-setelan"); const alerts = () => p.locator("main [role=alert]").evaluateAll((a) => a.map((e) => [e.innerText, getComputedStyle(e).color])); const r = [await alerts(), await p.locator("main input[aria-invalid=true]").count()]; await p.locator("#folder-rounds").fill("1"); await p.locator("#folder-limit").fill("45"); await p.locator("#folder-check").focus(); await p.waitForTimeout(500); r.push(await alerts(), await p.locator("#folder-rounds").inputValue(), await p.locator("#folder-limit").inputValue()); await shot(p, "56-benar"); return r; });
  await run("57-pilih", { quiet: 1, big: 1 }, undefined, async (p) => { await card(p).getByRole("button", { name: "Pilih file" }).click(); await p.waitForTimeout(400); await card(p).evaluate((e) => e.scrollIntoView({ block: "start" })); await p.waitForTimeout(300); await shot(p, "57-pilih"); const r = [await card(p).locator(".ui-checkbox").count(), await card(p).locator(".actions button").first().innerText()]; const all = card(p).locator(".all .ui-checkbox"); if (!(await all.count())) return r; await all.click(); await p.waitForTimeout(200); r.push(await card(p).locator(".actions button").first().innerText()); await card(p).locator(".tree .ui-checkbox").first().click(); await p.waitForTimeout(200); await shot(p, "57-folder"); r.push(await card(p).locator(".actions button").first().innerText(), await all.getAttribute("data-state")); return r; });
  await run("58-warna", { colors: 1, quiet: 1 }, undefined, async (p) => { await p.keyboard.press("Control+Backquote"); await p.waitForTimeout(800); await p.getByRole("button", { name: /Claude Code/ }).first().click().catch(() => {}); await p.waitForTimeout(1500); await shot(p, "58-warna"); return p.locator(".xterm-rows span").evaluateAll((a) => [...new Set(a.filter((e) => e.innerText.trim()).map((e) => getComputedStyle(e).color))]); });
  await run("58-pasang", { badinstall: 1, bare: 1 }, undefined, async (p) => { await nav(/Program|Programs/)(p); await p.waitForTimeout(400); await p.locator("button.worker").nth(1).click(); await p.waitForTimeout(300); await p.getByRole("button", { name: "Pasang Codex" }).click(); await p.waitForTimeout(400); await p.locator("[role=dialog] button.primary").click(); await p.waitForTimeout(2500); await shot(p, "58-pasang"); return true; });
  await run("59-perintah", { quiet: 1 }, undefined, async (p) => { await box(p).fill("/"); await p.waitForTimeout(400); await shot(p, "59-perintah"); const rows = () => p.locator(".ui-suggestion").evaluateAll((a) => a.map((e) => [e.querySelector(".mono").innerText, Math.round(e.getBoundingClientRect().height)])); const r = [await rows()]; await box(p).fill("/pe"); await p.waitForTimeout(300); r.push(await rows()); await box(p).fill("/putaran 1"); await p.keyboard.press("Enter"); await p.waitForTimeout(400); r.push(await p.locator(".note, .answer").allInnerTexts()); await p.keyboard.press("Control+k"); await p.keyboard.type("putaran"); await p.waitForTimeout(400); r.push(await p.locator("[role=dialog] .ui-suggestion").allInnerTexts()); return r; });
  await run("60-besar", { quiet: 1, big: 1 }, [1440, 860], async (p) => { await p.evaluate(() => { window.__gaps = []; let last = performance.now(); const f = () => { const t = performance.now(); window.__gaps.push(t - last); if (t - last > 50) (window.__big ??= []).push(Math.round(t - last)); last = t; requestAnimationFrame(f); }; requestAnimationFrame(f); }); const worst = () => p.evaluate(() => { const m = Math.round(Math.max(...window.__gaps)); window.__gaps = []; return m; }); await p.waitForTimeout(300); await worst(); await card(p).getByRole("button", { name: "Buka diff" }).click(); await p.waitForTimeout(3500); const r = { ukuran: await p.evaluate(() => window.__patch), buka: await worst(), baris: await p.locator("[data-slot] [data-line]").count() }; await shot(p, "60-besar"); const view = p.locator('[role=region][aria-label="Diff"]'); await view.hover(); for (let i = 0; i < 12; i++) { await p.mouse.wheel(0, 900); await p.waitForTimeout(120); } await p.waitForTimeout(600); r.gulir = await worst(); r.jeda = await p.evaluate(() => window.__big); r.kosong = await view.evaluate((v) => { const b = v.getBoundingClientRect(); let empty = 0; for (let y = b.top + 20; y < b.bottom; y += 40) { let e = document.elementFromPoint(b.left + 200, y); while (e?.shadowRoot) { const n = e.shadowRoot.elementFromPoint(b.left + 200, y); if (!n || n === e) break; e = n; } if (!e?.closest?.("[data-line], [data-diffs-header], .file, [data-separator]")) empty++; } return empty; }); await shot(p, "60-gulir"); await p.keyboard.press("Control+j"); await p.waitForTimeout(400); await card(p).locator("button.more").click().catch(() => {}); await p.waitForTimeout(300); await card(p).getByRole("button", { name: /bagian37\.ts/ }).click(); await p.waitForTimeout(2500); r.file = await p.locator('[data-path="src/keranjang/bagian37.ts"]').evaluate((e) => Math.round(e.getBoundingClientRect().top - e.closest(".ui-scroll-view").getBoundingClientRect().top)); await shot(p, "60-file"); return r; });
  await run("60-kecil", { quiet: 1 }, [1440, 860], async (p) => { await p.evaluate(() => { window.__gaps = []; let last = performance.now(); const f = () => { const t = performance.now(); window.__gaps.push(Math.round(t - last)); last = t; requestAnimationFrame(f); }; requestAnimationFrame(f); }); await p.waitForTimeout(300); await card(p).getByRole("button", { name: "Buka diff" }).click(); await p.waitForTimeout(2500); return p.evaluate(() => window.__gaps.filter((g) => g > 50)); });
  await run("60-komentar", { ...wide, big: 1 }, [1440, 860], async (p) => { await p.waitForTimeout(1500); await note(p, 1, 5, "Ini juga di diff besar"); await p.keyboard.press("Enter"); await p.waitForTimeout(300); await shot(p, "60-komentar"); return p.locator(".comment").allInnerTexts(); });
  await run("61-dilihat", wide, [1440, 860], async (p) => { await shot(p, "61-dilihat-awal"); const s = p.locator("[data-slot] .mark .ui-checkbox"); if (!(await s.count())) return "tidak ada"; const tall = () => p.locator("[data-slot]").evaluateAll((a) => a.map((e) => Math.round(e.getBoundingClientRect().height))); const r = [await tall()]; await s.first().click(); await p.waitForTimeout(500); r.push(await tall()); await shot(p, "61-dilihat"); r.push(await p.evaluate(() => localStorage.getItem("mandor.seen")?.length)); await p.keyboard.press("Control+j"); await p.waitForTimeout(400); await p.keyboard.press("Control+j"); await p.waitForTimeout(1200); r.push(await tall()); await s.first().click(); await p.waitForTimeout(500); r.push(await tall()); return r; });
  await run("61-besar", { ...wide, big: 1 }, [1440, 860], async (p) => { await p.waitForTimeout(1500); const s = p.locator("[data-slot] .mark .ui-checkbox"); if (!(await s.count())) return "tidak ada"; await s.nth(0).click(); await p.waitForTimeout(300); await s.nth(1).click(); await p.waitForTimeout(600); await shot(p, "61-besar"); return p.locator("[data-slot]").evaluateAll((a) => a.slice(0, 4).map((e) => Math.round(e.getBoundingClientRect().height))); });
  await run("62-alamat", { quiet: 1, links: 1 }, undefined, async (p) => { await p.context().grantPermissions(["clipboard-read", "clipboard-write"]).catch(() => {}); await p.locator('[data-task="t1"]').scrollIntoViewIfNeeded(); await p.waitForTimeout(500); await shot(p, "62-jawaban"); const w = p.locator(".ui-web"); const r = { jumlah: await w.allInnerTexts() }; if (!(await w.count())) return r; await w.first().dblclick(); await p.waitForTimeout(300); r.dobel = await p.evaluate(() => window.__opened ?? null); await p.waitForTimeout(500); await shot(p, "62-alamat"); r.isi = await p.locator("[role=dialog]").innerText(); r.fokus = await p.evaluate(() => document.activeElement.innerText); await p.getByRole("button", { name: "Salin", exact: true }).click(); await p.waitForTimeout(200); r.salin = await p.evaluate(() => navigator.clipboard.readText()).catch(String); await p.getByRole("button", { name: "Buka di browser" }).click(); await p.waitForTimeout(300); r.dibuka = await p.evaluate(() => window.__opened); r.dialog = await p.locator("[role=dialog]").count(); await w.nth(1).focus(); await p.keyboard.press("Enter"); await p.waitForTimeout(700); r.kedua = await p.locator(".ui-address").innerText(); await p.keyboard.press("Escape"); await p.waitForTimeout(200); r.tutup = [await p.locator("[role=dialog]").count(), await p.evaluate(() => window.__opened.length)]; return r; });
  await run("62-pasang", { bare: 1 }, undefined, async (p) => { await nav(/Program|Programs/)(p); await p.waitForTimeout(400); await p.locator("button.worker").nth(1).click(); await p.waitForTimeout(300); await p.getByRole("button", { name: "Pasang Codex" }).click(); await p.waitForTimeout(500); const w = p.locator("[role=dialog] .ui-web"); if (!(await w.count())) return "tidak ada"; await w.click(); await p.waitForTimeout(800); await shot(p, "62-pasang"); const r = [await p.locator(".ui-address").innerText()]; await p.keyboard.press("Escape"); await p.waitForTimeout(300); r.push(await p.locator("[role=dialog]").count()); return r; });
  await run("63-verifikasi", { quiet: 1 }, undefined, async (p) => { await card(p).getByRole("button", { name: "Verifikasi" }).click(); await p.waitForTimeout(500); await p.getByRole("button", { name: /memperbaiki/ }).click(); await p.waitForTimeout(300); await p.keyboard.type("Pakai nama yang lebih jelas"); await p.waitForTimeout(200); await shot(p, "63-verifikasi"); return white(p, ".verification"); });
  await run("63-sisa", wide, [1440, 860], async (p) => { const at = (await p.locator("[data-changes]").count()) ? p.locator("[data-changes]") : card(p); await at.getByRole("button", { name: "Pilih file" }).click(); await p.waitForTimeout(300); await p.locator(".files .pick .ui-checkbox").first().click(); await p.waitForTimeout(200); await shot(p, "63-memilih"); await at.locator(".actions button").first().click(); await p.waitForTimeout(700); await shot(p, "63-sisa"); return p.locator("[data-slot]").evaluateAll((a) => a.map((e) => e.querySelector(".mark")?.innerText ?? e.innerText)); });
  await run("63-urungkan", { quiet: 1 }, undefined, async (p) => { await cmd(p, "/urungkan"); await p.waitForTimeout(400); await shot(p, "63-urungkan"); return p.locator("#undo-about").evaluate((e) => [e.innerText, e.scrollWidth, e.clientWidth]); });
  for (const [lang, w, h] of [["id", 760, 520], ["en", 760, 520], ["en-125", 608, 416]]) await run(`64-izin-${lang}`, { ask: 1, lang: lang.slice(0, 2) }, [w, h], async (p) => { await p.evaluate(() => window.__feed()); await p.keyboard.press("Control+Backquote"); await p.waitForTimeout(1000); await shot(p, `64-izin-${lang}`); return p.locator(".approvals .actions button").evaluateAll((a) => a.map((e) => { const b = e.getBoundingClientRect(); const top = document.elementFromPoint(b.x + b.width / 2, b.bottom - 3); return [e.innerText, Math.round(b.bottom), !!top && (e === top || e.contains(top))]; })); });
  await run("65-kecil", { quiet: 1, badcheck: 1, ui: { sidebar: false, panel: true, tab: "diff", width: 420 } }, [760, 520], async (p) => { await shot(p, "65-kecil"); return true; });
  await run("65-inggris", { ...wide, lang: "en", links: 1 }, [1440, 860], async (p) => { await shot(p, "65-inggris"); await cmd(p, "/help"); await shot(p, "65-inggris-help"); return p.locator(".answer").innerText().catch(() => null); });
}
if (!only || only.includes("audit3")) {
  const say = (name, x) => log.push(`audit3 ${name}: ${JSON.stringify(x)}`);
  const open = async (scene, [width, height] = [1280, 800]) => { const page = await browser.newPage({ viewport: { width, height } }); page.setDefaultTimeout(4000); page.on("pageerror", (e) => say("ERROR", e.message)); await page.addInitScript(`window.__SCENE__ = ${JSON.stringify(scene)};\n${mock}`); await page.goto(url); await page.waitForTimeout(1900); return page; };
  const shot = (p, name) => p.screenshot({ path: join(out, `${name}.png`) });
  const run = async (name, scene, size, f) => { const p = await open(scene, size); try { say(name, await f(p)); } catch (e) { say(`${name} FAILED`, String(e).slice(0, 300)); await shot(p, `${name}-gagal`); } await p.close(); };
  const box = (p) => p.locator("#message");
  const words = (p, at) => p.locator(at).innerText().then((x) => x.split("\n").filter(Boolean));
  const wide = { quiet: 1, ui: { sidebar: true, panel: true, tab: "diff", width: 560 } };
  await run("17-buang", wide, [1440, 860], async (p) => { const card = p.locator("div.right"); await card.getByRole("button", { name: /^Buang/ }).click(); await p.waitForTimeout(500); await shot(p, "17-buang"); const asked = await p.locator(".modal").count(); if (asked) return { asked }; const b = await card.locator(".actions button").allInnerTexts(); await card.getByRole("button", { name: "Kembalikan" }).click(); await p.waitForTimeout(500); await shot(p, "17-kembali"); return { asked, b, then: await card.locator(".actions button").allInnerTexts(), acts: await p.evaluate(() => window.__acts.map((a) => a.action)) }; });
  await run("18-cari", {}, undefined, async (p) => { await shot(p, "18-awal"); const f = p.locator("aside input[type=search]"); if (await f.count()) await f.fill("keranjang"); else { await p.locator("aside .search").click(); await p.waitForTimeout(300); await p.keyboard.type("keranjang"); } await p.waitForTimeout(700); await shot(p, "18-cari"); return p.locator(await p.locator(".modal, [role=dialog]").count() ? "[role=dialog]" : "aside").innerText(); });
  await run("19-model", { quiet: 1 }, undefined, async (p) => { await box(p).fill("@penulis rapikan halaman profil"); await p.waitForTimeout(300); await p.locator("button.to").click(); await p.waitForTimeout(500); await shot(p, "19-model"); const w = await words(p, "[role=dialog]"); const once = p.getByRole("button", { name: /Hanya untuk pesan/ }); if (!(await once.count())) return { w }; const off = await p.locator("[role=dialog] button").evaluateAll((a) => a.map((b) => [b.innerText, b.disabled])); await p.locator("[role=dialog] button[aria-haspopup=listbox]").first().click(); await p.waitForTimeout(300); await p.locator("[role=option]", { hasText: "mini" }).first().click(); await p.waitForTimeout(300); await shot(p, "19-pilih"); await once.click(); await p.waitForTimeout(400); await shot(p, "19-sekali"); await box(p).focus(); await p.keyboard.press("Enter"); await p.waitForTimeout(500); return { w, off, sent: await p.evaluate(() => window.__sent.map((a) => [a.goal, a.tune])), teams: await p.evaluate(() => (window.__teams || []).length), line: await p.locator("button.to").innerText().catch(() => null) }; });
  await run("20-status", { ask: 1 }, undefined, async (p) => { await p.evaluate(() => window.__feed()); await p.waitForTimeout(700); await shot(p, "20-status"); return { status: await p.locator("footer").innerText(), card: await p.locator(".approval, .askcard, [class*=approval]").first().innerText().catch(() => null) }; });
  await run("20-batas", { ask: 1, limit: 200000 }, undefined, async (p) => { await p.evaluate(() => window.__feed()); await p.waitForTimeout(700); await shot(p, "20-batas"); return p.getByText(/berhenti dalam/).allInnerTexts(); });
  await run("21-pemakaian", {}, undefined, async (p) => { await nav(/Pemakaian|Usage/)(p); await p.waitForTimeout(600); const h = await p.locator("main .ui-scroll-view").first().evaluate((e) => e.scrollHeight); await p.setViewportSize({ width: 1280, height: Math.min(h + 90, 1800) }); await p.waitForTimeout(300); await shot(p, "21-pemakaian"); for (const f of await p.locator(".folds .ui-fold-title").all()) await f.click(); await p.waitForTimeout(300); await p.setViewportSize({ width: 1280, height: 1800 }); await p.waitForTimeout(300); await shot(p, "21-terbuka"); return h; });
  await run("22-setelan", {}, undefined, async (p) => { await nav(/Pengaturan|Settings/)(p); await p.waitForTimeout(400); await shot(p, "22-setelan"); await p.locator("main .ui-scroll-view").first().evaluate((e) => (e.scrollTop = 500)); await p.waitForTimeout(200); await shot(p, "22-bawah"); return words(p, "main"); });
  await run("23-tentang", {}, undefined, async (p) => { await nav(/Tentang|About/)(p); await p.waitForTimeout(500); await shot(p, "23-tentang"); const r = [await p.locator("main .ui-scroll-view").first().evaluate((e) => [e.scrollHeight, e.innerText.split(/\s+/).length])]; const f = p.locator("main .ui-fold-title"); if (await f.count()) { await f.click(); await p.waitForTimeout(300); r.push(await p.locator("main .ui-scroll-view").first().evaluate((e) => e.scrollHeight)); } return r; });
  await run("24-pertama", { empty: 1 }, undefined, async (p) => { await shot(p, "24-pertama"); return words(p, "main"); });
  await run("25-ketik", { starters: 1 }, undefined, async (p) => { await p.keyboard.type("rapikan"); await p.waitForTimeout(300); await shot(p, "25-ketik"); return { box: await box(p).inputValue(), focus: await p.evaluate(() => document.activeElement.id) }; });
  await run("26-rata", { ...wide, oldfail: 1 }, [1440, 860], async (p) => { await shot(p, "26-rata"); const right = await p.locator("[data-task] .badge").evaluateAll((a) => a.map((e) => [e.innerText, Math.round(e.closest("[data-task]").getBoundingClientRect().right - e.getBoundingClientRect().right)])); await p.locator('[data-task="o6"]').evaluate((e) => e.scrollIntoView({ block: "center" })).catch(() => {}); await p.waitForTimeout(400); await shot(p, "26-gagal"); return { right, head: await p.locator("[data-slot]").first().locator("[data-metadata]").innerText().catch(() => null) }; });
  for (const size of [[1280, 800], [1024, 640], [760, 520]]) await run(`27-kartu-${size[0]}`, { ask: 1 }, size, async (p) => { await p.evaluate(() => window.__feed()); await p.keyboard.press("Control+Backquote"); await p.waitForTimeout(900); await shot(p, `27-kartu-${size[0]}`); return p.locator(".approvals").evaluateAll((a) => a.map((e) => { const v = e.querySelector(".ui-scroll-view"); return [Math.round(e.getBoundingClientRect().height), v?.scrollHeight, [...e.querySelectorAll(".detail, .detail .ui-scroll-view")].map((d) => [d.clientHeight, d.scrollHeight])]; })); });
  await run("29-besar", {}, undefined, async (p) => { const r = []; for (const k of ["Control+=", "Control+=", "Control+=", "Control+-", "Control+0"]) { await p.keyboard.press(k); await p.waitForTimeout(250); if (r.length === 1) await shot(p, "29-besar"); r.push(await p.evaluate(() => (window.__zoom || []).at(-1))); } r.push(await p.evaluate(() => JSON.parse(localStorage.getItem("mandor.ui")).windowSize)); return r; });
  await run("29-kecil", {}, [608, 416], async (p) => { await shot(p, "29-kecil"); return p.evaluate(() => [document.documentElement.scrollWidth, innerWidth]); });
  await run("30-utama", { quiet: 1 }, undefined, async (p) => { await p.context().grantPermissions(["clipboard-read", "clipboard-write"]).catch(() => {}); await box(p).fill("@utama tolong rangkum hasil hari ini"); await p.waitForTimeout(200); await p.keyboard.press("Enter"); await p.waitForTimeout(400); await shot(p, "30-utama"); const r = { focus: await p.evaluate(() => document.activeElement.innerText || document.activeElement.id), sent: await p.evaluate(() => (window.__sent || []).length) }; const c = p.getByRole("button", { name: "Salin pesannya" }); if (!(await c.count())) return r; await c.click(); await p.waitForTimeout(300); await shot(p, "30-tersalin"); r.clip = await p.evaluate(() => navigator.clipboard.readText()).catch((e) => String(e)); await p.getByRole("button", { name: "Buka Terminal" }).click(); await p.waitForTimeout(800); await shot(p, "30-terminal"); r.typed = await p.evaluate(() => window.__calls.filter(([c]) => /terminal_(write|input)/.test(c))); return r; });
  await run("logo", {}, undefined, async (p) => { await nav(/^\s*(Tim|Team)/)(p); await p.waitForTimeout(500); await shot(p, "logo-tim"); await nav(/Program|Programs/)(p); await p.waitForTimeout(500); await shot(p, "logo-program"); return p.locator("main .mark").count(); });
}
if (!only || only.includes("audit2")) {
  const say = (name, x) => log.push(`audit2 ${name}: ${JSON.stringify(x)}`);
  const open = async (scene, [width, height] = [1280, 800]) => { const page = await browser.newPage({ viewport: { width, height } }); page.setDefaultTimeout(4000); page.on("pageerror", (e) => say("ERROR", e.message)); await page.addInitScript(`window.__SCENE__ = ${JSON.stringify(scene)};\n${mock}`); await page.goto(url); await page.waitForTimeout(1900); return page; };
  const cancels = (p) => p.evaluate(() => (window.__calls || []).filter(([c]) => /^cancel/.test(c)).map(([c, a]) => [c, a.taskId || a.task_id || ""]));
  const shot = (p, name) => p.screenshot({ path: join(out, `${name}.png`) });
  const run = async (name, scene, size, f) => { const p = await open(scene, size); try { say(name, await f(p)); } catch (e) { say(`${name} FAILED`, String(e).slice(0, 300)); await shot(p, `${name}-gagal`); } await p.close(); };
  const box = (p) => p.locator("#message");
  const wide = { quiet: 1, ui: { sidebar: true, panel: true, tab: "diff", width: 560 } };
  const words = (p, at) => p.locator(at).innerText().then((x) => x.split("\n").filter(Boolean));
  await run("9-program", {}, undefined, async (p) => { await nav(/Pekerja|Program|Workers|Programs/)(p); await p.waitForTimeout(400); await shot(p, "9-program"); return words(p, "main"); });
  await run("9-panel", { ask: 1, ui: { sidebar: true, panel: true, tab: "workers", width: 420 } }, undefined, async (p) => { await shot(p, "9-panel"); return words(p, "div.right"); });
  await run("10-pengaturan", {}, undefined, async (p) => { await nav(/Pengaturan|Settings/)(p); await p.waitForTimeout(400); await p.locator("main .ui-scroll-view").first().evaluate((e) => (e.scrollTop = 9999)); await p.waitForTimeout(200); await shot(p, "10-pengaturan"); return words(p, "main"); });
  await run("11-help", { quiet: 1 }, undefined, async (p) => { await p.locator("#message").fill("/help"); await p.keyboard.press("Escape"); await p.keyboard.press("Enter"); await p.waitForTimeout(500); await shot(p, "11-help"); return p.locator(".note, .answer .said .ui-scroll-view > div, .answer [role=status]").last().evaluate((e) => [e.innerText.split(/\s+/).length, e.children.length]); });
  await run("12-kotak", wide, [1440, 860], async (p) => { await shot(p, "12-kotak"); return p.locator(".box .tools").evaluate((e) => [Math.round(e.getBoundingClientRect().width), Math.round(e.getBoundingClientRect().height), e.innerText]); });
  await run("12-kotak-kecil", { quiet: 1 }, [500, 600], async (p) => { await shot(p, "12-kotak-kecil"); return p.locator(".box .tools").evaluate((e) => [Math.round(e.getBoundingClientRect().height), e.scrollWidth > e.clientWidth]); });
  await run("13-verifikasi", { quiet: 1 }, undefined, async (p) => { await p.locator('[data-task="t2"] button', { hasText: "Verifikasi" }).click(); await p.waitForTimeout(500); await shot(p, "13-verifikasi"); const w = await words(p, ".verification"); await p.getByRole("button", { name: /memperbaiki/ }).click(); await p.waitForTimeout(300); const focus = await p.evaluate(() => document.activeElement.tagName); await p.keyboard.type("Pakai nama yang lebih jelas"); await p.waitForTimeout(200); await shot(p, "13-perbaiki"); await p.getByRole("button", { name: /memperbaiki/ }).click(); await p.waitForTimeout(500); return { w, focus, sent: await p.evaluate(() => window.__sent) }; });
  await run("13-roles", { quiet: 1, roles: 1 }, undefined, async (p) => { await p.locator('header button[aria-label*="Verifikasi"]').click(); await p.waitForTimeout(500); await p.getByRole("button", { name: /Cara lain/ }).click(); await p.waitForTimeout(300); await shot(p, "13-cara-lain"); const items = await p.locator(".ui-list .ui-item").allInnerTexts(); await p.locator(".ui-list .ui-item").last().click(); await p.waitForTimeout(400); await shot(p, "13-bukti"); return { items, w: await words(p, ".verification") }; });
  await run("13-perisai", { starters: 1 }, undefined, async (p) => p.locator('header button[aria-label*="Verifikasi"]').count());
  await run("13-urungkan", { quiet: 1 }, undefined, async (p) => { await p.locator("#message").fill("/undo"); await p.keyboard.press("Escape"); await p.keyboard.press("Enter"); await p.waitForTimeout(600); await shot(p, "13-urungkan"); return words(p, ".undo"); });
  await run("14-f8", { ask: 1 }, undefined, async (p) => { const at = () => p.evaluate(() => (document.activeElement.innerText || document.activeElement.id || document.activeElement.tagName).slice(0, 50)); const r = []; await p.evaluate(() => window.__feed()); await p.waitForTimeout(400); await p.keyboard.press("F8"); await p.waitForTimeout(900); r.push(await at()); await p.keyboard.press("Tab"); r.push(await at()); await p.waitForTimeout(150); await shot(p, "14-f8"); await p.keyboard.press("F8"); await p.waitForTimeout(900); await p.keyboard.press("Tab"); r.push(await at()); await p.locator("#message").focus(); await p.keyboard.press("Shift+Tab"); r.push(await at(), await p.evaluate(() => window.__calls.filter(([c]) => c === "set_project_write").length)); await p.locator("#message").focus(); await p.keyboard.press("Control+Shift+M"); await p.waitForTimeout(200); r.push(await p.evaluate(() => window.__calls.filter(([c]) => c === "set_project_write").map(([, a]) => a.mode))); return r; });
  await run("15-sidebar", {}, undefined, async (p) => { await shot(p, "15-sidebar-awal"); const g = p.locator("aside.sidebar .grip"); const b = await g.boundingBox(); await p.mouse.move(b.x + b.width / 2, 400); await p.mouse.down(); await p.mouse.move(360, 400, { steps: 6 }); await p.mouse.up(); await p.waitForTimeout(300); await shot(p, "15-sidebar"); const w = () => p.locator("aside.sidebar").evaluate((e) => Math.round(e.getBoundingClientRect().width)); const r = [await w()]; await g.focus(); await p.keyboard.press("ArrowRight"); await p.keyboard.press("ArrowRight"); await p.keyboard.press("ArrowRight"); r.push(await w(), await p.evaluate(() => JSON.parse(localStorage.getItem("mandor.ui")).sidebarWidth)); await g.dblclick(); await p.waitForTimeout(200); r.push(await w()); return r; });
  await run("16-bentrok", { quiet: 1, clash: 1 }, undefined, async (p) => { await shot(p, "16-bentrok"); const card = p.locator('[data-task="t2"] .card'); const w = await words(p, '[data-task="t2"] .card'); await card.getByRole("button", { name: /menyesuaikan/ }).click(); await p.waitForTimeout(600); await shot(p, "16-diminta"); return { w, sent: await p.evaluate(() => window.__sent) }; });
  await run("16-simpan", { quiet: 1, unsaved: 1 }, undefined, async (p) => { await shot(p, "16-simpan"); return words(p, '[data-task="t2"] .card'); });
  await run("11-setelan", { quiet: 1 }, undefined, async (p) => { await p.locator("header .name").click(); await p.waitForTimeout(500); await shot(p, "11-setelan"); await p.locator("#folder-limit").fill("abc"); await p.keyboard.press("Enter"); await p.waitForTimeout(200); const bad = await words(p, ".page"); await p.locator("#folder-limit").fill("90"); await p.keyboard.press("Enter"); await p.waitForTimeout(300); await p.locator("#folder-budget").fill("2,5"); await p.locator("#folder-rounds").fill("6"); await p.keyboard.press("Tab"); await p.waitForTimeout(400); await shot(p, "11-disimpan"); const calls = await p.evaluate(() => window.__calls.filter(([c]) => /^set_project/.test(c))); await p.locator("header .name").click(); await p.waitForTimeout(300); return { bad, calls, back: await p.locator("#message").count() }; });
}
if (!only || only.includes("audit")) {
  const say = (name, x) => log.push(`audit ${name}: ${JSON.stringify(x)}`);
  const open = async (scene, [width, height] = [1280, 800]) => { const page = await browser.newPage({ viewport: { width, height } }); page.setDefaultTimeout(4000); page.on("pageerror", (e) => say("ERROR", e.message)); await page.addInitScript(`window.__SCENE__ = ${JSON.stringify(scene)};\n${mock}`); await page.goto(url); await page.waitForTimeout(1900); return page; };
  const cancels = (p) => p.evaluate(() => (window.__calls || []).filter(([c]) => /^cancel/.test(c)).map(([c, a]) => [c, a.taskId || a.task_id || ""]));
  const shot = (p, name) => p.screenshot({ path: join(out, `${name}.png`) });
  const run = async (name, scene, size, f) => { const p = await open(scene, size); try { say(name, await f(p)); } catch (e) { say(`${name} FAILED`, String(e).slice(0, 300)); await shot(p, `${name}-gagal`); } await p.close(); };
  const box = (p) => p.locator("#message");
  await run("1-esc", {}, undefined, async (p) => { await box(p).focus(); await p.keyboard.press("Escape"); await p.waitForTimeout(300); const one = await cancels(p); await shot(p, "1-esc"); await p.keyboard.press("Escape"); await p.waitForTimeout(300); return { one, two: await cancels(p), dialog: await p.locator(".undo").count() }; });
  await run("1-esc-lambat", {}, undefined, async (p) => { await box(p).focus(); await p.keyboard.press("Escape"); await p.waitForTimeout(3300); await p.keyboard.press("Escape"); await p.waitForTimeout(200); return cancels(p); });
  await run("1-esc-cari", {}, undefined, async (p) => { await p.locator("aside .search").click(); const f = p.locator("[role=dialog] input"); await f.fill("ker"); await p.waitForTimeout(200); await p.keyboard.press("Escape"); await p.waitForTimeout(400); if (await f.count()) return { stillOpen: true }; return { calls: await cancels(p) }; await p.waitForTimeout(200); return { calls: await cancels(p), text: await f.inputValue() }; });
  await run("1-esc-lain", {}, undefined, async (p) => { const r = {}; const esc = async (n) => { await p.keyboard.press("Escape"); await p.waitForTimeout(250); r[n] = (await cancels(p)).length; };
    await p.locator("aside .task").first().click({ button: "right" }); await p.waitForTimeout(200); await esc("menu"); await p.locator("button.to").click(); await p.waitForTimeout(200); await esc("dialog"); await p.keyboard.press("Control+k"); await p.waitForTimeout(200); await esc("palette"); await box(p).fill("/"); await p.waitForTimeout(200); await esc("list"); return r; });
  await run("1-esc-panel", { ui: { sidebar: true, panel: true, tab: "diff", width: 420 } }, [760, 520], async (p) => { await p.locator(".right button").first().focus().catch(() => {}); const had = await p.locator(".right").count(); await p.keyboard.press("Escape"); await p.waitForTimeout(400); return { had, left: await p.locator(".right").count(), calls: await cancels(p) }; });
  await run("2-klik-dua", { quiet: 1 }, undefined, async (p) => { const card = p.locator('[data-task="t2"]'); const b = await card.getByRole("button", { name: "Terapkan", exact: true }).boundingBox(); await p.mouse.dblclick(b.x + b.width / 2, b.y + b.height / 2, { delay: 60 }); await p.waitForTimeout(150); await p.mouse.click(b.x + b.width / 2, b.y + b.height / 2); await p.waitForTimeout(700); await shot(p, "2-klik-dua"); const acts = await p.evaluate(() => (window.__acts || []).map((a) => a.action)); await card.getByRole("button", { name: /^(Urungkan|Undo)/ }).click(); await p.waitForTimeout(300); return { acts, then: await p.evaluate(() => (window.__acts || []).map((a) => a.action)) }; });
  await run("3-cek-gagal", { quiet: 1, badcheck: 1 }, undefined, async (p) => { const card = p.locator('[data-task="t2"]'); const buttons = await card.locator(".actions button").allInnerTexts(); await shot(p, "3-cek-gagal"); await card.getByRole("button", { name: "Terapkan", exact: true }).click(); await p.waitForTimeout(400); await shot(p, "3-tanya"); const asked = await p.locator(".modal").count(); const acts = await p.evaluate(() => (window.__acts || []).length); await p.keyboard.press("Escape"); await p.waitForTimeout(300); await card.getByRole("button", { name: "Minta diperbaiki" }).click(); await p.waitForTimeout(700); await shot(p, "3-diminta"); return { buttons, asked, acts, sent: await p.evaluate(() => window.__sent) }; });
  await run("4-clear", { unseen: ["t3"] }, undefined, async (p) => { await box(p).fill("/clear"); await p.keyboard.press("Escape"); await p.keyboard.press("Enter"); await p.waitForTimeout(500); await shot(p, "4-clear"); const n = await p.locator("[data-task]").count(); await p.locator(".modal button").last().click(); await p.waitForTimeout(500); await shot(p, "4-setelah"); return { n, left: await p.locator("[data-task]").evaluateAll((a) => a.map((e) => e.dataset.task)), side: (await p.locator("aside").innerText()).split("\n") }; });
  await run("5-gagal", { oldfail: 1, unseen: ["o4", "o6"] }, [1280, 800], async (p) => { await shot(p, "5-gagal"); const side = (await p.locator("aside").innerText()).split("\n"); await p.locator('[data-task="o6"]').evaluate((e) => e.scrollIntoView({ block: "center" })); await p.waitForTimeout(1500); return { side, seen: await p.evaluate(() => localStorage.getItem("mandor.unseen")) }; });
  await run("6-satuan", { oldfail: 1 }, [1280, 800], async (p) => (await p.locator("aside .when").allInnerTexts()));
  await run("6-kecil", { oldfail: 1 }, [760, 520], async (p) => { await shot(p, "6-kecil"); return p.locator("aside .when").evaluateAll((a) => a.map((e) => [e.innerText, e.scrollWidth > e.clientWidth])); });
  await run("7-tombol", {}, undefined, async (p) => { await p.locator('[data-task="t2"] button.danger').click(); await p.waitForTimeout(400); await shot(p, "7-buang"); const words = await p.locator(".modal button").allInnerTexts(); await p.keyboard.press("Escape"); return { words, all: await p.getByRole("button", { name: /Batalkan/ }).allInnerTexts() }; });
  await run("8-masuk", { quiet: 1, login: 1 }, undefined, async (p) => { await box(p).fill("@penulis rapikan halaman profil"); await p.waitForTimeout(700); await shot(p, "8-masuk"); const line = await p.locator(".composer, form").last().innerText(); await p.getByRole("button", { name: /^Masuk/ }).last().click(); await p.waitForTimeout(900); await shot(p, "8-terminal"); return { line, open: await p.evaluate(() => window.__calls.filter(([c]) => /terminal_(open|login)/.test(c)).map(([c, a]) => [c, a.agent, a.login, a.cli])) }; });
  await run("8-tanpa-program", { noteam: 1, bare: 1 }, undefined, async (p) => { await shot(p, "8-tanpa-program"); return p.locator("main button").allInnerTexts(); });
}
if (!only || only.includes("part")) {
  const say = (name, x) => log.push(`part ${name}: ${JSON.stringify(x)}`);
  const page = await browser.newPage({ viewport: { width: 1440, height: 860 } }); page.on("pageerror", (e) => say("ERROR", e.message));
  await page.addInitScript(`window.__SCENE__ = {"quiet":1,"ui":{"sidebar":true,"panel":true,"tab":"diff","width":600}};\n${mock}`); await page.goto(url); await page.waitForTimeout(1800);
  const card = page.locator('div.right'), btn = (t) => card.getByRole("button", { name: t, exact: true });
  try {
    say("buttons", await card.locator(".actions button").allInnerTexts()); await btn("Pilih file").click(); await page.waitForTimeout(250);
    say("picking", [await card.locator(".actions button").allInnerTexts(), await card.locator(".ui-checkbox").count(), await page.locator(".files .pick").count()]);
    await card.locator(".ui-checkbox").first().click(); await page.locator(".files .pick .ui-checkbox").last().click(); await page.waitForTimeout(200);
    say("one left", await card.locator(".actions button").allInnerTexts()); await page.screenshot({ path: join(out, "70-pilih-file.png") });
    await card.locator(".actions button").first().click(); await page.waitForTimeout(500);
    say("applied", [await page.evaluate(() => window.__acts.map((a) => [a.action, a.files])), (await card.innerText()).split("\n")]); await page.screenshot({ path: join(out, "71-diterapkan-sebagian.png") });
    await btn("Terapkan sisanya").click(); await page.waitForTimeout(400); say("rest", [await page.evaluate(() => window.__acts.map((a) => [a.action, a.files])), await card.locator(".actions button").allInnerTexts()]);
    await btn("Urungkan").click(); await page.waitForTimeout(400); say("undone", await card.locator(".actions button").allInnerTexts());
    await btn("Pilih file").click(); await btn("Kembali").click(); await page.waitForTimeout(200); say("back", [await card.locator(".actions button").allInnerTexts(), await card.locator(".ui-checkbox").count()]);
  } catch (e) { say("FAILED", String(e).slice(0, 500)); await page.screenshot({ path: join(out, "part-failed.png") }); }
  await page.close();
}
if (!only || only.includes("comments")) {
  const say = (name, x) => log.push(`comments ${name}: ${JSON.stringify(x)}`);
  const page = await browser.newPage({ viewport: { width: 1440, height: 860 } }); page.on("pageerror", (e) => say("ERROR", e.message));
  await page.addInitScript(`window.__SCENE__ = {"quiet":1,"ui":{"sidebar":true,"panel":true,"tab":"diff","width":600}};\n${mock}`); await page.goto(url); await page.waitForTimeout(1800);
  try {
    say("lines", await page.locator("[data-slot]").first().locator("[data-line]").evaluateAll((a) => a.slice(0, 12).map((e) => [e.dataset.line, e.dataset.lineType])));
    await note(page, 1, 40, "Namanya kurang jelas"); say("typed", [await page.locator(".comment textarea").inputValue(), await page.locator("div.send").innerText()]);
    await page.keyboard.press("Enter"); await page.waitForTimeout(200); say("closed", [await page.locator(".comment").allInnerTexts(), await page.evaluate(() => localStorage.getItem("mandor.comments"))]);
    await note(page, 2, 2, "satu"); await page.keyboard.press("Escape"); await page.waitForTimeout(150); say("two", await page.locator("div.send").innerText());
    await note(page, 2, 3, ""); await page.keyboard.press("Escape"); await page.waitForTimeout(150); say("empty one goes", await page.locator(".comment").count());
    await page.locator(".tools .icon-btn").last().click(); await page.locator(".ui-list .ui-item").first().click(); await page.waitForTimeout(250); await page.keyboard.type("Lebih singkat"); await page.keyboard.press("Enter"); await page.waitForTimeout(200);
    await page.locator(".tools .icon-btn").last().click(); await page.locator(".ui-list .ui-item").nth(2).click(); await page.waitForTimeout(700); say("after wrapping they are still there", await page.locator(".comment .text").allInnerTexts());
    await page.locator("div.send button").click(); await page.waitForTimeout(500);
    say("sent", await page.evaluate(() => (window.__sent ?? []).map((a) => [a.mention, a.replyTo, a.scope, a.goal]))); say("gone", [await page.locator(".comment").count(), await page.evaluate(() => localStorage.getItem("mandor.comments"))]);
  } catch (e) { say("FAILED", String(e).slice(0, 500)); await page.screenshot({ path: join(out, "comments-failed.png") }); }
  await page.close();
}
if (!only || only.includes("queue")) {
  const say = (name, x) => log.push(`queue ${name}: ${JSON.stringify(x)}`);
  const open = async (scene) => { const page = await browser.newPage({ viewport: { width: 1280, height: 800 } }); page.setDefaultTimeout(4000); page.on("pageerror", (e) => say("ERROR", e.message)); await page.addInitScript(`window.__SCENE__ = ${JSON.stringify(scene)};\n${mock}`); await page.goto(url); await page.waitForTimeout(1100); return page; };
  const box = (p) => p.locator("#message").inputValue(), strip = (p) => p.locator(".editing").allInnerTexts();
  const edit = (p) => p.locator('[data-task="t6"] .head button').first().click();
  let p = await open({ queue: 1 });
  say("buttons", await p.locator('[data-task="t6"] .head button').allInnerTexts()); await edit(p); await p.waitForTimeout(200);
  say("in the box", [await box(p), await strip(p), await p.evaluate(() => document.activeElement.id)]);
  await p.keyboard.press("Escape"); await p.waitForTimeout(200); say("escape leaves it", [await box(p), await strip(p), await p.locator('[data-task="t6"]').count()]);
  await edit(p); await p.locator("#message").fill('@penulis @"src/profil" rapikan halaman profil dan fotonya'); await p.keyboard.press("Enter"); await p.waitForTimeout(400);
  say("sent", await p.evaluate(() => (window.__sent ?? []).map((a) => [a.goal, a.replaces]))); say("same place", [await p.evaluate(() => [...document.querySelectorAll("[data-task]")].map((e) => e.dataset.task)), await box(p), await strip(p)]);
  await p.close();
  p = await open({ queue: 1, late: 1 }); await edit(p); await p.keyboard.press("Enter"); await p.waitForTimeout(400); say("too late keeps the text", [await box(p), await p.locator(".conv .bad").last().innerText().catch(String)]);
  await p.evaluate(() => window.__emit("mandor://task", { ...window.__waits, phase: "running" })); await p.waitForTimeout(200); say("strip after the start", await strip(p)); await p.keyboard.press("Enter"); await p.waitForTimeout(300); say("then as a new one", await p.evaluate(() => (window.__sent ?? []).map((a) => a.replaces ?? null)));
  await p.close();
}

// Ctrl+K does what it says.
if (!only || only.includes("keys")) {
  const page = await browser.newPage({ viewport: { width: 1280, height: 800 } });
  const err = []; page.on("pageerror", (e) => err.push(e.message));
  await page.addInitScript(`window.__SCENE__ = {"quiet":1};\n${mock}`);
  await page.goto(url); await page.waitForTimeout(900);
  const open = () => page.locator(".modal.palette").count();
  const rows = () => page.locator(".palette .ui-suggestion").allInnerTexts();
  const say = (name, x) => log.push(`keys ${name}: ${JSON.stringify(x)}`);
  const go = async (text, ...keys) => { await page.keyboard.press("Control+k"); await page.waitForTimeout(150); await page.keyboard.type(text); for (const k of keys) await page.keyboard.press(k); await page.waitForTimeout(350); };
  await page.locator("#message").focus();
  await go(""); say("start", await rows());
  await page.keyboard.press("Escape"); await page.waitForTimeout(200);
  say("escape closes, focus back", [await open(), await page.evaluate(() => document.activeElement.id)]);
  await go("reviewer", "ArrowDown"); say("reviewer", await rows()); await page.keyboard.press("Control+k"); await page.waitForTimeout(150); say("again closes", await open());
  await go("@reviewer", "Enter"); say("agent in the box", [await open(), await page.locator("#message").inputValue(), await page.evaluate(() => document.activeElement.id)]);
  await go("/"); say("no command over a text", await rows()); await page.keyboard.press("Escape");
  await page.locator("#message").fill("");
  await go("/clear", "Enter"); say("command waits in the box", [await page.locator("#message").inputValue(), await page.locator("[data-task]").count()]);
  await page.locator("#message").fill("");
  await go("pengaturan", "Enter"); say("page", await page.locator("h1").innerText());
  await go("retur", "Enter"); say("task elsewhere", [await page.locator("h1").innerText(), await page.locator("aside .task.on").innerText()]);
  await go("toko", "Enter"); say("folder", await page.locator("h1").innerText());
  await go("zzzz"); say("nothing", await page.locator(".palette").innerText()); await page.keyboard.press("Escape");
  await tab(page); await page.locator(".xterm-helper-textarea").first().focus(); await page.keyboard.press("Control+k"); await page.waitForTimeout(300);
  say("in a terminal it stays shut", await open());
  await page.locator("aside .search").click(); await page.waitForTimeout(300); say("button opens", await open());
  await page.keyboard.type("@peneliti"); await page.keyboard.press("Enter"); await page.waitForTimeout(500);
  say("agent from the Terminal tab", [await page.locator("#message").inputValue()]);
  say("errors", err);
  await page.close();
}

// The choices under the message at every width, a permission that is asked once, and one changed file.
if (only && only.includes("gap")) {
  const open = async (scene, [width, height]) => { const page = await browser.newPage({ viewport: { width, height }, deviceScaleFactor: 1.5 }); page.setDefaultTimeout(4000); page.on("pageerror", (e) => log.push(`gap ERROR ${e.message}`)); await page.addInitScript(`window.__SCENE__ = ${JSON.stringify(scene)};\n${mock}`); await page.goto(url); await page.waitForTimeout(1100); await page.evaluate(() => window.__feed()); await page.waitForTimeout(400); return page; };
  const cut = (p) => p.evaluate(() => { const t = document.querySelector(".tools:has(#x), .box .tools"); const see = (e) => { const r = e.getBoundingClientRect(); return r.width > 0 && r.height > 0; }; return { box: Math.round(t.clientWidth), side: t.scrollWidth > t.clientWidth + 1, parts: [...t.querySelectorAll(".ui-value, .mention, .model")].filter(see).map((e) => (e.scrollWidth > e.clientWidth + 1 ? "CUT " : "") + e.innerText) }; });
  for (const lang of ["id", "en"]) for (const mode of ["auto", "approve", "read_only"]) for (const spend of ["automatic", "subscription_only", "known_cost_only", "ask_before_paid"]) {
    const p = await open({ quiet: 1, lang, mode, spend }, [1280, 800]);
    for (const w of [760, 820, 900, 1000, 1060, 1100, 1280]) { await p.setViewportSize({ width: w, height: 640 }); await p.waitForTimeout(120); const c = await cut(p); log.push(`gap ${lang} ${mode} ${spend} ${w} ${c.side || c.parts.some((x) => x.startsWith("CUT")) ? "CUT" : "ok"} ${JSON.stringify(c)}`); }
    await p.close();
  }
  const pic = async (name, scene, size, act) => { const p = await open(scene, size); if (act) await act(p).catch((e) => log.push(`gap ${name} FAILED ${String(e).slice(0, 300)}`)); await p.waitForTimeout(400); await p.screenshot({ path: join(out, `gap-${name}.png`) }); log.push(`gap ${name}: ${JSON.stringify(await cut(p).catch(String))}`); await p.close(); };
  const S1 = { quiet: 1, mode: "auto", spend: "ask_before_paid", plain: 1 };
  await pic("kotak-1000", S1, [1000, 680]);
  await pic("kotak-760", S1, [760, 520]);
  await pic("kotak-1280", S1, [1280, 800]);
  await pic("kotak-daftar", S1, [1000, 680], async (p) => { await p.locator(".box .choices .ui-select").first().click(); });
  await pic("kotak-biaya", S1, [1000, 680], async (p) => { await p.locator(".box .choices .ui-select").nth(1).click(); });
  await pic("kotak-tip", { ...S1, plain: 0 }, [1000, 680], async (p) => { await p.locator("button.to").hover(); await p.waitForTimeout(700); });
  await pic("kotak-tip-biaya", S1, [1000, 680], async (p) => { await p.locator(".box .choices .pick").nth(1).hover(); await p.waitForTimeout(700); });
  await pic("terminal", S1, [1000, 680], tab);
  await pic("izin-bayar", { ...S1, quiet: 0, ask: 1, paid: 1 }, [1000, 680]);
  await pic("izin-bayar-langkah", { ...S1, quiet: 0, ask: 1, paid: 1 }, [1000, 680], async (p) => { await p.keyboard.press("Control+o"); });
  await pic("izin-perintah", { ...S1, quiet: 0, ask: 1 }, [1000, 680]);
  await pic("izin-perintah-buka", { ...S1, quiet: 0, ask: 1 }, [1000, 680], async (p) => { await p.locator('[data-task="t4"] button.fold').click(); });
  await pic("jalan", { ...S1, quiet: 0 }, [1000, 680]);
  for (const one of [0, 1]) {
    await pic(`file-${one}`, { ...S1, one, applied: 1 }, [1000, 680], async (p) => { await p.locator('[data-task="t2"] .card').evaluate((e) => e.scrollIntoView({ block: "center" })); });
    await pic(`file-panel-${one}`, { ...S1, one, applied: 1, ui: { sidebar: true, panel: true, tab: "diff", width: 560 } }, [1440, 860], async (p) => { await p.waitForTimeout(1500); await p.locator('[data-task="t2"] .card').evaluate((e) => e.scrollIntoView({ block: "center" })); });
  }
}

// Frames of what moves: a conversation that loads slowly, and an agent at work.
if (!only || only.includes("film")) for (const [name, scene, ms] of [["film-muat", { slow: 1700, quiet: 1 }, 2600], ["film-jalan", { }, 2600]]) {
  const page = await browser.newPage({ viewport: { width: 1100, height: 700 }, deviceScaleFactor: 1 });
  await page.addInitScript(`window.__SCENE__ = ${JSON.stringify(scene)};\n${mock}`);
  await mkdir(join(out, name), { recursive: true });
  await page.goto(url, { waitUntil: "commit" });
  if (name === "film-jalan") { await page.waitForTimeout(900); await page.evaluate(() => window.__feed()); await page.waitForTimeout(400); }
  const t0 = Date.now(); let i = 0;
  while (Date.now() - t0 < ms) { const at = Date.now() - t0; await writeFile(join(out, name, `${String(i++).padStart(3, "0")}-${at}.jpg`), await page.screenshot({ type: "jpeg", quality: 80 })); }
  await page.close();
}

// An agent that thinks and works in turn, and the ways to wait for a task.
if (!only || only.includes("anim")) await Promise.all([["film-pikir", [860, 460], {}, 9000], ["film-tunggu", [1600, 1000], { quiet: 1, roles: 1 }, 8000]].map(async ([name, [width, height], scene, ms]) => {
  const page = await browser.newPage({ viewport: { width, height }, deviceScaleFactor: 1 });
  await page.addInitScript(`window.__SCENE__ = ${JSON.stringify(scene)};\n${mock}`);
  await mkdir(join(out, name), { recursive: true });
  await page.goto(url);
  await page.waitForTimeout(900);
  if (name === "film-tunggu") { await tab(page); await openAll(page); }
  else {
    await page.locator('[data-task="t4"]').evaluate((e) => e.scrollIntoView({ block: "center" }));
    const say = (at, e) => page.evaluate(([at, e]) => { setTimeout(() => window.__step(e), at); }, [at, e]);
    await say(2200, { type: "tool_call", name: "read", detail: "src/checkout/TombolBayar.svelte", call_id: "1" });
    await say(3500, { type: "tool_result", ok: true, call_id: "1", output: { text: "", lines: 84 } });
    await say(5300, { type: "tool_call", name: "shell", detail: "npm test -- checkout", call_id: "2" });
    await say(7000, { type: "tool_result", ok: true, call_id: "2", output: { text: "", lines: 12 } });
  }
  const t0 = Date.now(); let i = 0;
  while (Date.now() - t0 < ms) { const at = Date.now() - t0; await writeFile(join(out, name, `${String(i++).padStart(3, "0")}-${at}.png`), await page.screenshot({ type: "png" })); await page.waitForTimeout(40); }
  await page.close();
}));

// How long a conversation of 200 tasks takes: from the click on its folder to the next paint.
if (!only || only.includes("speed")) {
  const runs = [], starts = [], seen = [], ends = [];
  for (let i = 0; i < 7; i++) {
    const page = await browser.newPage({ viewport: { width: 1280, height: 800 } });
    await page.addInitScript(`window.__SCENE__ = {"long":1,"quiet":1};\n${mock}`);
    await page.addInitScript(() => { const look = () => { const all = [...document.querySelectorAll("[data-task]")], v = all.at(-1)?.getBoundingClientRect(); if (all.length > 5 && v.bottom > 0 && v.top < innerHeight) requestAnimationFrame(() => setTimeout(() => (window.__end = Math.round(performance.now())))); else setTimeout(look, 4); }; look(); });
    await page.goto(url);
    await page.waitForFunction(() => document.querySelectorAll("[data-task]").length > 150 && window.__end);
    starts.push(await page.evaluate(() => Math.round(performance.now())));
    ends.push(await page.evaluate(() => window.__end));
    await page.locator(".pname").nth(1).click();
    await page.waitForTimeout(400);
    runs.push(await page.evaluate(() => new Promise((done) => {
      const t = performance.now();
      document.querySelectorAll(".pname")[0].click();
      let shown = 0;
      const end = () => { const all = [...document.querySelectorAll("[data-task]")]; const v = all.at(-1)?.getBoundingClientRect(); return all.length > 5 && v && v.bottom > 0 && v.top < innerHeight; };
      const watch = () => end() ? requestAnimationFrame(() => setTimeout(() => (window.__seen = Math.round(performance.now() - t)))) : setTimeout(watch, 4);
      setTimeout(watch, 4);
      const poll = () => document.querySelectorAll("[data-task]").length > 150 ? requestAnimationFrame(() => setTimeout(() => done(Math.round(performance.now() - t)))) : setTimeout(poll, 4);
      poll();
    })));
    seen.push(await page.evaluate(() => window.__seen ?? -1));
    await page.close();
  }
  seen.sort((a, b) => a - b);
  runs.sort((a, b) => a - b); starts.sort((a, b) => a - b);
  ends.sort((a, b) => a - b);
  log.push(`speed: start with the end in view ${ends[3]} ms (all ${ends}); end of 200 tasks in view ${seen[3]} ms (all ${seen}); open 200 tasks ${runs[3]} ms (all ${runs}); start with 200 tasks ${starts[3]} ms (all ${starts})`);
}
await writeFile(join(out, "log.txt"), log.join("\n") + "\n");
console.log(log.join("\n"));
await browser.close();
server.close();
