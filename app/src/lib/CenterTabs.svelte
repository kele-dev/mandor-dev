<script lang="ts">
  // The two views of a folder: Conversation and Terminal.
  import { tick } from "svelte";
  import { reportTone, reportWords } from "./agentstatus";
  import { t } from "./i18n";
  import { store } from "./store.svelte";
  import { termReport, termRunning } from "./termstate.svelte";

  function centerTabKey(e: KeyboardEvent) {
    if (!["ArrowLeft", "ArrowRight", "Home", "End"].includes(e.key)) return;
    const tabs: ("chat" | "terminal")[] = ["chat", "terminal"];
    const now = tabs.indexOf(store.centerTab);
    const next =
      e.key === "Home"
        ? tabs[0]!
        : e.key === "End"
          ? tabs[1]!
          : tabs[(now + (e.key === "ArrowRight" ? 1 : -1) + tabs.length) % tabs.length]!;
    if (next === "terminal" && !store.terminalReady) return;
    e.preventDefault();
    store.centerTab = next;
    void tick().then(() => document.getElementById(`center-tab-${next}`)?.focus());
  }

  const report = $derived(termReport(store.current));
  const terminalTitle = $derived(
    t("This folder's agents in terminals, you do the typing (Ctrl+`)", "Agen folder ini di terminal, kamu yang mengetik (Ctrl+`)") +
      (report ? ` · ${reportWords(report)}` : ""),
  );
</script>

<div class="seg" role="tablist" tabindex="-1" aria-label={t("Middle view", "Tampilan tengah")} onkeydown={centerTabKey}>
  <button
    id="center-tab-chat"
    role="tab"
    aria-controls="center-panel-chat"
    aria-selected={store.centerTab === "chat"}
    tabindex={store.centerTab === "chat" ? 0 : -1}
    onclick={() => (store.centerTab = "chat")}
  >{t("Conversation", "Percakapan")}</button>
  <button
    id="center-tab-terminal"
    role="tab"
    aria-controls="center-panel-terminal"
    aria-selected={store.centerTab === "terminal"}
    tabindex={store.centerTab === "terminal" ? 0 : -1}
    title={terminalTitle}
    disabled={!store.terminalReady}
    onclick={() => (store.centerTab = "terminal")}
  >
    {t("Terminal", "Terminal")}{#if termRunning(store.current)}<span class={["dot", report ? reportTone(report) : "work"]} aria-hidden="true"></span><span class="sr-only">{report ? reportWords(report) : t("running", "berjalan")}</span>{/if}
  </button>
</div>

<style>
  .seg { flex: none; --control-h-sm: 28px; }
  .seg > button { padding: 0 10px; font-size: var(--text-sm); }
  .dot { display: inline-block; width: 6px; height: 6px; margin-left: 6px; border-radius: 50%; background: currentColor; vertical-align: middle; }
</style>
