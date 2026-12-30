<script lang="ts">
  // The files named in what lies inside: the right button offers to open one in the editor of the user, and
  // Ctrl and a click does it at once. An element says with `data-file` (and `data-at`, the line) what it names.
  import type { Snippet } from "svelte";
  import type { HTMLAttributes } from "svelte/elements";
  import { fileUnder, type FileAt } from "./files";
  import { t } from "./i18n";
  import { store } from "./store.svelte";
  import ContextMenu from "./ui/ContextMenu.svelte";

  let { children }: { children: Snippet<[HTMLAttributes<HTMLElement>]> } = $props();

  let at: FileAt | null = $state(null);

  const items = $derived([
    store.editor
      ? { id: "open", label: t(`Open in ${store.editor.name}`, `Buka di ${store.editor.name}`) }
      : { id: "choose", label: t("Choose an editor", "Pilih editor") },
    { id: "copy", label: t("Copy the path", "Salin path-nya") },
  ]);

  function pick(id: string) {
    if (!at) return;
    if (id === "open") void store.openFile(at);
    else if (id === "choose") void store.openEditors();
    else navigator.clipboard.writeText(at.file).catch(() => (store.error = t("Could not copy to the clipboard. Try again.", "Gagal menyalin ke clipboard. Coba lagi.")));
  }

  const wrap = (props: HTMLAttributes<HTMLElement>): HTMLAttributes<HTMLElement> => ({
    ...props,
    oncontextmenu: (e) => {
      // Selected text keeps the menu of the browser, with Copy.
      const found = getSelection()?.toString() ? null : fileUnder(e.composedPath());
      if (!found) return;
      at = found;
      props.oncontextmenu?.(e);
    },
    onclickcapture: (e) => {
      const found = e.ctrlKey ? fileUnder(e.composedPath()) : null;
      if (!found) return;
      e.preventDefault();
      e.stopPropagation();
      if (store.editor) void store.openFile(found);
      else void store.openEditors();
    },
    onkeydown: (e) => {
      if (e.key === "Enter" && !e.altKey && !e.shiftKey && e.target instanceof HTMLElement && e.target.matches("[data-file]")) {
        const found = fileUnder(e.composedPath());
        if (found) {
          e.preventDefault();
          e.stopPropagation();
          if (store.editor) void store.openFile(found);
          else void store.openEditors();
          return;
        }
      }
      props.onkeydown?.(e);
    },
  });
</script>

<ContextMenu label={t("File", "File")} {items} onpick={pick}>
  {#snippet children(props)}{@render children(wrap(props))}{/snippet}
</ContextMenu>
