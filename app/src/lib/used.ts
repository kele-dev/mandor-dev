// What Settings shows first: the programs and keys that are in use on this computer.
// Pure functions: no Svelte, so node can test them (tests/used.test.mjs).
import { CLI_NAMES, type CliId, type KeyStatus, type Team, type WorkersReport } from "./api.ts";

export interface Split<T> {
  first: T[];
  /** Behind one line; empty when nothing is in use yet, because then all of it comes first. */
  rest: T[];
}

function split<T>(all: T[], used: (x: T) => boolean): Split<T> {
  const first = all.filter(used);
  return first.length ? { first, rest: all.filter((x) => !used(x)) } : { first: all, rest: [] };
}

const agents = (teams: Team[]) => teams.flatMap((x) => [x.main, ...x.helpers]);

/** A program of a team, or one that is on this computer and not an experiment that is off. */
export const splitPrograms = (workers: WorkersReport["workers"], teams: Team[]) =>
  split(workers, (w) => agents(teams).some((a) => a.cli === w.cli) || (w.installed && (!w.experimental || w.enabled)));

/** A key that is there, one that an agent of a team needs, or one for the program someone came here for. */
export function splitKeys(keys: KeyStatus[], teams: Team[], wanted: CliId | null = null): Split<KeyStatus> {
  const programs = new Set(agents(teams).flatMap((a) => (a.auth === "api_key" && !a.provider ? [CLI_NAMES[a.cli]] : [])));
  if (wanted) programs.add(CLI_NAMES[wanted]);
  return split(keys, (k) => k.stored || k.in_env || k.used_by.some((name) => programs.has(name)));
}
