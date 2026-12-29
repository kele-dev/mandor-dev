<script lang="ts" module>
  import type { AgentSpec } from "./api";
  import { t } from "./i18n";

  /** What a helper's next task runs with, in a few words. */
  export const tuneText = (h: Pick<AgentSpec, "model" | "effort">) => [h.model ?? t("Default model", "Model bawaan"), h.effort].filter(Boolean).join(" · ");
  export const tuneLabel = (name: string) => t(`Model and thinking of ${name}`, `Model dan tingkat berpikir ${name}`);
</script>

<script lang="ts">
  // The model and effort of a helper. From the message box they are for the next message; the team, which
  // other folders may use too, only changes with its own button. The program, the login and the provider
  // are the team's, and the team is checked again when this is saved.
  import { untrack } from "svelte";
  import { errorText, type Helper, type Tune } from "./api";
  import AgentTuning, { tune } from "./AgentTuning.svelte";
  import { store } from "./store.svelte";
  import Button from "./ui/Button.svelte";
  import Dialog from "./ui/Dialog.svelte";
  import Spinner from "./ui/Spinner.svelte";

  let { helper, name, id, once, ononce, onclose }: {
    helper: Helper;
    name: string;
    id: string;
    /** What the next message has instead of the team's. */
    once?: Tune;
    /** Missing where there is no message: then only the team can change. */
    ononce?: (tune: Tune | null) => void;
    onclose: () => void;
  } = $props();

  let error: string | null = $state(null);
  let saving = $state(false);
  let draft = $state(untrack(() => ({ ...$state.snapshot(helper), ...once }) as Helper));
  const same = (a: Pick<Helper, "model" | "effort">, b: Pick<Helper, "model" | "effort">) => (a.model || null) === (b.model || null) && (a.effort || null) === (b.effort || null);
  const others = $derived(store.team ? store.alsoUsing(store.team.id) : []);

  function useOnce() {
    ononce?.(same(draft, helper) ? null : { model: draft.model || null, effort: draft.effort || null });
    onclose();
  }

  async function saveTeam() {
    const team = store.team;
    const index = team ? team.helpers.indexOf(helper) : -1;
    if (!team || index < 0) return;
    saving = true;
    error = null;
    try {
      await store.tuneHelper(team.id, index, { model: draft.model || null, effort: draft.effort || null });
      ononce?.(null);
      onclose();
    } catch (e) {
      error = errorText(e);
    } finally {
      saving = false;
    }
  }
</script>

<Dialog title={tuneLabel(name)} width="min(560px, calc(100vw - 48px))" {onclose}>
  <div class="form">
    <AgentTuning agent={draft} idPrefix={id} onchange={(c) => tune(draft, c)} />
  </div>
  <p class="muted small">
    {others.length
      ? t(`The team "${store.team?.name}" also works in: ${others.join(", ")}. Saving to the team changes it there too.`, `"${store.team?.name}" juga dipakai di: ${others.join(", ")}. Kalau disimpan ke Tim, di sana ikut berubah.`)
      : t(`Saving to the team ${store.team?.name} changes every next task in this folder.`, `Kalau disimpan ke Tim ${store.team?.name}, semua tugas berikutnya di folder ini ikut berubah.`)}
  </p>
  {#if error}<div class="bad" role="alert">{error}</div>{/if}
  <div class="actions">
    <Button onclick={onclose}>{t("Go back", "Kembali")}</Button>
    <Button variant={ononce ? undefined : "primary"} disabled={saving || same(draft, helper)} onclick={saveTeam}>{#if saving}<Spinner />{/if}{t("Save to the team", "Simpan ke Tim")}</Button>
    {#if ononce}
      <Button variant="primary" disabled={saving} onclick={useOnce}>{t("Only for the next message", "Hanya untuk pesan berikutnya")}</Button>
    {/if}
  </div>
</Dialog>

<style>
  .form { display: flex; flex-wrap: wrap; gap: 8px; align-items: flex-end; margin-top: 12px; }
  .form :global(label.other) { flex: 1; }
  .small { margin-top: 10px; font-size: var(--text-xs); }
  .actions { display: flex; flex-wrap: wrap; justify-content: flex-end; gap: 8px; margin-top: 16px; }
</style>
