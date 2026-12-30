<script lang="ts">
  // The keys and signs of Mandor at a glance (/help or Ctrl+/): what you press, and what it does.
  import { t } from "./i18n";
  import { commandName } from "./recipient";
  import { store } from "./store.svelte";
  import Button from "./ui/Button.svelte";
  import Dialog from "./ui/Dialog.svelte";

  const quick = $derived(store.info?.settings.quick_task);
  const groups = $derived<{ title: string; rows: [string, string][] }[]>([
    {
      title: t("Writing", "Menulis"),
      rows: [
        ["Enter", t("Send", "Kirim")],
        ["Shift+Enter", t("New line", "Baris baru")],
        [t("@role", "@peran"), t("Send it to that agent", "Kirim ke agen itu")],
        [t("@file or @folder", "@file atau @folder"), t("Only this may change", "Hanya ini yang boleh diubah")],
        ["/", t("Commands", "Perintah")],
        ["Ctrl+V", t("Add a picture", "Tambah gambar")],
        ["↑", t("Your earlier messages", "Pesanmu yang lalu")],
        ["Ctrl+R", t("Search in them", "Cari di pesan lalu")],
        ["Ctrl+Enter", t("Add to the running task (Codex)", "Sisipkan ke tugas yang berjalan (Codex)")],
        ...(quick ? [[quick, t("Quick task, from any program", "Tugas cepat, dari program apa pun")] as [string, string]] : []),
        ["Ctrl+Shift+M", t("Change the write mode", "Ganti mode tulis")],
      ],
    },
    {
      title: t("Going around", "Berpindah"),
      rows: [
        ["Ctrl+K", t("Go to anything", "Lompat ke mana saja")],
        ["Ctrl+F", t("Find in this conversation", "Cari di percakapan ini")],
        ["F8", t("Next one that waits for you", "Berikutnya yang menunggu kamu")],
        [t("Ctrl+↑ or ↓", "Ctrl+↑ atau ↓"), t("Between your messages", "Antar pesanmu")],
        ["Page Up/Down", t("Scroll the conversation", "Gulir percakapan")],
        ["Ctrl+`", t("Conversation or terminal", "Percakapan atau terminal")],
        ["Ctrl+Shift+D", "Diff"],
        ["Ctrl+J", t("Right panel", "Panel kanan")],
        ["Ctrl+B", "Sidebar"],
        [t("Ctrl+click", "Ctrl+klik"), t("Open that file in your editor", "Buka file itu di editormu")],
        ["Ctrl+O", t("All steps of the agents", "Semua langkah agen")],
        [t("Esc twice", "Esc dua kali"), t("Stop the newest task", "Hentikan tugas terbaru")],
      ],
    },
  ]);
</script>

<Dialog title={t("Keys and signs", "Tombol dan tanda")} width="min(720px, calc(100vw - 48px))" onclose={() => (store.help = false)}>
  <div class="cols">
    {#each groups as g (g.title)}
      <section>
        <h3>{g.title}</h3>
        <dl>
          {#each g.rows as [key, what] (key)}<div><dt>{key}</dt><dd>{what}</dd></div>{/each}
        </dl>
      </section>
    {/each}
  </div>
  <p class="hint">
    {t(
      `/${commandName("undo")} takes a change back. Checks, limits and costs are in the folder settings: press the folder's name at the top.`,
      `/${commandName("undo")} mengurungkan perubahan. Cek, batas, dan biaya ada di Setelan folder: tekan nama foldernya di atas.`,
    )}
  </p>
  <div class="ui-actions"><Button data-autofocus onclick={() => (store.help = false)}>{t("Close", "Tutup")}</Button></div>
</Dialog>

<style>
  .cols { display: grid; grid-template-columns: repeat(auto-fit, minmax(270px, 1fr)); gap: 16px 32px; margin-top: 14px; }
  h3 { margin: 0 0 6px; color: var(--muted); font-size: var(--text-xs); font-weight: 400; }
  dl { margin: 0; }
  dl > div { display: grid; grid-template-columns: 124px minmax(0, 1fr); gap: 12px; padding: 4px 0; font-size: var(--text-sm); line-height: 18px; }
  dt { color: var(--text); font-weight: 550; }
  dd { margin: 0; color: var(--muted); }
  .hint { margin: 14px 0 0; }
</style>
