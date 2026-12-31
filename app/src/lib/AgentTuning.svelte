<script lang="ts" module>
  import type { AgentSpec, CliId, Effort, ModelChoice } from "./api";

  /** The model lists, shared by every AgentTuning on the page: each CLI is asked once. */
  export const modelLists: Partial<Record<CliId, ModelChoice[] | "loading" | "failed">> = $state({});

  /** Applies what an AgentTuning reports; only the keys it sends change. Shared by every caller. */
  export function tune(a: AgentSpec, change: { model?: string | null; effort?: Effort | null }) {
    if (change.model !== undefined) a.model = change.model;
    if (change.effort !== undefined) {
      if (change.effort) a.effort = change.effort;
      else delete a.effort;
    }
  }
</script>

<script lang="ts">
  import { tick, untrack } from "svelte";
  import { CLI_NAMES, EFFORTS, api } from "./api";
  import { t } from "./i18n";
  import Input from "./ui/Input.svelte";
  import Label from "./ui/Label.svelte";
  import Select from "./ui/Select.svelte";

  type Change = { model?: string | null; effort?: Effort | null };

  let {
    agent,
    idPrefix,
    invalid = false,
    describedby,
    small = false,
    commit = "input",
    onchange,
  }: {
    agent: AgentSpec;
    idPrefix: string;
    invalid?: boolean;
    describedby?: string;
    small?: boolean;
    commit?: "input" | "change";
    onchange: (change: Change) => void;
  } = $props();

  /** Whether the typed name is shown instead of the list ("Other name…"). */
  let other = $state(false);
  let seenCli = untrack(() => agent.cli);
  $effect(() => {
    if (agent.cli !== seenCli) {
      seenCli = agent.cli;
      other = false;
    }
  });

  // Asked once per CLI; a failed one is asked again when this component is mounted again.
  $effect(() => {
    const cli = agent.cli;
    if (agent.provider) return;
    untrack(() => {
      const have = modelLists[cli];
      if (have !== undefined && have !== "failed") return;
      modelLists[cli] = "loading";
      api.listModels(cli).then(
        (list) => {
          modelLists[cli] = list;
        },
        () => {
          modelLists[cli] = "failed";
        },
      );
    });
  });

  const listState = $derived(modelLists[agent.cli]);
  const listed = $derived(Array.isArray(listState) ? listState : []);

  const placeholder = $derived(
    agent.provider
      ? t("model name at this provider", "nama model di penyedia ini")
      : agent.cli === "opencode" || agent.cli === "omp"
        ? "provider/model"
        : t("model (empty = CLI default)", "model (kosong = bawaan CLI)"),
  );

  const options = $derived.by(() => {
    const current =
      agent.model && !listed.some((m) => m.id === agent.model) ? [{ value: agent.model, label: agent.model }] : [];
    const group =
      listState === "failed"
        ? { label: t("The list could not be read", "Daftarnya tidak bisa dibaca"), options: [] }
        : listState === undefined || listState === "loading"
          ? { label: t("Loading models…", "Memuat daftar model…"), options: [] }
          : { label: CLI_NAMES[agent.cli], options: listed.map((m) => ({ value: m.id, label: m.name })) };
    return [
      {
        value: "",
        label:
          agent.cli === "opencode" || agent.cli === "omp"
            ? t("Choose a model", "Pilih model")
            : t("Default model", "Model bawaan"),
      },
      ...current,
      group,
      { value: "other:", label: t("Other name…", "Nama lain…") },
    ];
  });

  function pick(value: string) {
    if (value === "other:") {
      other = true;
      void tick().then(() => document.getElementById(`${idPrefix}-other`)?.focus());
      return;
    }
    other = false;
    // Antigravity names already hold the effort ("Gemini Neon (High)"), so a listed model drops it.
    if (agent.cli === "agy" && listed.some((m) => m.id === value)) onchange({ model: value, effort: null });
    else onchange({ model: value || null });
  }

  function typed(value: string) {
    onchange({ model: value.trim() ? value : null });
  }

  function effort(value: string) {
    onchange({ effort: value ? (value as Effort) : null });
  }
</script>

{#snippet typedName()}
  <Input
    id="{idPrefix}-other"
    aria-label={t("Model name", "Nama model")}
    aria-invalid={invalid}
    aria-describedby={describedby}
    {placeholder}
    value={agent.model ?? ""}
    oninput={commit === "input" ? (e) => typed(e.currentTarget.value) : undefined}
    onchange={commit === "change" ? (e) => typed(e.currentTarget.value) : undefined}
  />
{/snippet}

{#if agent.provider}
  <Label class="other">
    <span>{t("Model", "Model")}</span>
    {@render typedName()}
  </Label>
{:else}
  <div class="pick">
    <span>{t("Model", "Model")}</span>
    <Select
      label={t("Model", "Model")}
      value={other ? "other:" : (agent.model ?? "")}
      {options}
      onchange={pick}
      {invalid}
      {describedby}
      {small}
    />
  </div>
  {#if other}
    <Label class="other">{@render typedName()}</Label>
  {/if}
{/if}

{#if agent.cli !== "opencode"}
  <div class="pick">
    <span>{t("Thinking", "Tingkat berpikir")}</span>
    <Select
      label={t("Thinking", "Tingkat berpikir")}
      value={agent.effort ?? ""}
      options={[
        { value: "", label: t("Default level", "Tingkat bawaan") },
        ...EFFORTS.map((level) => ({ value: level, label: level })),
      ]}
      onchange={effort}
      {invalid}
      {describedby}
      {small}
    />
  </div>
{/if}

<style>
  .pick { display: flex; flex-direction: column; gap: 4px; min-width: 0; max-width: 100%; color: var(--muted); font-size: var(--text-xs); }
  :global(label.other) { display: flex; flex-direction: column; gap: 4px; flex: 1; min-width: min(240px, 100%); color: var(--muted); font-size: var(--text-xs); }
  :global(label.other) :global(input) { height: var(--control-h); }
</style>
