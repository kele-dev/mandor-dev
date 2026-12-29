<script lang="ts">
  // The question before a commit: what goes in, where, and with which message. Only the files of this task
  // go in, and nothing is sent anywhere (crates/mandor-runner/src/commit.rs).
  import { onMount, tick } from "svelte";
  import { api, errorText, type CommitPlan } from "./api";
  import { counted, t } from "./i18n";
  import { store } from "./store.svelte";
  import Button from "./ui/Button.svelte";
  import Dialog from "./ui/Dialog.svelte";
  import Label from "./ui/Label.svelte";
  import Loading from "./ui/Loading.svelte";
  import Scroll from "./ui/Scroll.svelte";
  import Spinner from "./ui/Spinner.svelte";
  import Textarea from "./ui/Textarea.svelte";

  let { taskId, title, onclose }: { taskId: string; title: string; onclose: () => void } = $props();

  let plan = $state<CommitPlan | null>(null);
  let error: string | null = $state(null);
  let busy = $state(false);
  let field = $state<HTMLTextAreaElement | null>(null);
  /** The commit takes the undoing in: the changes themselves are in an earlier one. */
  const back = $derived(store.writeOf(taskId)?.state === "undone");
  const words = $derived(back ? t(`Take back: ${title}`, `Urungkan: ${title}`) : title.charAt(0).toUpperCase() + title.slice(1));
  /** What is typed; until then the words of the task. */
  let typed = $state<string | null>(null);
  const message = $derived(typed ?? words);

  onMount(async () => {
    try {
      plan = await api.commitPlan(taskId);
      // The dialog opened before there was a field. All of it is chosen: what you type takes its place.
      await tick();
      field?.focus();
      field?.select();
    } catch (e) {
      error = errorText(e);
    }
  });

  const ready = $derived(!!plan && !busy && (!plan.files.length || !!message.trim()));

  async function save() {
    if (!ready || !plan) return;
    busy = true;
    error = null;
    try {
      await store.commit(taskId, message.trim() || words);
      onclose();
    } catch (e) {
      error = errorText(e);
      busy = false;
    }
  }
  function onkeydown(e: KeyboardEvent) {
    if (e.key !== "Enter" || !e.ctrlKey || e.repeat) return;
    e.preventDefault();
    void save();
  }
</script>

<Dialog title={t("Save to Git", "Simpan ke Git")} width="min(480px, calc(100vw - 48px))" onclose={() => !busy && onclose()}>
  {#if plan && !plan.files.length}
    <p>{back
        ? t("The last commit no longer holds these changes, so there is nothing to save.", "Commit terakhir sudah tidak berisi perubahan ini, jadi tidak ada yang perlu disimpan.")
        : t("The last commit holds these changes already.", "Perubahan ini sudah ada di commit terakhir.")}</p>
  {:else if plan}
    <p>
      {t(`${counted(plan.files.length, "file goes", "files go")} into a commit on`, `${plan.files.length} file masuk ke satu commit di`)}
      <code>{plan.branch}</code>. {t("Nothing is sent: pushing stays with you.", "Belum dikirim ke mana pun: push tetap kamu yang jalankan.")}
    </p>
    <Scroll class="names" label={t("Files of the commit", "File di commit ini")}>
      {#each plan.files as f (f)}<div class="mono">{f}{#if plan.mixed.includes(f)}<span class="warn">{" · "}{t("other changes too", "ada perubahan lain")}</span>{/if}</div>{/each}
    </Scroll>
    {#if plan.mixed.length}
      <p class="warn">{t("The marked files also hold changes that are not from this task. They go in as well.", "File yang ditandai juga berisi perubahan di luar tugas ini. Semuanya ikut masuk.")}</p>
    {/if}
    {#if plan.secrets.length}
      <p class="muted">{t("Left out, because it looks like a secret:", "Tidak ikut, karena tampak seperti rahasia:")} <code>{plan.secrets.join(", ")}</code></p>
    {/if}
    {#if plan.nobody}
      <p class="muted">{t("Git does not know your name yet, so the commit names Mandor.", "Git belum tahu namamu, jadi commit ini memakai nama Mandor.")}</p>
    {/if}
    <Label>
      <span class="label">{t("Message", "Pesan")}</span>
      <Textarea bind:ref={field} rows={3} maxlength={5000} disabled={busy} bind:value={() => message, (v) => (typed = v)} {onkeydown} />
    </Label>
  {:else if !error}
    <Loading text={t("Looking at the files…", "Melihat file-nya…")} />
  {/if}
  {#if error}<Scroll class="why" label={t("Why it did not work", "Kenapa belum berhasil")}><p class="bad" role="alert">{error}</p></Scroll>{/if}
  <div class="ui-actions">
    <Button disabled={busy} onclick={onclose}>{t("Back", "Kembali")}</Button>
    {#if plan}
      <Button variant="primary" disabled={!ready} onclick={() => void save()}>
        {#if busy}<Spinner />{/if}{plan.files.length ? (busy ? t("Saving…", "Menyimpan…") : t("Save", "Simpan")) : t("All right", "Oke")}
      </Button>
    {/if}
  </div>
</Dialog>

<style>
  p { margin: 10px 0 0; line-height: 20px; }
  p.warn, p.muted { font-size: var(--text-sm); }
  :global(.names) { max-height: 132px; margin-top: 10px; padding: 8px 12px; border-radius: var(--radius-in); background: var(--panel); font-size: var(--text-xs); line-height: 20px; }
  .label { display: block; margin: 14px 0 6px; color: var(--muted); font-size: var(--text-xs); }
  :global(.names) ~ :global(label) { display: block; }
  :global(.names) ~ :global(label textarea) { width: 100%; }
  :global(.why) { max-height: 132px; }
  :global(.why) p { white-space: pre-wrap; overflow-wrap: anywhere; }
</style>
