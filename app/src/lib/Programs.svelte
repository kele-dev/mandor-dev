<script lang="ts">
  // The first section of Settings: the coding programs of this computer, right above their API keys.
  import { untrack } from "svelte";
  import { lang, t } from "./i18n";
  import { store } from "./store.svelte";
  import WorkerTable from "./WorkerTable.svelte";
  import Button from "./ui/Button.svelte";
  import Loading from "./ui/Loading.svelte";
  import Spinner from "./ui/Spinner.svelte";

  // Again in a new language: the texts of the login modes come from Rust.
  $effect(() => {
    void lang();
    untrack(() => void store.detect());
  });
</script>

<div class="bar" data-programs>
  <h2 class="group-title">{t("Coding programs on this computer", "Program koding di komputer ini")}</h2>
  <Button small onclick={() => store.detect()} disabled={store.detecting}>{#if store.detecting}<Spinner />{/if}{store.detecting ? t("Checking…", "Memeriksa…") : t("Check again", "Periksa lagi")}</Button>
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

<style>
  .bar { display: flex; align-items: end; justify-content: space-between; gap: 16px; }
  .bar > :global(button) { margin-bottom: 5px; }
  .hint { margin: 8px 14px 0; }
</style>
