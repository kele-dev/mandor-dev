<script lang="ts">
  // What an agent still needs, in a word, and the button that gets it.
  import type { AgentSpec } from "./api";
  import { t } from "./i18n";
  import type { AgentState } from "./ready";
  import { store } from "./store.svelte";
  import Button from "./ui/Button.svelte";
  import Dot from "./ui/Dot.svelte";
  import Spinner from "./ui/Spinner.svelte";

  let { agent, state, onUseLogin, quiet = false }: {
    agent: AgentSpec;
    /** null while it is looked for. */
    state: AgentState | null;
    /** Given only where the rules allow the login. */
    onUseLogin?: () => void;
    /** Says nothing of an agent that is ready. */
    quiet?: boolean;
  } = $props();
</script>

{#if state?.need === "mode"}
  {#if agent.auth === "api_key"}
    <Button small onclick={() => { store.keyFor = agent.cli; store.view = "settings"; }}>{t("Open Settings", "Buka Pengaturan")}</Button>
  {/if}
  {#if onUseLogin}
    <Button small onclick={onUseLogin}>{t("Use my Codex login", "Pakai login Codex-ku")}</Button>
  {/if}
{:else if state?.need === "install" && store.installable(agent.cli)}
  <Button small onclick={() => (store.installing = agent.cli)}>{t("Install", "Pasang")}</Button>
{:else if state?.need === "login"}
  <Button small onclick={() => (store.signingIn = agent.cli)}>{t("Sign in", "Masuk")}</Button>
{/if}
{#if !quiet || state?.need !== "ready"}
  <span class="state">
    {#if !state}
      <Spinner />{t("Checking…", "Memeriksa…")}
    {:else}
      <Dot tone={state.need === "ready" ? "ok" : state.need === "install" ? "bad" : "warn"} />{state.need === "ready" ? t("Ready", "Siap") : state.need === "install" ? t("Not installed", "Belum terpasang") : state.need === "login" ? t("Not signed in", "Belum login") : t("Not ready", "Belum siap")}
    {/if}
  </span>
{/if}

<style>
  .state { display: inline-flex; flex: none; gap: 7px; align-items: center; color: var(--muted); font-size: var(--text-xs); }
</style>
