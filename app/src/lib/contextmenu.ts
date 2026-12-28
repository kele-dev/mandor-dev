// Where the menu of the browser stays. Elsewhere it is stopped: its Refresh reloads the window.
const KEEPS =
  'textarea, input:not([type="checkbox"], [type="radio"], [type="range"], [type="button"], [type="submit"]), [contenteditable]:not([contenteditable="false"]), a[href]';

export function keepsBrowserMenu(click: {
  dev: boolean;
  /** A right click pastes or copies there. */
  terminal: boolean;
  onSelection: boolean;
  target: { closest(selector: string): unknown } | null;
}): boolean {
  return click.dev || click.terminal || click.onSelection || !!click.target?.closest(KEEPS);
}
