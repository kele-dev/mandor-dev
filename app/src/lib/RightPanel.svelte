<script lang="ts">
  // The right panel next to the conversation: Diff, Workers and Notes tabs, closed with Ctrl+J
  // and resized by dragging its left edge.
  import DiffPanel from "./DiffPanel.svelte";
  import { commandName } from "./recipient";
  import { t } from "./i18n";
  import NotesPanel from "./NotesPanel.svelte";
  import { store, type PanelTab } from "./store.svelte";
  import { tip } from "./ui/tip";
  import Icon, { type IconName } from "./ui/Icon.svelte";
  import Kbd from "./ui/Kbd.svelte";
  import Segments from "./ui/Segments.svelte";
  import WorkersPanel from "./WorkersPanel.svelte";
  import IconButton from "./ui/IconButton.svelte";

  const tabs = $derived<{ id: PanelTab; label: string; icon: IconName; key: string }[]>([
    { id: "diff", label: "Diff", icon: "diff", key: "Ctrl+Shift+D" },
    { id: "workers", label: t("Workers", "Pekerja"), icon: "workers", key: "Ctrl+T" },
    { id: "notes", label: t("Notes", "Catatan"), icon: "file", key: `/${commandName("notes")}` },
  ]);

  const counts = $derived<Record<PanelTab, number>>({
    diff: 0,
    workers: store.liveAll().length,
    notes: store.project?.notes?.length ?? 0,
  });
  const unseen = $derived(!!store.current && !!store.unseenNotes[store.current]);

  let dragging = $state(false);
  function startDrag(e: PointerEvent) {
    const handle = e.currentTarget as HTMLElement;
    handle.setPointerCapture(e.pointerId);
    const startX = e.clientX;
    const startW = store.panelWidth;
    dragging = true;
    const move = (ev: PointerEvent) => {
      store.panelWidth = Math.min(900, Math.max(320, startW + (startX - ev.clientX)));
    };
    const up = () => {
      dragging = false;
      store.setPanelWidth(store.panelWidth);
      handle.removeEventListener("pointermove", move);
      handle.removeEventListener("pointerup", up);
    };
    handle.addEventListener("pointermove", move);
    handle.addEventListener("pointerup", up);
  }

  function keyResize(e: KeyboardEvent) {
    if (e.key === "ArrowLeft") store.setPanelWidth(store.panelWidth + 24);
    else if (e.key === "ArrowRight") store.setPanelWidth(store.panelWidth - 24);
  }

</script>

<aside class="panel">
  <button
    class={["grip", { dragging }]}
    aria-label={t("Change the panel width (drag, or left and right arrows)", "Ubah lebar panel (seret, atau panah kiri dan kanan)")}
    {@attach tip(t("Drag to change the width", "Seret untuk mengubah lebar"))}
    onpointerdown={startDrag}
    onkeydown={keyResize}
  ></button>
  <div class="tabs">
    <Segments
      kind="tabs"
      ids="panel"
      label={t("Right panel", "Panel kanan")}
      items={tabs.map((tab) => ({ id: tab.id, label: tab.label, tip: tab.key }))}
      value={store.panelTab}
      onchange={(id) => store.setPanel(true, id)}
    >
      {#snippet item(i)}
        <Icon name={tabs.find((tab) => tab.id === i.id)!.icon} size={15} />
        {i.label}
        {#if counts[i.id]}<span class="count">{counts[i.id]}</span>{/if}
        {#if i.id === "notes" && unseen}<span class="mark" aria-hidden="true"></span><span class="sr-only">{t("new note from @main", "catatan baru dari @main")}</span>{/if}
      {/snippet}
    </Segments>
    <span class="spacer"></span>
    <span class="hint"><Kbd>Ctrl+J</Kbd></span>
    <IconButton icon="close" size={15} label={t("Close the panel (Ctrl+J)", "Tutup panel (Ctrl+J)")} onclick={() => store.setPanel(false)} />
  </div>
  {#if store.panelTab === "diff"}
    <div class="tabbody" role="tabpanel" id="panel-panel-diff" aria-labelledby="panel-tab-diff"><DiffPanel /></div>
  {:else if store.panelTab === "workers"}
    <div class="tabbody" role="tabpanel" id="panel-panel-workers" aria-labelledby="panel-tab-workers"><WorkersPanel /></div>
  {:else}
    <div class="tabbody" role="tabpanel" id="panel-panel-notes" aria-labelledby="panel-tab-notes"><NotesPanel /></div>
  {/if}
</aside>

<style>
  .panel {
    position: relative;
    display: flex;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
    height: 100%;
    background: var(--bg);
    border-left: 1px solid var(--line);
  }
  .grip {
    padding: 0;
    border: none;
    border-radius: 0;
    box-shadow: none;
    min-height: 0;
    transform: none;
    background: transparent;
    position: absolute;
    left: -12px;
    top: 0;
    bottom: 0;
    width: 24px;
    cursor: col-resize;
    touch-action: none;
    z-index: 2;
  }
  .grip::before { content: ""; position: absolute; left: 11px; top: 0; bottom: 0; width: 1px; transition: background-color 150ms ease-out; }
  .grip:hover::before, .grip.dragging::before { background: var(--line-strong); }
  .grip:focus-visible::before { background: var(--text); }
  .grip:focus-visible { outline: 2px solid var(--text); outline-offset: -2px; }
  .tabs {
    container-type: inline-size;
    display: flex;
    align-items: center;
    gap: 2px;
    padding: 6px 8px;
    --control-h: 30px;
    --control-h-sm: 26px;
    border-bottom: 1px solid var(--line);
    background: var(--panel);
  }
  .tabbody { display: flex; flex-direction: column; flex: 1; min-height: 0; min-width: 0; }
  .tabs :global(.seg > button) {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 0 10px;
  }
  .count { font-variant-numeric: tabular-nums; }
  .mark { width: 6px; height: 6px; border-radius: 50%; background: var(--text); }
  /* Three tabs need the room of the key hint; the close button names the key too. */
  @container (max-width: 400px) { .hint { display: none; } }
  .spacer { flex: 1; }
  .hint { margin-right: 4px; }
</style>
