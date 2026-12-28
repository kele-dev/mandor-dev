<script lang="ts">
  import { t } from "./i18n";
  import { parse, type Inline } from "./markdown";
  import Button from "./ui/Button.svelte";
  import { scrollable } from "./ui/scrollable";
  import Separator from "./ui/Separator.svelte";

  let { text, top = 4, copyAll = true }: { text: string; top?: number; copyAll?: boolean } = $props();
  const blocks = $derived(parse(text));

  // The copy button says "Copied" (or "Copy failed") for two seconds, then "Copy" again.
  let shown = $state<{ key: string; ok: boolean } | null>(null);
  let timer: ReturnType<typeof setTimeout> | undefined;
  // Timer cleared when the answer leaves the screen, so it does not fire on a gone component.
  $effect(() => () => clearTimeout(timer));

  async function copy(key: string, value: string) {
    let ok = true;
    try {
      await navigator.clipboard.writeText(value);
    } catch {
      ok = false;
    }
    clearTimeout(timer);
    shown = { key, ok };
    timer = setTimeout(() => (shown = null), 2000);
  }

  function buttonLabel(key: string): string {
    if (shown?.key !== key) return t("Copy", "Salin");
    return shown.ok ? t("Copied", "Tersalin") : t("Copy failed", "Gagal menyalin");
  }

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
          <Button small onclick={() => copy(`code-${i}`, b.text)}>{buttonLabel(`code-${i}`)}</Button>
        </div>
        <pre {@attach scrollable(t("Code", "Kode"))}><code>{b.text}</code></pre>
      </div>
    {:else if b.type === "list"}
      <svelte:element this={b.ordered ? "ol" : "ul"} start={b.ordered ? b.start : undefined}>
        {#each b.items as item, n (n)}
          <li value={b.ordered ? item.num : undefined}>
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
      <div class="table" {@attach scrollable(t("Table", "Tabel"))}>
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
      </div>
    {:else}
      <Separator />
    {/if}
  {/each}
  {#if copyAll && text.trim()}
    <div class="foot">
      <Button small onclick={() => copy("all", text)}>{buttonLabel("all")}</Button>
    </div>
  {/if}
</div>

{#snippet spans(nodes: Inline[])}
  {#each nodes as node, k (k)}
    {#if node.type === "text"}{node.text}
    {:else if node.type === "code"}<code>{node.text}</code>
    {:else if node.type === "bold"}<strong>{@render spans(node.children)}</strong>
    {:else if node.type === "italic"}<em>{@render spans(node.children)}</em>
    {:else}{@render spans(node.children)} <span class="addr">({node.href})</span>
    {/if}
  {/each}
{/snippet}

<style>
  .md { line-height: 1.55; overflow-wrap: anywhere; }
  .md p, .md ul, .md ol, .md blockquote, .md .code, .md .table, .md :global(.ui-separator) { margin: 6px 0; }
  .md .para { white-space: pre-wrap; }
  .md ul, .md ol { padding-left: 22px; }
  .md li + li { margin-top: 2px; }
  .md code { font-family: var(--mono); font-size: 12px; background: var(--panel-2); border-radius: var(--radius-xs); padding: 0 4px; }
  .h { font-weight: 600; margin: 10px 0 4px; }
  .h4 { font-size: 15px; }
  .h5 { font-size: 14px; }
  .h6 { font-size: 13px; }
  .code { border: 1px solid var(--line); border-radius: var(--radius-sm); background: var(--panel); }
  .code-head {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 8px;
    padding: 2px 6px 0 10px;
    font-size: var(--text-xs);
    color: var(--muted);
  }
  .code pre { margin: 0; padding: 6px 10px 8px; overflow-x: auto; }
  .code pre code { font-family: var(--mono); font-size: 12px; background: none; padding: 0; }
  blockquote { padding-left: 10px; border-left: 2px solid var(--line); color: var(--muted); }
  blockquote p { margin: 2px 0; }
  .table { overflow-x: auto; }
  table { border-collapse: collapse; font-size: var(--text-sm); }
  th, td { border: 1px solid var(--line); padding: 3px 8px; text-align: left; vertical-align: top; }
  th { background: var(--panel-2); font-weight: 600; }
  .addr { color: var(--muted); font-size: 12px; overflow-wrap: anywhere; }
  .foot { display: flex; justify-content: flex-end; margin-top: 4px; }
</style>
