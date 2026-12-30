<script lang="ts">
  // The program with the changes of this task, while it runs in a copy of its own. The user's folder stays as it
  // is; closing this ends the program and takes the copy away (crates/mandor-runner/src/tryout.rs).
  import { showAddress } from "./address.svelte";
  import { t } from "./i18n";
  import { store, type TryRun } from "./store.svelte";
  import Button from "./ui/Button.svelte";
  import Dot from "./ui/Dot.svelte";
  import Fold from "./ui/Fold.svelte";
  import Scroll from "./ui/Scroll.svelte";
  import Spinner from "./ui/Spinner.svelte";

  let { run }: { run: TryRun } = $props();
  const failed = $derived(!!run.over && (!!run.over.why || run.over.code !== 0));
  const said = $derived(run.over?.why || run.lines.join("\n"));
  /** What went wrong stands open. */
  let open = $state<boolean | null>(null);
</script>

<div class="try" role="group" aria-label={t("Trying the changes", "Mencoba perubahan")}>
  <div class="row">
    <span class="state" role="status">
      {#if run.over}
        <Dot tone={failed ? "bad" : "muted"} />{run.over.why || run.over.code === null
          ? t("The program could not run", "Programnya tidak bisa berjalan")
          : t(`The program ended (code ${run.over.code})`, `Programnya berhenti (kode ${run.over.code})`)}
      {:else if run.stopped}
        <Spinner />{t("Stopping…", "Menghentikan…")}
      {:else if run.phase === "running"}
        <Dot tone="work" />{t("Runs in a copy with these changes", "Berjalan di salinan dengan perubahan ini")}
      {:else}
        <Spinner />{run.phase === "setup" ? t("Running the setup command…", "Menjalankan perintah persiapan…") : t("Making a copy…", "Membuat salinan…")}
      {/if}
    </span>
    {#if run.address && !run.over && !run.stopped}
      <Button small onclick={() => showAddress(run.address)}>{t("Open", "Buka")} {run.address.replace(/^https?:\/\//, "").replace(/\/$/, "")}</Button>
    {/if}
    <Button small disabled={run.stopped && !run.over} onclick={() => void store.stopTrying()}>{run.over ? t("Close", "Tutup") : t("Stop", "Hentikan")}</Button>
  </div>
  {#if said}
    <Fold bind:open={() => open ?? failed, (o) => (open = o)} title={t("What it says", "Keluarannya")}>
      <Scroll class="says" axis="both" label={t("Output of the program", "Keluaran program")}><pre>{said}</pre></Scroll>
    </Fold>
  {/if}
</div>

<style>
  .try { margin-top: 8px; padding-top: 8px; border-top: 1px solid var(--line); font-size: var(--text-sm); }
  .row { display: flex; flex-wrap: wrap; align-items: center; gap: 4px 6px; }
  .state { flex: 1 1 12rem; display: inline-flex; align-items: center; gap: 8px; min-width: 0; }
  .try :global(.says) { max-height: 200px; margin: 4px 0; background: var(--bg); border-radius: var(--radius-sm); }
  pre { margin: 0; padding: 6px 8px; font-size: 12px; white-space: pre-wrap; }
</style>
