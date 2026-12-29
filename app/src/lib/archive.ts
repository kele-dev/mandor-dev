// Which finished tasks leave the lists of the sidebar for "Archived". Nothing is deleted: the task
// stays in the conversation and in the search, and it can be brought back.
// Pure functions: tests/archive.test.mjs.

/** After how many days a finished task is archived; 0 is never. */
export const ARCHIVE_DAYS = [0, 1, 3, 7, 30] as const;
export const ARCHIVE_AFTER = 7;

/** What the user did by hand, by task id: archived (true) or brought back (false). It wins over the days. */
export type ArchivePicks = Record<string, boolean>;

export function savedDays(saved: unknown): number {
  return ARCHIVE_DAYS.find((days) => days === saved) ?? ARCHIVE_AFTER;
}

/**
 * `finished` is false for a task that runs, waits for the user or holds changes that are not applied,
 * and for one whose state has not been read: none of those is ever archived, also not by hand.
 * `unread` is a failure the user has not seen: the days never take it, only the user does.
 */
export function isArchived(task: { id: string; created: number; finished: boolean; unread?: boolean }, picks: ArchivePicks, days: number, now: number): boolean {
  if (!task.finished) return false;
  const pick = Object.hasOwn(picks, task.id) ? picks[task.id] : undefined;
  if (pick !== undefined) return pick;
  return !task.unread && days > 0 && now - task.created > days * 86_400_000;
}

/** What was saved, without the tasks that are gone and what is not a choice. */
export function savedPicks(saved: unknown, ids: Set<string>): ArchivePicks {
  if (!saved || typeof saved !== "object") return {};
  return Object.fromEntries(Object.entries(saved).filter(([id, pick]) => typeof pick === "boolean" && ids.has(id))) as ArchivePicks;
}
