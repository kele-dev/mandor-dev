<script lang="ts" module>
  import type { AgentSpec } from "./api";
  import { t } from "./i18n";

  /** What a helper's next task runs with, in a few words. */
  export const tuneText = (h: AgentSpec) => [h.model ?? t("Default model", "Model bawaan"), h.effort].filter(Boolean).join(" · ");
  export const tuneLabel = (name: string) => t(`Model and thinking of ${name}`, `Model dan tingkat berpikir ${name}`);
</script>

<script lang="ts">
  // The model and effort of a helper, for its next task. Only those two: the program, the login and the
  // provider are the team's, and the team is checked again when this is saved.
  import { errorText, type Effort, type Helper } from "./api";
  import AgentTuning from "./AgentTuning.svelte";
  import { store } from "./store.svelte";
  import Button from "./ui/Button.svelte";
  import Dialog from "./ui/Dialog.svelte";

  let { helper, name, id, onclose }: { helper: Helper; name: string; id: string; onclose: () => void } = $props();

  let error: string | null = $state(null);

  /** Saves the change for the helper's next task; the team is the one the window shows. */
  async function save(change: { model?: string | null; effort?: Effort | null }) {
    error = null;
    const team = store.team;
    const index = team ? team.helpers.indexOf(helper) : -1;
    if (!team || index < 0) return;
    try {
      await store.tuneHelper(team.id, index, change);
    } catch (e) {
      error = errorText(e);
    }
  }
</script>

<Dialog title={tuneLabel(name)} width="min(560px, calc(100vw - 48px))" {onclose}>
  {#snippet action()}
    <Button onclick={onclose}>{t("Close", "Tutup")}</Button>
  {/snippet}
  <div class="form">
    <AgentTuning agent={helper} idPrefix={id} commit="change" onchange={save} />
  </div>
  <p class="muted small">
    {t(
      "Saved at once, for the next task. Other folders with this team change too.",
      "Langsung tersimpan, untuk tugas berikutnya. Folder lain yang memakai tim ini ikut berubah.",
    )}
  </p>
  {#if error}<div class="bad" role="alert">{error}</div>{/if}
</Dialog>

<style>
  .form { display: flex; flex-wrap: wrap; gap: 8px; align-items: flex-end; margin-top: 12px; }
  .form :global(label.other) { flex: 1; }
  .small { font-size: var(--text-xs); }
</style>
