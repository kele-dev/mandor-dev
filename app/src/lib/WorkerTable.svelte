<script lang="ts">
  import { authLabel, type Detection, type WorkersReport } from "./api";
  import { t } from "./i18n";
  import { store } from "./store.svelte";
  import { tip } from "./ui/tip";
  import AgentMark from "./ui/AgentMark.svelte";
  import Button from "./ui/Button.svelte";
  import Dot from "./ui/Dot.svelte";
  import Fold from "./ui/Fold.svelte";
  import Icon from "./ui/Icon.svelte";

  let { report, detection = null, bare = false }: {
    report: WorkersReport;
    detection?: Detection | null;
    /** Without a box of its own. */
    bare?: boolean;
  } = $props();

  const extra = (cli: string) => detection?.clis.find((c) => c.cli === cli);
</script>

{#if report.in_ci}
  <p class="warn">{t("The CI variable is set, so subscription modes are off.", "Variabel CI menyala, jadi mode langganan dimatikan.")}</p>
{/if}
<ul class={["workers", { bare }]}>
  {#each report.workers as w (w.cli)}
    {const more = $derived(extra(w.cli))}
    {const modes = $derived(more?.modes.length ? more.modes : w.modes.map((m) => ({ auth: m.auth, usable: m.usable, text: m.reason })))}
    {const ready = $derived(w.installed && modes.some((m) => m.usable))}
    <li>
      <Fold>
        {#snippet row(props)}
          <Button {...props} variant="bare" class="worker">
            <AgentMark cli={w.cli} />
            <span>{w.name}</span>
            {#if w.experimental}<span class="muted small">{w.enabled ? t("experimental", "eksperimental") : t("experimental, off", "eksperimental, mati")}</span>{/if}
            <span class="state"><Dot tone={ready ? "ok" : w.installed ? "warn" : "muted"} />{ready ? t("Ready", "Siap") : w.installed ? t("Needs a login", "Perlu login") : t("Not installed", "Belum terpasang")}</span>
            <span class={["turn", { open: props["aria-expanded"] === "true" || props["aria-expanded"] === true }]}><Icon name="chevronRight" size={14} /></span>
          </Button>
        {/snippet}
        <div class="more">
          {#each modes as m (m.auth)}
            {const state = $derived(m.usable ? t("Can be used", "Bisa dipakai") : t("Cannot be used", "Tidak bisa dipakai"))}
            <div class="mode">
              <span class={m.usable ? "ok" : "muted"} {@attach tip(state)}><Icon name={m.usable ? "check" : "close"} size={14} label={state} /></span>
              <span>{authLabel(m.auth)}{#if m.text}<span class="muted">: {m.text}</span>{/if}</span>
            </div>
          {/each}
          {#if w.installed}
            <div class="muted small where">
              {[more?.version && `${t("Version", "Versi")} ${more.version}`, w.path].filter(Boolean).join(" · ")}
            </div>
          {:else}
            <div class="muted small">{t("Mandor looks for the command", "Mandor mencari perintah")} <code>{w.program ?? w.cli}</code> {t("on PATH.", "di PATH.")}</div>
            {#if store.installable(w.cli)}
              <div class="get"><Button small onclick={() => (store.installing = w.cli)}>{t(`Install ${w.name}`, `Pasang ${w.name}`)}</Button></div>
            {/if}
          {/if}
        </div>
      </Fold>
    </li>
  {/each}
</ul>

<style>
  .workers { list-style: none; margin: 0; padding: 6px; background: var(--panel); border-radius: var(--radius); container-type: inline-size; }
  .bare { padding: 0; background: transparent; }
  .workers :global(:where(.worker)) { display: flex; gap: 10px; align-items: center; width: 100%; min-height: 38px; padding: 0 8px; background: transparent; font-size: var(--text-sm); text-align: left; }
  .state { display: inline-flex; flex: 1; justify-content: flex-end; align-items: center; gap: 7px; color: var(--muted); font-size: var(--text-xs); }
  .turn { color: var(--muted); }
  .more { display: flex; flex-direction: column; gap: 5px; padding: 2px 8px 12px 38px; font-size: var(--text-sm); }
  .mode { display: flex; gap: 7px; }
  .mode > :first-child { flex: none; display: grid; align-items: center; height: 1lh; }
  .small { font-size: var(--text-xs); }
  .get { margin-top: 5px; }
  .where { overflow-wrap: anywhere; }
  /* A narrow pane cannot fit the name, the disclosure and the readiness on one line. */
  @container (max-width: 300px) {
    .workers :global(:where(.worker)) { flex-wrap: wrap; }
    .workers :global(:where(.worker) .state) { flex: 1 0 100%; order: 1; justify-content: flex-start; padding-left: 30px; }
    .turn { order: 0; margin-left: auto; }
  }
</style>
