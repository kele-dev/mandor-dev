<script lang="ts">
  import { tick } from "svelte";
  import { errorText, folderName } from "./api";
  import { mentionLabel, t } from "./i18n";
  import NewTeam from "./NewTeam.svelte";
  import { store } from "./store.svelte";
  import Button from "./ui/Button.svelte";
  import Spinner from "./ui/Spinner.svelte";

  let { onDone }: { onDone: () => void } = $props();

  /** The team being taken. */
  let busy: string | null = $state(null);
  let error: string | null = $state(null);
  let heading: HTMLHeadingElement | undefined = $state();
  let first = $state<HTMLElement | null>(null);

  // Only focus that would otherwise be lost is taken.
  $effect(() => {
    const target = first ?? heading;
    if (!target) return;
    void tick().then(() => {
      if (document.activeElement === document.body || document.activeElement === heading) target.focus();
    });
  });

  async function take(id: string, button: HTMLButtonElement) {
    // This component is gone once the folder has its team.
    const done = onDone;
    busy = id;
    error = null;
    try {
      await store.setTeam(id);
      done();
    } catch (e) {
      error = errorText(e);
      busy = null;
      await tick();
      button.focus();
    }
  }
</script>

<div class="setup">
  <h2 bind:this={heading} tabindex="-1">
    {t("Pick a team for", "Pilih Tim untuk")} {store.current ? folderName(store.current) : ""}
  </h2>
  <p class="muted">
    {t(
      "A team is the agents that work in this folder; you give each one tasks by name.",
      "Tim adalah para agen yang bekerja di folder ini; kamu memberi tugas ke tiap agen dengan menyebut namanya.",
    )}
  </p>
  {#if error}<p class="bad" role="alert">{error}</p>{/if}

  {#if store.teams.teams.length}
    <ul>
      {#each store.teams.teams as team (team.id)}
        <li>
          <strong>{team.name}</strong>
          <span class="muted called">
            {#each store.mentionsOf(team.id) as m (m)}<span class="mention">@{mentionLabel(m)}</span>{" "}{/each}
          </span>
          <Button small disabled={busy !== null} onclick={(e) => take(team.id, e.currentTarget)}>{#if busy === team.id}<Spinner />{/if}{t("Use", "Pakai")}</Button>
        </li>
      {/each}
    </ul>
  {/if}

  <h3>
    {store.teams.teams.length ? t("Or start a new one", "Atau buat yang baru") : t("Suggested for this computer", "Saran untuk komputer ini")}
  </h3>
  <NewTeam bind:first action={t("Use this team", "Pakai Tim ini")} disabled={busy !== null} onUse={async (team) => { const done = onDone; await store.adoptTeam(team); done(); }}>
    {#snippet more()}
      <Button variant="ghost" disabled={busy !== null} onclick={() => { store.examples = true; store.editTeam = null; store.view = "teams"; }}>{t("Start from an example", "Mulai dari contoh")}</Button>
    {/snippet}
  </NewTeam>
</div>

<style>
  .setup { margin: 24px 0; }
  h3 { font-size: var(--text-sm); margin: 16px 0 8px; }
  ul { list-style: none; margin: 0; padding: 0; }
  li {
    display: flex;
    flex-wrap: wrap;
    gap: 4px 8px;
    align-items: center;
    padding: 6px 0;
  }
  .called { flex: 1 1 12rem; }
</style>
