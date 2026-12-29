<script lang="ts">
  import { authLabel, type Detection, type WorkersReport } from "./api";
  import { t } from "./i18n";
  import { tip } from "./ui/tip";
  import AgentMark from "./ui/AgentMark.svelte";
  import Dot from "./ui/Dot.svelte";
  import Icon from "./ui/Icon.svelte";

  let { report, detection = null }: { report: WorkersReport; detection?: Detection | null } = $props();

  const extra = (cli: string) => detection?.clis.find((c) => c.cli === cli);
</script>

{#if report.in_ci}
  <p class="warn">{t("The CI variable is set, so subscription modes are off.", "Variabel CI menyala, jadi mode langganan dimatikan.")}</p>
{/if}
<table class="grid">
  <thead>
    <tr><th>CLI</th><th>{t("Installed", "Terpasang")}</th><th>{t("Login modes per the ToS table", "Mode login menurut tabel ToS")}</th></tr>
  </thead>
  <tbody>
    {#each report.workers as w (w.cli)}
      <tr>
        <td>
          <div class="name">
            <AgentMark cli={w.cli} />
            <strong>{w.name}</strong>
            {#if w.experimental}
              <span class={["tag", w.enabled && "ok"]}>{w.enabled ? t("experimental, on", "eksperimental, menyala") : t("experimental", "eksperimental")}</span>
            {/if}
          </div>
          <div class="muted mono">{w.program ?? "-"}</div>
        </td>
        <td>
          {#if w.installed}
            <Dot tone="ok" /> <span>{t("Yes", "Ya")}</span>{#if extra(w.cli)?.version}<span class="muted mono">{" "}{extra(w.cli)?.version}</span>{/if}
            <div class="muted mono path" {@attach tip(w.path)}>{w.path}</div>
            {#if extra(w.cli) && extra(w.cli)?.saved_login !== null}
              <div class="muted">{t("Saved CLI login", "Login tersimpan CLI")}: {extra(w.cli)?.saved_login ? t("yes", "ada") : t("none", "tidak ada")}</div>
            {/if}
          {:else}
            <Dot tone="muted" /> <span class="muted">{t("Not on PATH", "Tidak ada di PATH")}</span>
          {/if}
        </td>
        <td>
          {#each extra(w.cli)?.modes ?? w.modes.map((m) => ({ auth: m.auth, usable: m.usable, text: m.reason })) as m (m.auth)}
            {const state = $derived(m.usable ? t("Can be used", "Bisa dipakai") : t("Cannot be used", "Tidak bisa dipakai"))}
            <div class="mode">
              <span class={m.usable ? "ok" : "bad"} {@attach tip(state)}><Icon name={m.usable ? "check" : "close"} size={14} label={state} /></span>
              <span><strong>{authLabel(m.auth)}</strong>{#if m.text}<span class="muted">: {m.text}</span>{/if}</span>
            </div>
          {/each}
        </td>
      </tr>
    {/each}
  </tbody>
</table>

<style>
  /* Fixed, so that a long path gets cut and the page never scrolls sideways. */
  table { table-layout: fixed; }
  th:nth-child(1) { width: 24%; }
  th:nth-child(2) { width: 32%; }
  .name { display: flex; flex-wrap: wrap; gap: 2px 6px; align-items: center; }
  .name .tag { margin-left: 0; }
  .mode { display: flex; gap: 6px; }
  .mode > :first-child { flex: none; display: grid; align-items: center; height: 1lh; }
  .path { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
</style>
