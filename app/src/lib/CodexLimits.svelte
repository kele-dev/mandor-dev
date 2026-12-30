<script lang="ts">
  // How much of the Codex plan is used, as Codex itself answers (app/src-tauri/src/limits.rs). There is no
  // row for a program that has no such figure, and none when no team uses this login.
  import { onMount } from "svelte";
  import { t } from "./i18n";
  import { store } from "./store.svelte";
  import { resetTime } from "./tasks";
  import { windowName } from "./usage";
  import AgentMark from "./ui/AgentMark.svelte";
  import Button from "./ui/Button.svelte";
  import Spinner from "./ui/Spinner.svelte";
  import { tip } from "./ui/tip";

  onMount(() => void store.askCodexLimits());
  const seen = $derived(store.codexLimits);
</script>

{#if store.usesCodexPlan}
  <div class="group">
    <div class="row limits">
      <div class="words">
        <span class="name"><AgentMark cli="codex" />{t("Codex subscription", "Langganan Codex")}</span>
        <span class="hint">{seen && !seen.why ? t(`Said by Codex at ${resetTime(seen.at / 1000)}`, `Kata Codex pukul ${resetTime(seen.at / 1000)}`) : t("Only Codex itself knows this.", "Hanya Codex sendiri yang tahu angkanya.")}</span>
      </div>
      {#if seen?.windows.length}
        <dl>
          {#each seen.windows as w (w.minutes)}
            <div>
              <dt>{windowName(w.minutes)}</dt>
              <dd class={{ warn: w.used_percent > 80 }}>{Math.round(w.used_percent)}% {t("used", "terpakai")}</dd>
              {#if w.resets_unix}<dd class="muted">{t("resets", "pulih")} {resetTime(w.resets_unix)}</dd>{/if}
            </div>
          {/each}
        </dl>
      {:else if seen}
        <span class="muted" {@attach tip(seen.why || undefined)}>{t("Codex gives no figure", "Codex tidak memberi angkanya")}</span>
      {/if}
      <Button small disabled={store.askingCodex} onclick={() => void store.askCodexLimits(true)}>{#if store.askingCodex}<Spinner />{/if}{t("Refresh", "Perbarui")}</Button>
    </div>
  </div>
{/if}

<style>
  .limits { flex-wrap: wrap; }
  .name { display: inline-flex; align-items: center; gap: 8px; }
  dl { display: grid; gap: 2px 12px; margin: 0; font-size: var(--text-sm); font-variant-numeric: tabular-nums; }
  dl > div { display: grid; grid-template-columns: subgrid; grid-column: 1 / -1; }
  dl { grid-template-columns: repeat(3, auto); }
  dt { color: var(--muted); }
  dd { margin: 0; }
</style>
