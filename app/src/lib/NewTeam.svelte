<script lang="ts">
  // A new team in three choices. Everything else about it is in the team editor.
  import { tick, untrack, type Snippet } from "svelte";
  import { errorText, type Team } from "./api";
  import AgentRows from "./AgentRows.svelte";
  import { lang, t } from "./i18n";
  import { choose, keyOf, optionsFor, suggested, teamOf, withLogin, type Part, type Picked } from "./newteam";
  import { agentState } from "./ready";
  import { store } from "./store.svelte";
  import Button from "./ui/Button.svelte";
  import Loading from "./ui/Loading.svelte";
  import Select from "./ui/Select.svelte";
  import Spinner from "./ui/Spinner.svelte";

  let { action, onUse, disabled = false, first = $bindable(null), more }: {
    action: string;
    onUse: (team: Team) => Promise<void>;
    disabled?: boolean;
    /** The button to press next. */
    first?: HTMLElement | null;
    more?: Snippet;
  } = $props();

  let picked = $state<Picked | null>(null);
  let saving = $state(false);
  let error: string | null = $state(null);
  let useButton = $state<HTMLElement | null>(null);
  let checkButton = $state<HTMLElement | null>(null);

  const choices = $derived(store.teams.choices);
  const team = $derived(picked && teamOf(picked, store.teams.teams.map((x) => x.name)));
  const PARTS: { part: Part; readonly label: string; readonly hint: string }[] = [
    { part: "main", get label() { return t("Main agent", "Agen utama"); }, get hint() { return t("You type to it yourself, in the Terminal tab", "Kamu mengetik sendiri kepadanya, di tab Terminal"); } },
    { part: "writer", get label() { return t("Who writes", "Yang menulis"); }, get hint() { return t("Changes files in a separate copy, as @coder", "Mengubah file di salinan terpisah, sebagai @penulis"); } },
    { part: "checker", get label() { return t("Who checks", "Yang memeriksa"); }, get hint() { return t("Reads only and reports what is wrong, as @reviewer", "Hanya membaca dan melaporkan yang salah, sebagai @reviewer"); } },
  ];

  /** A program of this team is not on this computer: looking again after the install comes first. */
  const absent = $derived(!!team && [team.main, ...team.helpers].some((a, i) => agentState(a, store.detection, i === 0, store.providers)?.need === "install"));

  // Again in a new language: the texts of the login modes come from Rust.
  $effect(() => {
    void lang();
    untrack(() => void store.detect());
  });

  // Once: a later detection must not swap the choices under the user's pointer.
  $effect(() => {
    if (picked || (!store.detection && !store.detectError)) return;
    picked = suggested(store.teams.templates, choices, store.detection);
  });

  $effect(() => {
    first = checkButton ?? useButton;
  });

  async function use() {
    if (!team || saving) return;
    saving = true;
    error = null;
    try {
      await onUse($state.snapshot(team) as Team);
    } catch (e) {
      error = errorText(e);
      await tick();
      useButton?.focus();
    }
    saving = false;
  }
</script>

{#if picked && team}
  <div class="group places">
    {#each PARTS as { part, label, hint } (part)}
      <div class="row">
        <div class="words">{label}<span class="hint" id="new-team-{part}">{hint}</span></div>
        <Select
          {label}
          describedby="new-team-{part}"
          value={keyOf(picked[part])}
          options={optionsFor(part, picked, choices, store.detection)}
          onchange={(v) => (picked = choose(picked!, part, v, choices))}
        />
      </div>
    {/each}
  </div>
  <div class="needs"><AgentRows {team} waiting recheck={!absent} onUseLogin={(i) => (picked = withLogin(picked!, i, "subscription"))} /></div>
  {#if error}<p class="bad" role="alert">{error}</p>{/if}
  <div class="actions">
    {#if absent}
      <Button bind:ref={checkButton} variant="primary" disabled={store.detecting} onclick={() => store.detect()}>{#if store.detecting}<Spinner />{/if}{store.detecting ? t("Checking…", "Memeriksa…") : t("Check again", "Periksa lagi")}</Button>
    {/if}
    <Button bind:ref={useButton} variant={absent ? undefined : "primary"} disabled={disabled || saving} onclick={use}>{#if saving}<Spinner />{/if}{saving ? t("Saving…", "Menyimpan…") : action}</Button>
    <Button variant="ghost" disabled={disabled || saving} onclick={() => { store.newTeam = $state.snapshot(team) as Team; store.view = "teams"; store.editTeam = "new:draft"; }}>{t("Set up in detail", "Atur lebih rinci")}</Button>
    {@render more?.()}
  </div>
{:else if store.detection || store.detectError}
  <p class="bad" role="alert">{store.detectError ?? t("No login may be used right now. Update Mandor.", "Belum ada login yang boleh dipakai. Perbarui Mandor.")}</p>
  <div class="actions">
    <Button bind:ref={checkButton} variant="primary" disabled={store.detecting} onclick={() => store.detect()}>{#if store.detecting}<Spinner />{/if}{store.detecting ? t("Checking…", "Memeriksa…") : t("Check again", "Periksa lagi")}</Button>
    <Button variant="ghost" disabled={disabled || saving} onclick={() => { store.newTeam = null; store.view = "teams"; store.editTeam = "new:"; }}>{t("Set up in detail", "Atur lebih rinci")}</Button>
    {@render more?.()}
  </div>
{:else}
  <Loading text={t("Checking your CLIs…", "Memeriksa CLI-mu…")} />
{/if}

<style>
  .places :global(.ui-select) { flex: 0 1 230px; }
  .needs { margin: 6px 14px 0; }
  .needs:not(:has(:global(li), :global(button), :global(p))) { display: none; }
  .actions { display: flex; flex-wrap: wrap; gap: 8px; margin-top: 10px; }
</style>
