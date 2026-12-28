<script lang="ts">
  import { tick, untrack } from "svelte";
  import {
    ALL_CLIS,
    CLI_NAMES,
    EFFORTS,
    ROLES,
    api,
    errorText,
    helperLabel,
    helperWrites,
    terminalAuth,
    type AgentSpec,
    type AuthMode,
    type CliId,
    type CustomRole,
    type Effort,
    type Helper,
    type Role,
    type Slot,
    type Team,
    type TeamIssue,
  } from "./api";
  import { counted, lang, t } from "./i18n";
  import { customMention } from "./roles";
  import { store } from "./store.svelte";
  import Button from "./ui/Button.svelte";
  import Fold from "./ui/Fold.svelte";
  import Checkbox from "./ui/Checkbox.svelte";
  import Select from "./ui/Select.svelte";
  import Spinner from "./ui/Spinner.svelte";
  import Input from "./ui/Input.svelte";
  import Label from "./ui/Label.svelte";
  import Textarea from "./ui/Textarea.svelte";

  let { initial, onDone }: { initial: Team; onDone: (saved: Team | null) => void } = $props();

  // A deep copy, so cancelling leaves the list as it was.
  let draft: Team = $state(
    untrack(() => {
      const copy = JSON.parse(JSON.stringify(initial)) as Team;
      for (const h of copy.helpers) if (h.role === "custom") h.custom ??= { name: "", writes: false, procedure: "" };
      return copy;
    }),
  );
  /** The custom texts of a helper while a built-in role is chosen; the saved team has none then. */
  const kept = new WeakMap<Helper, CustomRole>();
  let issues: TeamIssue[] = $state([]);
  let error: string | null = $state(null);
  let saving = $state(false);

  const MAX_HELPERS = 3;
  const MAIN_CLIS = ["claude", "codex"] as const;

  $effect(() => {
    const snapshot = JSON.parse(JSON.stringify(draft)) as Team;
    // Checked again in a new language: the issue texts come from Rust.
    void lang();
    const timer = setTimeout(async () => {
      try {
        issues = await api.checkTeam(snapshot);
      } catch (e) {
        error = errorText(e);
      }
    }, 150);
    return () => clearTimeout(timer);
  });

  const sameSlot = (a: Slot, b: Slot) =>
    a.kind === b.kind && (a.kind !== "helper" || (b.kind === "helper" && a.index === b.index));
  const issuesFor = (slot: Slot) => issues.filter((i) => sameSlot(i.slot, slot));
  const slotHasError = (slot: Slot) => issuesFor(slot).some((i) => i.severity === "error");
  const describedBy = (...ids: (string | false | undefined)[]) => ids.filter(Boolean).join(" ") || undefined;
  const hasErrors = $derived(issues.some((i) => i.severity === "error"));

  function addHelper() {
    if (draft.helpers.length >= MAX_HELPERS) return;
    draft.helpers.push({ role: "reviewer", cli: "codex", auth: "api_key", model: null });
  }

  /** A custom role that starts as the helper's role now: same access, its steps one per line. */
  function ownVersion(h: Helper, name = ""): CustomRole {
    return { name, writes: helperWrites(h), procedure: store.stepsOf(h.role).join("\n") };
  }

  function chooseRole(h: Helper, role: Role) {
    if (role === "custom") {
      h.custom = kept.get(h) ?? ownVersion(h);
    } else {
      if (h.custom) kept.set(h, $state.snapshot(h.custom));
      delete h.custom;
    }
    h.role = role;
  }

  /** Takes the steps that are shown; a name typed before stays. */
  async function makeOwnVersion(h: Helper, index: number) {
    h.custom = ownVersion(h, kept.get(h)?.name);
    h.role = "custom";
    await tick();
    document.getElementById(`helper-${index}-name`)?.focus();
  }

  /** A login is an auth mode, or "provider:<id>". Changing the CLI keeps it; Rust explains a mismatch. */
  function chooseLogin(h: Helper, value: string) {
    if (value.startsWith("provider:")) {
      h.provider = value.slice("provider:".length);
      h.auth = "api_key";
    } else {
      delete h.provider;
      h.auth = value as AuthMode;
    }
    keepTerminal(h);
  }

  /** Whether the helper's CLI and login let its tasks run in a terminal. Only omp takes a custom provider there. */
  const fitsTerminal = (h: Pick<Helper, "cli" | "auth" | "provider">) =>
    terminalAuth(h.cli) === h.auth && (!h.provider || h.cli === "omp");
  /** Drops the option when the helper no longer fits a terminal. */
  function keepTerminal(h: Helper) {
    if (!fitsTerminal(h)) delete h.in_terminal;
  }

  const providerFits = (cli: CliId) => store.providers.some((p) => p.clis.includes(cli));

  /** Those that fit the CLI, and the chosen one even when it does not fit or is gone. */
  function providerOptions(h: Helper): { id: string; name: string }[] {
    const list = store.providers.filter((p) => p.clis.includes(h.cli) || p.id === h.provider);
    return h.provider && !list.some((p) => p.id === h.provider) ? [...list, { id: h.provider, name: h.provider }] : list;
  }

  async function save() {
    saving = true;
    error = null;
    try {
      const saved = await api.saveTeam(JSON.parse(JSON.stringify(draft)) as Team);
      await store.loadTeams();
      onDone(saved);
    } catch (e) {
      error = errorText(e);
    } finally {
      saving = false;
    }
  }

  function setModel(a: AgentSpec, value: string) {
    a.model = value.trim() ? value : null;
  }

  function setEffort(a: AgentSpec, value: string) {
    if (value) a.effort = value as Effort;
    else delete a.effort;
  }
</script>

{#snippet effortSelect(a: AgentSpec, slot: Slot, issuesId: string)}
  <div class="pick">
    <span>{t("Effort", "Effort")}</span>
    <Select
      label={t("Effort", "Effort")}
      value={a.effort ?? ""}
      options={[
        { value: "", label: t("Default effort", "Effort bawaan") },
        ...EFFORTS.map((level) => ({ value: level, label: level })),
      ]}
      onchange={(v) => setEffort(a, v)}
      invalid={slotHasError(slot)}
      describedby={issuesId}
    />
  </div>
{/snippet}

{#snippet issueList(slot: Slot, id: string)}
  <div id={id} class="issues" role={slotHasError(slot) ? "alert" : "status"} aria-live="polite">
    {#each issuesFor(slot) as i (i.message)}
      <div class={["issue", i.severity]}>
        <span><strong>{i.severity === "error" ? t("Problem:", "Masalah:") : t("Note:", "Catatan:")}</strong> {i.message}</span>
        {#if i.suggestion}<span class="muted">{" "}{t("Suggestion", "Saran")}: {i.suggestion}</span>{/if}
      </div>
    {/each}
  </div>
{/snippet}

<div class="editor">
  <Label class="field">
    <span>{t("Team name", "Nama Tim")}</span>
    <Input
      bind:value={draft.name}
      placeholder={t("for example Shop project", "misalnya Proyek toko")}
      aria-invalid={slotHasError({ kind: "team" })}
      aria-describedby="team-issues"
    />
  </Label>
  {@render issueList({ kind: "team" }, "team-issues")}

  <fieldset>
    <legend>{t("Main agent", "Agen utama")}</legend>
    <div class="row">
      <div class="pick">
        <span>{t("CLI", "CLI")}</span>
        <Select
          label={t("CLI", "CLI")}
          value={draft.main.cli}
          options={MAIN_CLIS.map((c) => ({ value: c, label: CLI_NAMES[c] }))}
          onchange={(v) => (draft.main.cli = v)}
          invalid={slotHasError({ kind: "main" })}
          describedby="main-issues"
        />
      </div>
      <div class="pick">
        <span>{t("Login", "Login")}</span>
        <Select
          label={t("Login", "Login")}
          value={draft.main.auth}
          options={[
            { value: "subscription", label: t("Subscription", "Langganan") },
            { value: "api_key", label: "API key" },
          ]}
          onchange={(v) => (draft.main.auth = v)}
          invalid={slotHasError({ kind: "main" })}
          describedby="main-issues"
        />
      </div>
      <Label>
        <span>{t("Model", "Model")}</span>
        <Input
          aria-invalid={slotHasError({ kind: "main" })}
          aria-describedby="main-issues"
          placeholder={t("model (empty = CLI default)", "model (kosong = bawaan CLI)")}
          value={draft.main.model ?? ""}
          oninput={(e) => setModel(draft.main, e.currentTarget.value)}
        />
      </Label>
      {@render effortSelect(draft.main, { kind: "main" }, "main-issues")}
    </div>
    <p class="muted small">
      {t(
        "The main agent runs in the Terminal tab: you type there, and Mandor never types into it. The helpers get tasks from the conversation with",
        "Agen utama berjalan di tab Terminal: kamu yang mengetik di sana, Mandor tidak pernah mengetik ke dalamnya. Agen pembantu menerima tugas dari percakapan lewat",
      )} <code>@{t("role", "peran")}</code>{t(", or from the main agent.", ", atau dari agen utama.")}
    </p>
    {@render issueList({ kind: "main" }, "main-issues")}
  </fieldset>

  {#each draft.helpers as h, i (i)}
    <fieldset>
      <legend>{t("Agent", "Agen")} {i + 2}</legend>
      {const noProvider = $derived(!providerFits(h.cli) && h.cli !== "agy" && h.cli !== "opencode")}
      {const slot = $derived<Slot>({ kind: "helper", index: i })}
      <div class="row">
        {const providers = $derived(providerOptions(h))}
        <div class="pick">
          <span>{t("Role", "Peran")}</span>
          <Select
            label={t("Role", "Peran")}
            value={h.role}
            options={[
              {
                label: t("Reads only", "Hanya membaca"),
                options: ROLES.filter((r) => !r.writes).map((r) => ({ value: r.id, label: r.label })),
              },
              {
                label: t("Writes files (Claude Code or Codex)", "Menulis file (Claude Code atau Codex)"),
                options: ROLES.filter((r) => r.writes).map((r) => ({ value: r.id, label: r.label })),
              },
              { value: "custom", label: t("Custom role…", "Peran kustom…") },
            ]}
            onchange={(v) => chooseRole(h, v)}
            invalid={slotHasError(slot)}
            describedby="helper-{i}-issues"
          />
        </div>
        <div class="pick">
          <span>{t("CLI", "CLI")}</span>
          <Select
            label={t("CLI", "CLI")}
            value={h.cli}
            options={ALL_CLIS.map((c) => ({ value: c, label: CLI_NAMES[c] }))}
            onchange={(v) => {
              h.cli = v;
              if (v === "opencode") delete h.effort;
              keepTerminal(h);
            }}
            invalid={slotHasError(slot)}
            describedby="helper-{i}-issues"
          />
        </div>
        <div class="pick">
          <span>{t("Login", "Login")}</span>
          <Select
            label={t("Login", "Login")}
            value={h.provider ? `provider:${h.provider}` : h.auth}
            options={[
              { value: "api_key", label: "API key" },
              { value: "subscription", label: t("Subscription", "Langganan") },
              ...(providers.length
                ? [
                    {
                      label: t("Custom provider", "Provider kustom"),
                      options: providers.map((p) => ({ value: `provider:${p.id}`, label: p.name })),
                    },
                  ]
                : []),
            ]}
            onchange={(v) => chooseLogin(h, v)}
            invalid={slotHasError(slot)}
            describedby={describedBy(noProvider && `helper-${i}-provider-hint`, `helper-${i}-issues`)}
          />
        </div>
        <Label>
          <span>{t("Model", "Model")}</span>
          <Input
            aria-invalid={slotHasError(slot)}
            aria-describedby="helper-{i}-issues"
            placeholder={h.provider
              ? t("model name at this provider", "nama model di provider ini")
              : h.cli === "opencode" || h.cli === "omp"
                ? "provider/model"
                : t("model (empty = CLI default)", "model (kosong = bawaan CLI)")}
            value={h.model ?? ""}
            oninput={(e) => setModel(h, e.currentTarget.value)}
          />
        </Label>
        {#if h.cli !== "opencode"}
          {@render effortSelect(h, slot, `helper-${i}-issues`)}
        {/if}
        <Button variant="danger" onclick={() => draft.helpers.splice(i, 1)}>{t("Delete", "Hapus")}</Button>
      </div>
      {#if fitsTerminal(h)}
        <div class="in-terminal">
          <Checkbox
            checked={h.in_terminal ?? false}
            onchange={(on) => (on ? (h.in_terminal = true) : delete h.in_terminal)}
            describedby="helper-{i}-terminal-hint"
          >
            {t("Works in a terminal", "Bekerja di terminal")}
          </Checkbox>
          <span class="muted small" id="helper-{i}-terminal-hint">
            {t(`You see its ${CLI_NAMES[h.cli]} work and can type in it.`, `Kamu melihat ${CLI_NAMES[h.cli]}-nya bekerja dan bisa mengetik di dalamnya.`)}
            {#if h.cli === "agy"}
              {t("There it only reads files, without shell commands such as git diff.", "Di sana ia hanya membaca file, tanpa perintah shell seperti git diff.")}
            {:else if h.cli === "opencode" || h.cli === "omp"}
              {t("There it only reads files. Mandor does not see what a turn costs there.", "Di sana ia hanya membaca file. Mandor tidak melihat biaya satu giliran di sana.")}
            {/if}
          </span>
        </div>
      {/if}
      {#if noProvider}
        <p class="muted small" id="helper-{i}-provider-hint">
          {t("Your own provider? Add it in Settings > Custom providers", "Punya provider sendiri? Tambahkan di Pengaturan > Provider kustom")}
        </p>
      {/if}
      {#if h.role !== "custom"}
        {const steps = $derived(store.stepsOf(h.role))}
        {#if steps.length}
          <Fold
            class="how"
            title={t(
              `How the ${helperLabel(h)} works: ${counted(steps.length, "step", "steps")}`,
              `Cara kerja ${helperLabel(h)}: ${steps.length} langkah`,
            )}
          >
            <ol>
              {#each steps as step, n (n)}<li>{step}</li>{/each}
            </ol>
            <Button small onclick={() => makeOwnVersion(h, i)}>{t("Make my own version", "Buat versiku sendiri")}</Button>
          </Fold>
        {/if}
      {:else if h.custom}
        <div class="custom">
          <Label for="helper-{i}-name">{t("Role name", "Nama peran")}</Label>
          <Input
            id="helper-{i}-name"
            maxlength="24"
            placeholder={t("for example Release manager", "misalnya Manajer rilis")}
            aria-invalid={slotHasError(slot)}
            aria-describedby={describedBy(h.custom.name.trim() && `helper-${i}-call`, `helper-${i}-issues`)}
            bind:value={h.custom.name}
          />
          {#if h.custom.name.trim()}
            <span class="muted small" id="helper-{i}-call">
              {t("You call it with", "Panggil dengan")} <code>@{customMention(h.custom.name)}</code>
            </span>
          {/if}
          <Label for="helper-{i}-access">{t("Access", "Akses")}</Label>
          <Select
            id="helper-{i}-access"
            label={t("Access", "Akses")}
            value={h.custom.writes ? "write" : "read"}
            options={[
              { value: "read", label: t("Reads only", "Hanya membaca") },
              { value: "write", label: t("Writes files (Claude Code or Codex)", "Menulis file (Claude Code atau Codex)") },
            ]}
            onchange={(v) => (h.custom!.writes = v === "write")}
            invalid={slotHasError(slot)}
            describedby="helper-{i}-issues"
          />
          <Label for="helper-{i}-procedure">{t("Procedure, one step per line", "Prosedur, satu langkah per baris")}</Label>
          <Textarea
            id="helper-{i}-procedure"
            rows="7"
            aria-invalid={slotHasError(slot)}
            aria-describedby="helper-{i}-hint helper-{i}-issues"
            bind:value={h.custom.procedure} />
          <span class="muted small" id="helper-{i}-hint">
            {t(
              "Mandor numbers the steps, tells the agent to follow them in order, and warns you when it skips one.",
              "Mandor memberi nomor, menyuruh agen mengikutinya sesuai urutan, dan memberi tahu kamu kalau ada yang dilewati.",
            )}
          </span>
        </div>
      {/if}
      {@render issueList(slot, `helper-${i}-issues`)}
    </fieldset>
  {/each}

  <Button onclick={addHelper} disabled={draft.helpers.length >= MAX_HELPERS}>
    + {t("Add a helper", "Tambah agen pembantu")} ({draft.helpers.length}/{MAX_HELPERS})
  </Button>

  {#if error}<p class="bad" role="alert">{error}</p>{/if}
  <div class="actions">
    <Button onclick={() => onDone(null)}>{t("Cancel", "Batalkan")}</Button>
    <Button variant="primary" onclick={save} disabled={saving || hasErrors}>
      {#if saving}<Spinner />{/if}{saving ? t("Saving…", "Menyimpan…") : t("Save team", "Simpan Tim")}
    </Button>
  </div>
</div>

<style>
  .editor { display: flex; flex-direction: column; gap: 12px; max-width: 860px; }
  .editor :global(.field) { display: flex; flex-direction: column; gap: 4px; max-width: 360px; }
  fieldset { border: 1px solid var(--line); border-radius: var(--radius); padding: 10px 12px; margin: 0; min-width: 0; background: var(--panel); box-shadow: var(--shadow-card); }
  legend { color: var(--muted); padding: 0 4px; }
  .row { display: flex; gap: 8px; flex-wrap: wrap; align-items: flex-end; }
  .row :global(label), .pick { display: flex; flex-direction: column; gap: 2px; min-width: 0; max-width: 100%; color: var(--muted); font-size: var(--text-xs); }
  .row :global(label:has(> input)) { flex: 1; min-width: min(240px, 100%); }
  .row :global(label input) { font-size: var(--text-md); }
  .row :global(input), .row :global(button:not(:where(.ui-select))) { height: var(--control-h); }
  .in-terminal { display: flex; flex-wrap: wrap; gap: 0 12px; align-items: center; margin-top: 8px; font-size: var(--text-sm); }
  .in-terminal .small { margin: 0; }
  .editor :global(.how) { margin-top: 8px; font-size: var(--text-sm); }
  ol { margin: 6px 0; padding-left: 20px; }
  .custom { display: flex; flex-direction: column; align-items: flex-start; gap: 4px; margin-top: 8px; max-width: 640px; }
  .custom :global(input), .custom :global(textarea) { align-self: stretch; min-width: 0; }
  .custom :global(textarea) { resize: vertical; }
  .custom :global(label) { margin-top: 6px; }
  .custom .small { margin: 0; overflow-wrap: anywhere; }
  .issue { margin-top: 6px; font-size: var(--text-sm); }
  .issue.error > span:first-child { color: var(--bad); }
  .issue.note > span:first-child { color: var(--muted); }
  .small:not(button) { font-size: var(--text-xs); margin: 6px 0 0; }
  .actions { display: flex; gap: 8px; justify-content: flex-end; }
</style>
