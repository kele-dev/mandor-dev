<script lang="ts">
  // Saves the changes of several tasks to Git at once: one commit for each task, the oldest first. What goes in
  // is what "Save to Git" on the card would take (crates/mandor-runner/src/commit.rs).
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
  const tasks: Entry[] = store.entries.filter((e) => !e.cleared && store.unsaved[folder]?.includes(e.task_id));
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
  /** Files of more than one picked task: the first commit takes them as they are now. */
  const shared = $derived.by(() => {
    const all = picked.flatMap((id) => good(id)!.files);
    return [...new Set(all.filter((f, i) => all.indexOf(f) !== i))];
  });
  const secrets = $derived([...new Set(picked.flatMap((id) => good(id)!.secrets))]);

  async function save() {
    if (!picked.length || busy) return;
    busy = true;
    failed = null;
    for (const id of [...picked]) {
      now = id;
      try {
        const entry = tasks.find((e) => e.task_id === id)!;
        await store.commit(id, commitWords(store.titleOf(entry).title || id, store.writeOf(id)?.state === "undone"));
        left = left.filter((other) => other !== id);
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
    {t("Each task becomes a commit of its own", "Tiap tugas jadi satu commit sendiri")}{#if branch}{" "}{t("on", "di")} <code>{branch}</code>{/if}. {t("Nothing is sent: pushing stays with you.", "Belum dikirim ke mana pun: push tetap kamu yang jalankan.")}
  </p>
  <Scroll class="tosave" label={t("Tasks to save", "Tugas yang disimpan")}>
    {#each tasks.filter((e) => left.includes(e.task_id)) as e (e.task_id)}
      {const id = $derived(e.task_id)}
      {const plan = $derived(plans[id])}
      {const why = $derived(failed?.id === id ? failed.why : plan && "why" in plan ? plan.why : "")}
      <div class="one">
        <Checkbox checked={!!good(id) && !off.includes(id)} disabled={busy || !good(id)} onchange={(on) => (off = on ? off.filter((o) => o !== id) : [...off, id])}>
          <span class="name">{store.titleOf(e).title || t("(untitled)", "(tanpa judul)")}</span>
        </Checkbox>
        <span class="muted files">{#if now === id}<Spinner />{:else if good(id)}{counted(good(id)!.files.length, t("file", "file"), t("files", "file"))}{/if}</span>
        {#if why}<p class="bad why" role={failed?.id === id ? "alert" : undefined}>{why}</p>{/if}
      </div>
    {/each}
  </Scroll>
  {#if !looked}<Loading text={t("Looking at the files…", "Melihat file-nya…")} />{/if}
  {#if shared.length}
    <p class="muted small">{t("In more than one of these tasks, so in the first commit that holds it:", "Diubah lebih dari satu tugas, jadi masuk ke commit pertama yang memuatnya:")} <code>{shared.join(", ")}</code></p>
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
