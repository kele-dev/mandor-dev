// The text of a worker tile that waits for a task, typed out letter by letter.
// Pure functions: no Svelte, no DOM, so node can test them (tests/waiting.test.mjs).
import type { Role } from "./api";
import { t } from "./i18n.ts";

/** How an agent waits: its text types itself, or a small picture (ui/WaitingArt.svelte) fits its role. */
export type WaitingStyle = "typed" | "lens" | "signal" | "checks" | "plan" | "shapes";

export function waitingStyle(role: Role): WaitingStyle {
  switch (role) {
    case "reviewer":
    case "security":
      return "lens";
    case "researcher":
      return "signal";
    case "tester":
    case "debugger":
      return "checks";
    case "planner":
      return "plan";
    case "designer":
      return "shapes";
    case "coder":
    case "custom":
      return "typed";
  }
}

/** One letter every TYPE_MS, then each line stays HOLD_MS before the next one starts. */
export const TYPE_MS = 45;
export const HOLD_MS = 2600;

/** The lines a waiting agent shows: its name, an example of what to say, and what does not run yet. */
export function waitingLines(name: string, example: string | null): string[] {
  const lines = [t(`${name} is ready. Waiting for a task…`, `${name} siap. Menunggu tugas…`)];
  if (example !== null) {
    lines.push(t(`Tell @main, for example: "${example}"`, `Bilang ke @utama, misalnya: "${example}"`));
  }
  lines.push(t("No program runs until then.", "Belum ada program yang berjalan sampai tugasnya datang."));
  return lines;
}

/** Which line shows at `ms` and how much of it is typed; the lines loop. Letters are code points. */
export function typed(lines: string[], ms: number): { line: number; text: string } {
  if (lines.length === 0) return { line: 0, text: "" };
  const chars = lines.map((l) => [...l]);
  const span = (c: string[]) => c.length * TYPE_MS + HOLD_MS;
  const total = chars.reduce((a, c) => a + span(c), 0);
  let left = ((ms % total) + total) % total;
  for (const [i, c] of chars.entries()) {
    if (left < span(c)) {
      const shown = Math.min(c.length, Math.floor(left / TYPE_MS));
      return { line: i, text: c.slice(0, shown).join("") };
    }
    left -= span(c);
  }
  return { line: 0, text: "" };
}

/** What a user could ask an agent of this role to do. */
export function roleExample(role: Role): string {
  switch (role) {
    case "researcher":
      return t("explain how this project is organized", "jelaskan susunan proyek ini");
    case "reviewer":
      return t("review the last changes in this folder", "review perubahan terakhir di folder ini");
    case "coder":
      return t("write a short README section about running this project", "tulis bagian README singkat tentang cara menjalankan proyek ini");
    case "tester":
      return t("run the tests and explain what fails", "jalankan tesnya dan jelaskan yang gagal");
    case "planner":
      return t("plan the next improvement for this project", "rencanakan perbaikan berikutnya untuk proyek ini");
    case "designer":
      return t("check the main screen for accessibility problems and fix them", "periksa layar utama dari masalah aksesibilitas dan perbaiki");
    case "debugger":
      return t("find out why the tests fail and fix the cause", "cari tahu kenapa tesnya gagal dan perbaiki penyebabnya");
    case "security":
      return t("check this project for leaked keys and unsafe input", "periksa proyek ini dari key yang bocor dan input yang tidak aman");
    case "custom":
      return t("do your procedure for this folder", "jalankan prosedurmu untuk folder ini");
  }
}
