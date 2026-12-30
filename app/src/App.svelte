<script lang="ts">
  import { onMount, tick, untrack, type Component } from "svelte";
  import { open } from "@tauri-apps/plugin-dialog";
  import { api, errorText, folderName } from "./lib/api";
  import { t } from "./lib/i18n";
  import { store, type View } from "./lib/store.svelte";
  import Help from "./lib/Help.svelte";
  import CenterTabs from "./lib/CenterTabs.svelte";
  import TeamBar from "./lib/TeamBar.svelte";
  import Conversation from "./lib/Conversation.svelte";
  import StatusLine from "./lib/StatusLine.svelte";
  import FirstRun from "./lib/FirstRun.svelte";
  import ProgramDialog from "./lib/ProgramDialog.svelte";
  import ConfirmQuit from "./lib/ConfirmQuit.svelte";
  import Sidebar from "./lib/Sidebar.svelte";
  import Palette from "./lib/Palette.svelte";
  import Guarded from "./lib/Guarded.svelte";
  import Button from "./lib/ui/Button.svelte";
  import { tip } from "./lib/ui/tip";
  import IconButton from "./lib/ui/IconButton.svelte";
  import TooltipProvider from "./lib/ui/TooltipProvider.svelte";
  import UpdateBanner from "./lib/UpdateBanner.svelte";
  import { fromTerminal } from "./lib/termstate.svelte";
  import { keySize } from "./lib/termsize";
  import { hostQuickTasks } from "./lib/quickhost";
  import { onFront, showOnTaskbar } from "./lib/taskbar";
  import { keepsBrowserMenu } from "./lib/contextmenu";
  import Confirm from "./lib/ui/Confirm.svelte";
  import OpenAddress from "./lib/ui/OpenAddress.svelte";
  import { answer, asking } from "./lib/ui/ask.svelte";
  import { dialogOpen } from "./lib/ui/Dialog.svelte";

  /** Below this window width the right panel floats over the conversation. */
  const MIN_CENTER = 480;

  let width = $state(1120);
  let panelEl: HTMLDivElement | null = $state(null);
  let panelBtn: HTMLElement | null = $state(null);
  let wasPanelOpen = false;

  function lazy<P extends Record<string, unknown> = Record<string, never>>(
    load: () => Promise<{ default: Component<P> }>,
  ) {
    let pending: Promise<Component<P>> | null = null;
    return () => (pending ??= load().then((m) => m.default));
  }
  const loadTeams = lazy<{ onPickFolder: () => void }>(() => import("./lib/Teams.svelte"));
  const loadUsage = lazy(() => import("./lib/Usage.svelte"));
  const loadFolderSettings = lazy(() => import("./lib/FolderSettings.svelte"));
  const loadSettings = lazy(() => import("./lib/Settings.svelte"));
  const loadRightPanel = lazy(() => import("./lib/RightPanel.svelte"));

  function focusPanel() {
    const target =
      panelEl?.querySelector<HTMLElement>('[role="tab"][aria-selected="true"]') ??
      panelEl?.querySelector<HTMLElement>('button:not(.grip), [href], input, select, textarea, [tabindex]:not([tabindex="-1"])');
    target?.focus();
  }

  function loadRightPanelAndFocus() {
    return loadRightPanel().then((View) => {
      if (store.panelOpen) {
        void tick().then(() => {
          if (panelEl && !panelEl.contains(document.activeElement)) focusPanel();
        });
      }
      return View;
    });
  }

  // Move focus into the panel on an explicit open; on close its toggle gets the focus that went away with the
  // panel. The active tab is the target, not the resize grip; view changes do not steal focus.
  $effect(() => {
    const open = store.panelOpen;
    if (open === wasPanelOpen) return;
    const opened = open;
    wasPanelOpen = open;
    if (opened) {
      void tick().then(focusPanel);
    } else if (document.activeElement === document.body) {
      panelBtn?.focus();
    }
  });

  onMount(() => {
    void store.init();
    // Nothing moves in a window that nobody sees (app.css).
    const seen = () => {
      document.documentElement.classList.toggle("away", document.visibilityState !== "visible");
      if (store.current && store.inSight(store.current)) store.sawFolder(store.current);
    };
    seen();
    document.addEventListener("visibilitychange", seen);
    const back = () => store.comeBack();
    const away = () => store.leave();
    window.addEventListener("focus", back);
    window.addEventListener("blur", away);
    // Windows tells it also when the page was not in the focus of the window.
    const told = onFront((front) => (front ? back() : away()));
    const quick = hostQuickTasks();
    const leave = () => store.saveDrafts();
    window.addEventListener("pagehide", leave);
    return () => {
      document.removeEventListener("visibilitychange", seen);
      window.removeEventListener("focus", back);
      window.removeEventListener("blur", away);
      void told.then((stop) => stop()).catch(() => {});
      void quick.then((stop) => stop()).catch(() => {});
      window.removeEventListener("pagehide", leave);
    };
  });

  // The taskbar button of a window that was closed to the tray is a new one, without the number: so it is set
  // again when the window comes to the front, and when it leaves it.
  $effect(() => {
    const n = store.waiting.length;
    const show = () => void showOnTaskbar(n);
    show();
    window.addEventListener("focus", show);
    window.addEventListener("blur", show);
    return () => {
      window.removeEventListener("focus", show);
      window.removeEventListener("blur", show);
    };
  });

  // A folder that is looked at has nothing new any more.
  $effect(() => {
    const project = store.current;
    void store.unseen;
    if (project && store.view === "conversation") untrack(() => store.inSight(project) && store.sawFolder(project));
  });

  // Quitting and the first run go before an open question and the list of Ctrl+K.
  $effect(() => {
    if (store.showFirstRun || store.programOpen || store.confirmQuit || asking()) store.palette = store.help = false;
    if ((store.showFirstRun || store.programOpen || store.confirmQuit) && asking()) answer(false);
  });

  async function pickFolder() {
    try {
      const path = await open({ directory: true, multiple: false, title: t("Choose a project folder", "Pilih folder proyek") });
      if (typeof path === "string") await store.openFolder(path);
    } catch (e) {
      store.error = errorText(e);
    }
  }

  // Its folder was forgotten while the page was open.
  $effect(() => {
    if (store.view === "folder" && !store.current) store.view = "conversation";
  });

  const pages = $derived<Partial<Record<View, string>>>({
    teams: t("Team", "Tim"),
    usage: t("Usage", "Pemakaian"),
    settings: t("Settings", "Pengaturan"),
  });

  const inConversation = $derived(store.view === "conversation");
  const showPanel = $derived(inConversation && store.panelOpen && !!store.current);
  const sidebarW = $derived(store.sidebarOpen ? store.sidebarWidth : 0);
  const overlay = $derived(showPanel && width - sidebarW - store.panelWidth < MIN_CENTER);
  const overlayW = $derived(Math.min(store.panelWidth, width - 24));
  const overlayCoversSidebar = $derived(overlay && overlayW > width - sidebarW);
  const columns = $derived(
    [store.sidebarOpen ? `${store.sidebarWidth}px` : "", "minmax(0, 1fr)", showPanel && !overlay ? `${store.panelWidth}px` : ""]
      .filter(Boolean)
      .join(" "),
  );

  /** The panel lives next to the conversation: opening it from another page goes back there. */
  function panel(open: boolean, tab?: "diff") {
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

  $effect(() => {
    api.zoom(store.windowSize / 100).catch((e) => (store.error = errorText(e)));
  });

  function onKey(e: KeyboardEvent) {
    if (store.showFirstRun || store.programOpen || store.confirmQuit || asking()) return;
    // The browser's own search opens for none of these keys: it does not see what is folded or not in the page.
    if ((e.key === "F3" || (e.ctrlKey && !e.altKey && (e.code === "KeyF" || e.code === "KeyG"))) && !fromTerminal(e)) e.preventDefault();
    if (store.help) {
      if (e.ctrlKey && (e.key === "/" || e.code === "Slash")) {
        e.preventDefault();
        store.help = false;
      }
      return;
    }
    if (dialogOpen() && !store.palette) return;
    // F8, as in code editors: the next one that needs you.
    if (e.key === "F8" && !e.ctrlKey && !e.altKey && !e.shiftKey && !store.palette && !fromTerminal(e)) {
      e.preventDefault();
      void store.nextWaiting();
      return;
    }
    // The panel lies over the rest of a small window: Esc closes it.
    if (e.key === "Escape" && overlay && !store.palette && !e.defaultPrevented && !fromTerminal(e)) {
      e.preventDefault();
      store.setPanel(false);
      return;
    }
    if (!e.ctrlKey || e.altKey) return;
    if (store.palette) {
      if (e.code === "KeyK" && !e.shiftKey) {
        e.preventDefault();
        store.palette = false;
      }
      return;
    }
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
    const resized = keySize(store.windowSize, e.key);
    if (resized !== null) {
      e.preventDefault();
      store.setWindowSize(resized);
      return;
    }
    const k = e.key.toLowerCase();
    // In the conversation Ctrl+F opens the bar there (Conversation.svelte).
    if (!e.shiftKey && (k === "k" || (k === "f" && (store.view !== "conversation" || store.centerTab !== "chat" || !store.current)))) {
      e.preventDefault();
      store.palette = true;
    } else if (k === "b" && !e.shiftKey) {
      e.preventDefault();
      store.toggleSidebar();
    } else if (k === "j" && !e.shiftKey) {
      e.preventDefault();
      panel(!showPanel);
    } else if (k === "d" && e.shiftKey) {
      e.preventDefault();
      panel(true, "diff");
    } else if (e.key === "/" || e.code === "Slash") {
      e.preventDefault();
      store.help = true;
    }
  }
</script>

<svelte:window onkeydown={onKey} oncontextmenu={onContextMenu} bind:innerWidth={width} />

<TooltipProvider disabled={store.showFirstRun || !!store.programOpen || store.confirmQuit || store.palette || !!asking()}>
  <div class="shell" style:grid-template-columns={columns} inert={store.showFirstRun || !!store.programOpen || store.confirmQuit || store.palette || asking()}>
    {#if store.sidebarOpen}
      <Sidebar onPickFolder={pickFolder} inert={overlayCoversSidebar} />
    {/if}

    <main inert={overlay} class={{ alone: !store.sidebarOpen }}>
      <header class={{ folder: inConversation && !!store.current }}>
        {#if !store.sidebarOpen}
          <IconButton icon="sidebar" label={t("Open the sidebar (Ctrl+B)", "Buka sidebar (Ctrl+B)")} onclick={() => store.toggleSidebar()} />
        {/if}
        <h1 class="crumbs" >
          {#if store.view === "folder" && store.current}
            <Button variant="bare" class="name" onclick={() => (store.view = "conversation")} {@attach tip(t("Back to the conversation", "Kembali ke percakapan"))}>{folderName(store.current)}</Button>
            <span class="sep">/</span>{t("Folder settings", "Setelan folder")}
          {:else if !inConversation}
            {pages[store.view] ?? ""}
          {:else if store.current}
            <Button variant="bare" class="name" onclick={() => (store.view = "folder")} {@attach tip(`${store.current} · ${t("press for the folder settings", "tekan untuk setelan folder")}`)}>
              {folderName(store.current)}
            </Button>
          {:else}
            {t("Conversation", "Percakapan")}
          {/if}
        </h1>
        {#if inConversation && store.current}
          <TeamBar />
          <span class="spacer"></span>
          <CenterTabs />
          <IconButton
            bind:ref={panelBtn}
            icon="panel"
            class={{ on: store.panelOpen }}
            label={store.panelOpen
              ? t("Close the panel (Ctrl+J)", "Tutup panel (Ctrl+J)")
              : t("Open the Diff and Notes panel (Ctrl+J)", "Buka panel Diff dan Catatan (Ctrl+J)")}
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
        {#each store.info?.warnings ?? [] as w, i (i)}
          <div class="banner warn" role="status">{w}</div>
        {/each}
        {#key store.view}
        <Guarded what={() => t("this page", "halaman ini")}>
        {#if store.view === "conversation"}
          <Conversation onPickFolder={pickFolder} />
        {:else if store.view === "teams"}
          {#await loadTeams() then Teams}<Teams onPickFolder={pickFolder} />{/await}
        {:else if store.view === "usage"}
          {#await loadUsage() then Usage}<Usage />{/await}
        {:else if store.view === "folder"}
          {#key store.current}{#await loadFolderSettings() then FolderSettings}<FolderSettings />{/await}{/key}
        {:else}
          {#await loadSettings() then Settings}<Settings />{/await}
        {/if}
        </Guarded>
        {/key}
      </section>
      <StatusLine />
    </main>

    {#if showPanel}
      <div bind:this={panelEl} class={["right", { overlay }]} style:width={overlay ? `${overlayW}px` : undefined}>
        <Guarded what={() => t("this panel", "panel ini")}>{#await loadRightPanelAndFocus() then RightPanel}<RightPanel />{/await}</Guarded>
      </div>
    {/if}
  </div>

  <!-- Stays under the question to quit: closing it would stop the program in it. The first check comes back after it. -->
  {#if store.help}<Help />{/if}
  {#if store.programOpen}
    <ProgramDialog cli={store.programOpen} login={!store.installing} onclose={() => (store.installing = store.signingIn = null)} />
  {/if}
  {#if store.confirmQuit}
    <ConfirmQuit />
  {:else if store.showFirstRun && !store.programOpen}
    <FirstRun onPickFolder={pickFolder} />
  {:else if store.palette}
    <Palette onPickFolder={pickFolder} />
  {/if}
  <Confirm />
  <OpenAddress />
</TooltipProvider>

<style>
  /* One frame round everything: the sidebar, the bar at the top and the line below it. What you work on
     lies in it as a darker sheet. */
  .shell { display: grid; height: 100%; position: relative; background: var(--ground); }
  main { container: main / inline-size; display: grid; grid-template-rows: auto 1fr auto; grid-template-columns: minmax(0, 1fr); min-width: 0; min-height: 0; padding-right: 8px; }
  .alone { padding-left: 8px; }
  header { display: flex; align-items: center; gap: 4px 8px; min-height: 44px; padding: 0 2px 0 14px; }
  .crumbs {
    flex: 0 1 auto;
    min-width: 0;
    margin: 0;
    padding: 3px 0;
    font-size: var(--text-md);
    font-weight: 500;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  /* The words stay in line with the other pages' titles. */
  .crumbs:has(> :global(.name)) { margin-left: -6px; }
  .crumbs :global(.name) { max-width: 100%; padding: 3px 6px; border-radius: var(--radius-in); background: transparent; font: inherit; overflow: hidden; text-overflow: ellipsis; }
  .crumbs :global(.name:hover) { background: var(--panel-2); }
  .crumbs .sep { color: var(--muted); margin: 0 6px 0 0; font-weight: 400; }
  .spacer { flex: 1; }
  .folder > :global(.teambar) { flex: none; }
  /* The Terminal tab has more in this bar: a row of its own when the window is narrow. */
  @container main (max-width: 820px) {
    .folder:has(> :global(.teambar.wide)) { flex-wrap: wrap; padding-top: 8px; padding-bottom: 6px; }
    .folder > :global(.teambar.wide) { order: 1; flex: 1 1 100%; margin-left: -6px; }
  }
  /* The smallest window with the largest text: the name of the folder keeps its room. */
  @container main (max-width: 440px) {
    .folder:has(> :global(.teambar)) { flex-wrap: wrap; padding-top: 8px; padding-bottom: 6px; }
    .folder > :global(.teambar) { order: 1; flex: 1 1 100%; margin-left: -6px; }
  }
  .content { overflow: hidden; min-height: 0; display: flex; flex-direction: column; background: var(--bg); border-radius: var(--radius); }
  .banner { display: flex; align-items: center; justify-content: space-between; gap: 12px; margin: 8px 8px 0; padding: 6px 12px; background: var(--panel); border-radius: var(--radius-sm); font-size: var(--text-sm); }
  .right { min-width: 0; min-height: 0; height: 100%; }
  .right.overlay {
    position: absolute;
    top: 0;
    right: 0;
    bottom: 0;
    z-index: 5;
    background: var(--ground);
    box-shadow: -12px 0 32px rgba(0, 0, 0, 0.45);
  }
</style>
