<script lang="ts">
  import { tick } from "svelte";
  import { authLabel, CLI_NAMES, helperLabel, type CliId, type Team } from "./api";
  import { t } from "./i18n";
  import AgentMark from "./ui/AgentMark.svelte";
  import Button from "./ui/Button.svelte";
  import Dot from "./ui/Dot.svelte";
  import { agentState, canUseLogin } from "./ready";
  import { store } from "./store.svelte";
  import Spinner from "./ui/Spinner.svelte";

  let { team, onUseLogin, recheck = true }: {
    team: Team;
    onUseLogin?: (index: number) => void;
    /** False: the page has its own button to look again. */
    recheck?: boolean;
  } = $props();

  const PACKAGES: Partial<Record<CliId, string>> = { codex: "@openai/codex", claude: "@anthropic-ai/claude-code" };

  let root: HTMLDivElement | undefined = $state();

  const rows = $derived(
    [team.main, ...team.helpers].map((agent, i) => ({
      agent,
      helper: i - 1,
      role: i === 0 ? t("Main agent", "Agen utama") : helperLabel(team.helpers[i - 1]!),
      state: agentState(agent, store.detection, i === 0, store.providers),
    })),
  );
  const missing = $derived(rows.some((r) => r.state && r.state.need !== "ready"));

  /** What to type in a terminal: once per program, however many agents use it. */
  const fixes = $derived.by(() => {
    const list = new Map<CliId, { words: string; command: string; then?: string }>();
    for (const { agent, state } of rows) {
      const name = CLI_NAMES[agent.cli], pack = PACKAGES[agent.cli];
      if (state?.need === "install" && pack && !store.installable(agent.cli)) list.set(agent.cli, { words: t(`To install ${name}, run this in a terminal:`, `Untuk memasang ${name}, jalankan di terminal:`), command: `npm install -g ${pack}` });
      else if (state?.need === "login") list.set(agent.cli, { words: t("In a terminal, run", "Di terminal, jalankan"), command: agent.cli, then: t("and sign in", "lalu login") });
    }
    return [...list.values()];
  });

  /** The button pressed may be disabled or gone afterwards: focus stays on the rows. */
  async function keepFocus(action: () => unknown) {
    await action();
    await tick();
    if (document.activeElement === document.body) root?.focus();
  }
</script>

<div class="agents" bind:this={root} tabindex="-1">
  <ul>
    {#each rows as r (r.helper)}
      <li>
        <AgentMark cli={r.agent.cli} />
        <div class="who">
          <span>{r.role}</span>
          <span class="muted small">{CLI_NAMES[r.agent.cli]} · {authLabel(r.agent.auth, store.providerName(r.agent.provider))}</span>
          {#if r.state?.need === "mode" || (r.state?.need === "ready" && r.helper >= 0 && r.agent.auth === "subscription" && r.state.text)}
            <div class="muted small">{r.state.text}</div>
          {/if}
        </div>
        {#if r.state?.need === "mode"}
          {#if r.agent.auth === "api_key"}
            <Button small onclick={() => (store.view = "settings")}>{t("Open Settings", "Buka Pengaturan")}</Button>
          {/if}
          {#if onUseLogin && canUseLogin(team, r.helper, store.detection)}
            <Button small onclick={() => keepFocus(() => onUseLogin(r.helper))}>{t("Use my Codex login", "Pakai login Codex-ku")}</Button>
          {/if}
        {/if}
        {#if r.state?.need === "install" && store.installable(r.agent.cli)}
          <Button small onclick={() => (store.installing = r.agent.cli)}>{t("Install", "Pasang")}</Button>
        {/if}
        <span class="state">
          {#if !r.state}
            <Spinner />{t("Checking…", "Memeriksa…")}
          {:else}
            <Dot tone={r.state.need === "ready" ? "ok" : r.state.need === "install" ? "bad" : "warn"} />{r.state.need === "ready" ? t("Ready", "Siap") : r.state.need === "install" ? t("Not installed", "Belum terpasang") : r.state.need === "login" ? t("Not signed in", "Belum login") : t("Not ready", "Belum siap")}
          {/if}
        </span>
      </li>
    {/each}
  </ul>
  {#each fixes as fix (fix.command)}
    <p class="muted small">{fix.words} <code>{fix.command}</code>{#if fix.then}{" "}{fix.then}{/if}</p>
  {/each}
  {#if recheck && (missing || store.detectError)}
    <Button small disabled={store.detecting} onclick={() => keepFocus(() => store.detect())}>{#if store.detecting}<Spinner />{/if}{store.detecting ? t("Checking…", "Memeriksa…") : t("Check again", "Periksa lagi")}</Button>
  {/if}
  {#if store.detectError}<p class="bad" role="alert">{store.detectError}</p>{/if}
</div>

<style>
  .agents { font-size: var(--text-sm); }
  ul { list-style: none; margin: 0 0 6px; padding: 0; }
  li { display: flex; gap: 10px; align-items: center; min-height: 34px; padding: 3px 0; }
  .who { flex: 1; min-width: 0; overflow-wrap: anywhere; }
  .who > :first-child { margin-right: 4px; }
  .state { display: inline-flex; flex: none; gap: 7px; align-items: center; color: var(--muted); font-size: var(--text-xs); }
  .small:not(button) { font-size: var(--text-xs); }
  p { margin: 4px 0; }
</style>
