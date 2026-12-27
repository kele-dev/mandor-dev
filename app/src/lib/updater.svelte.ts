// Update notices: wrappers around the commands in app/src-tauri/src/updater.rs and the
// state the update banner and the About page share.
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { errorText } from "./api";
import { number } from "./i18n";

export type UpdateCheck =
  | { state: "off"; reason: string }
  | { state: "up_to_date"; current: string }
  | { state: "available"; current: string; version: string; notes: string | null; date: string | null }
  | { state: "failed"; message: string };

const EVENT_UPDATE_PROGRESS = "mandor://update-progress";
/// How often a running Mandor looks again: every six hours.
const RECHECK_MS = 6 * 60 * 60 * 1000;

class UpdaterStore {
  /// The last check's answer, or null before the first check.
  last: UpdateCheck | null = $state(null);
  checking = $state(false);
  installing = $state(false);
  /// Bytes downloaded so far and the total, while installing.
  downloaded = $state(0);
  total: number | null = $state(null);
  error: string | null = $state(null);
  /// The version the user chose "Later" for; its banner stays hidden until Mandor starts again.
  dismissed: string | null = $state(null);

  #started = false;

  /// The update the banner shows, if any.
  get banner(): Extract<UpdateCheck, { state: "available" }> | null {
    const l = this.last;
    if (l?.state !== "available") return null;
    if (l.version === this.dismissed && !this.installing) return null;
    return l;
  }

  /// Checks a few seconds after start and then every six hours, quietly.
  start() {
    if (this.#started) return;
    this.#started = true;
    void listen<{ downloaded: number; total: number | null }>(EVENT_UPDATE_PROGRESS, (e) => {
      this.downloaded = e.payload.downloaded;
      this.total = e.payload.total;
    });
    setTimeout(() => void this.check(), 5000);
    setInterval(() => void this.check(), RECHECK_MS);
  }

  async check(): Promise<UpdateCheck | null> {
    if (this.checking || this.installing) return this.last;
    this.checking = true;
    try {
      this.last = await invoke<UpdateCheck>("update_check");
    } catch (e) {
      this.last = { state: "failed", message: errorText(e) };
    } finally {
      this.checking = false;
    }
    return this.last;
  }

  later() {
    if (this.last?.state === "available") this.dismissed = this.last.version;
    this.error = null;
  }

  async install() {
    this.error = null;
    this.installing = true;
    this.downloaded = 0;
    this.total = null;
    try {
      // On success Mandor closes and the setup program starts it again.
      await invoke("update_install");
    } catch (e) {
      this.error = errorText(e);
      this.installing = false;
    }
  }
}

export const updater = new UpdaterStore();

export function formatBytes(n: number): string {
  const one = { minimumFractionDigits: 1, maximumFractionDigits: 1 };
  if (n >= 1024 * 1024) return `${number(n / (1024 * 1024), one)} MB`;
  return `${number(Math.max(1, Math.round(n / 1024)))} KB`;
}
