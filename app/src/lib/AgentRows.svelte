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

  let { team, onUseLogin }: { team: Team; onUseLogin?: (index: number) => void } = $props();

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
        <span class="sign">
          {#if !r.state}
            <Spinner />
          {:else}
            <Dot tone={r.state.need === "ready" ? "ok" : r.state.need === "install" ? "bad" : "warn"} />
          {/if}
        </span>
        <AgentMark cli={r.agent.cli} />
        <strong>{r.role}</strong>
        <span class="muted">{CLI_NAMES[r.agent.cli]} · {authLabel(r.agent.auth, store.providerName(r.agent.provider))}</span>
        <span class="state">
          {#if !r.state}
            {t("Checking…", "Memeriksa…")}
          {:else if r.state.need === "ready"}
            {t("Ready", "Siap")}
            {#if r.helper >= 0 && r.agent.auth === "subscription" && r.state.text}<span class="muted">{" "}· {r.state.text}</span>{/if}
          {:else if r.state.need === "install"}
            {#if PACKAGES[r.agent.cli]}
              {t("Not installed. In a terminal, run", "Belum terpasang. Di terminal, jalankan")} <code>npm install -g {PACKAGES[r.agent.cli]}</code>
            {:else}
              {t("Not installed.", "Belum terpasang.")}
            {/if}
          {:else if r.state.need === "login"}
            {t("Not signed in. In a terminal, run", "Belum login. Di terminal, jalankan")} <code>{r.agent.cli}</code> {t("and sign in", "lalu login")}
          {:else}
            {r.state.text}
          {/if}
        </span>
        {#if r.state?.need === "mode"}
          {#if r.agent.auth === "api_key"}
            <Button small onclick={() => (store.view = "settings")}>{t("Open Settings", "Buka Pengaturan")}</Button>
          {/if}
          {#if onUseLogin && canUseLogin(team, r.helper, store.detection)}
            <Button small onclick={() => keepFocus(() => onUseLogin(r.helper))}>{t("Use my Codex login", "Pakai login Codex-ku")}</Button>
          {/if}
        {/if}
      </li>
    {/each}
  </ul>
  {#if missing || store.detectError}
    <Button small disabled={store.detecting} onclick={() => keepFocus(() => store.detect())}>{#if store.detecting}<Spinner />{/if}{store.detecting ? t("Checking…", "Memeriksa…") : t("Check again", "Periksa lagi")}</Button>
  {/if}
  {#if store.detectError}<p class="bad" role="alert">{store.detectError}</p>{/if}
</div>

<style>
  .agents { font-size: var(--text-sm); }
  ul { list-style: none; margin: 0 0 6px; padding: 0; }
  li { position: relative; display: flex; flex-wrap: wrap; gap: 2px 8px; align-items: center; padding: 4px 0 4px 20px; }
  .sign { position: absolute; left: 0; top: 4px; display: grid; align-items: center; height: 20px; }
  .state { flex: 1 1 14rem; min-width: 0; overflow-wrap: anywhere; }
  p { margin: 6px 0 0; }
</style>
