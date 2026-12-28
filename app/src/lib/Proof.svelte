<script lang="ts">
  // The proof of one change: which of its files the folder's check does not need.
  import { tick } from "svelte";
  import { counted, t } from "./i18n";
  import { store } from "./store.svelte";
  import Button from "./ui/Button.svelte";
  import Fold from "./ui/Fold.svelte";
  import { tip } from "./ui/tip";
  import { VerificationRun } from "./verification.svelte";
  import Spinner from "./ui/Spinner.svelte";
  import Scroll from "./ui/Scroll.svelte";

  let { taskId, project }: { taskId: string; project: string } = $props();

  let root: HTMLElement | undefined;
  // Whether the keyboard focus is inside this section; set by focus events, not by the check.
  let focusInside = false;
  const run = $derived(store.verification[project]);
  const working = $derived(run?.stage === "proof" && run.proof?.taskId === taskId);
  const stopping = $derived(working && !!run?.cancelled);
  const answer = $derived.by(() => {
    const found = run?.proof?.taskId === taskId ? run.proof.answer : null;
    // An answer of an earlier check of this folder says nothing about the check it has now.
    return found && typeof found === "object" && found.check.command !== store.project?.accept ? null : found;
  });

  function prove() {
    store.verification[project] ??= new VerificationRun(project);
    void store.verification[project].prove(taskId);
  }

  /** The pressed button is gone or disabled once the check ends: keep focus inside the section, but only if it was there. */
  async function keepFocus() {
    await tick();
    const active = document.activeElement;
    if (focusInside && (active === document.body || active?.matches(":disabled"))) root?.focus();
  }

  $effect(() => {
    void working;
    void stopping;
    void keepFocus();
  });
</script>

<section
  bind:this={root}
  tabindex="-1"
  class="proof"
  aria-label={t("What the check does not need", "Yang tidak dibutuhkan cek")}
  onfocusin={() => (focusInside = true)}
  onfocusout={(e) => {
    if (e.relatedTarget && !root?.contains(e.relatedTarget as Node)) focusInside = false;
  }}
>
  <div class="line">
    {#if working}
      <Button small disabled={stopping} onclick={() => run?.cancel()}>{t("Stop", "Hentikan")}</Button>
    {:else}
      <Button
        small
        aria-describedby={answer === null ? "proof-about" : undefined}
        disabled={!!run?.busy}
        {@attach tip(run?.busy ? t("Another check is running in this folder", "Cek lain sedang berjalan di folder ini") : undefined)}
        onclick={prove}
      >
        {answer === null ? t("Find changes the check does not need", "Cari perubahan yang tidak dibutuhkan cek") : t("Check again", "Periksa lagi")}
      </Button>
    {/if}
  </div>
  {#if !working && answer === null}
    <div class="muted small" id="proof-about">
      {t(
        "Runs the folder's check in a private copy, once with all changes and once without each file (at most 12 files).",
        "Menjalankan cek folder di salinan terpisah, sekali dengan semua perubahan dan sekali tanpa tiap file (paling banyak 12 file).",
      )}
    </div>
  {/if}
  <div class="stack" role="status">
    {#if working}
      <span><Spinner />{stopping ? t("Stopping the check…", "Menghentikan cek…") : t("Running the check without each file…", "Menjalankan cek tanpa tiap file…")}</span>
    {:else if answer && typeof answer === "object"}
      {#if !answer.check.passed}
        <div class="bad">{t("The check does not pass with all changes, so no file was left out.", "Cek tidak lulus dengan semua perubahan, jadi tidak ada file yang dikeluarkan.")}</div>
        {#if answer.check.output_tail}
          <Fold class="output" title={t("Output of the check", "Keluaran cek")}>
            <Scroll class="tail" axis="both" label={t("Output of the check", "Keluaran cek")}><pre>{answer.check.output_tail}</pre></Scroll>
          </Fold>
        {/if}
      {/if}
      {#if answer.unneeded.length}
        <div>{t("The check also passes without the change in:", "Cek tetap lulus tanpa perubahan di:")}</div>
        <ul class="list">
          {#each answer.unneeded as path (path)}
            <li>
              <Button variant="bare" class="mono path" {@attach tip(t("Show this file in the diff", "Tampilkan file ini di diff"))} onclick={() => (store.focusFile = path)}>{path}</Button>
            </li>
          {/each}
        </ul>
        <div class="muted small">{t("No check guards these changes, so read them first.", "Tidak ada cek yang menjaga perubahan ini, jadi baca ini dulu.")}</div>
      {/if}
      {#if answer.check.passed && !answer.unneeded.length && answer.needed.length}
        <div class="muted small">{t("Every file tried is needed for the check to pass.", "Semua file yang dicoba dibutuhkan agar cek lulus.")}</div>
      {/if}
      {#if answer.needed.length && answer.unneeded.length}
        <div class="muted small">{t(`The check needs the change in ${counted(answer.needed.length, "file", "files")}.`, `Cek membutuhkan perubahan di ${answer.needed.length} file.`)}</div>
      {/if}
      {#if answer.unknown.length}
        <div class="muted small">{t(`Not tried or no answer: ${answer.unknown.join(", ")}`, `Tidak dicoba atau tanpa jawaban: ${answer.unknown.join(", ")}`)}</div>
      {/if}
      {#each answer.warnings as warning}<div class="muted small message">{warning}</div>{/each}
    {/if}
  </div>
  {#if !working && typeof answer === "string"}<div class="bad message" role="alert">{answer}</div>{/if}
</section>

<style>
  .proof { display: flex; flex-direction: column; gap: 8px; margin-bottom: 16px; font-size: var(--text-sm); }
  .proof:focus-visible { outline: 2px solid var(--text); outline-offset: 2px; }
  .line { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; }
  .stack { display: flex; flex-direction: column; gap: 6px; }
  .list { margin: 0; padding: 0; list-style: none; display: flex; flex-direction: column; gap: 2px; }
  .list :global(:where(.path)) { text-align: left; max-width: 100%; white-space: normal; overflow-wrap: anywhere; }
  .message { white-space: pre-wrap; overflow-wrap: anywhere; }
  .small:not(button) { font-size: var(--text-xs); }
  .proof :global(.output) { font-size: var(--text-xs); }
  .proof :global(.tail) { max-height: 10rem; margin: 4px 0; }
  .proof pre { margin: 0; font-size: var(--text-xs); white-space: pre-wrap; overflow-wrap: anywhere; }
</style>
