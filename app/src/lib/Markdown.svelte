<script lang="ts">
  import { t } from "./i18n";
  import { fileAt } from "./files";
  import { parse, type Inline } from "./markdown";
  import Checkbox from "./ui/Checkbox.svelte";
  import CopyButton from "./ui/CopyButton.svelte";
  import Separator from "./ui/Separator.svelte";
  import Scroll from "./ui/Scroll.svelte";
  import WebLink from "./ui/WebLink.svelte";
  import { webAddress, webParts } from "./web";
  import Button from "./ui/Button.svelte";

  let { text, top = 4, picked, onpick }: {
    text: string;
    top?: number;
    /** With these, each numbered point has a box to pick it, known by its line. */
    picked?: number[];
    onpick?: (line: number, on: boolean) => void;
  } = $props();
  const blocks = $derived(parse(text));

  // Headings sit below the window's own headings: level 1 is aria `top` (4 by default), level 3 and up is aria `top + 2`.
  function ariaLevel(level: number): number {
    return Math.min(level, 3) + top - 1;
  }
</script>

<div class="md">
  {#each blocks as b, i (i)}
    {#if b.type === "heading"}
      <div class="h h{ariaLevel(b.level)}" role="heading" aria-level={ariaLevel(b.level)}>{@render spans(b.content)}</div>
    {:else if b.type === "paragraph"}
      <!-- One line: white space of the template would show, because of pre-wrap. -->
      <p class="para">{#each b.lines as line, n (n)}{#if n > 0}<br />{/if}{@render spans(line)}{/each}</p>
    {:else if b.type === "code"}
      <div class="code">
        <div class="code-head">
          <span>{b.lang}</span>
          <CopyButton text={b.text} label={t("Copy the code", "Salin kode")} />
        </div>
        <Scroll axis="both" label={t("Code", "Kode")}><pre><code>{b.text}</code></pre></Scroll>
      </div>
    {:else if b.type === "list"}
      <svelte:element this={b.ordered ? "ol" : "ul"} start={b.ordered ? b.start : undefined}>
        {#each b.items as item, n (n)}
          <li value={b.ordered ? item.num : undefined}>
            {#if picked && b.ordered}
              <span class="pick"><Checkbox checked={picked.includes(item.line)} onchange={(on) => onpick?.(item.line, on)}><span class="sr-only">{t(`Point ${item.num}`, `Poin ${item.num}`)}</span></Checkbox></span>
            {/if}
            {@render spans(item.content)}
            {#each item.sub as list, m (m)}
              <svelte:element this={list.ordered ? "ol" : "ul"}>
                {#each list.items as sub, p (p)}
                  <li value={list.ordered ? sub.num : undefined}>{@render spans(sub.content)}</li>
                {/each}
              </svelte:element>
            {/each}
          </li>
        {/each}
      </svelte:element>
    {:else if b.type === "quote"}
      <blockquote>
        {#each b.lines as line, n (n)}<p>{@render spans(line)}</p>{/each}
      </blockquote>
    {:else if b.type === "table"}
      <Scroll class="table" axis="both" label={t("Table", "Tabel")}>
        <table>
          <thead>
            <tr>{#each b.header as cell, n (n)}<th scope="col">{@render spans(cell)}</th>{/each}</tr>
          </thead>
          <tbody>
            {#each b.rows as row, r (r)}
              <tr>{#each row as cell, n (n)}<td>{@render spans(cell)}</td>{/each}</tr>
            {/each}
          </tbody>
        </table>
      </Scroll>
    {:else}
      <Separator />
    {/if}
  {/each}
</div>

{#snippet spans(nodes: Inline[], linked = false)}
  {#each nodes as node, k (k)}
    {#if node.type === "text"}{#if linked}{node.text}{:else}{#each webParts(node.text) as part, p (p)}{#if typeof part === "string"}{part}{:else}<WebLink href={part.href}>{part.shown}</WebLink>{/if}{/each}{/if}
    {:else if node.type === "code"}{const at = $derived(fileAt(node.text))}{#if at}<Button variant="bare" class="file-ref" data-file={at.file} data-at={at.line ?? undefined}><code>{node.text}</code></Button>{:else}<code>{node.text}</code>{/if}
    {:else if node.type === "bold"}<strong>{@render spans(node.children, linked)}</strong>
    {:else if node.type === "italic"}<em>{@render spans(node.children, linked)}</em>
    {:else}{const href = $derived(webAddress(node.href))}{#if href}<WebLink {href}>{@render spans(node.children, true)}</WebLink>{:else}{@render spans(node.children, true)} <span class="addr">({node.href})</span>{/if}
    {/if}
  {/each}
{/snippet}

<style>
  .md { line-height: 1.55; overflow-wrap: anywhere; }
  .md p, .md ul, .md ol, .md blockquote, .md .code, .md :global(.table), .md :global(.ui-separator) { margin: 6px 0; }
  .md .para { white-space: pre-wrap; }
  .md ul, .md ol { padding-left: 22px; }
  .md li + li { margin-top: 3px; }
  .md code { font-family: var(--mono); font-size: 12px; background: var(--panel-2); border-radius: var(--radius-xs); padding: 0 4px; }
  .md :global(.file-ref) { display: inline; min-height: 0; min-width: 0; padding: 0; border: none; background: transparent; color: inherit; font: inherit; border-radius: var(--radius-xs); vertical-align: baseline; }
  .md :global(.file-ref:focus-visible) { outline: 2px solid var(--accent); outline-offset: 1px; }
  .h { font-weight: 550; margin: 10px 0 4px; }
  .h4, .h5 { font-size: 14px; }
  .h6 { font-size: 13px; }
  /* The words of a point stand beside its box, also from their second line on. */
  li:has(> .pick) { position: relative; padding-left: 26px; }
  .pick { position: absolute; top: 2px; left: 0; }
  .pick > :global(.ui-toggle) { gap: 0; }
  .pick :global(.ui-checkbox) { margin: 0; }
  .code { border-radius: var(--radius-sm); background: var(--panel); }
  .code-head {
    position: relative; /* holds the text for screen readers of ui/CopyButton */
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 8px;
    padding: 1px 2px 0 10px;
    font-size: var(--text-xs);
    color: var(--muted);
  }
  .code pre { margin: 0; padding: 6px 10px 8px; }
  .code pre code { font-family: var(--mono); font-size: 12px; background: none; padding: 0; }
  blockquote { padding-left: 10px; border-left: 2px solid var(--line); color: var(--muted); }
  blockquote p { margin: 2px 0; }
  table { padding: 4px 6px; border-spacing: 0; background: var(--panel); border-radius: var(--radius-sm); font-size: var(--text-sm); }
  th, td { padding: 4px 10px; text-align: left; vertical-align: top; }
  th { color: var(--muted); font-size: var(--text-xs); font-weight: 400; }
  .addr { color: var(--muted); font-size: 12px; overflow-wrap: anywhere; }
</style>
