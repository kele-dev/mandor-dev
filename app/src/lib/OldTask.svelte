<script lang="ts">
  // A finished task of an earlier day in one line: your message and the start of its answer, or why it failed.
  // A press opens the whole task under it, and folds it again.
  import { cause, failure } from "./failure";
  import { t } from "./i18n";
  import { plainLine } from "./palette";
  import { withoutResult } from "./steps";
  import { store, type Entry } from "./store.svelte";
  import { clockOf } from "./tasks";
  import type { Snippet } from "svelte";
  import Dot from "./ui/Dot.svelte";
  import Button from "./ui/Button.svelte";
  import Fold from "./ui/Fold.svelte";
  import Icon from "./ui/Icon.svelte";

  let { entry, open = $bindable(false), children }: { entry: Entry; open?: boolean; children: Snippet } = $props();

  const title = $derived(store.titleOf(entry).title);
  const status = $derived(store.statusOf(entry.task_id));
  const failed = $derived(status.tone === "bad" ? store.tasks[entry.task_id]?.info?.result?.error : null);
  const answer = $derived(
    failed ? cause(failure(failed.kind, failed.message), failed.message).text :
    withoutResult(store.tasks[entry.task_id]?.info?.result?.final_text ?? "")
      .split("\n")
      .map(plainLine)
      .find((l) => /[\p{L}\p{N}]/u.test(l) && !/^(```|\|)/.test(l))
      ?.slice(0, 200) ?? status.label,
  );
</script>

<Fold bind:open>
  {#snippet row(props)}
    <Button {...props} variant="bare" class="old">
      <span class={["turn", { open }]}><Icon name="chevronRight" size={12} /></span>
      {#if open}
        <span class="answer">{t("Fold", "Lipat")}<span class="sr-only"> {title}</span></span>
      {:else}
        <span class="goal">{title || t("(untitled)", "(tanpa judul)")}</span>
        {#if status.tone === "bad"}<Dot tone="bad" /><span class="sr-only">{status.label}</span>{/if}
        <span class="answer">{answer}</span>
      {/if}
      {#if store.isUnsaved(entry.task_id)}<span class="unsaved">{t("not saved in Git", "belum disimpan ke Git")}</span>{/if}
      <span class="clock">{clockOf(entry.created)}</span>
    </Button>
  {/snippet}
  {@render children()}
</Fold>

<style>
  .turn { color: var(--muted); }
  .goal { flex: 0 1 auto; min-width: 0; max-width: 55%; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .answer { flex: 1; min-width: 0; color: var(--muted); font-weight: 400; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .unsaved { flex: none; color: var(--muted); font-size: var(--text-xs); font-weight: 400; }
  .clock { flex: none; color: var(--muted); font-size: var(--text-xs); font-weight: 400; font-variant-numeric: tabular-nums; }
</style>
