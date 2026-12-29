<script lang="ts">
  // The language of the app: first in Settings and at the top of the first-run window.
  import { errorText } from "./api";
  import { lang, type Lang } from "./i18n";
  import { store } from "./store.svelte";
  import Select from "./ui/Select.svelte";

  let error: string | null = $state(null);

  async function choose(language: Lang) {
    error = null;
    try {
      await store.saveSettings({ language });
    } catch (e) {
      error = errorText(e);
    }
  }
</script>

<div class="language">
  <span>Language / Bahasa</span>
  <Select
    label="Language / Bahasa"
    value={lang()}
    options={[{ value: "en", label: "English" }, { value: "id", label: "Bahasa Indonesia" }]}
    onchange={choose}
  />
</div>
{#if error}<p class="bad" role="alert">{error}</p>{/if}

<style>
  .language { display: flex; flex-wrap: wrap; gap: 10px; align-items: center; justify-content: space-between; width: 100%; }
</style>
