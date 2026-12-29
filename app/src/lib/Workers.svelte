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
      <h2>{t("Coding programs on this computer", "Program koding di komputer ini")}</h2>
      <Button onclick={() => store.detect()} disabled={store.detecting}>{#if store.detecting}<Spinner />{/if}{store.detecting ? t("Checking…", "Memeriksa…") : t("Check again", "Periksa lagi")}</Button>
    </div>
    {#if store.detectError}<p class="bad" role="alert">{store.detectError}</p>{/if}
    {#if store.detection}
      <WorkerTable report={store.detection.report} detection={store.detection} />
      <p class="hint">
        {t(
          "Which logins may be used follows each provider's terms. Mandor only looks whether a key or login exists and never reads it.",
          "Login mana yang boleh dipakai mengikuti ketentuan tiap penyedia. Mandor hanya melihat apakah key atau login ada, dan tidak pernah membacanya.",
        )}
      </p>
    {:else if !store.detectError}
      <Loading text={t("Checking…", "Memeriksa…")} />
    {/if}
  </div>
</Scroll>

<style>
  .bar { display: flex; align-items: center; gap: 16px; justify-content: space-between; margin-bottom: 10px; padding-left: 14px; }
  h2 { margin: 0; }
  .hint { margin: 8px 14px 0; }
</style>
