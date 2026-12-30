<script lang="ts">
  // Why the changes of a task wait, what the folder's check said and what a try to apply them met. Under
  // the card in the conversation, or in the Diff panel while that shows them.
  import type { HoldReason, WriteOutcome } from "./api";
  import { number, t } from "./i18n";
  import Fold from "./ui/Fold.svelte";
  import Scroll from "./ui/Scroll.svelte";

  let { write, part, partly = false, asked = false }: {
    write: WriteOutcome;
    /** The agent stopped with a question: it did not fail. */
    asked?: boolean;
    /** Only why they wait, which stands over the list of files, or only the rest, under it. */
    part?: "why" | "check";
    /** Only some of the files go, or went, to the folder. */
    partly?: boolean;
  } = $props();

  function heldText(reason: HoldReason): string {
    switch (reason) {
      case "manual_mode":
        return t("Write with approval mode: the changes wait for you.", "Mode tulis dengan persetujuan: perubahan menunggu kamu.");
      case "test_task":
        return t("Changes from the tester are not applied automatically. Apply them yourself if needed.", "Perubahan dari penguji tidak diterapkan otomatis. Terapkan sendiri kalau perlu.");
      case "worker_failed":
        if (asked) return t("What the agent has so far is held, since it stopped with a question.", "Hasil sejauh ini ditahan, karena agennya berhenti untuk bertanya.");
        return t("The agent did not finish well, so the changes are held.", "Agen tidak selesai dengan baik, jadi perubahannya ditahan.");
      case "accept_failed":
        return t("The check failed, so the changes are held.", "Cek gagal, jadi perubahannya ditahan.");
      case "out_of_scope":
        return t("Some files are outside the part this task may change, so the changes are held.", "Ada file di luar bagian yang boleh diubah, jadi perubahannya ditahan.");
    }
  }
</script>

{#if part !== "check"}
<!-- A failed check is told above the card, and its line below is red. -->
{#if write.held && write.held !== "manual_mode" && write.held !== "accept_failed" && write.state === "pending"}<div class="muted line">{heldText(write.held)}</div>{/if}
{#if write.state === "conflict"}
  <div class="warn line">
    {#if !write.files.length}
      {write.note ?? t("Mandor could not read these changes.", "Mandor tidak bisa membaca perubahan ini.")}
    {:else}
      {t(
        "Your folder changed in the same places since this task started. Nothing was overwritten.",
        "Foldermu berubah di tempat yang sama sejak tugas ini mulai. Tidak ada yang ditimpa.",
      )}
    {/if}
  </div>
{/if}
{/if}
{#if part !== "why"}
{#if write.state === "undone" && write.committed}
  <div class="warn line">
    {t(
      `Undone in your folder, but commit ${write.committed.id} still holds the changes. Save to Git takes them back there too.`,
      `Di foldermu sudah diurungkan, tapi commit ${write.committed.id} masih berisi perubahannya. Simpan ke Git mengurungkannya di sana juga.`,
    )}
  </div>
{/if}
{#each [{ label: t("Setup", "Persiapan"), o: write.setup }, { label: t("Check", "Cek"), o: write.accept }] as { label, o } (label)}
  {#if o}
    <Fold class={["accept", o.passed ? "passed" : "failed"]}>
      {#snippet title()}
        {label} <code>{o.command}</code>
        {o.passed
          ? t("passed", "lulus")
          : o.timed_out
            ? t("stopped because it took too long", "dihentikan karena terlalu lama")
            : t(`failed (code ${o.exit_code ?? "?"})`, `gagal (kode ${o.exit_code ?? "?"})`)}
        · {number(o.duration_ms / 1000, { minimumFractionDigits: 1, maximumFractionDigits: 1 })} {t("s", "dtk")}
      {/snippet}
      {#if o.output_tail}<Scroll class="tail" axis="both" label={t(`Output of ${o.command}`, `Output ${o.command}`)}><pre>{o.output_tail}</pre></Scroll>{/if}
    </Fold>
  {/if}
{/each}
{#if write.accept && partly}
  <div class="muted line">{t("The check ran on all of these changes together, not on a part of them.", "Cek dijalankan untuk semua perubahan ini sekaligus, bukan untuk sebagian saja.")}</div>
{/if}
{#if write.note && write.state !== "conflict" && !write.conflicts?.length}
  <!-- They fit the folder: something else kept Mandor from applying them, and Git's own words say what. -->
  <div class="muted line">{write.state === "pending" ? t("The last try to apply these did not work:", "Percobaan terakhir untuk menerapkannya belum berhasil:") : ""} {write.note}</div>
{/if}
{/if}

<style>
  .line { margin-top: 6px; font-size: var(--text-sm); overflow-wrap: anywhere; }
  .line + :global(.accept), :global(.accept) { margin-top: 8px; font-size: var(--text-sm); }
  :global(.accept.passed > .ui-fold-title) { color: var(--muted); }
  :global(.accept.failed > .ui-fold-title) { color: var(--bad); }
  :global(.accept .tail) { max-height: 260px; margin: 4px 0; background: var(--bg); border-radius: var(--radius-sm); }
  pre { margin: 0; padding: 6px 8px; font-size: 12px; white-space: pre-wrap; }
</style>
