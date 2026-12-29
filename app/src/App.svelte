<script lang="ts">
  import { onMount, tick } from "svelte";
  import { open } from "@tauri-apps/plugin-dialog";
  import { errorText, folderName } from "./lib/api";
  import { t } from "./lib/i18n";
  import { store, type View } from "./lib/store.svelte";
  import Workers from "./lib/Workers.svelte";
  import Usage from "./lib/Usage.svelte";
  import Settings from "./lib/Settings.svelte";
  import About from "./lib/About.svelte";
  import CenterTabs from "./lib/CenterTabs.svelte";
  import TeamBar from "./lib/TeamBar.svelte";
  import Conversation from "./lib/Conversation.svelte";
  import Teams from "./lib/Teams.svelte";
  import StatusLine from "./lib/StatusLine.svelte";
  import FirstRun from "./lib/FirstRun.svelte";
  import ConfirmQuit from "./lib/ConfirmQuit.svelte";
  import Sidebar from "./lib/Sidebar.svelte";
  import RightPanel from "./lib/RightPanel.svelte";
  import Button from "./lib/ui/Button.svelte";
  import { tip } from "./lib/ui/tip";
  import IconButton from "./lib/ui/IconButton.svelte";
  import TooltipProvider from "./lib/ui/TooltipProvider.svelte";
  import UpdateBanner from "./lib/UpdateBanner.svelte";
  import { fromTerminal } from "./lib/termstate.svelte";
  import { keepsBrowserMenu } from "./lib/contextmenu";
  import Confirm from "./lib/ui/Confirm.svelte";
  import { answer, asking } from "./lib/ui/ask.svelte";

  /** Below this window width the right panel floats over the conversation. */
  const MIN_CENTER = 480;

  let width = $state(1120);
  let panelEl: HTMLDivElement | null = $state(null);
  let panelBtn: HTMLElement | null = $state(null);
  let wasPanelOpen = false;

  // Move focus into the panel on an explicit open; on close its toggle gets the focus that went away with the
  // panel. The active tab is the target, not the resize grip; view changes do not steal focus.
  $effect(() => {
    const open = store.panelOpen;
    if (open === wasPanelOpen) return;
    const opened = open;
    wasPanelOpen = open;
    if (opened) {
      void tick().then(() => {
        const target =
          panelEl?.querySelector<HTMLElement>('[role="tab"][aria-selected="true"]') ??
          panelEl?.querySelector<HTMLElement>('button:not(.grip), [href], input, select, textarea, [tabindex]:not([tabindex="-1"])');
        target?.focus();
      });
    } else if (document.activeElement === document.body) {
      panelBtn?.focus();
    }
  });

  onMount(() => {
    void store.init();
  });

  // Quitting and the first run go before an open question.
  $effect(() => {
    if ((store.showFirstRun || store.confirmQuit) && asking()) answer(false);
  });

  async function pickFolder() {
    try {
      const path = await open({ directory: true, multiple: false, title: t("Choose a project folder", "Pilih folder proyek") });
      if (typeof path === "string") await store.openFolder(path);
    } catch (e) {
      store.error = errorText(e);
    }
  }

  const pages = $derived<Partial<Record<View, string>>>({
    teams: t("Team", "Tim"),
    workers: t("Workers", "Pekerja"),
    usage: t("Usage", "Pemakaian"),
    settings: t("Settings", "Pengaturan"),
    about: t("About", "Tentang"),
  });

  const inConversation = $derived(store.view === "conversation");
  const showPanel = $derived(inConversation && store.panelOpen && !!store.current);
  const sidebarW = $derived(store.sidebarOpen ? 260 : 0);
  const overlay = $derived(showPanel && width - sidebarW - store.panelWidth < MIN_CENTER);
  const overlayW = $derived(Math.min(store.panelWidth, width - 24));
  const overlayCoversSidebar = $derived(overlay && overlayW > width - sidebarW);
  const columns = $derived(
    [store.sidebarOpen ? "var(--sidebar-w)" : "", "minmax(0, 1fr)", showPanel && !overlay ? `${store.panelWidth}px` : ""]
      .filter(Boolean)
      .join(" "),
  );
  const focusEntry = $derived(store.focusTask ? store.entries.find((e) => e.task_id === store.focusTask) : undefined);

  /** The panel lives next to the conversation: opening it from another page goes back there. */
  function panel(open: boolean, tab?: "diff" | "workers") {
    if (open && store.current) store.view = "conversation";
    store.setPanel(open, tab);
  }

  function onContextMenu(e: MouseEvent) {
    const target = e.target instanceof Element ? e.target : null;
    const selection = getSelection();
    const node = selection && !selection.isCollapsed ? selection.getRangeAt(0).commonAncestorContainer : null;
    const selected = node instanceof Element ? node : node?.parentElement;
    const keep = keepsBrowserMenu({
      dev: import.meta.env.DEV,
      terminal: fromTerminal(e),
      onSelection: !!target && !!selected?.contains(target),
      target,
    });
    if (!keep) e.preventDefault();
  }

  function onKey(e: KeyboardEvent) {
    if (store.showFirstRun || store.confirmQuit || asking()) return;
    if (!e.ctrlKey || e.altKey) return;
    // Ctrl+` switches between the conversation and the terminal, also from inside it.
    if (e.code === "Backquote" && !e.shiftKey) {
      e.preventDefault();
      if (store.current && store.terminalReady) {
        store.view = "conversation";
        store.centerTab = store.centerTab === "terminal" ? "chat" : "terminal";
      }
      return;
    }
    // Every other key typed in the terminal belongs to the program running there.
    if (fromTerminal(e)) return;
    const k = e.key.toLowerCase();
    if (k === "b" && !e.shiftKey) {
      e.preventDefault();
      store.toggleSidebar();
    } else if (k === "j" && !e.shiftKey) {
      e.preventDefault();
      panel(!showPanel);
    } else if (k === "d" && e.shiftKey) {
      e.preventDefault();
      panel(true, "diff");
    } else if (k === "t" && !e.shiftKey) {
      e.preventDefault();
      panel(!(showPanel && store.panelTab === "workers"), "workers");
    }
  }
</script>

<svelte:window onkeydown={onKey} oncontextmenu={onContextMenu} bind:innerWidth={width} />

<TooltipProvider disabled={store.showFirstRun || store.confirmQuit || !!asking()}>
  <div class="shell" style:grid-template-columns={columns} inert={store.showFirstRun || store.confirmQuit || asking()}>
    {#if store.sidebarOpen}
      <Sidebar onPickFolder={pickFolder} inert={overlayCoversSidebar} />
    {/if}

    <main inert={overlay}>
      <header class={{ folder: inConversation && !!store.current }}>
        {#if !store.sidebarOpen}
          <IconButton icon="sidebar" label={t("Open the sidebar (Ctrl+B)", "Buka sidebar (Ctrl+B)")} onclick={() => store.toggleSidebar()} />
        {/if}
        <h1 class="crumbs" {@attach tip(inConversation ? (store.current ?? "") : "")}>
          {#if !inConversation}
            {pages[store.view] ?? ""}
          {:else if store.current}
            <span class={focusEntry ? "muted" : ""}>{folderName(store.current)}</span>
            {#if focusEntry}<span class="sep">/</span><span class="task">{focusEntry.goal}</span>{/if}
          {:else}
            {t("Conversation", "Percakapan")}
          {/if}
        </h1>
        {#if inConversation && store.current}
          <TeamBar />
          <CenterTabs />
          <IconButton
            bind:ref={panelBtn}
            icon="panel"
            class={{ on: store.panelOpen }}
            label={store.panelOpen
              ? t("Close the panel (Ctrl+J)", "Tutup panel (Ctrl+J)")
              : t("Open the Diff and Workers panel (Ctrl+J)", "Buka panel Diff dan Pekerja (Ctrl+J)")}
            onclick={() => store.setPanel(!store.panelOpen)}
          />
        {/if}
      </header>
      <section class="content">
        <UpdateBanner />
        {#if store.error}
          <div class="banner bad" role="alert">
            <span>{store.error}</span>
            <Button small onclick={() => (store.error = null)}>{t("Close", "Tutup")}</Button>
          </div>
        {/if}
        {#each store.info?.warnings ?? [] as w (w)}
          <div class="banner warn" role="status">{w}</div>
        {/each}
        {#if store.view === "conversation"}
          <Conversation onPickFolder={pickFolder} />
        {:else if store.view === "teams"}
          <Teams onPickFolder={pickFolder} />
        {:else if store.view === "workers"}
          <Workers />
        {:else if store.view === "usage"}
          <Usage />
        {:else if store.view === "about"}
          <About />
        {:else}
          <Settings />
        {/if}
      </section>
      <StatusLine />
    </main>

    {#if showPanel}
      <div bind:this={panelEl} class={["right", { overlay }]} style:width={overlay ? `${overlayW}px` : undefined}>
        <RightPanel />
      </div>
    {/if}
  </div>

  {#if store.showFirstRun}
    <FirstRun onPickFolder={pickFolder} />
  {:else if store.confirmQuit}
    <ConfirmQuit />
  {/if}
  <Confirm />
</TooltipProvider>

<style>
  .shell {
    display: grid;
    height: 100%;
    position: relative;
  }
  main { container: main / inline-size; display: grid; grid-template-rows: auto 1fr auto; grid-template-columns: minmax(0, 1fr); min-width: 0; min-height: 0; }
  header {
    display: flex;
    align-items: center;
    gap: 8px;
    height: 44px;
    padding: 0 10px 0 16px;
    border-bottom: 1px solid var(--line);
  }
  /* One row for a folder: its name, how it is worked on, and its two views. A narrow window has two. */
  .folder { gap: 8px 12px; }
  .folder .crumbs { flex: 0 1 auto; min-width: 0; }
  .folder > :global(.teambar) { flex: 1 0 auto; }
  @container main (max-width: 820px) {
    .folder { flex-wrap: wrap; gap: 4px 8px; height: auto; padding-top: 7px; padding-bottom: 6px; }
    .folder .crumbs { flex: 1 1 0; }
    .folder > :global(.teambar) { order: 1; flex: 1 1 100%; }
  }
  .crumbs {
    flex: 1;
    margin: 0;
    font-size: var(--text-md);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .crumbs .sep { color: var(--muted); margin: 0 6px; font-weight: 400; }
  .crumbs .task { font-weight: 500; }
  .content { overflow: hidden; min-height: 0; display: flex; flex-direction: column; }
  .banner {
    display: flex;
    justify-content: space-between;
    gap: 12px;
    padding: 6px 16px;
    border-bottom: 1px solid var(--line);
    background: var(--panel);
    margin-bottom: 8px;
  }
  .right { min-width: 0; min-height: 0; height: 100%; }
  .right.overlay {
    position: absolute;
    top: 0;
    right: 0;
    bottom: 0;
    z-index: 5;
    box-shadow: -12px 0 32px rgba(0, 0, 0, 0.45);
  }
</style>
