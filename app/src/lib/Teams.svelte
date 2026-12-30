<script lang="ts">
  import { api, agentLabel, errorText, folderName, helperLabel, type Team } from "./api";
  import { counted, mentionLabel, t } from "./i18n";
  import { store } from "./store.svelte";
  import NewTeam from "./NewTeam.svelte";
  import TeamEditor from "./TeamEditor.svelte";
  import AgentMark from "./ui/AgentMark.svelte";
  import Button from "./ui/Button.svelte";
  import { ask } from "./ui/ask.svelte";
  import Fold from "./ui/Fold.svelte";
  import Loading from "./ui/Loading.svelte";
  import Scroll from "./ui/Scroll.svelte";

  let { onPickFolder }: { onPickFolder: () => void } = $props();

  let error: string | null = $state(null);

  const editing: Team | null = $derived.by(() => {
    const id = store.editTeam;
    if (!id) return null;
    if (id === "new:draft" && store.newTeam) return $state.snapshot(store.newTeam) as Team;
    if (id.startsWith("new:")) {
      const tpl = store.teams.templates.find((x) => `new:${x.id}` === id);
      return tpl
        ? { ...structuredClone($state.snapshot(tpl.team)), id: "" }
        : {
            schema: "mandor.team/v0",
            id: "",
            name: "",
            main: { cli: "claude", auth: "subscription", model: null },
            helpers: [{ role: "reviewer", cli: "codex", auth: "api_key", model: null }],
          };
    }
    return store.teams.teams.find((x) => x.id === id) ?? null;
  });

  const usedBy = (id: string) => store.projects.filter((p) => p.team_id === id);

  async function remove(team: Team) {
    const folders = usedBy(team.id).length;
    const sure = await ask({
      title: t(`Delete team "${team.name}"?`, `Hapus tim "${team.name}"?`),
      text: folders
        ? t(
            `${counted(folders, "folder uses", "folders use")} it and will have no team until you pick another.`,
            `${folders} folder memakainya dan tidak akan punya tim sampai kamu memilih yang lain.`,
          )
        : undefined,
      action: t("Delete team", "Hapus tim"),
      danger: true,
    });
    if (!sure) return;
    error = null;
    try {
      await api.deleteTeam(team.id);
      await store.loadTeams();
      await store.loadProjects();
    } catch (e) {
      error = errorText(e);
    }
  }

  async function create(team: Team) {
    const saved = await api.saveTeam(team);
    await store.loadTeams();
    await done(saved);
  }

  async function done(saved: Team | null) {
    store.editTeam = null;
    // A team made while a folder without a team is open goes to that folder.
    if (saved && store.project && !store.project.team_id) {
      await store.setTeam(saved.id);
      store.view = "conversation";
    }
  }
</script>

<Scroll fill>
  <div class="page">
    {#if editing}
      {#key store.editTeam}
        <h2>{editing.id ? t(`Edit ${editing.name}`, `Ubah ${editing.name}`) : t("New team", "Tim baru")}</h2>
        <TeamEditor initial={editing} onDone={done} />
      {/key}
    {:else}
      {#if !store.teamsLoaded}
        <Loading text={t("Loading…", "Memuat…")} />
      {:else}
      {#if error}<p class="bad" role="alert">{error}</p>{/if}

      {#if store.teams.teams.length && !store.projects.length}
        <div class="next">
          <span>{t("Next: choose the folder your team works in", "Berikutnya: pilih folder tempat Tim-mu bekerja")}</span>
          <Button variant="primary" small onclick={onPickFolder}>{t("Choose a folder", "Pilih folder")}</Button>
        </div>
      {/if}

      <h2 class="group-title">{t("Your teams", "Tim kamu")}</h2>
      {#each store.teams.teams as team (team.id)}
        <div class="team">
          <div class="head">
            <span class="name">{team.name}</span>
            <div class="buttons">
              {#if store.project && store.project.team_id !== team.id}
                <Button small onclick={() => store.setTeam(team.id)}>
                  {t("Use for", "Pakai untuk")} {folderName(store.project.path)}
                </Button>
              {/if}
              <Button small onclick={() => (store.editTeam = team.id)}>{t("Edit", "Ubah")}</Button>
              <Button variant="danger" small onclick={() => remove(team)}>{t("Delete", "Hapus")}</Button>
            </div>
          </div>
          <div class="agent"><AgentMark cli={team.main.cli} /><span><span class="mention">{t("Main agent", "Agen utama")}</span> <span class="muted">{agentLabel(team.main, store.providerName(team.main.provider))}</span></span></div>
          {#each team.helpers as h, i (i)}
            <div class="agent"><AgentMark cli={h.cli} /><span><span class="mention">@{mentionLabel(store.mentionsOf(team.id)[i] ?? "")}</span> <span class="muted">{helperLabel(h)} · {agentLabel(h, store.providerName(h.provider))}</span></span></div>
          {/each}
          {#if usedBy(team.id).length}
            <div class="muted small">{t("Used in", "Dipakai di")}: {usedBy(team.id).map((p) => folderName(p.path)).join(", ")}</div>
          {/if}
        </div>
      {:else}
        <p class="muted">{t("No teams yet. Three choices below make one.", "Belum ada Tim. Tiga pilihan di bawah sudah cukup.")}</p>
      {/each}

      <h2 class="group-title">{t("New team", "Tim baru")}</h2>
      <NewTeam action={t("Create team", "Buat Tim")} onUse={create} />
      <Fold class="examples" title={t("Start from an example", "Mulai dari contoh")} bind:open={store.examples}>
      <div class="picks">
        {#each store.teams.templates as tpl (tpl.id)}
          <Button onclick={() => (store.editTeam = `new:${tpl.id}`)}>
            <span>{tpl.name}</span>
            <span class="muted">{tpl.description}</span>
          </Button>
        {/each}
        <Button onclick={() => (store.editTeam = "new:")}>
          <span>{t("Empty team", "Tim kosong")}</span>
          <span class="muted">{t("Set it up yourself from scratch", "Susun sendiri dari awal")}</span>
        </Button>
      </div>
      </Fold>
      <p class="hint foot">
        {t(
          "A team is one main agent and up to three other agents, each with a role. Teams are stored in Mandor's data folder, not in your project.",
          "Tim adalah satu agen utama dan sampai tiga agen lain dengan perannya. Tim disimpan di folder data Mandor, bukan di proyekmu.",
        )}
      </p>
      {/if}
    {/if}
  </div>
</Scroll>

<style>
  .page :global(.examples) { margin: 14px 14px 0; }
  .picks { margin: 6px -14px 0; }
  .foot { margin: 10px 14px 0; }
  .next { display: flex; flex-wrap: wrap; gap: 8px; align-items: center; }
  .picks :global(button > span:first-child) { flex: 0 0 11rem; }
  .picks :global(button .muted) { flex: 1 1 20rem; font-size: var(--text-xs); }
  .team { border-radius: var(--radius); padding: 8px 14px 10px; margin-bottom: 8px; background: var(--panel); }
  .agent { display: flex; gap: 8px; padding: 3px 0; font-size: var(--text-sm); }
  .head { display: flex; justify-content: space-between; align-items: center; min-height: 28px; margin-bottom: 2px; }
  .buttons { display: flex; gap: 2px; margin-right: -8px; }
  .small:not(button) { margin-top: 4px; font-size: var(--text-xs); }
</style>
