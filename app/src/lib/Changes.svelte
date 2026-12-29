<script lang="ts">
  // The "changed files" card under a task that wrote: how many files and lines changed, a
  // compact folder tree, the accept check, and Apply, Discard and Undo. The diff itself
  // opens in the right panel.
  import type { FileDiff, HoldReason, WriteOutcome } from "./api";
  import ChangeActions from "./ChangeActions.svelte";
  import { counted, number, t } from "./i18n";
  import { store } from "./store.svelte";
  import { diffStat, fileTree } from "./tasks";
  import Button from "./ui/Button.svelte";
  import Checkbox from "./ui/Checkbox.svelte";
  import Fold from "./ui/Fold.svelte";
  import { tip } from "./ui/tip";
  import Badge from "./ui/Badge.svelte";
  import Icon from "./ui/Icon.svelte";
  import Scroll from "./ui/Scroll.svelte";

  let { taskId, write }: { taskId: string; write: WriteOutcome } = $props();

  /** Rows of the tree shown before the "more lines" button. */
  const TREE_ROWS = 8;
  let showAll = $state(false);

  type Tone = "ok" | "warn" | "bad" | "muted";

  function stateBadge(state: string): { label: string; tone: Tone } {
    switch (state) {
      case "no_changes":
        return { label: t("no files changed", "tidak ada file yang diubah"), tone: "muted" };
      case "pending":
        return { label: t("waiting for you", "menunggu kamu"), tone: "warn" };
      case "applied":
        return { label: t("applied", "sudah diterapkan"), tone: "ok" };
      case "conflict":
        return { label: t("cannot be applied yet", "belum bisa diterapkan"), tone: "warn" };
      case "discarded":
        return { label: t("discarded", "dibuang"), tone: "muted" };
      case "undone":
        return { label: t("undone", "diurungkan"), tone: "muted" };
      default:
        return { label: state, tone: "muted" };
    }
  }

  function heldText(reason: HoldReason): string {
    switch (reason) {
      case "manual_mode":
        return t("Write with approval mode: the changes wait for you.", "Mode tulis dengan persetujuan: perubahan menunggu kamu.");
      case "test_task":
        return t("Changes from the tester are not applied automatically. Apply them yourself if needed.", "Perubahan dari penguji tidak diterapkan otomatis. Terapkan sendiri kalau perlu.");
      case "worker_failed":
        return t("The agent did not finish well, so the changes are held.", "Agen tidak selesai dengan baik, jadi perubahannya ditahan.");
      case "accept_failed":
        return t("The check failed, so the changes are held.", "Cek gagal, jadi perubahannya ditahan.");
      case "out_of_scope":
        return t("Some files are outside the part this task may change, so the changes are held.", "Ada file di luar bagian yang boleh diubah, jadi perubahannya ditahan.");
    }
  }

  const stat = $derived(diffStat(write.files));
  const tree = $derived(fileTree(write.files));
  const left = $derived(write.state === "applied" ? (write.left_out ?? []) : []);
  const takesBack = $derived(write.state === "applied" || write.state === "discarded");
  const picked = $derived(store.picking[taskId] ?? null);
  const badge = $derived(left.length ? { label: t("applied in part", "diterapkan sebagian"), tone: "ok" as const } : stateBadge(write.state));
  const focused = $derived(store.panelOpen && store.panelTab === "diff" && store.focusTask === taskId);

  const clash = $derived(new Set(write.conflicts ?? []));
</script>

{#snippet fileRow(f: FileDiff, name: string, depth: number)}
  <div class="pick">
  {#if picked}
    <Checkbox checked={picked.includes(f.path)} onchange={(on) => store.pickFile(taskId, f.path, on)}><span class="sr-only">{t(`Apply ${f.path}`, `Terapkan ${f.path}`)}</span></Checkbox>
  {/if}
  <Button variant="bare" class="file" style="padding-left: {depth * 14 + 4}px" onclick={() => store.openDiff(taskId, f.path)} {@attach tip(f.path)}>
    <span class="name">{name}</span>
    {#if f.change === "added"}<span class="add">{t("new", "baru")}</span>{:else if f.change === "deleted"}<span class="bad">{t("deleted", "dihapus")}</span>{/if}
    {#if clash.has(f.path)}<span class="warn">{t("clashes with your folder", "bentrok dengan foldermu")}</span>{/if}
    {#if !f.in_scope}<span class="bad">{t("outside the chosen part", "di luar bagian yang boleh diubah")}</span>{/if}
    <span class="spacer"></span>
    {#if f.additions != null}
      <span class="add">+{f.additions}</span><span class="del">−{f.deletions}</span>
    {:else}
      <span class="muted">{t("binary", "biner")}</span>
    {/if}
  </Button>
  </div>
{/snippet}

{#snippet treeRows(rows: typeof tree)}
  {#each rows as r, i (i)}
    {#if r.file}
      {@render fileRow(r.file, r.name, r.depth)}
    {:else}
      <div class="dir muted" style:padding-left="{r.depth * 14 + 4}px">
        <Icon name="folder" size={13} />{r.name}
      </div>
    {/if}
  {/each}
{/snippet}

{#if write.files.length || write.accept || write.setup || write.state === "conflict"}
  <div class={["card", { focused }]}>
    <div class="row">
      <span>{stat.files
          ? t(`${counted(stat.files, "file", "files")} changed`, `${stat.files} file berubah`)
          : write.state === "conflict"
            ? t("Changes not saved", "Perubahan tidak tersimpan")
            : t("No files changed", "Tidak ada file berubah")}</span>
      {#if stat.files}
        <span class="stat"><span class="add">+{stat.additions}</span><span class="del">−{stat.deletions}</span></span>
      {/if}
      <span class="spacer"></span>
      <Badge tone={badge.tone}>{badge.label}</Badge>
    </div>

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

    {#if tree.length}
      <div class="tree">
        {@render treeRows(tree.slice(0, TREE_ROWS))}
        {#if tree.length > TREE_ROWS}
          <Fold bind:open={showAll} above>
            {#snippet row(props)}
              <Button {...props} variant="ghost" small class="more">
                {showAll
                  ? t("Show fewer", "Ringkas")
                  : t(`${counted(tree.length - TREE_ROWS, "more line", "more lines")}`, `${tree.length - TREE_ROWS} baris lainnya`)}
              </Button>
            {/snippet}
            {@render treeRows(tree.slice(TREE_ROWS))}
          </Fold>
        {/if}
      </div>
    {/if}
    {#if left.length}
      <div class="muted line">{t(`Not applied: ${counted(left.length, "file", "files")}`, `Tidak diterapkan: ${left.length} file`)}</div>
      <div class="tree left">{@render treeRows(fileTree(left))}</div>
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

    {#if write.accept && (left.length || picked)}
      <div class="muted line">{t("The check ran on all of these changes together, not on a part of them.", "Cek dijalankan untuk semua perubahan ini sekaligus, bukan untuk sebagian saja.")}</div>
    {/if}
    {#if write.note && write.state !== "conflict" && !clash.size}
      <!-- They fit the folder: something else kept Mandor from applying them, and Git's own words say what. -->
      <div class="muted line">{write.state === "pending" ? t("The last try to apply these did not work:", "Percobaan terakhir untuk menerapkannya belum berhasil:") : ""} {write.note}</div>
    {/if}

    <div class="row foot">
      <!-- What takes an action back never stands where that action was: a second click there does nothing. -->
      {#if takesBack}<span class="spacer"></span>{/if}
      <ChangeActions {taskId} {write} />
      {#if !takesBack}<span class="spacer"></span>{/if}
      {#if stat.files}
        <Button small class="open" onclick={() => store.openDiff(taskId)} {@attach tip(t("Open the diff in the right panel", "Buka diff di panel kanan"))}>
          <Icon name="diff" size={14} /> {t("Open diff", "Buka diff")}
        </Button>
      {/if}
    </div>
  </div>
{/if}

<style>
  .card {
    margin: 10px 0 4px;
    padding: 10px 14px 8px;
    border-radius: var(--radius);
    background: var(--panel);
    font-size: var(--text-sm);
  }
  .card.focused { background: color-mix(in srgb, var(--text) 4%, var(--panel)); }
  .foot { margin: 6px -6px 0 0; }
  .row { display: flex; gap: 8px; align-items: center; flex-wrap: wrap; }
  .spacer { flex: 1; }
  .stat { font-size: var(--text-xs); font-variant-numeric: tabular-nums; }
  .row :global(:where(.open)) { display: inline-flex; align-items: center; gap: 5px; }
  .line { margin-top: 6px; font-size: var(--text-sm); }
  .tree { margin: 6px -6px 0; font-size: var(--text-xs); }
  .tree :global(:where(.file)), .dir { display: flex; gap: 8px; align-items: center; width: 100%; min-height: 24px; }
  .tree :global(:where(.file)) {
    text-align: left;
    background: transparent;
    border: 1px solid transparent;
    border-radius: var(--radius-xs);
    padding-top: 0;
    padding-bottom: 0;
    padding-right: 4px;
  }
  .pick { display: flex; align-items: center; }
  .pick > :global(.file) { flex: 1; min-width: 0; }
  .left { opacity: 0.75; }
  .dir { gap: 5px; }
  .name { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .add { color: var(--ok); }
  .del { color: var(--bad); margin-left: 6px; }
  .tree :global(:where(.more)) { margin-top: 2px; color: var(--muted); }
  .card :global(.accept) { margin-top: 8px; font-size: var(--text-sm); }
  .card :global(.passed > .ui-fold-title) { color: var(--muted); }
  .card :global(.failed > .ui-fold-title) { color: var(--bad); }
  .card :global(.tail) { max-height: 260px; margin: 4px 0; background: var(--bg); border-radius: var(--radius-sm); }
  pre { margin: 0; padding: 6px 8px; font-size: 12px; white-space: pre-wrap; }
</style>
