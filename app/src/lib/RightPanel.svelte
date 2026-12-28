<script lang="ts">
  // The right panel next to the conversation: Diff, Workers and Notes tabs, closed with Ctrl+J
  // and resized by dragging its left edge.
  import { tick } from "svelte";
  import DiffPanel from "./DiffPanel.svelte";
  import { commandName } from "./recipient";
  import { t } from "./i18n";
  import NotesPanel from "./NotesPanel.svelte";
  import { store, type PanelTab } from "./store.svelte";
  import Icon, { type IconName } from "./ui/Icon.svelte";
  import Kbd from "./ui/Kbd.svelte";
  import WorkersPanel from "./WorkersPanel.svelte";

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

  function tabKey(e: KeyboardEvent) {
    if (!["ArrowLeft", "ArrowRight", "Home", "End"].includes(e.key)) return;
    const ids = tabs.map((tab) => tab.id);
    const now = ids.indexOf(store.panelTab);
    const next =
      e.key === "Home"
        ? ids[0]!
        : e.key === "End"
          ? ids[ids.length - 1]!
          : ids[(now + (e.key === "ArrowRight" ? 1 : -1) + ids.length) % ids.length]!;
    e.preventDefault();
    store.setPanel(true, next);
    void tick().then(() => document.getElementById(`panel-tab-${next}`)?.focus());
  }
</script>

<aside class="panel">
  <button
    class={["grip", { dragging }]}
    aria-label={t("Change the panel width (drag, or left and right arrows)", "Ubah lebar panel (seret, atau panah kiri dan kanan)")}
    title={t("Drag to change the width", "Seret untuk mengubah lebar")}
    onpointerdown={startDrag}
    onkeydown={keyResize}
  ></button>
  <div class="tabs">
    <div class="seg" role="tablist" tabindex="-1" aria-label={t("Right panel", "Panel kanan")} onkeydown={tabKey}>
      {#each tabs as tab (tab.id)}
        <button
          id={`panel-tab-${tab.id}`}
          role="tab"
          aria-controls={`panel-panel-${tab.id}`}
          aria-selected={store.panelTab === tab.id}
          tabindex={store.panelTab === tab.id ? 0 : -1}
          class="tab"
          title={tab.key}
          onclick={() => store.setPanel(true, tab.id)}
        >
          <Icon name={tab.icon} size={15} />
          {tab.label}
          {#if counts[tab.id]}<span class="count">{counts[tab.id]}</span>{/if}
          {#if tab.id === "notes" && unseen}<span class="mark" aria-hidden="true"></span><span class="sr-only">{t("new note from @main", "catatan baru dari @main")}</span>{/if}
        </button>
      {/each}
    </div>
    <span class="spacer"></span>
    <span class="hint"><Kbd>Ctrl+J</Kbd></span>
    <button class="icon-btn" aria-label={t("Close the panel (Ctrl+J)", "Tutup panel (Ctrl+J)")} title={t("Close the panel (Ctrl+J)", "Tutup panel (Ctrl+J)")} onclick={() => store.setPanel(false)}>
      <Icon name="close" size={15} />
    </button>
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
  .grip::before { content: ""; position: absolute; left: 11px; top: 0; bottom: 0; width: 2px; background: var(--line); }
  .grip:hover::before, .grip.dragging::before { background: var(--line-strong); }
  .grip:focus-visible::before { background: var(--text); }
  .grip:focus-visible { outline: 2px solid var(--text); outline-offset: -2px; }
  .tabs {
    container-type: inline-size;
    display: flex;
    align-items: center;
    gap: 2px;
    padding: 6px 8px;
    --control-h-sm: 28px;
    border-bottom: 1px solid var(--line);
    background: var(--panel);
  }
  .tabbody { display: flex; flex-direction: column; flex: 1; min-height: 0; min-width: 0; }
  .tab {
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
