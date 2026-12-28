// The one open question, instead of window.confirm. Unlike it, the program goes on meanwhile.
export interface Question { title: string; text?: string; action: string; danger?: boolean }

let pending = $state.raw<{ question: Question; resolve: (yes: boolean) => void } | null>(null);

export function ask(question: Question): Promise<boolean> {
  if (pending) return Promise.resolve(false);
  return new Promise((resolve) => (pending = { question, resolve }));
}

export function asking(): boolean {
  return pending !== null;
}

/** The open question, for ui/Confirm.svelte. */
export function question(): Question | null {
  return pending?.question ?? null;
}

export function answer(yes: boolean): void {
  const open = pending;
  if (!open) return;
  pending = null;
  open.resolve(yes);
}
