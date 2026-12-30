// Why a task did not succeed, in one sentence, and the one step that helps.
// Pure functions: no Svelte, so node can test them (tests/failure.test.mjs).
import { t } from "./i18n.ts";

export interface Failure {
  text: string;
  /** Where the cause can be changed. */
  page?: "settings" | "programs" | "teams" | "folder";
  /** Sending it again, perhaps in other words, can help. */
  retry?: boolean;
  /** The program's own words say more than ours, which only stand in when it said nothing. */
  own?: boolean;
}

/** Letters and lines of the program's message that stand in the red box. */
const CAUSE_LETTERS = 300;
const CAUSE_LINES = 3;

/** What the runner writes about a task that was stopped before its agent started. */
const NOT_BEGUN = /^cancelled (?:before (?:a|the) worker started|before paid work|while waiting for another|while the setup command ran)/;

/** How outcome.rs starts the message of a program that stopped: it says that it did, and not why. */
const STOPPED = /^(?:the worker (?:exited with code -?\d+|was killed by signal \d+|exited abnormally)|programnya (?:berhenti dengan kode -?\d+|dihentikan oleh sinyal \d+|berhenti tidak wajar))(?:: |$)/;

/**
 * What the red box says. Where only the program knows the cause, its message stands there and not a general
 * sentence. `more` is what the box leaves out of the message.
 */
export function cause(f: Failure, message: string): { text: string; more: string } {
  const said = message.trim();
  const why = said.replace(STOPPED, "").trim();
  if (!f.own || !why) return { text: f.text, more: said };
  const lines = why.split("\n").map((l) => l.trimEnd()).filter(Boolean);
  if (lines.length <= CAUSE_LINES && why.length <= CAUSE_LETTERS) return { text: lines.join("\n"), more: "" };
  let start = lines.slice(0, CAUSE_LINES).join("\n");
  if (start.length > CAUSE_LETTERS) start = `${start.slice(0, CAUSE_LETTERS).trimEnd()}…`;
  return { text: start, more: said };
}

/** For every kind of error in mandor-core (error.rs), and for one that is newer than this window. */
export function failure(kind: string, message = ""): Failure {
  switch (kind) {
    case "worker_error":
      return { text: t("The program reports an error.", "Programnya melaporkan kesalahan."), retry: true, own: true };
    case "worker_exit":
      return { text: t("The program stopped in the middle of its work.", "Programnya berhenti di tengah pekerjaan."), retry: true, own: true };
    case "empty_output":
      return { text: t("The agent ended without an answer. Send it again, or say more exactly what you want.", "Agennya selesai tanpa jawaban. Kirim lagi, atau tulis lebih jelas yang kamu mau."), retry: true };
    case "worker_asks":
      return { text: t("The agent needs your answer before it can go on.", "Agennya butuh jawabanmu sebelum bisa lanjut.") };
    case "worker_blocked":
      return { text: t("The agent could not finish it. Its answer says why.", "Agennya tidak bisa menyelesaikannya. Alasannya ada di jawabannya."), retry: true };
    case "usage":
      return { text: t("The task could not start like this.", "Tugasnya tidak bisa dimulai seperti ini."), retry: true, own: true };
    case "config":
      return { text: t("Something in the settings of Mandor is not valid.", "Ada pengaturan Mandor yang tidak valid."), page: "settings", own: true };
    case "tos_denied":
      return { text: t("The provider's terms do not allow this login for an agent. Choose another login or program in the team.", "Aturan penyedianya tidak mengizinkan login ini untuk agen. Pilih login atau program lain di Tim."), page: "teams" };
    case "spending_denied":
      return { text: t("The Spending Guard held it back, because it could cost money.", "Penjaga Biaya menahannya karena bisa memakan biaya."), page: "folder" };
    case "subscription_busy":
      return { text: t("Another task uses this subscription. Mandor runs them one at a time.", "Langganan ini sedang dipakai tugas lain. Mandor menjalankannya satu per satu."), retry: true };
    case "limit_reached":
      return { text: t("This login or key reached its usage limit.", "Login atau key ini sudah mencapai batas pemakaian.") };
    case "recursion":
      return { text: t("An agent may not start tasks from inside its own. Send it from the message box.", "Agen tidak boleh memulai tugas dari dalam tugasnya sendiri. Kirim dari kotak pesan."), retry: true };
    case "cli_not_found":
      return { text: t("This CLI is not installed on this computer.", "CLI ini belum terpasang di komputermu."), page: "programs", retry: true };
    case "auth_missing":
      return { text: t("There is no API key yet.", "API key belum ada."), page: "settings", retry: true };
    case "spawn_failed":
      return { text: t("The program could not be started.", "Programnya tidak bisa dijalankan."), page: "programs", retry: true, own: true };
    case "io":
      return { text: t("Mandor could not read or write a file it needs. Look whether the disk is full.", "Mandor tidak bisa membaca atau menulis file yang dibutuhkan. Periksa apakah disknya penuh."), retry: true, own: true };
    case "internal":
      return { text: t("Something went wrong in Mandor itself.", "Ada yang salah di Mandor sendiri."), retry: true, own: true };
    case "timeout_total":
      return { text: t("The task took longer than its time limit.", "Tugas ini melewati batas waktunya."), retry: true };
    case "timeout_idle":
      return { text: t("The agent gave no output for too long, so it was stopped.", "Agen terlalu lama tanpa keluaran, jadi dihentikan."), retry: true };
    case "cancelled":
      // The runner says so when it stopped a task whose agent had not started yet.
      if (NOT_BEGUN.test(message)) return { text: t("Stopped before the agent started.", "Dihentikan sebelum agennya mulai."), retry: true };
      return { text: t("Stopped. What it wrote so far is kept.", "Dihentikan. Keluarannya sejauh ini tetap tersimpan."), retry: true };
    case "adapter_disabled":
      return { text: t("This program is experimental and off. Turn it on in Settings.", "Program ini masih eksperimental dan mati. Nyalakan di Pengaturan."), page: "settings" };
    case "orphaned":
      return { text: t("Mandor was closed before this task ended.", "Mandor tertutup sebelum tugas ini selesai."), retry: true };
    case "not_started":
      return { text: t("Mandor was closed before this message got its turn.", "Mandor tertutup sebelum pesan ini mendapat giliran."), retry: true };
    case "accept_failed":
      return { text: t("The check failed, so the changes are held.", "Cek gagal, jadi perubahannya ditahan.") };
    case "accept_broken":
      return { text: t("The check fails, also without these changes. They are held.", "Cek gagal, juga tanpa perubahan ini. Perubahannya ditahan.") };
    case "out_of_scope":
      return { text: t("The agent changed files outside the part it may change, so the changes are held.", "Agen mengubah file di luar bagian yang boleh diubah, jadi perubahannya ditahan.") };
    case "setup_failed":
      return { text: t("The setup command (/setup) failed, so the agent did not start.", "Perintah persiapan (/setup) gagal, jadi agen tidak mulai."), page: "folder", retry: true };
    case "no_worker":
      return { text: t("No program on this computer can do this task. Look at the team.", "Tidak ada program di komputer ini yang bisa mengerjakannya. Periksa Tim-nya."), page: "teams" };
    case "budget_exceeded":
      return { text: t("The budget of this task is used up. The changes are held.", "Anggaran tugas ini habis. Perubahannya ditahan."), page: "folder" };
    default:
      return { text: t("The task did not succeed.", "Tugasnya tidak berhasil."), retry: true, own: true };
  }
}
