<script lang="ts">
  // The line above the message box of a folder in which tasks cannot write yet: they need Git with a first commit.
  // A folder that is not in its place any more stands here too, and then nothing works in it.
  // Mandor makes both, and lets Git into a folder of another account, but only after the user has read what that is.
  import { open } from "@tauri-apps/plugin-dialog";
  import { showAddress } from "./address.svelte";
  import { api, errorText, folderName, type GitState } from "./api";
  import { counted, t } from "./i18n";
  import { store } from "./store.svelte";
  import { ask } from "./ui/ask.svelte";
  import Button from "./ui/Button.svelte";
  import Dot from "./ui/Dot.svelte";
  import { tip } from "./ui/tip";
  import Spinner from "./ui/Spinner.svelte";

  let { folder, need, button = $bindable(null), onnote, ondone }: {
    folder: string;
    need: GitState;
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

  async function trust() {
    const yes = await ask({
      title: t(`Trust ${folderName(folder)}?`, `Percayai ${folderName(folder)}?`),
      text: t(
        "This folder belongs to another account of this computer, for example because a program that ran as administrator made it. Trust it only when you know who made it: the Git settings in a folder can start programs. Git keeps this choice for every app of your account.",
        "Folder ini milik akun lain di komputer ini, misalnya karena dibuat program yang berjalan sebagai administrator. Percayai hanya kalau kamu tahu siapa yang membuatnya, karena pengaturan Git di dalam folder bisa menjalankan program. Git menyimpan pilihan ini untuk semua aplikasi di akunmu.",
      ),
      action: t("Trust", "Percayai"),
    });
    if (yes) await wait(() => store.trustGit(folder));
  }

  /** The folder has another name or place now: the user shows it, and its conversation goes along. */
  async function find() {
    const to = await open({ directory: true, multiple: false, title: t(`Where is ${folderName(folder)} now?`, `Di mana ${folderName(folder)} sekarang?`) }).catch(() => null);
    if (typeof to !== "string") return;
    const same = await api.sameProject(folder, to).catch(() => null);
    if (same === false) {
      const yes = await ask({
        title: t(`Use ${folderName(to)} all the same?`, `Tetap pakai ${folderName(to)}?`),
        text: t(
          `This looks like another project: Git there knows none of the commits that the tasks of ${folderName(folder)} started from.\n${to}`,
          `Ini tampaknya proyek lain: Git di sana tidak mengenal satu pun commit yang jadi awal tugas-tugas ${folderName(folder)}.\n${to}`,
        ),
        action: t("Use it", "Tetap pakai"),
      });
      if (!yes) return;
    } else if (folderName(to) !== folderName(folder)) {
      const yes = await ask({
        title: t(`Is ${folderName(to)} the same project?`, `Apakah ${folderName(to)} proyek yang sama?`),
        text: t(
          `The conversation, team and settings of ${folderName(folder)} go to this folder:\n${to}\n\nThe files stay as they are.`,
          `Percakapan, Tim, dan setelan ${folderName(folder)} pindah ke folder ini:\n${to}\n\nFile di dalamnya tidak berubah.`,
        ),
        action: t("Yes, use it", "Ya, pakai ini"),
      });
      if (!yes) return;
    }
    await wait(() => store.moveFolder(folder, to));
  }

  /** Looks again, after the user did something about it elsewhere. */
  const again = () => wait(() => store.checkGit(folder));

  async function wait(step: () => Promise<unknown>) {
    busy = true;
    try {
      await step();
    } catch (e) {
      if (store.current === folder) onnote([errorText(e)], true);
    } finally {
      busy = false;
      if (store.current === folder && store.git[folder]?.state === "ready") ondone();
    }
  }
</script>

<!-- Git or a first commit may come from another program meanwhile. -->
<svelte:window onfocus={() => void (busy || store.checkGit(folder))} />

<!-- Enter in the message box comes here: held down, it must not press the button too. -->
<div class="git" role="status" onkeydowncapture={(e) => e.repeat && e.preventDefault()}>
  <Dot tone="warn" />
  {#if need.state === "gone"}
    <span {@attach tip(folder)}>{t("This folder is no longer in its place.", "Folder ini tidak ada lagi di tempatnya.")}</span>
    <Button small bind:ref={button} disabled={busy} onclick={() => void find()}>{#if busy}<Spinner />{/if}{t("Show where it is", "Tunjukkan foldernya")}</Button>
  {:else if need.state === "no_git"}
    <span>{t("Agents that write need Git, which is not installed yet.", "Agen yang menulis butuh Git, dan Git belum terpasang.")}</span>
    <Button small bind:ref={button} onclick={() => showAddress(GIT_PAGE)}>{t("Download Git", "Unduh Git")}</Button>
  {:else if need.state === "not_trusted"}
    <span>{t("Git does not work here yet, because this folder belongs to another account of this computer.", "Git belum mau bekerja di sini, karena folder ini milik akun lain di komputer ini.")}</span>
    <Button small bind:ref={button} disabled={busy} onclick={() => void trust()}>{#if busy}<Spinner />{/if}{t("Trust the folder", "Percayai folder")}</Button>
  {:else if need.state === "empty_branch" || need.state === "other"}
    <span>{need.state === "empty_branch"
      ? t(`The branch ${need.branch} has no commit yet. Switch to a branch that has one, or make its first commit.`, `Branch ${need.branch} belum punya commit. Pindah ke branch yang sudah punya, atau buat commit pertamanya.`)
      : t(`Agents cannot write here, because Git reports: ${need.why}`, `Agen belum bisa menulis di sini, karena Git melaporkan: ${need.why}`)}</span>
    <Button small bind:ref={button} disabled={busy} onclick={() => void again()}>{#if busy}<Spinner />{/if}{t("Check again", "Periksa lagi")}</Button>
  {:else}
    <span>{need.state === "no_repo"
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
