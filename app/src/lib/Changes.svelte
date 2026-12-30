<script lang="ts">
  // The "changed files" card under a task that wrote: how many files and lines changed, a
  // compact folder tree, the accept check, and Apply, Discard and Undo. The diff itself
  // opens in the right panel; while it shows these changes the card is one line, so that no button stands twice.
  import { taskAgentLabel, type FileDiff, type WriteOutcome } from "./api";
  import ChangeActions from "./ChangeActions.svelte";
  import ChangeNotes from "./ChangeNotes.svelte";
  import { written } from "./comments";
  import { counted, t } from "./i18n";
  import { store } from "./store.svelte";
  import { canCommit, diffStat, fileTree, leaf } from "./tasks";
  import TryOut from "./TryOut.svelte";
  import PickAll from "./PickAll.svelte";
  import Button from "./ui/Button.svelte";
  import Checkbox from "./ui/Checkbox.svelte";
  import Fold from "./ui/Fold.svelte";
  import { tip } from "./ui/tip";
  import Badge from "./ui/Badge.svelte";
  import Dot from "./ui/Dot.svelte";
  import Icon from "./ui/Icon.svelte";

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

  const stat = $derived(diffStat(write.files));
  const tree = $derived(fileTree(write.files));
  /** Everything stands open while files are picked: what is hidden would be picked unseen. */
  const rows = $derived(store.picking[taskId] ? tree.length : TREE_ROWS);
  const left = $derived(write.state === "applied" ? (write.left_out ?? []) : []);
  const takesBack = $derived(write.state === "applied" || write.state === "discarded");
  const picked = $derived(store.picking[taskId] ?? null);
  /** Someone works on these changes again: they wait for that, not for the user. */
  const fixer = $derived(store.reworkedBy(taskId));
  /** Its question comes first, and the answer goes on with these changes. */
  const asks = $derived(!fixer && store.asksYou(taskId));
  const asked = $derived(["asks", "answered"].includes(store.stateOf(taskId) ?? ""));
  const inPanel = $derived(store.diffOpen(taskId));
  const unsent = $derived(fixer ? 0 : written(store.comments[taskId] ?? []).length);
  const badge = $derived(fixer
    ? { label: t(`being changed by ${taskAgentLabel(fixer)}`, `sedang diperbaiki ${taskAgentLabel(fixer)}`), tone: "muted" as const }
    : asks && write.state === "pending" ? { label: t("not finished", "belum selesai"), tone: "muted" as const }
    : write.state === "applied" && write.committed && !canCommit(write) ? { label: store.onGitHub(taskId) ? t("on GitHub", "sudah di GitHub") : t("saved in Git", "tersimpan di Git"), tone: "ok" as const }
    : left.length ? { label: t("applied in part", "diterapkan sebagian"), tone: "ok" as const } : stateBadge(write.state));
  /** An agent went on with these changes, and its own hold them too: this card has nothing more to say. */
  const newer = $derived(write.state === "discarded" ? store.replacedBy(taskId) : null);
  const clash = $derived(new Set(write.conflicts ?? []));
  /** All of it is in the folder and nothing went wrong: it asks nothing any more, so it takes one line. */
  const settled = $derived(
    write.state === "applied" && !!write.files.length && !left.length && !picked && !unsent && !inPanel && !write.note &&
      write.accept?.passed !== false && write.setup?.passed !== false && store.trying?.taskId !== taskId,
  );
  let unfolded = $state(false);
</script>

{#snippet fileRow(f: FileDiff, name: string, depth: number)}
  <div class="pick">
  {#if picked}
    <Checkbox checked={picked.includes(f.path)} onchange={(on) => store.pickFile(taskId, f.path, on)}><span class="sr-only">{t(`Apply ${f.path}`, `Terapkan ${f.path}`)}</span></Checkbox>
  {/if}
  <Button variant="bare" class="file" style="padding-left: {depth * 14 + 4}px" data-file={f.path} onclick={() => store.openDiff(taskId, f.path)} {@attach tip(f.path)}>
    {#if name.includes("/")}<span class="muted where">{name.slice(0, -leaf(name).length)}</span>{/if}<span class="name">{leaf(name)}</span>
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
      <div class="pick">
        {#if picked}<PickAll {taskId} files={r.under} folder={r.name} />{/if}
        <div class="dir muted" style:padding-left="{r.depth * 14 + 4}px">
          <Icon name="folder" size={13} />{r.name}
        </div>
      </div>
    {/if}
  {/each}
{/snippet}

{#if newer}
  <div class="replaced"><Button variant="bare" class="newer" {@attach tip(t("Go to that task", "Ke tugas itu"))} onclick={() => store.current && void store.selectTask(store.current, newer.task_id)}>
    {t("Replaced by the changes of a later task", "Digantikan perubahan dari tugas berikutnya")}<Icon name="chevronRight" size={12} />
  </Button></div>
{:else if settled}
  <div class="done">
    <Fold bind:open={unfolded}>
      {#snippet row(props)}
        <div class="row">
          <Button {...props} variant="bare" class="what" {@attach tip(write.files.length === 1 ? `${write.files[0]!.path}: ${unfolded ? t("Fold", "Lipat") : t("Show the files", "Tampilkan filenya")}` : unfolded ? t("Fold", "Lipat") : t("Show the files", "Tampilkan filenya"))}>
            <Dot tone="ok" /><span class="sr-only">{badge.label}</span>
            <span class="name">{write.files.length === 1 ? leaf(write.files[0]!.path) : t(`${write.files.length} files`, `${write.files.length} file`)}</span>
            <span class="stat">{#if stat.binary === stat.files}<span class="muted">{t("binary", "biner")}</span>{:else}<span class="add">+{stat.additions}</span><span class="del">−{stat.deletions}</span>{/if}</span>
            {#if write.accept}<span class="muted said">{t("check passed", "cek lulus")}</span>{/if}
            {#if write.committed && !canCommit(write)}<span class="muted said">{badge.label}</span>{/if}
            <span class={["turn", { open: unfolded }]}><Icon name="chevronRight" size={12} /></span>
          </Button>
          <span class="spacer"></span>
          <ChangeActions {taskId} {write}>
            {#snippet line()}
              <Button small class="open" onclick={() => store.openDiff(taskId)} {@attach tip(t("Open the diff in the right panel", "Buka diff di panel kanan"))}>{t("Open diff", "Buka diff")}</Button>
            {/snippet}
          </ChangeActions>
        </div>
      {/snippet}
      <div class="card">
        <div class="tree first">{@render treeRows(tree)}</div>
        <ChangeNotes {write} part="check" />
      </div>
    </Fold>
  </div>
{:else if write.files.length || write.accept || write.setup || write.state === "conflict"}
  <div class={["card", { slim: inPanel }]}>
    <div class="row">
      <span>{stat.files
          ? t(`${counted(stat.files, "file", "files")} changed`, `${stat.files} file berubah`)
          : write.state === "conflict"
            ? t("Changes not saved", "Perubahan tidak tersimpan")
            : t("No files changed", "Tidak ada file berubah")}</span>
      <!-- Of one file the numbers are beside its name, here or in the panel. -->
      {#if stat.files > 1}
        <span class="stat"><span class="add">+{stat.additions}</span><span class="del">−{stat.deletions}</span></span>
      {/if}
      {#if inPanel}<span class="muted stat">{t("open in the panel", "terbuka di panel")}</span>{/if}
      <span class="spacer"></span>
      <Badge tone={badge.tone}>{badge.label}</Badge>
    </div>
    {#if !inPanel}

    <ChangeNotes {write} part="why" {asked} />
    {#if tree.length}
      {#if picked}<div class="all"><PickAll {taskId} files={write.files} /></div>{/if}
      <div class="tree">
        {@render treeRows(tree.slice(0, rows))}
        {#if tree.length > rows}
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

    <ChangeNotes {write} part="check" partly={!!left.length || !!picked} />

    {#if unsent}
      <Button variant="bare" class="unsent" onclick={() => store.openDiff(taskId)}>
        <Icon name="message" size={13} />{t(`${counted(unsent, "comment", "comments")} not sent yet`, `${unsent} komentar belum dikirim`)}
      </Button>
    {/if}
    <div class={["row foot", { stays: picked }]}>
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
    {/if}
    {#if store.trying?.taskId === taskId}<TryOut run={store.trying} />{/if}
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
  .replaced > :global(.newer) { display: flex; align-items: center; gap: 4px; margin: 6px -6px 2px; padding: 0 6px; background: transparent; color: var(--muted); font-size: var(--text-sm); font-weight: 400; }
  .replaced > :global(.newer:hover) { color: var(--text); }
  .slim { padding: 6px 14px; }
  .done { margin: 8px 0 4px; font-size: var(--text-sm); }
  .done > .row { min-height: 28px; }
  .done > .row > :global(.what) { display: flex; gap: 8px; align-items: center; min-width: 0; max-width: 100%; margin-left: -6px; padding: 0 6px; background: transparent; }
  .done .stat { flex: none; }
  .said { flex: none; font-size: var(--text-xs); }
  .turn { color: var(--muted); }
  .done .card { margin-top: 4px; }
  .done .first { margin-top: 0; }
  .foot { margin: 6px -6px 0 0; }
  /* While files are picked from a long list, how many go and the button for it stay in sight. */
  .stays { position: sticky; z-index: 1; bottom: 0; margin: 0 -14px -8px; padding: 8px 8px 8px 14px; border-radius: 0 0 var(--radius) var(--radius); background: var(--panel); }
  .row { display: flex; gap: 8px; align-items: center; flex-wrap: wrap; }
  .spacer { flex: 1; }
  .stat { font-size: var(--text-xs); font-variant-numeric: tabular-nums; }
  .card :global(:where(.unsent)) { display: flex; align-items: center; gap: 6px; margin: 6px -6px 0; padding: 0 6px; background: transparent; color: var(--warn); font-size: var(--text-sm); }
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
  .all { margin: 8px 0 -2px; }
  .left { opacity: 0.75; }
  .dir { gap: 5px; }
  .name { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  /* The folder of a file that is alone in it. Without room it goes first. */
  .where { flex: 0 1000 auto; min-width: 0; margin-right: -8px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .add { color: var(--ok); }
  .del { color: var(--bad); margin-left: 6px; }
  .tree :global(:where(.more)) { margin-top: 2px; color: var(--muted); }
</style>
