// The slash commands with their help, for the suggestions, /help and Ctrl+K.
import { t } from "./i18n.ts";
import { commandName, type CommandId } from "./recipient.ts";

/** The commands in the chosen language; a function, so that they follow it. */
export function commands(): { id: CommandId; name: string; args?: string; help: string }[] {
  const remove = t("remove", "hapus");
  const limit = commandName("limit");
  const budget = commandName("budget");
  const rounds = commandName("rounds");
  const check = commandName("check");
  const picture = commandName("picture");
  const setup = commandName("setup");
  const list: { id: CommandId; args?: string; help: string }[] = [
    { id: "help", help: t("List of commands and keys", "Daftar perintah dan tombol") },
    {
      id: "use",
      args: t("<role>", "<peran>"),
      help: t(
        `Pick the agent for messages without @ (for example /use reviewer)`,
        `Pilih agen untuk pesan tanpa @ (misalnya /pakai reviewer)`,
      ),
    },
    { id: "new", help: t("New topic, also for the main agent's tasks: the next task does not take the earlier tasks along", "Topik baru, juga untuk tugas dari agen utama: tugas berikutnya tidak membawa tugas sebelumnya") },
    {
      id: "limit",
      args: t("<minutes>", "<menit>"),
      help: t(
        `Time limit of each task in this folder, for example /${limit} 90 (/${limit} ${remove} removes it)`,
        `Batas waktu tiap tugas di folder ini, misalnya /${limit} 90 (/${limit} ${remove} menghapusnya)`,
      ),
    },
    {
      id: "budget",
      args: "<usd>",
      help: t(
        `Cost limit of each task in USD, for example /${budget} 2 (/${budget} ${remove} removes it)`,
        `Batas biaya tiap tugas dalam USD, misalnya /${budget} 2 (/${budget} ${remove} menghapusnya)`,
      ),
    },
    {
      id: "rounds",
      args: t("<number>", "<jumlah>"),
      help: t(
        `Let an agent go on until /check passes, at most this many runs, for example /${rounds} 8 (/${rounds} ${remove} removes it)`,
        `Biarkan agen lanjut sampai /cek lolos, paling banyak sekian putaran, misalnya /${rounds} 8 (/${rounds} ${remove} menghapusnya)`,
      ),
    },
    { id: "mode", help: t("Login mode of each agent in the team, and what the providers' terms say", "Mode login tiap agen Tim dan kata aturan penyedianya") },
    { id: "tasks", help: t("Running and queued tasks of this folder", "Tugas yang berjalan dan antre di folder ini") },
    { id: "cancel", help: t("Stop all tasks of this folder", "Hentikan semua tugas folder ini") },
    { id: "workers", help: t("Open the Programs page", "Buka halaman Program") },
    { id: "team", help: t("Open the Team page", "Buka halaman Tim") },
    { id: "config", help: t("Open Settings", "Buka Pengaturan") },
    { id: "clear", help: t("Move the finished tasks to Archived and start a new topic", "Pindahkan tugas yang selesai ke Arsip dan mulai topik baru") },
    { id: "undo", help: t("List of changes you can undo", "Daftar perubahan yang bisa diurungkan") },
    { id: "diff", help: t("Open the diff of the last task that changed files in the right panel", "Buka diff tugas terakhir yang mengubah file di panel kanan") },
    {
      id: "check",
      args: t("<command>", "<perintah>"),
      help: t(
        `Check command for tasks that write, for example /${check} npm test (/${check} ${remove} removes it)`,
        `Perintah cek untuk tugas yang menulis, misalnya /${check} npm test (/${check} ${remove} menghapusnya)`,
      ),
    },
    {
      id: "setup",
      args: t("<command>", "<perintah>"),
      help: t(
        `Setup in the separate copy before the agent writes, for example /${setup} npm ci (/${setup} ${remove} removes it)`,
        `Persiapan di salinan terpisah sebelum agen menulis, misalnya /${setup} npm ci (/${setup} ${remove} menghapusnya)`,
      ),
    },
    {
      id: "picture",
      args: t("<command>", "<perintah>"),
      help: t(
        `Command that makes a picture before and after a change, for example /${picture} npm run shot (/${picture} ${remove} removes it)`,
        `Perintah pembuat gambar sebelum dan sesudah perubahan, misalnya /${picture} npm run shot (/${picture} ${remove} menghapusnya)`,
      ),
    },
    { id: "permissions", help: t("Change the write mode (also Ctrl+Shift+M)", "Ganti mode tulis (juga Ctrl+Shift+M)") },
    {
      id: "notes",
      args: t("[text]", "[teks]"),
      help: t("Notes that every task of this folder gets: opens the tab, or adds the text", "Catatan yang diterima semua tugas folder ini: membuka tab, atau menambah teksnya"),
    },
    { id: "usage", help: t("Open the Usage page: tokens per model, day and task", "Buka halaman Pemakaian: token per model, hari dan tugas") },
  ];
  return list.map((c) => ({ ...c, name: commandName(c.id) }));
}
