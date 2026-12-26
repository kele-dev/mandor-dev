// No Svelte, so node can test it (tests/origin.test.mjs).

/** Scheme, host and port, as the key is tied to them; null when this is not a web address (yet). */
export function originOf(address: string): string | null {
  try {
    const url = new URL(address.trim());
    return (url.protocol === "https:" || url.protocol === "http:") && url.host ? url.origin : null;
  } catch {
    return null;
  }
}

/** Whether the typed address is at another origin than the saved one. */
export function originChanged(saved: string, typed: string): boolean {
  const now = originOf(typed);
  return now !== null && now !== originOf(saved);
}
