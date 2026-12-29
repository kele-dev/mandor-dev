<script lang="ts">
  // One box for several files while they are picked for an apply: all of them, or those of a folder.
  import type { FileDiff } from "./api";
  import { t } from "./i18n";
  import { store } from "./store.svelte";
  import Checkbox from "./ui/Checkbox.svelte";

  let { taskId, files, folder }: { taskId: string; files: FileDiff[]; folder?: string } = $props();

  const picked = $derived(store.picking[taskId] ?? []);
  /** A file outside the task's part is only picked by itself. */
  const own = $derived(files.filter((f) => f.in_scope).map((f) => f.path));
  const count = $derived(own.filter((p) => picked.includes(p)).length);
</script>

{#if own.length}
  <Checkbox checked={count === own.length} partly={count > 0 && count < own.length} onchange={(on) => store.pickMany(taskId, own, on)}>
    {#if folder}<span class="sr-only">{t(`Everything in ${folder}`, `Semua di ${folder}`)}</span>
    {:else if own.length < files.length}{t("All files this task may change", "Semua file yang boleh diubah tugas ini")}
    {:else}{t("All files", "Semua file")}{/if}
  </Checkbox>
{/if}
