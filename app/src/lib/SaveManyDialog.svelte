<script lang="ts">
  // Saves the changes of several tasks to Git at once: one commit for each task, the oldest first. A file that
  // several of them changed goes into the commit of the last one, so that the history names what made it so
  // (crates/mandor-runner/src/commit.rs).
  import { onMount } from "svelte";
  import { api, errorText, type CommitPlan } from "./api";
  import { counted, t } from "./i18n";
  import { store, type Entry } from "./store.svelte";
  import { commitWords } from "./tasks";
  import Button from "./ui/Button.svelte";
  import Checkbox from "./ui/Checkbox.svelte";
  import Dialog from "./ui/Dialog.svelte";
  import Loading from "./ui/Loading.svelte";
  import Scroll from "./ui/Scroll.svelte";
  import Spinner from "./ui/Spinner.svelte";

  let { onclose }: { onclose: () => void } = $props();

  const folder = store.current ?? "";
  /** Those that waited when the dialog opened: a task that ends meanwhile does not slip in. */
  const at = (e: Entry) => store.writeOf(e.task_id)?.updated_at ?? "";
  const tasks: Entry[] = store.entries
    .filter((e) => !e.cleared && store.unsaved[folder]?.includes(e.task_id))
    .sort((a, b) => (at(a) < at(b) ? -1 : at(a) > at(b) ? 1 : 0));
  let plans: Record<string, CommitPlan | { why: string }> = $state({});
  let left = $state(tasks.map((e) => e.task_id));
  let off: string[] = $state([]);
  let busy = $state(false);
  /** The task that is being saved. */
  let now: string | null = $state(null);
  let failed: { id: string; why: string } | null = $state(null);

  onMount(async () => {
    // One after the other: each look holds the lock of the changes.
    for (const { task_id: id } of tasks) plans[id] = await api.commitPlan(id).catch((e) => ({ why: errorText(e) }));
  });

  const good = (id: string) => {
    const plan = plans[id];
    return plan && !("why" in plan) ? plan : null;
  };
  const looked = $derived(tasks.every((e) => plans[e.task_id]));
  const picked = $derived(left.filter((id) => good(id) && !off.includes(id)));
  const branch = $derived(tasks.map((e) => good(e.task_id)?.branch).find(Boolean));
  /** The last selected task owns each shared file, both in the preview and when saving. */
  const ownership = $derived.by(() => {
    const owner = new Map<string, string>();
    const shared = new Set<string>();
    for (const id of picked) {
      for (const path of good(id)!.files) {
        if (owner.has(path)) shared.add(path);
        owner.set(path, id);
      }
    }
    return { owner, shared: [...shared] };
  });
  const mixed = $derived.by(() => {
    const edits = new Map<string, string[]>();
    for (const id of picked) {
      const files = good(id)!.mixed.filter((path) => ownership.owner.get(path) === id);
      if (files.length) edits.set(id, files);
    }
    return edits;
  });
  const leaves = (id: string) => good(id)!.files.filter((path) => ownership.owner.get(path) !== id);
  const secrets = $derived([...new Set(picked.flatMap((id) => good(id)!.secrets))]);

  async function save() {
    if (!picked.length || busy) return;
    busy = true;
    failed = null;
    const list = picked.map((id) => ({ id, leave: leaves(id) }));
    for (const { id, leave } of list) {
      if (leave.length && leave.length === good(id)!.files.length) continue;
      now = id;
      try {
        const entry = tasks.find((e) => e.task_id === id)!;
        await store.commit(id, commitWords(store.titleOf(entry).title || id, store.writeOf(id)?.state === "undone"), leave);
        // One that a later commit took along is saved by now too.
        left = left.filter((other) => other !== id && store.unsaved[folder]?.includes(other));
      } catch (e) {
        // Those before it are saved; the rest waits, because it may fail for the same reason.
        failed = { id, why: errorText(e) };
        break;
      }
    }
    busy = false;
    now = null;
    if (!failed) onclose();
  }
</script>

<Dialog title={t("Save to Git", "Simpan ke Git")} width="min(520px, calc(100vw - 48px))" onclose={() => !busy && onclose()}>
  <p>
    {t("Save the selected tasks", "Simpan tugas yang dipilih")}{#if branch}{" "}{t("on", "di")} <code>{branch}</code>{/if}. {t("Nothing is sent to GitHub yet.", "Belum dikirim ke GitHub.")}
  </p>
  {#if mixed.size}
    <p class="warn small" role="status">{t("Other edits in the marked files will be committed too.", "Perubahan lain di file yang ditandai juga ikut masuk commit.")}</p>
  {/if}
  <Scroll class="tosave" label={t("Tasks to save", "Tugas yang disimpan")}>
    {#each tasks.filter((e) => left.includes(e.task_id)) as e (e.task_id)}
      {const id = $derived(e.task_id)}
      {const plan = $derived(plans[id])}
      {const selected = $derived(picked.includes(id))}
      {const count = $derived((good(id)?.files.length ?? 0) - (selected ? leaves(id).length : 0))}
      {const edits = $derived(mixed.get(id))}
      {const why = $derived(failed?.id === id ? failed.why : plan && "why" in plan ? plan.why : "")}
      <div class="one">
        <Checkbox checked={selected} describedby={edits ? `mixed-${id}` : undefined} disabled={busy || !good(id)} onchange={(on) => (off = on ? off.filter((o) => o !== id) : [...off, id])}>
          <span class="name">{store.titleOf(e).title || t("(untitled)", "(tanpa judul)")}</span>
        </Checkbox>
        <span class="muted files">{#if now === id}<Spinner />{:else if selected && !count && good(id)!.files.length}{t("with a later task", "ikut tugas berikutnya")}{:else if good(id)}{counted(count, "file", t("files", "file"))}{/if}</span>
        {#if edits}
          <p class="warn why" id="mixed-{id}">{t("Other edits:", "Perubahan lain:")} <code>{edits.join(", ")}</code></p>
        {/if}
        {#if why}<p class="bad why" role={failed?.id === id ? "alert" : undefined}>{why}</p>{/if}
      </div>
    {/each}
  </Scroll>
  {#if !looked}<Loading text={t("Looking at the files…", "Melihat file-nya…")} />{/if}
  {#if ownership.shared.length}
    <p class="muted small">{t("Changed by more than one of these tasks, so it goes into the commit of the last one:", "Diubah lebih dari satu tugas, jadi masuk ke commit tugas yang terakhir mengubahnya:")} <code>{ownership.shared.join(", ")}</code></p>
  {/if}
  {#if secrets.length}
    <p class="muted small">{t("Left out, because it looks like a secret:", "Tidak ikut, karena tampak seperti rahasia:")} <code>{secrets.join(", ")}</code></p>
  {/if}
  <div class="ui-actions">
    <Button data-autofocus disabled={busy} onclick={onclose}>{t("Back", "Kembali")}</Button>
    <Button variant="primary" disabled={busy || !looked || !picked.length} onclick={() => void save()}>
      {#if busy}<Spinner />{/if}{busy ? t("Saving…", "Menyimpan…") : t(`Save ${counted(picked.length, "task", "tasks")}`, `Simpan ${picked.length} tugas`)}
    </Button>
  </div>
</Dialog>

<style>
  p { margin: 10px 0 0; line-height: 20px; overflow-wrap: anywhere; }
  .small { font-size: var(--text-sm); }
  :global(.tosave) { max-height: min(280px, 40vh); margin-top: 12px; padding: 4px 12px; border-radius: var(--radius-in); background: var(--panel); }
  .one { display: flex; flex-wrap: wrap; align-items: center; gap: 0 8px; min-height: 32px; }
  .one > :global(:first-child) { flex: 1; min-width: 0; }
  .name { overflow-wrap: anywhere; font-size: var(--text-sm); }
  .files { flex: none; font-size: var(--text-xs); }
  .why { flex: 1 1 100%; margin: 0 0 6px 24px; font-size: var(--text-xs); white-space: pre-line; }
</style>
