// The tooltip of every element outside the lists: the text is kept here, ui/Tips shows it.
import type { Attachment } from "svelte/attachments";

export const texts = new WeakMap<Element, string>();
const watchers = new Set<(el: Element) => void>();

export function watchTips(changed: (el: Element) => void): () => void {
  watchers.add(changed);
  return () => watchers.delete(changed);
}

export const plain = (text: string | null | undefined) => (text ?? "").replace(/\s+/g, " ").trim();

/** `el` and the elements in it whose whole text is this one. */
export const showing = (el: Element, words: string) => [el, ...el.querySelectorAll("*")].filter((e) => plain(e.textContent) === words);

export function tip(text: string | null | undefined): Attachment {
  return (el) => {
    const words = plain(text);
    if (!words) return;
    texts.set(el, text!);
    // A text the element already shows or is named by would be read twice.
    const named = [el, ...el.querySelectorAll("[aria-label]")].some((e) => plain(e.getAttribute("aria-label")) === words);
    if (!named && !showing(el, words).length) el.setAttribute("aria-description", text!);
    // The watchers look later: an element that only got a new text has it again by then.
    for (const changed of watchers) changed(el);
    return () => {
      texts.delete(el);
      el.removeAttribute("aria-description");
      for (const changed of watchers) changed(el);
    };
  };
}
