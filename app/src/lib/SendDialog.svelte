<script lang="ts">
  // The question before a push: which commits go where. Mandor never sends by itself and never forces; what
  // GitHub has and this folder has not is taken in first (crates/mandor-runner/src/push.rs).
  import { onMount } from "svelte";
  import { api, errorText, type PushPlan } from "./api";
  import { counted, t } from "./i18n";
  import { store } from "./store.svelte";
  import Button from "./ui/Button.svelte";
  import Dialog from "./ui/Dialog.svelte";
  import Loading from "./ui/Loading.svelte";
  import Scroll from "./ui/Scroll.svelte";
  import Spinner from "./ui/Spinner.svelte";

  let { folder, onclose }: { folder: string; onclose: () => void } = $props();

  let plan = $state<PushPlan | null>(null);
  let error: string | null = $state(null);
  let busy = $state(false);
  const commits = $derived(plan ? counted(plan.count, "commit", t("commits", "commit")) : "");

  async function look() {
    plan = null;
    plan = await api.pushPlan(folder);
  }
  /** Runs a step; what goes wrong stands in the dialog, which looks at GitHub again. */
  async function run(step: () => Promise<boolean>) {
    // Closing takes the folder away before the last look at it.
    const path = folder;
    busy = true;
    error = null;
    try {
      if (await step()) return onclose();
    } catch (e) {
      error = errorText(e);
    } finally {
      busy = false;
      void store.checkUnsaved(path);
    }
  }
  const send = () =>
    run(async () => {
      const p = plan!;
      try {
        await api.pushCommits(folder, p.head, p.target, p.repo);
        return true;
      } catch (e) {
        await look().catch(() => {});
        throw e;
      }
    });
  const take = () =>
    run(async () => {
      await api.takeNewer(folder);
      await look();
      return false;
    });
  onMount(() => void run(async () => (await look(), false)));
</script>

<Dialog title={t("Send to GitHub", "Kirim ke GitHub")} width="min(480px, calc(100vw - 48px))" onclose={() => (busy && plan ? undefined : onclose())}>
  {#if !plan && busy}
    <Loading text={t("Looking at GitHub…", "Melihat GitHub…")} />
  {:else if plan?.newer}
    <p>
      {t("GitHub has commits of", "Di GitHub ada commit di")} <code>{plan.target}</code> {t(
        "that are not here, so nothing can be sent yet. Mandor can take them in first. If they clash with yours, nothing changes.",
        "yang belum ada di sini, jadi belum bisa dikirim. Mandor bisa mengambil dan menggabungkannya dulu. Kalau bentrok dengan punyamu, tidak ada yang berubah.",
      )}
    </p>
  {:else if plan && !plan.count}
    <p>{t("GitHub has all commits of this branch already.", "Semua commit di branch ini sudah ada di GitHub.")}</p>
  {:else if plan}
    <p>
      {t(`${commits} from`, `${commits} dari`)} <code>{plan.branch}</code> {t("to", "ke")} <strong>{plan.repo}</strong>{#if plan.target !== plan.branch}{" "}({t("branch", "branch")} <code>{plan.target}</code>){/if}.
      {t("Everyone who can open that repo will see them.", "Siapa pun yang bisa membuka repo itu akan melihatnya.")}
      {#if plan.first}{t("The branch is new there.", "Branch ini baru di sana.")}{/if}
    </p>
    <Scroll class="names" label={t("Commits that go", "Commit yang dikirim")}>
      {#each plan.commits as c (c.id)}<div><code class="muted">{c.id}</code> {c.subject}</div>{/each}
      {#if plan.count > plan.commits.length}<div class="muted">{t(`and ${plan.count - plan.commits.length} older ones`, `dan ${plan.count - plan.commits.length} yang lebih lama`)}</div>{/if}
    </Scroll>
    {#if plan.secrets.length}
      <p class="warn">{t("These commits hold files that look like secrets. Once sent, others can read them:", "Di commit ini ada file yang tampak seperti rahasia. Setelah dikirim, orang lain bisa membacanya:")} <code>{plan.secrets.join(", ")}</code></p>
    {/if}
  {/if}
  {#if error}<Scroll class="why" label={t("Why it did not work", "Kenapa belum berhasil")}><p class="bad" role="alert">{error}</p></Scroll>{/if}
  <div class="ui-actions">
    <Button data-autofocus disabled={busy && !!plan} onclick={onclose}>{t("Back", "Kembali")}</Button>
    {#if plan?.newer}
      <Button variant="primary" disabled={busy} onclick={() => void take()}>{#if busy}<Spinner />{/if}{t("Take them in", "Ambil dan gabungkan")}</Button>
    {:else if plan?.count}
      <Button variant="primary" disabled={busy} onclick={() => void send()}>{#if busy}<Spinner />{/if}{busy ? t("Sending…", "Mengirim…") : t(`Send ${commits}`, `Kirim ${commits}`)}</Button>
    {:else if !plan && !busy}
      <Button onclick={() => void run(async () => (await look(), false))}>{t("Try again", "Coba lagi")}</Button>
    {/if}
  </div>
</Dialog>

<style>
  p { margin: 10px 0 0; line-height: 20px; overflow-wrap: anywhere; }
  p.warn { font-size: var(--text-sm); }
  strong { font-weight: 500; }
  :global(.names) > :global(*) { overflow-wrap: anywhere; }
</style>
