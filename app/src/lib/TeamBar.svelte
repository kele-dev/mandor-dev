<script lang="ts">
  // The team of the open folder, in the bar at the top. While the Terminal tab is open, what the message
  // box says about costs and files stands here too.
  import { errorText } from "./api";
  import FolderChoices from "./FolderChoices.svelte";
  import { mentionLabel, t } from "./i18n";
  import { store } from "./store.svelte";
  import Button from "./ui/Button.svelte";
  import Select from "./ui/Select.svelte";

  const agents = $derived(store.team ? store.mentionsOf(store.team.id).map((m) => `@${mentionLabel(m)}`).join(" ") : "");

  async function choose(id: string) {
    try {
      await store.setTeam(id || null);
    } catch (e) {
      store.error = errorText(e);
    }
  }
</script>

<div class={["teambar", { wide: store.centerTab === "terminal" }]}>
  <Select
    small
    quiet
    label={t("Team", "Tim")}
    tip={store.team ? `${t("Team", "Tim")}: ${agents}` : undefined}
    value={store.project?.team_id ?? ""}
    options={[
      { value: "", label: t("No team", "Tanpa Tim") },
      ...store.teams.teams.map((team) => ({ value: team.id, label: team.name })),
    ]}
    onchange={choose}
  />
  {#if !store.team}
    <Button small onclick={() => { store.view = "teams"; store.editTeam = "new:claude-codex"; }}>{t("Set up a team", "Susun Tim")}</Button>
  {/if}
  {#if store.centerTab === "terminal"}<FolderChoices />{/if}
</div>

<style>
  .teambar { display: flex; flex-wrap: wrap; gap: 4px 8px; align-items: center; min-width: 0; }
  .teambar :global(button) { white-space: nowrap; }
</style>
