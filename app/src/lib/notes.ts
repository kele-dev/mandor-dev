// The shared notes of a folder: their limits and the lines that name them.
// Pure functions: no Svelte, no DOM, so node can test them (tests/notes.test.mjs).
// Rust holds the same limits and refuses what does not fit.
import { counted, number, t } from "./i18n.ts";

export const NOTE_MAX = 1000;
export const NOTES_MAX = 4000;

interface Sized {
  id: number;
  text: string;
}

// Code points, as Rust counts them; `length` would count an emoji twice.
const size = (text: string) => [...text.trim()].length;

export function usedChars(notes: Sized[]): number {
  return notes.reduce((sum, n) => sum + size(n.text), 0);
}

/** Why the text does not fit; null when it does. `id` is the note that the text replaces. */
export function noteIssue(text: string, notes: Sized[], id?: number): string | null {
  const own = size(text);
  if (own > NOTE_MAX) {
    return t(
      `A note takes at most ${number(NOTE_MAX)} characters; this one has ${number(own)}.`,
      `Satu catatan paling panjang ${number(NOTE_MAX)} karakter; yang ini ${number(own)}.`,
    );
  }
  const all = usedChars(notes.filter((n) => n.id !== id)) + own;
  if (all > NOTES_MAX) {
    return t(
      `All notes together take at most ${number(NOTES_MAX)} characters; with this one it would be ${number(all)}. Shorten it or remove a note.`,
      `Semua catatan bersama paling panjang ${number(NOTES_MAX)} karakter; dengan yang ini jadi ${number(all)}. Persingkat atau hapus satu catatan.`,
    );
  }
  return null;
}

/** The first characters of a note, for a line or a button name. */
export function excerpt(text: string, max = 120): string {
  const chars = [...text];
  return chars.length > max ? `${chars.slice(0, max).join("")}…` : text;
}

/** What goes along with the next task, for the line under the message box; "" for nothing. */
export function alongLine(tasks: number, notes: number, newCommand: string): string {
  if (!tasks && !notes) return "";
  const noteWords = counted(notes, "note", "notes");
  if (!tasks) return t(`takes ${noteWords} along`, `membawa ${number(notes)} catatan`);
  const taskWords = counted(tasks, "earlier task", "earlier tasks");
  if (!notes) return t(`takes ${taskWords} along, /${newCommand} for a new topic`, `membawa ${number(tasks)} tugas sebelumnya, /${newCommand} untuk topik baru`);
  return t(
    `takes ${taskWords} and ${noteWords} along, /${newCommand} for a new topic`,
    `membawa ${number(tasks)} tugas sebelumnya dan ${number(notes)} catatan, /${newCommand} untuk topik baru`,
  );
}
