<script lang="ts">
  import { tick, untrack } from "svelte";
  import { helperWrites, type Helper, type Team } from "./api";
  import AgentRows from "./AgentRows.svelte";
  import { lang, mentionLabel, t } from "./i18n";
  import { agentState } from "./ready";
  import { store } from "./store.svelte";
  import { roleExample } from "./waiting";
  import Button from "./ui/Button.svelte";

  let { team, mentions, onPick, onArrive }: {
    team: Team;
    mentions: string[];
    onPick: (text: string) => void;
    /** Puts the focus in the message box: what one types first must land somewhere. */
    onArrive: () => void;
  } = $props();

  const missing = $derived(
    [team.main, ...team.helpers].some((a, i) => {
      const state = agentState(a, store.detection, i === 0, store.providers);
      return !!state && state.need !== "ready";
    }),
  );

  // Again in a new language: the texts of the login modes come from Rust.
  $effect(() => {
    void lang();
    untrack(() => void store.detect());
  });

  // On arrival, and when the rows with the focused button go away: focus is not left on the body.
  $effect(() => {
    void missing;
    void tick().then(() => {
      if (document.activeElement === document.body) onArrive();
    });
  });

  function note(helper: Helper): string {
    if (!helperWrites(helper)) return t("reads only", "hanya membaca");
    return store.project?.write_mode === "read_only"
      ? t("write mode is read only", "mode tulis: baca saja")
      : t("writes files (only in a Git folder), can be undone", "menulis file (hanya di folder Git), bisa diurungkan");
  }
</script>

<div class="starters">
  <h2>{t("What should be done first?", "Apa yang dikerjakan dulu?")}</h2>
  <p class="muted">{t("Pick an example or write your own below. Enter sends it.", "Pilih contoh atau tulis sendiri di bawah. Enter untuk mengirim.")}</p>
  <div class="picks">
    {#each team.helpers as h, i (i)}
      {const name = $derived(mentionLabel(mentions[i] ?? ""))}
      <Button onclick={() => onPick(`@${name} ${roleExample(h.role)}`)}>
        <span class="mention">@{name}</span>
        <span class="text">{roleExample(h.role)}</span>
        <span class="muted note">{note(h)}</span>
      </Button>
    {/each}
  </div>
  {#if missing}<AgentRows {team} />{/if}
  <p class="muted">
    <code>/help</code> {t("lists the commands; the main agent is in the", "menampilkan daftar perintah; agen utama ada di tab")}
    <strong>Terminal</strong>{t(" tab.", ".")}
  </p>
</div>

<style>
  .starters { margin: 24px 0; }
  .text { flex: 1 1 14rem; }
  .note { font-size: var(--text-xs); }
  p:last-child { font-size: var(--text-sm); }
</style>
