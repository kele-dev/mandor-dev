import { test } from "node:test";
import assert from "node:assert/strict";
import { readdirSync, readFileSync } from "node:fs";
import { themes } from "../src/lib/diff/pierre-themes.ts";

const css = readFileSync(new URL("../src/app.css", import.meta.url), "utf8");
const design = readFileSync(new URL("../../DESIGN.md", import.meta.url), "utf8");

// Custom properties whose value is a hex color, by name without the dashes.
const tokens = {};
for (const m of css.matchAll(/--([\w-]+):\s*(#[\da-f]{6});/gi)) tokens[m[1]] = m[2].toLowerCase();

// The colors block of the front matter: lines like `  name: "#rrggbb"`.
const front = /^---\r?\n([\s\S]*?)\r?\n---/.exec(design)[1];
const block = /^colors:\r?\n((?:  .*\r?\n?)+)/m.exec(front)[1];
const DESIGN_TO_CSS = { primary: "accent", "on-primary": "on-accent" };
const expected = {};
for (const m of block.matchAll(/^  ([\w-]+): "(#[\da-f]{6})"\s*$/gim)) {
  expected[DESIGN_TO_CSS[m[1]] ?? m[1]] = m[2].toLowerCase();
}

function luminance(hex) {
  const [r, g, b] = [1, 3, 5].map((i) => {
    const c = parseInt(hex.slice(i, i + 2), 16) / 255;
    return c <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
  });
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

function contrast(a, b) {
  const [hi, lo] = [luminance(a), luminance(b)].sort((x, y) => y - x);
  return (hi + 0.05) / (lo + 0.05);
}

test("the colors of the front matter in DESIGN.md are the custom properties of app.css", () => {
  assert.deepStrictEqual(expected, tokens);
});

test("text, muted, accent, ok, bad and warn have a contrast of at least 4.5 on bg, ground, panel and panel-2, and on-accent on accent", () => {
  for (const fg of ["text", "muted", "accent", "ok", "bad", "warn"]) {
    for (const bg of ["bg", "ground", "panel", "panel-2"]) {
      assert.ok(contrast(tokens[fg], tokens[bg]) >= 4.5, `${fg} on ${bg}`);
    }
  }
  assert.ok(contrast(tokens["on-accent"], tokens.accent) >= 4.5);
});

test("no component has a color of its own or a font size of 11px", () => {
  const src = new URL("../src/", import.meta.url);
  const files = readdirSync(src, { recursive: true }).filter((f) => f.endsWith(".svelte"));
  assert.ok(files.length > 0);
  const found = [];
  for (const file of files) {
    const text = readFileSync(new URL(file.replaceAll("\\", "/"), src), "utf8");
    const styles = [
      ...text.matchAll(/^<style[^>]*>([\s\S]*?)^<\/style>/gm),
      ...text.matchAll(/\sstyle(?::[\w-]+)?=("[^"]*"|'[^']*'|\{.*)/g),
    ];
    for (const [, style] of styles) {
      for (const [hit] of style.matchAll(/#(?:[\da-f]{6}|[\da-f]{3})\b|font-size:\s*11px/gi)) found.push(`${file}: ${hit}`);
    }
  }
  assert.deepStrictEqual(found, []);
});

test("controls and questions come from lib/ui, and only lib/ui imports bits-ui", () => {
  const src = new URL("../src/", import.meta.url);
  const files = readdirSync(src, { recursive: true })
    .map((f) => f.replaceAll("\\", "/"))
    .filter((f) => /\.(svelte|ts)$/.test(f) && !f.startsWith("lib/ui/"));
  assert.ok(files.some((f) => f.endsWith(".svelte")));
  const found = [];
  for (const file of files) {
    const text = readFileSync(new URL(file, src), "utf8");
    const banned = [/(?:from|import)\s*\(?\s*["']bits-ui\b/g];
    if (file.endsWith(".svelte")) banned.push(/<select\b|type=["']checkbox["']|window\.confirm\(|role=["']dialog["']/g);
    for (const pattern of banned) {
      for (const [hit] of text.matchAll(pattern)) found.push(`${file}: ${hit}`);
    }
  }
  assert.deepStrictEqual(found, []);
});

test("a button with only an icon outside lib/ui is an IconButton, which names it in a tooltip", () => {
  const src = new URL("../src/", import.meta.url);
  const files = readdirSync(src, { recursive: true })
    .map((f) => f.replaceAll("\\", "/"))
    .filter((f) => f.endsWith(".svelte") && !f.startsWith("lib/ui/"));
  assert.ok(files.length > 0);
  assert.deepStrictEqual(files.filter((f) => /\bicon-btn\b/.test(readFileSync(new URL(f, src), "utf8"))), []);
});

test("tabs and a choice of one come from ui/Segments", () => {
  const src = new URL("../src/", import.meta.url);
  const files = readdirSync(src, { recursive: true })
    .map((f) => f.replaceAll("\\", "/"))
    .filter((f) => f.endsWith(".svelte") && !f.startsWith("lib/ui/"));
  assert.ok(files.length > 0);
  // Not the selector of one, `[role="tab"]`.
  const byHand = /(?<!\[)role="tab"|class="seg"|class=\{\["seg"/;
  assert.deepStrictEqual(files.filter((f) => byHand.test(readFileSync(new URL(f, src), "utf8"))), []);
});

test("only app.css and lib/ui make something move for ever", () => {
  const src = new URL("../src/", import.meta.url);
  const files = readdirSync(src, { recursive: true })
    .map((f) => f.replaceAll("\\", "/"))
    .filter((f) => /\.(svelte|css)$/.test(f) && f !== "app.css" && !f.startsWith("lib/ui/"));
  assert.ok(files.length > 0);
  assert.deepStrictEqual(files.filter((f) => /\binfinite\b/.test(readFileSync(new URL(f, src), "utf8"))), []);
});

test("every color of the code in a diff has a contrast of at least 4.5 on a changed word", async () => {
  const viewer = readFileSync(new URL("../src/lib/diff/DiffViewer.svelte", import.meta.url), "utf8");
  const share = (name, token, base) => {
    const m = new RegExp(`--diffs-bg-${name}-override: color-mix\\(in srgb, var\\(--${token}\\) (\\d+)%, ${base}\\)`).exec(viewer);
    assert.ok(m, `no share for --diffs-bg-${name}-override in DiffViewer.svelte`);
    return Number(m[1]) / 100;
  };
  const mix = (top, under, part) =>
    "#" +
    [1, 3, 5]
      .map((i) => Math.round(parseInt(top.slice(i, i + 2), 16) * part + parseInt(under.slice(i, i + 2), 16) * (1 - part)))
      .map((c) => c.toString(16).padStart(2, "0"))
      .join("");
  const grounds = [
    ["addition", "ok"],
    ["deletion", "bad"],
  ].map(([change, token]) => {
    const line = mix(tokens[token], tokens.ground, share(change, token, "var\\(--ground\\)"));
    return mix(tokens[token], line, share(`${change}-emphasis`, token, "transparent"));
  });

  const colors = new Set();
  const walk = (node) => {
    if (!node || typeof node !== "object") return;
    if (node.settings?.foreground) colors.add(node.settings.foreground);
    Object.values(node).forEach(walk);
  };
  walk(await themes.getTheme("pierre-dark").load());
  assert.ok(colors.size > 0);
  for (const color of colors) {
    assert.match(color, /^#[\da-f]{6}$/i);
    for (const ground of grounds) assert.ok(contrast(color, ground) >= 4.5, `${color} on ${ground}: ${contrast(color, ground).toFixed(2)}`);
  }
});

test("outside lib/ui no element has a title of the browser: its tooltip is ui/tip", () => {
  const src = new URL("../src/", import.meta.url);
  const files = readdirSync(src, { recursive: true })
    .map((f) => f.replaceAll("\\", "/"))
    .filter((f) => f.endsWith(".svelte") && !f.startsWith("lib/ui/"));
  assert.ok(files.length > 0);
  const found = [];
  for (const file of files) {
    // What stands in braces goes, so that no ">" in an expression ends a tag too early.
    let text = readFileSync(new URL(file, src), "utf8").replace(/(\s)\{title\}/g, "$1title=");
    for (let last = ""; last !== text; ) [last, text] = [text, text.replace(/\{[^{}]*\}/g, "_")];
    // Elements of HTML are lowercase; `title` of a component such as Dialog is a property.
    for (const [hit] of text.matchAll(/<[a-z][\w:-]*\s(?:[^<>"]|"[^"]*")*?(?<=\s)title=/g)) found.push(`${file}: ${hit}`);
  }
  assert.deepStrictEqual(found, []);
});

test("outside lib/ui no page writes a button, field, label, dialog, separator or toggle of its own", () => {
  const src = new URL("../src/", import.meta.url);
  const files = readdirSync(src, { recursive: true })
    .map((f) => f.replaceAll("\\", "/"))
    .filter((f) => f.endsWith(".svelte") && !f.startsWith("lib/ui/"));
  assert.ok(files.length > 0);
  // Bits UI has no divider to drag: the one of the right panel is a button of its own.
  const dividers = { "lib/RightPanel.svelte": /<button\s+class=\{\["grip"/g };
  const found = [];
  for (const file of files) {
    let text = readFileSync(new URL(file, src), "utf8");
    if (dividers[file]) text = text.replace(dividers[file], "");
    for (const [hit] of text.matchAll(/<(?:button|input|textarea|label|dialog|hr)\b|\saria-pressed=/g)) found.push(`${file}: ${hit.trim()}`);
  }
  assert.deepStrictEqual(found, []);
});

test("nothing imports bits-ui/experimental/agent, which would let a script press every control", () => {
  const src = new URL("../src/", import.meta.url);
  const files = readdirSync(src, { recursive: true })
    .map((f) => f.replaceAll("\\", "/"))
    .filter((f) => /\.(svelte|ts)$/.test(f));
  assert.ok(files.length > 0);
  assert.deepStrictEqual(files.filter((f) => readFileSync(new URL(f, src), "utf8").includes("experimental/agent")), []);
});

test("what folds is ui/Fold: no <details> and no aria-expanded by hand", () => {
  const src = new URL("../src/", import.meta.url);
  const files = readdirSync(src, { recursive: true })
    .map((f) => f.replaceAll("\\", "/"))
    .filter((f) => f.endsWith(".svelte") && !f.startsWith("lib/ui/"));
  assert.ok(files.length > 0);
  // Not folds: the button that opens the verification panel, and the message box with its suggestions.
  const others = {
    "App.svelte": /icon="verify"\s+aria-expanded=/g,
    "lib/Conversation.svelte": /role="combobox"\s+aria-autocomplete="list"\s+aria-expanded=/g,
    "lib/Palette.svelte": /aria-autocomplete="list"\s+aria-expanded=/g,
  };
  const found = [];
  for (const file of files) {
    let text = readFileSync(new URL(file, src), "utf8");
    if (others[file]) text = text.replace(others[file], "");
    for (const [hit] of text.matchAll(/<(?:details|summary)\b|\saria-expanded=/g)) found.push(`${file}: ${hit.trim()}`);
  }
  assert.deepStrictEqual(found, []);
});

test("outside lib/ui nothing scrolls by itself: that is ui/Scroll", () => {
  const src = new URL("../src/", import.meta.url);
  const files = readdirSync(src, { recursive: true })
    .map((f) => f.replaceAll("\\", "/"))
    .filter((f) => /\.(svelte|css)$/.test(f) && !f.startsWith("lib/ui/"));
  assert.ok(files.length > 0);
  // The frames that hold terminals: they measure themselves against these, and a box round
  // the content could take its size from the terminal instead.
  const terminals = {
    "lib/Terminals.svelte": /\.terminals \{[^}]*\}/g,
    "lib/TerminalTiles.svelte": /\.(?:tiles|workers) \{[^}]*\}/g,
  };
  const found = [];
  for (const file of files) {
    let text = readFileSync(new URL(file, src), "utf8");
    if (terminals[file]) text = text.replace(terminals[file], "");
    for (const [hit] of text.matchAll(/overflow(?:-[xy])?:\s*(?:[\w-]+ )?(?:auto|scroll)\b/g)) found.push(`${file}: ${hit}`);
  }
  assert.deepStrictEqual(found, []);
});
