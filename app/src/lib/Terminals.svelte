<script lang="ts">
  // The folder's terminals, side by side, each running one agent of its team.
  import { onDestroy, onMount, tick } from "svelte";
  import { CLI_NAMES, errorText } from "./api";
  import { mentionLabel, t } from "./i18n";
  import { store } from "./store.svelte";
  import { terms } from "./terminal.svelte";
  import TerminalView from "./TerminalView.svelte";
  import { MAX_TERMINALS, terminalAgents, terminalColumns, terminalNames, type TerminalAgent } from "./terminals";
  import { panelKeys, termKeys, termStatus } from "./termstate.svelte";
  import Button from "./ui/Button.svelte";
  import Menu from "./ui/Menu.svelte";
  import Loading from "./ui/Loading.svelte";
  import Scroll from "./ui/Scroll.svelte";

  let { project }: { project: string } = $props();

  let width = $state(0);
  /** The running terminals are read: a running agent is never hidden behind a second one. */
  let loaded = $state(terms.loaded);
  let failure = $state<string | null>(null);
  let gone = false;

  const helpers = $derived(store.team ? store.mentionsOf(store.team.id) : []);
  // A sign-in whose helper left the team has no tile, and must not run unseen.
  const keys = $derived(termKeys(project).filter((key) => !termStatus[key]!.login || !helpers.includes(termStatus[key]!.agent)));
  const names = $derived(terminalNames(keys.map((key) => termStatus[key]!.agent)));
  const agents = $derived(terminalAgents(store.team, store.team ? store.mentionsOf(store.team.id) : []));
  const full = $derived(keys.length >= MAX_TERMINALS);
  const addLabel = $derived(t("Open another terminal", "Buka terminal lain"));

  const agentText = (a: TerminalAgent) => `@${mentionLabel(a.agent)} · ${CLI_NAMES[a.cli]}`;

  async function add(agent: string) {
    const key = terms.open(project, agent);
    // The tile of a new session is in the page after this.
    await tick();
    terms.focus(key);
  }

  async function load() {
    failure = null;
    try {
      await terms.ready();
    } catch (e) {
      failure = errorText(e);
      return;
    }
    if (gone) return;
    loaded = true;
    if (!panelKeys(project).length && agents.some((a) => a.agent === "utama")) terms.open(project, "utama");
    await tick();
    const key = terms.last(project);
    if (key !== undefined) terms.focus(key);
  }

  onMount(() => void load());
  onDestroy(() => (gone = true));
</script>

{#snippet picker()}
  <Menu
    small
    text="+ Terminal"
    label={addLabel}
    tip={full ? t("This folder already has 4 terminals. Close one first.", "Folder ini sudah punya 4 terminal. Tutup salah satu dulu.") : addLabel}
    disabled={full}
    items={agents.map((a) => ({ id: a.agent, label: agentText(a) }))}
    onpick={(agent) => !full && void add(agent)}
  />
{/snippet}

<div class="column">
  {#if loaded}
    {#if keys.length > 1}
      <p class="shared muted">{t("Same folder: two agents can change the same file.", "Foldernya sama: dua agen bisa mengubah file yang sama.")}</p>
    {/if}
    <div class={["terminals", { two: terminalColumns(keys.length, width) === 2 }]} bind:clientWidth={width}>
      {#each keys as key, i (key)}
        <section class="cell" aria-label={names[i]}>
          <TerminalView
            termKey={key}
            name={names[i]!}
            alone={keys.length === 1}
            extra={i === 0 && agents.length ? picker : undefined}
          />
        </section>
      {:else}
        <div class="none">
          <Scroll>
            <div class="pad">
              {#if agents.length}
                <p class="muted">{t("No terminal is open.", "Belum ada terminal yang terbuka.")}</p>
                <div class="choices">
                  {#each agents as a (a.agent)}
                    <Button small data-after-close onclick={() => add(a.agent)}>{agentText(a)}</Button>
                  {/each}
                </div>
              {:else}
                <p class="muted">
                  {t(
                    "This team has no agent that can run in a terminal (Claude Code or Codex).",
                    "Tim ini tidak punya agen yang bisa berjalan di terminal (Claude Code atau Codex).",
                  )}
                </p>
              {/if}
            </div>
          </Scroll>
        </div>
      {/each}
    </div>
  {:else}
    <div class="none">
      <Scroll>
        <div class="pad">
          {#if failure === null}
            <Loading text={t("Reading the running terminals…", "Membaca terminal yang masih berjalan…")} />
          {:else}
            <p class="bad" role="alert">
              {t(`The running terminals cannot be read: ${failure}`, `Terminal yang masih berjalan tidak bisa dibaca: ${failure}`)}
            </p>
            <Button variant="primary" small onclick={load}>{t("Try again", "Coba lagi")}</Button>
          {/if}
        </div>
      </Scroll>
    </div>
  {/if}
</div>

<style>
  .column { display: flex; flex-direction: column; height: 100%; min-height: 0; }
  .shared { margin: 0; padding: 2px 8px 2px 12px; font-size: var(--text-xs); }
  .terminals {
    flex: 1;
    min-height: 0;
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    grid-auto-rows: minmax(160px, 1fr);
    gap: 8px;
    min-width: 0;
    overflow: auto;
  }
  .two { grid-template-columns: repeat(2, minmax(0, 1fr)); }
  .two .cell:nth-child(odd):last-child { grid-column: 1 / -1; }
  .cell, .none { min-width: 0; min-height: 0; overflow: hidden; background: var(--ground); border-radius: var(--radius); }
  .none { flex: 1; display: flex; flex-direction: column; }
  .pad { padding: 16px; }
  .choices { display: flex; flex-wrap: wrap; gap: 8px; }
</style>
