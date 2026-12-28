<script lang="ts">
  import { untrack } from "svelte";
  import { lang, t } from "./i18n";
  import { store } from "./store.svelte";
  import WorkerTable from "./WorkerTable.svelte";
  import Button from "./ui/Button.svelte";
  import Loading from "./ui/Loading.svelte";
  import Spinner from "./ui/Spinner.svelte";
  import Scroll from "./ui/Scroll.svelte";

  // Again in a new language: the texts of the login modes come from Rust.
  $effect(() => {
    void lang();
    untrack(() => void store.detect());
  });
</script>

<Scroll fill>
  <div class="page">
    <div class="bar">
      <p class="muted">
        {t(
          "Mandor looks for the CLIs on PATH, checks whether an API key is in the environment or in Credential Manager without reading it, and only looks whether a CLI's login file exists. Login modes are marked according to the ToS table.",
          "Mandor mencari CLI di PATH, mengecek apakah API key ada di environment atau Credential Manager tanpa membaca isinya, dan hanya melihat apakah file login CLI ada. Mode login ditandai menurut tabel ToS.",
        )}
      </p>
      <Button onclick={() => store.detect()} disabled={store.detecting}>{#if store.detecting}<Spinner />{/if}{store.detecting ? t("Checking…", "Memeriksa…") : t("Check again", "Periksa lagi")}</Button>
    </div>
    {#if store.detectError}<p class="bad" role="alert">{store.detectError}</p>{/if}
    {#if store.detection}
      <WorkerTable report={store.detection.report} detection={store.detection} />
    {:else if !store.detectError}
      <Loading text={t("Checking…", "Memeriksa…")} />
    {/if}
  </div>
</Scroll>

<style>
  .bar { display: flex; align-items: flex-start; gap: 16px; justify-content: space-between; }
  .bar p { margin: 0 0 12px; max-width: 680px; }
  .bar :global(button) { flex: none; }
</style>
