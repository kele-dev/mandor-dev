import { test } from "node:test";
import assert from "node:assert/strict";
import { parse } from "../src/lib/markdown.ts";

const txt = (text) => ({ type: "text", text });

test("headings, paragraphs and rules", () => {
  assert.deepStrictEqual(parse("# Judul\n\nBaris satu\nbaris dua\n\n---"), [
    { type: "heading", level: 1, content: [txt("Judul")] },
    { type: "paragraph", lines: [[txt("Baris satu")], [txt("baris dua")]] },
    { type: "rule" },
  ]);
});

test("fenced code keeps its language and text", () => {
  assert.deepStrictEqual(parse("```ts\nconst a = 1;\n```"), [
    { type: "code", lang: "ts", text: "const a = 1;" },
  ]);
});

test("lists, numbered and with one level below", () => {
  assert.deepStrictEqual(parse("1. satu\n   - sub\n2. dua"), [
    {
      type: "list",
      ordered: true,
      start: 1,
      items: [
        { content: [txt("satu")], num: 1, line: 0, sub: [{ ordered: false, items: [{ content: [txt("sub")], num: 1 }] }] },
        { content: [txt("dua")], num: 2, line: 2, sub: [] },
      ],
    },
  ]);
});

test("quotes", () => {
  assert.deepStrictEqual(parse("> kutip\n> kedua"), [
    { type: "quote", lines: [[txt("kutip")], [txt("kedua")]] },
  ]);
});

test("tables", () => {
  assert.deepStrictEqual(parse("| a | b |\n| --- | --- |\n| 1 | 2 |"), [
    {
      type: "table",
      header: [[txt("a")], [txt("b")]],
      rows: [[[txt("1")], [txt("2")]]],
    },
  ]);
});

test("inline code, bold, italic and links with their address", () => {
  assert.deepStrictEqual(parse("**tebal** *miring* `kode` [situs](https://x.test)"), [
    {
      type: "paragraph",
      lines: [
        [
          { type: "bold", children: [txt("tebal")] },
          txt(" "),
          { type: "italic", children: [txt("miring")] },
          txt(" "),
          { type: "code", text: "kode" },
          txt(" "),
          { type: "link", children: [txt("situs")], href: "https://x.test" },
        ],
      ],
    },
  ]);
});

test("an open fence runs to the end of the text as code", () => {
  assert.deepStrictEqual(parse("```js\nkode **x**\na_b_c"), [
    { type: "code", lang: "js", text: "kode **x**\na_b_c" },
  ]);
});

test("an escaped pipe stays inside its cell", () => {
  assert.deepStrictEqual(parse("| x \\| y | z |\n| --- | --- |"), [
    { type: "table", header: [[txt("x | y")], [txt("z")]], rows: [] },
  ]);
});

test("raw HTML is shown as text", () => {
  assert.deepStrictEqual(parse("<script>alert(1)</script>"), [
    { type: "paragraph", lines: [[txt("<script>alert(1)</script>")]] },
  ]);
});

test("underscores inside words stay as they are", () => {
  assert.deepStrictEqual(parse("my_file_name dan _miring_"), [
    {
      type: "paragraph",
      lines: [[txt("my_file_name dan "), { type: "italic", children: [txt("miring")] }]],
    },
  ]);
});

test("unfinished emphasis stays plain text", () => {
  assert.deepStrictEqual(parse("**tanpa tutup"), [
    { type: "paragraph", lines: [[txt("**tanpa tutup")]] },
  ]);
});

test("a line of 48,000 characters parses in under a second", () => {
  const line = "*a [b `c".repeat(6000);
  const started = performance.now();
  const blocks = parse(line);
  const elapsed = performance.now() - started;
  assert.equal(blocks.length, 1);
  assert.ok(elapsed < 1000, `took ${elapsed.toFixed(0)} ms`);
});

const para = (...lines) => ({ type: "paragraph", lines: lines.map((l) => [txt(l)]) });

test("a numbered list keeps its numbers", () => {
  assert.deepStrictEqual(parse("5. lima\n7. tujuh")[0].items.map((i) => i.num), [5, 7]);
  assert.deepStrictEqual(parse("1. a\n1. b\n1. c")[0].items.map((i) => i.num), [1, 2, 3]);
});

test("a numbered sub-list stays numbered; a change of kind starts a new one", () => {
  const [list] = parse("- langkah\n  1. satu\n  2. dua\n  - titik");
  assert.deepStrictEqual(list.items[0].sub, [
    { ordered: true, items: [{ content: [txt("satu")], num: 1 }, { content: [txt("dua")], num: 2 }] },
    { ordered: false, items: [{ content: [txt("titik")], num: 1 }] },
  ]);
});

test("stars and underscores of names and globs stay", () => {
  for (const line of [
    "Ubah __init__.py dan __main__.py",
    "src/**/*.ts dan test/**/*.ts",
    "src/*.ts and lib/*.ts",
    "**/*.ts,**/*.js",
  ]) {
    assert.deepStrictEqual(parse(line), [para(line)], line);
  }
  assert.deepStrictEqual(parse("(**_x_**)")[0].lines[0][1], {
    type: "bold",
    children: [{ type: "italic", children: [txt("x")] }],
  });
});

test("the words after a fence's language stay", () => {
  assert.equal(parse("```rust src/main.rs\nx\n```")[0].lang, "rust src/main.rs");
});

test("no table without a matching separator, and # signs alone are text", () => {
  assert.deepStrictEqual(parse("jalankan a || b\n---"), [para("jalankan a || b"), { type: "rule" }]);
  assert.deepStrictEqual(parse("#"), [para("#")]);
});

test("leading spaces of a paragraph line stay", () => {
  assert.deepStrictEqual(parse("    let a = 1;\n  b"), [para("    let a = 1;", "  b")]);
});
