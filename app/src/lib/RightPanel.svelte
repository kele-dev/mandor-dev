<script lang="ts">
  // The right panel next to the conversation: Diff and Workers tabs, closed with Ctrl+J
  // and resized by dragging its left edge.
  import { tick } from "svelte";
  import DiffPanel from "./DiffPanel.svelte";
  import { t } from "./i18n";
  import { store, type PanelTab } from "./store.svelte";
  import Icon, { type IconName } from "./ui/Icon.svelte";
  import Kbd from "./ui/Kbd.svelte";
  import WorkersPanel from "./WorkersPanel.svelte";

  const tabs = $derived<{ id: PanelTab; label: string; icon: IconName; key: string }[]>([
    { id: "diff", label: "Diff", icon: "diff", key: "Ctrl+Shift+D" },
    { id: "workers", label: t("Workers", "Pekerja"), icon: "workers", key: "Ctrl+T" },
  ]);

  const liveCount = $derived(store.liveAll().length);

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
  <div class="tabs" role="tablist" tabindex="-1" aria-label={t("Right panel", "Panel kanan")} onkeydown={tabKey}>
    {#each tabs as tab (tab.id)}
      <button
        id={`panel-tab-${tab.id}`}
        role="tab"
        aria-controls={`panel-panel-${tab.id}`}
        aria-selected={store.panelTab === tab.id}
        tabindex={store.panelTab === tab.id ? 0 : -1}
        class={["tab", { on: store.panelTab === tab.id }]}
        title={tab.key}
        onclick={() => store.setPanel(true, tab.id)}
      >
        <Icon name={tab.icon} size={15} />
        {tab.label}
        {#if tab.id === "workers" && liveCount}<span class="count">{liveCount}</span>{/if}
      </button>
    {/each}
    <span class="spacer"></span>
    <span class="hint"><Kbd>Ctrl+J</Kbd></span>
    <button class="icon-btn" aria-label={t("Close the panel (Ctrl+J)", "Tutup panel (Ctrl+J)")} title={t("Close the panel (Ctrl+J)", "Tutup panel (Ctrl+J)")} onclick={() => store.setPanel(false)}>
      <Icon name="close" size={15} />
    </button>
  </div>
  {#if store.panelTab === "diff"}
    <div class="tabbody" role="tabpanel" id="panel-panel-diff" aria-labelledby="panel-tab-diff"><DiffPanel /></div>
  {:else}
    <div class="tabbody" role="tabpanel" id="panel-panel-workers" aria-labelledby="panel-tab-workers"><WorkersPanel /></div>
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
  .grip:hover::before, .grip.dragging::before, .grip:focus-visible::before { background: var(--accent); }
  .grip:focus-visible { outline: 2px solid var(--accent); outline-offset: -2px; }
  .tabs {
    display: flex;
    align-items: center;
    gap: 2px;
    padding: 6px 8px;
    border-bottom: 1px solid var(--line);
    background: var(--panel);
  }
  .tabbody { display: flex; flex-direction: column; flex: 1; min-height: 0; min-width: 0; }
  .tab {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    background: transparent;
    border-color: transparent;
    color: var(--muted);
    height: 28px;
    padding: 0 10px;
  }
  .tab.on { color: var(--text); background: var(--panel-2); border-color: var(--line); }
  .count { font-size: 11px; background: var(--accent); color: #1a1a1a; border-radius: 8px; padding: 0 5px; line-height: 16px; }
  .spacer { flex: 1; }
  .hint { margin-right: 4px; }
</style>
