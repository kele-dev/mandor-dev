// The pure parts of the Usage page: periods, day ranges, columns and number formats.
import type { CliId, LimitWindow, UsageReport } from "./api";
import { counted, date, number, t } from "./i18n.ts";

export type Period = "today" | "7" | "30" | "all";
/** The labels are getters: they follow the language. */
export const PERIODS: { id: Period; readonly label: string; days: number | null }[] = [
  { id: "today", get label() { return t("Today", "Hari ini"); }, days: 1 },
  { id: "7", get label() { return t("7 days", "7 hari"); }, days: 7 },
  { id: "30", get label() { return t("30 days", "30 hari"); }, days: 30 },
  { id: "all", get label() { return t("All", "Semua"); }, days: null },
];

const money = (digits: number): Intl.NumberFormatOptions => ({
  style: "currency",
  currency: "USD",
  minimumFractionDigits: digits,
  maximumFractionDigits: digits,
});

/** Unknown is "-", never 0. */
export const formatTokens = (n: number | null) => (n === null ? "-" : number(n));
export const compactTokens = (n: number) => number(n, { notation: "compact", maximumFractionDigits: 1 });
export const formatCost = (n: number | null) => (n === null ? "-" : number(n, money(4)));
/** 2 decimals from US$1 up, 4 below. */
export const formatCostTotal = (n: number | null) =>
  n === null ? "-" : number(n, money(Math.abs(n) >= 1 ? 2 : 4));

/** Keep the sample size visible. A group with no patches has no acceptance rate. */
export const formatRate = (count: number, total: number) =>
  total === 0 ? "-" : `${number(count / total, { style: "percent", maximumFractionDigits: 1 })} (${number(count)}/${number(total)})`;

/** Unknown plus unknown stays unknown. */
export function addTokens(a: number | null, b: number | null): number | null {
  return a === null ? b : b === null ? a : a + b;
}

// Days are `YYYY-MM-DD` strings counted in UTC, so summer time cannot skip one.
const DAY_MS = 86_400_000;
const dayNumber = (day: string) => Date.parse(`${day}T00:00:00Z`) / DAY_MS;
const dayText = (n: number) => new Date(n * DAY_MS).toISOString().slice(0, 10);

export const formatDay = (day: string, withYear = false) =>
  date(new Date(`${day}T00:00:00Z`), {
    day: "numeric",
    month: "short",
    ...(withYear ? { year: "numeric" as const } : {}),
    timeZone: "UTC",
  });

/** How long a window of a plan is: "5 hours", "1 week". */
export function windowName(minutes: number | null): string {
  if (!minutes) return t("Now", "Sekarang");
  if (minutes < 1440) return counted(Math.round(minutes / 60), t("hour", "jam"), t("hours", "jam"));
  const days = Math.round(minutes / 1440);
  return days % 7 ? counted(days, t("day", "hari"), t("days", "hari")) : counted(days / 7, t("week", "minggu"), t("weeks", "minggu"));
}

/** The fullest window that is above this share and has not started again; null when none is. */
const NEARLY_FULL = 80;
export function nearlyFull(windows: LimitWindow[], now = Date.now()): LimitWindow | null {
  const full = windows.filter((w) => w.used_percent > NEARLY_FULL && (w.resets_unix === null || w.resets_unix * 1000 > now));
  return full.sort((a, b) => b.used_percent - a.used_percent)[0] ?? null;
}

/** One column of the chart: a day, or 7 or 28 days. */
export interface Bucket {
  from: string;
  to: string;
  runs: number;
  total: number | null;
  clis: Partial<Record<CliId, number>>;
}

/**
 * The columns of a report, oldest first, empty ones included. Groups are counted back from
 * today, so only the oldest one can be shorter.
 */
export function buckets(report: UsageReport): { size: 1 | 7 | 28; list: Bucket[] } {
  const until = dayNumber(report.until);
  const first = dayNumber(report.since ?? report.days[0]?.day ?? report.until);
  const span = Math.max(1, until - first + 1);
  const size = span <= 62 ? 1 : span <= 434 ? 7 : 28;
  const count = Math.ceil(span / size);
  const list: Bucket[] = Array.from({ length: count }, (_, i) => {
    const to = until - (count - 1 - i) * size;
    return { from: dayText(Math.max(first, to - size + 1)), to: dayText(to), runs: 0, total: null, clis: {} };
  });
  for (const d of report.days) {
    // A day after `until` (the clock was ahead when the run was recorded) goes into the last column.
    const index = Math.min(count - 1, count - 1 - Math.floor((until - dayNumber(d.day)) / size));
    const bucket = list[index];
    if (!bucket) continue;
    bucket.runs += d.runs;
    bucket.total = addTokens(bucket.total, d.total_tokens);
    for (const c of d.clis) {
      if (c.total_tokens !== null) bucket.clis[c.cli] = (bucket.clis[c.cli] ?? 0) + c.total_tokens;
    }
  }
  return { size, list };
}
