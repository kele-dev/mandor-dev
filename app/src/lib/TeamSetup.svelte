<script lang="ts">
  import { tick, untrack } from "svelte";
  import { errorText, folderName, type Team } from "./api";
  import AgentRows from "./AgentRows.svelte";
  import { lang, mentionLabel, t } from "./i18n";
  import { bestTemplate } from "./ready";
  import { store } from "./store.svelte";
  import Button from "./ui/Button.svelte";
  import Loading from "./ui/Loading.svelte";
  import Spinner from "./ui/Spinner.svelte";

  let { onDone }: { onDone: () => void } = $props();

  let chosen: string | null = $state(null);
  let draft: Team | null = $state(null);
  /** The team being taken: its id, or "new" for the suggested one. */
  let busy: string | null = $state(null);
  let error: string | null = $state(null);
  let heading: HTMLHeadingElement | undefined = $state();
  let useButton = $state<HTMLElement | null>(null);

  const template = $derived(store.teams.templates.find((x) => x.id === chosen) ?? null);

  // Again in a new language: the texts of the login modes come from Rust.
  $effect(() => {
    void lang();
    untrack(() => void store.detect());
  });

  // Once: a later detection must not swap the card under the user's pointer.
  $effect(() => {
    if (chosen !== null || (!store.detection && !store.detectError)) return;
    const best = bestTemplate(store.teams.templates, store.detection);
    if (!best) return;
    chosen = best.id;
    draft = { ...$state.snapshot(best.team), id: "" };
  });

  // Only focus that would otherwise be lost is taken.
  $effect(() => {
    const target = draft ? useButton : heading;
    if (!target) return;
    void tick().then(() => {
      if (document.activeElement === document.body || document.activeElement === heading) target.focus();
    });
  });

  async function apply(which: string, button: HTMLButtonElement, action: () => Promise<void>) {
    // This component is gone once the folder has its team.
    const done = onDone;
    busy = which;
    error = null;
    try {
      await action();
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
          <span class="muted names">
            {#each store.mentionsOf(team.id) as m (m)}<code>@{mentionLabel(m)}</code>{" "}{/each}
          </span>
          <Button small disabled={busy !== null} onclick={(e) => apply(team.id, e.currentTarget, () => store.setTeam(team.id))}>{#if busy === team.id}<Spinner />{/if}{t("Use", "Pakai")}</Button>
        </li>
      {/each}
    </ul>
  {/if}

  <h3>
    {store.teams.teams.length ? t("Or start a new one", "Atau buat yang baru") : t("Suggested for this computer", "Saran untuk komputer ini")}
  </h3>
  {#if template && draft}
    <div class="card">
      <strong>{template.name}</strong>
      <div class="muted">{template.description}</div>
      <AgentRows team={draft} onUseLogin={(i) => (draft!.helpers[i]!.auth = "subscription")} />
      <div class="actions">
        <Button
          bind:ref={useButton}
          variant="primary"
          disabled={busy !== null}
          onclick={(e) => apply("new", e.currentTarget, () => store.adoptTeam({ ...$state.snapshot(draft!), name: template.team.name }))}
        >
          {#if busy === "new"}<Spinner />{/if}{busy === "new" ? t("Saving…", "Menyimpan…") : t("Use this team", "Pakai Tim ini")}
        </Button>
        <Button disabled={busy !== null} onclick={() => { store.view = "teams"; store.editTeam = `new:${template.id}`; }}>{t("Change it", "Ubah dulu")}</Button>
        <Button variant="ghost" disabled={busy !== null} onclick={() => { store.view = "teams"; store.editTeam = null; }}>{t("Other templates", "Template lain")}</Button>
      </div>
    </div>
  {:else}
    <Loading text={t("Checking your CLIs…", "Memeriksa CLI-mu…")} />
  {/if}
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
    border-bottom: 1px solid var(--line);
  }
  .names { flex: 1 1 12rem; }
  .card { border: 1px solid var(--line); border-radius: var(--radius); background: var(--panel); box-shadow: var(--shadow-card); padding: 10px 12px; }
  .card > .muted { margin-bottom: 6px; font-size: var(--text-sm); }
  .actions { display: flex; flex-wrap: wrap; gap: 8px; margin-top: 10px; }
</style>
