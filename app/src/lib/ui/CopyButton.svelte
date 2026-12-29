<script lang="ts">
  // Copies a text. For two seconds its icon and its name say how that went.
  import { t } from "../i18n";
  import IconButton from "./IconButton.svelte";

  let { text, label }: { text: string; label: string } = $props();

  let done = $state<"ok" | "failed" | null>(null);
  let timer: ReturnType<typeof setTimeout> | undefined;
  $effect(() => () => clearTimeout(timer));

  async function copy() {
    let ok = true;
    try {
      await navigator.clipboard.writeText(text);
    } catch {
      ok = false;
    }
    clearTimeout(timer);
    done = ok ? "ok" : "failed";
    timer = setTimeout(() => (done = null), 2000);
  }
</script>

<IconButton
  icon={done === "ok" ? "check" : done === "failed" ? "close" : "copy"}
  size={14}
  class="copy"
  label={done === "ok" ? t("Copied", "Tersalin") : done === "failed" ? t("Copy failed", "Gagal menyalin") : label}
  onclick={copy}
/>
<span class="sr-only" role="status">{done === "ok" ? t("Copied", "Tersalin") : done === "failed" ? t("Copy failed", "Gagal menyalin") : ""}</span>
