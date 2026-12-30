// Reads what a program says while it is tried out. Pure functions: tests/tryout.test.mjs.

/** Without the colors and the moves of the cursor that a terminal would show. */
export function plainOutput(line: string): string {
  // eslint-disable-next-line no-control-regex
  return line.replace(/\u001b\[[0-9;?]*[ -/]*[@-~]/g, "").replace(/\u001b\][^\u0007\u001b]*(\u0007|\u001b\\\\)/g, "").replace(/[\u0000-\u0008\u000b-\u001f]/g, "");
}

/** The first address of this computer in a line, such as the one a development server names. */
export function localAddress(line: string): string | null {
  const found = /\bhttps?:\/\/(localhost|127\.0\.0\.1|\[::1\])(:\d{1,5})?(\/[^\s"'<>()]*)?/i.exec(line);
  return found ? found[0].replace(/[.,;:]+$/, "") : null;
}
