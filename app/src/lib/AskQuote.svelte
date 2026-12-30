<script lang="ts">
  // One small button over a selected piece of an agent's answer: it goes into the message box as a quote.
  import { t } from "./i18n";
  import { clampFloat, quoted } from "./quote";
  import Button from "./ui/Button.svelte";

  let { onquote }: { onquote: (quote: string, taskId: string) => void } = $props();

  let at: { x: number; y: number; text: string; id: string } | null = $state(null);

  /** Looked at when the selection is made, not while the pointer still draws it. */
  function look() {
    const s = getSelection();
    const text = s && !s.isCollapsed ? quoted(s.toString()) : "";
    const from = s?.anchorNode?.parentElement?.closest<HTMLElement>("[data-quote]");
    if (!s || !text || !from || from !== s.focusNode?.parentElement?.closest("[data-quote]")) return void (at = null);
    const lines = s.getRangeAt(0).getClientRects();
    const last = lines[lines.length - 1];
    if (!last) return void (at = null);
    // Below its end: above it the pointer and the first line would be covered.
    const pos = clampFloat(last, { width: window.innerWidth, height: window.innerHeight });
    at = { x: pos.x, y: pos.y, text, id: from.dataset.quote! };
  }
  const later = () => setTimeout(look);
  function onKeyDown(e: KeyboardEvent) {
    if (e.key !== "Escape" || !at) return;
    e.preventDefault();
    e.stopPropagation();
    getSelection()?.removeAllRanges();
    at = null;
  }
  function take() {
    if (!at) return;
    onquote(at.text, at.id);
    getSelection()?.removeAllRanges();
    at = null;
  }
</script>

<svelte:document onpointerup={later} onkeyup={(e) => e.shiftKey && later()} onselectionchange={() => getSelection()?.isCollapsed && (at = null)} />
<svelte:window onkeydowncapture={onKeyDown} onscrollcapture={() => (at = null)} onresize={() => (at = null)} />

{#if at}
  <!-- The press must not take the selection away first. -->
  <div class="float" style:left="{at.x}px" style:top="{at.y}px" role="presentation" onpointerdown={(e) => e.preventDefault()} onmousedown={(e) => e.preventDefault()}>
    <Button small onclick={take}>{t("Ask about this", "Tanyakan ini")}</Button>
  </div>
{/if}

<style>
  .float > :global(button) { color: var(--text); }
  .float { position: fixed; z-index: 4; border-radius: var(--radius-in); background: var(--panel-2); box-shadow: var(--shadow-popover); animation: list-in 150ms ease-out; }
</style>
