<script lang="ts">
  import { onMount } from "svelte";
  import { t } from "./i18n";
  import { formatBytes, updater } from "./updater.svelte";
  import Button from "./ui/Button.svelte";
  import Fold from "./ui/Fold.svelte";
  import Progress from "./ui/Progress.svelte";
  import Spinner from "./ui/Spinner.svelte";
  import Scroll from "./ui/Scroll.svelte";

  onMount(() => updater.start());

  const u = $derived(updater.banner);
  const percent = $derived(
    updater.total ? Math.min(100, Math.round((updater.downloaded / updater.total) * 100)) : null,
  );
</script>

{#if u}
  <div class="update" role="status">
    <div class="text">
      <strong>{t(`Mandor ${u.version} is available`, `Mandor ${u.version} tersedia`)}</strong>
      <span class="muted">{t(`You use ${u.current}.`, `Kamu memakai ${u.current}.`)}</span>
      {#if updater.installing}
        <span class="muted">
          {#if percent !== null}
            {t("Downloading", "Mengunduh")} {percent}% ({formatBytes(updater.downloaded)} {t("of", "dari")} {formatBytes(updater.total ?? 0)}).
          {:else if updater.downloaded > 0}
            {t("Downloading", "Mengunduh")} {formatBytes(updater.downloaded)}.
          {:else}
            {t("Starting the download.", "Mulai mengunduh.")}
          {/if}
          {t("Then Mandor closes, installs the update and opens again.", "Setelah itu Mandor menutup, memasang update, lalu terbuka lagi.")}
        </span>
        <Progress value={percent} label={t("Downloading the update", "Mengunduh update")} />
      {/if}
      {#if updater.error}<span class="bad">{updater.error}</span>{/if}
      {#if u.notes && !updater.installing}
        <Fold class="news" title={t("What's new", "Apa yang baru")}>
          <Scroll class="words"><pre>{u.notes}</pre></Scroll>
        </Fold>
      {/if}
    </div>
    <div class="actions">
      <Button small onclick={() => updater.later()} disabled={updater.installing}>{t("Later", "Nanti")}</Button>
      <Button variant="primary" small onclick={() => updater.install()} disabled={updater.installing}>
        {#if updater.installing}<Spinner />{/if}{updater.installing ? t("Installing…", "Memasang…") : t("Update now", "Update sekarang")}
      </Button>
    </div>
  </div>
{/if}

<style>
  .update {
    display: flex;
    justify-content: space-between;
    align-items: flex-start;
    gap: 12px;
    padding: 8px 16px;
    border-bottom: 1px solid var(--line);
    background: var(--panel);
    margin-bottom: 8px;
  }
  .text { display: flex; flex: 1; flex-direction: column; gap: 2px; min-width: 0; }
  .actions { display: flex; gap: 6px; flex-shrink: 0; }
  .text :global(.news) { margin-top: 4px; }
  .text :global(.ui-fold-title) { color: var(--muted); font-size: var(--text-xs); }
  .text :global(.words) { max-height: 160px; margin-top: 4px; }
  pre {
    white-space: pre-wrap;
    font-family: inherit;
    margin: 0;
  }
</style>
