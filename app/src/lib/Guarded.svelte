<script lang="ts">
  // Draws its children, or says that they cannot be shown. One part that fails must not take the rest of the
  // window along: without this the whole conversation stays at "Loading".
  import { t } from "./i18n";
  import type { Snippet } from "svelte";
  import Button from "./ui/Button.svelte";

  let { what, children }: { what: () => string; children: Snippet } = $props();
  // Even the name may be what cannot be read.
  const named = () => {
    try {
      return what();
    } catch {
      return t("this part", "bagian ini");
    }
  };
  const words = (e: unknown) => (e instanceof Error ? e.message : String(e)).split("\n")[0]!.slice(0, 300);
</script>

<svelte:boundary onerror={(e) => console.error(e)}>
  {@render children()}
  {#snippet failed(error, reset)}
    <div class="failed" role="alert">
      {const name = $derived(named())}
      <span>{t(`Mandor could not show ${name}. Nothing of it is lost.`, `Mandor tidak bisa menampilkan ${name}. Isinya tidak hilang.`)} <span class="why">{words(error)}</span></span>
      <Button small onclick={reset}>{t("Try again", "Coba lagi")}</Button>
    </div>
  {/snippet}
</svelte:boundary>

<style>
  .failed { display: flex; align-items: center; justify-content: space-between; gap: 12px; margin: 12px 0; padding: 8px 12px; border-radius: var(--radius-sm); background: var(--panel); font-size: var(--text-sm); }
  .failed > span { min-width: 0; overflow-wrap: anywhere; }
  .why { color: var(--muted); }
</style>
