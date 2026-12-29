<script lang="ts">
  // The right panel next to the conversation: Diff, Workers and Notes tabs, closed with Ctrl+J
  // and resized by dragging its left edge.
  import DiffPanel from "./DiffPanel.svelte";
  import { commandName } from "./recipient";
  import { t } from "./i18n";
  import NotesPanel from "./NotesPanel.svelte";
  import { PANEL_MAX, PANEL_MIN, store, type PanelTab } from "./store.svelte";
  import Grip from "./ui/Grip.svelte";
  import Icon, { type IconName } from "./ui/Icon.svelte";
  import Segments from "./ui/Segments.svelte";
  import WorkersPanel from "./WorkersPanel.svelte";
  import IconButton from "./ui/IconButton.svelte";

  const tabs = $derived<{ id: PanelTab; label: string; icon: IconName; key: string }[]>([
    { id: "diff", label: "Diff", icon: "diff", key: "Ctrl+Shift+D" },
    { id: "workers", label: t("Running", "Berjalan"), icon: "workers", key: "Ctrl+T" },
    { id: "notes", label: t("Notes", "Catatan"), icon: "file", key: `/${commandName("notes")}` },
  ]);

  const counts = $derived<Record<PanelTab, number>>({
    diff: 0,
    workers: store.liveAll().length,
    notes: store.project?.notes?.length ?? 0,
  });
  const unseen = $derived(!!store.current && !!store.unseenNotes[store.current]);
</script>

<aside class="panel">
  <Grip
    side="left"
    value={store.panelWidth}
    label={t("Change the panel width (drag, or left and right arrows)", "Ubah lebar panel (seret, atau panah kiri dan kanan)")}
    about={t("Drag to change the width", "Seret untuk mengubah lebar")}
    onmove={(w) => (store.panelWidth = Math.min(PANEL_MAX, Math.max(PANEL_MIN, w)))}
    onend={(w) => store.setPanelWidth(w)}
  />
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
        {#if i.id === "notes" && unseen}<span class="mark" aria-hidden="true"></span><span class="sr-only">{t("new note from @main", "catatan baru dari @utama")}</span>{/if}
      {/snippet}
    </Segments>
    <span class="spacer"></span>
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
    padding-right: 8px;
  }
  .tabs {
    container-type: inline-size;
    display: flex;
    align-items: center;
    gap: 2px;
    min-height: 44px;
    padding: 0;
    --control-h: 28px;
    --control-h-sm: 24px;
  }
  .tabbody { margin-bottom: 28px; overflow: hidden; background: var(--bg); border-radius: var(--radius); display: flex; flex-direction: column; flex: 1; min-height: 0; min-width: 0; }
  .tabs :global(.seg > button) {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 0 10px;
  }
  .count { font-variant-numeric: tabular-nums; }
  .mark { width: 6px; height: 6px; border-radius: 50%; background: var(--text); }
  .spacer { flex: 1; }
</style>
