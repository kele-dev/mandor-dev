// The two languages of the window. Both texts stand side by side where they are shown:
// t("Save", "Simpan"). Pure functions: no Svelte, no DOM, so node can test them.

export type Lang = "en" | "id";

let reader: () => Lang = () => "en";

/** Where the language comes from: i18n.svelte.ts in the window, a variable in the tests. */
export function setReader(read: () => Lang): void {
  reader = read;
}

export const lang = (): Lang => reader();

/** The text in the chosen language. Call it where the text is drawn, not in a constant. */
export function t(en: string, id: string): string {
  return lang() === "id" ? id : en;
}

/** The stored name of an agent, then its English and Indonesian ones. */
const AGENTS = [
  ["peneliti", "researcher", "peneliti"],
  ["reviewer", "reviewer", "reviewer"],
  ["penguji", "tester", "penguji"],
  ["penulis", "coder", "penulis"],
  ["perencana", "planner", "perencana"],
  ["desainer", "designer", "desainer"],
  ["debugger", "debugger", "debugger"],
  ["auditor", "auditor", "auditor"],
  ["utama", "main", "utama"],
] as const;

/** "penulis2" is the name "penulis" with the number "2". */
function parts(name: string): [string, string] {
  const m = /^(\D*)(\d*)$/.exec(name);
  return m ? [m[1] ?? "", m[2] ?? ""] : [name, ""];
}

/** The shown name of a stored agent name. Any other word (a CLI id) stays. */
export function mentionLabel(stored: string): string {
  const [base, num] = parts(stored);
  const found = AGENTS.find((a) => a[0] === base);
  return found ? t(found[1], found[2]) + num : stored;
}

/** Whether the word names an agent, in either language. */
export function isAgentName(word: string): boolean {
  const [base] = parts(word.toLowerCase());
  return AGENTS.some((a) => a[1] === base || a[2] === base);
}

/** The stored name of a typed agent name, in either language. Any other word stays. */
export function mentionId(typed: string): string {
  const [base, num] = parts(typed.toLowerCase());
  const found = AGENTS.find((a) => a[1] === base || a[2] === base);
  return found ? found[0] + num : typed.toLowerCase();
}

const locale = () => t("en-US", "id-ID");

const numbers = new Map<string, Intl.NumberFormat>();
export function number(n: number, options: Intl.NumberFormatOptions = {}): string {
  const key = locale() + JSON.stringify(options);
  let format = numbers.get(key);
  if (!format) numbers.set(key, (format = new Intl.NumberFormat(locale(), options)));
  return format.format(n);
}

const dates = new Map<string, Intl.DateTimeFormat>();
export function date(d: Date, options: Intl.DateTimeFormatOptions = {}): string {
  const key = locale() + JSON.stringify(options);
  let format = dates.get(key);
  if (!format) dates.set(key, (format = new Intl.DateTimeFormat(locale(), options)));
  return format.format(d);
}

/** A number with its noun; English needs the singular for 1. */
export function counted(n: number, one: string, many: string): string {
  return `${number(n)} ${n === 1 ? one : many}`;
}
