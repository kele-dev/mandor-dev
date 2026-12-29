<script lang="ts">
  // At the right of a file's name in the diff: what is special about it, and the box that says you have
  // looked at it, which folds the file. DiffViewer puts it there.
  import { t } from "../i18n";
  import { store } from "../store.svelte";
  import { isLockfile } from "./lockfiles";
  import Badge from "../ui/Badge.svelte";
  import Button from "../ui/Button.svelte";
  import Checkbox from "../ui/Checkbox.svelte";

  let { taskId, path, print }: { taskId: string; path: string; print: string } = $props();

  const write = $derived(store.writeOf(taskId));
  const mark = $derived.by((): { text: string; tone: "muted" | "warn" | "bad" } | null => {
    if (write?.state === "applied" && write.left_out?.some((f) => f.path === path)) return { text: t("not applied yet", "belum diterapkan"), tone: "muted" };
    if (write?.conflicts?.includes(path)) return { text: t("clashes with your folder", "bentrok dengan foldermu"), tone: "warn" };
    if (write?.files.some((f) => f.path === path && !f.in_scope)) return { text: t("outside the chosen part", "di luar bagian yang boleh diubah"), tone: "bad" };
    return null;
  });
</script>

<div class="mark">
  {#if isLockfile(path) && !store.hasSeen(path, print)}
    {const at = $derived(`${taskId}:${path}`)}
    <!-- Written by a package manager, so it is folded until you ask for it. -->
    <Button variant="link" onclick={() => (store.unfolded[at] = !store.unfolded[at])}><span class="sr-only">{path}: </span>{store.unfolded[at] ? t("Fold the lock file", "Lipat file kunci") : t("Show the lock file", "Tampilkan file kunci")}</Button>
  {/if}
  {#if mark}<Badge tone={mark.tone}>{mark.text}</Badge>{/if}
  <Checkbox checked={store.hasSeen(path, print)} onchange={(on) => store.markSeen(path, on ? print : null)}><span class="sr-only">{path}: </span>{t("Seen", "Sudah dilihat")}</Checkbox>
</div>

<style>
  .mark { display: flex; align-items: center; gap: 12px; margin-left: 8px; font-family: var(--sans); font-size: var(--text-xs); color: var(--muted); white-space: nowrap; }
  .mark :global(.ui-toggle) { align-items: center; }
  .mark :global(.ui-checkbox) { margin-top: 0; }
</style>
