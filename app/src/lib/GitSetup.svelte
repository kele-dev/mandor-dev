<script lang="ts">
  // The line above the message box of a folder in which tasks cannot write yet: they need Git with a first commit.
  // Mandor makes both, but only after the user has read what that is.
  import { showAddress } from "./address.svelte";
  import { errorText, folderName, type GitState } from "./api";
  import { counted, t } from "./i18n";
  import { store } from "./store.svelte";
  import { ask } from "./ui/ask.svelte";
  import Button from "./ui/Button.svelte";
  import Dot from "./ui/Dot.svelte";
  import Spinner from "./ui/Spinner.svelte";

  let { folder, need, button = $bindable(null), onnote, ondone }: {
    folder: string;
    need: Exclude<GitState["state"], "ready" | "other">;
    button: HTMLElement | null;
    onnote: (lines: string[], error?: boolean) => void;
    ondone: () => void;
  } = $props();

  const GIT_PAGE = "https://git-scm.com/downloads/win";
  /** So many of the files that stay out are named. */
  const NAMED = 5;
  let busy = $state(false);

  async function setUp() {
    const yes = await ask({
      title: t(`Set up Git in ${folderName(folder)}?`, `Siapkan Git di ${folderName(folder)}?`),
      text: t(
        "Mandor makes a first commit of the files that are here now. Files that look like secrets, such as .env, and installed packages stay out; without a .gitignore, Mandor makes one for them. Nothing is sent to the internet.",
        "Mandor membuat commit pertama dari file yang ada sekarang. File yang tampak seperti rahasia, misalnya .env, dan paket terpasang tidak ikut. Kalau belum ada .gitignore, Mandor membuatnya untuk itu. Tidak ada yang dikirim ke internet.",
      ),
      action: t("Set up", "Siapkan"),
    });
    if (!yes) return;
    busy = true;
    // Another folder may be open by the end.
    const say = (lines: string[], error = false) => store.current === folder && onnote(lines, error);
    try {
      const made = await store.prepareGit(folder);
      const lines = [t(`Git is ready. The first commit has ${counted(made.files, "file", "files")}.`, `Git sudah siap. Commit pertamanya berisi ${made.files} file.`)];
      if (made.left_out.length) {
        const names = made.left_out.slice(0, NAMED).join(", ");
        const more = made.left_out.length - NAMED;
        lines.push(more > 0 ? t(`Not in it: ${names}, and ${more} more`, `Tidak ikut: ${names}, dan ${more} lagi`) : t(`Not in it: ${names}`, `Tidak ikut: ${names}`));
      }
      if (made.ignore_file) lines.push(t("Mandor made a .gitignore, so that they stay out.", "Mandor membuat .gitignore supaya yang seperti itu tetap di luar Git."));
      say(lines);
    } catch (e) {
      say([errorText(e)], true);
    } finally {
      busy = false;
      if (store.current === folder) ondone();
    }
  }
</script>

<!-- Git or a first commit may come from another program meanwhile. -->
<svelte:window onfocus={() => void (busy || store.checkGit(folder))} />

<!-- Enter in the message box comes here: held down, it must not press the button too. -->
<div class="git" role="status" onkeydowncapture={(e) => e.repeat && e.preventDefault()}>
  <Dot tone="warn" />
  {#if need === "no_git"}
    <span>{t("Agents that write need Git, which is not installed yet.", "Agen yang menulis butuh Git, dan Git belum terpasang.")}</span>
    <Button small bind:ref={button} onclick={() => showAddress(GIT_PAGE)}>{t("Download Git", "Unduh Git")}</Button>
  {:else}
    <span>{need === "no_repo"
      ? t("Agents that write need Git, and this folder does not use it yet.", "Agen yang menulis butuh Git, dan folder ini belum memakainya.")
      : t("Agents that write need a first commit, and this folder has none yet.", "Agen yang menulis butuh commit pertama, dan folder ini belum punya.")}</span>
    <Button small bind:ref={button} disabled={busy} onclick={() => void setUp()}>
      {#if busy}<Spinner />{/if}{busy ? t("Setting up…", "Menyiapkan…") : t("Set up Git", "Siapkan Git")}
    </Button>
  {/if}
</div>

<style>
  .git { display: flex; flex-wrap: wrap; align-items: center; gap: 6px 8px; margin-bottom: 6px; padding: 5px 6px 5px 14px; background: var(--panel); border-radius: var(--radius); font-size: var(--text-sm); }
  .git > span { flex: 1 1 14rem; min-width: 0; }
</style>
