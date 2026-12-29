<script lang="ts">
  import { tick, untrack } from "svelte";
  import type { HTMLButtonAttributes } from "svelte/elements";
  import {
    ALL_CLIS,
    CLI_NAMES,
    ROLES,
    api,
    authLabel,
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
  import AgentMark from "./ui/AgentMark.svelte";
  import Button from "./ui/Button.svelte";
  import Fold from "./ui/Fold.svelte";
  import Icon from "./ui/Icon.svelte";
  import Checkbox from "./ui/Checkbox.svelte";
  import Select from "./ui/Select.svelte";
  import Spinner from "./ui/Spinner.svelte";
  import Input from "./ui/Input.svelte";
  import Label from "./ui/Label.svelte";
  import Textarea from "./ui/Textarea.svelte";
  import AgentTuning, { tune } from "./AgentTuning.svelte";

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

  /** The agent whose fields are open: "main", the place of a helper, or none. */
  let opened = $state<"main" | number | null>(null);
  /** An agent with a problem is open, so that the problem can be read and solved. */
  const isOpen = (key: "main" | number) =>
    opened === key || slotHasError(key === "main" ? { kind: "main" } : { kind: "helper", index: key });

  function addHelper() {
    if (draft.helpers.length >= MAX_HELPERS) return;
    opened = draft.helpers.push({ role: "reviewer", cli: "codex", auth: "api_key", model: null }) - 1;
  }
  function removeHelper(index: number) {
    draft.helpers.splice(index, 1);
    opened = null;
  }

  /** What an agent runs with, on one line. */
  const summary = (a: AgentSpec & { in_terminal?: boolean }) =>
    [CLI_NAMES[a.cli], authLabel(a.auth, store.providerName(a.provider)), a.model ?? t("default model", "model bawaan"), a.effort, a.in_terminal && t("in a terminal", "di terminal")]
      .filter(Boolean)
      .join(" · ");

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

</script>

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

{#snippet agentRow(props: HTMLButtonAttributes, cli: CliId, name: string, about: string, open: boolean)}
  <Button {...props} variant="bare" class="agent">
    <AgentMark {cli} />
    <span class="who">{name}</span>
    <span class="muted about">{about}</span>
    <span class={["turn", { open }]}><Icon name="chevronRight" size={14} /></span>
  </Button>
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
    <legend class="sr-only">{t("Main agent", "Agen utama")}</legend>
    <Fold bind:open={() => isOpen("main"), (open) => (opened = open ? "main" : null)}>
    {#snippet row(props)}{@render agentRow(props, draft.main.cli, t("Main agent", "Agen utama"), summary(draft.main), isOpen("main"))}{/snippet}
    <div class="fields">
      <div class="pick">
        <span>{t("CLI", "CLI")}</span>
        <Select
          label={t("CLI", "CLI")}
          value={draft.main.cli}
          options={MAIN_CLIS.map((c) => ({ value: c, label: CLI_NAMES[c] }))}
          onchange={(v) => {
            draft.main.cli = v;
            draft.main.model = null;
          }}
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
      <AgentTuning
        agent={draft.main}
        idPrefix="main"
        invalid={slotHasError({ kind: "main" })}
        describedby="main-issues"
        onchange={(c) => tune(draft.main, c)}
      />
    </div>
    <p class="hint">
      {t(
        "The main agent runs in the Terminal tab: you type there, and Mandor never types into it. The helpers get tasks from the conversation with",
        "Agen utama berjalan di tab Terminal: kamu yang mengetik di sana, Mandor tidak pernah mengetik ke dalamnya. Agen pembantu menerima tugas dari percakapan lewat",
      )} <span class="mention">@{t("role", "peran")}</span>{t(", or from the main agent.", ", atau dari agen utama.")}
    </p>
    </Fold>
    {@render issueList({ kind: "main" }, "main-issues")}
  </fieldset>

  {#each draft.helpers as h, i (h)}
    <fieldset>
      <legend class="sr-only">{t("Agent", "Agen")} {i + 2}</legend>
      {const noProvider = $derived(!providerFits(h.cli) && h.cli !== "agy" && h.cli !== "opencode")}
      {const slot = $derived<Slot>({ kind: "helper", index: i })}
      <Fold bind:open={() => isOpen(i), (open) => (opened = open ? i : null)}>
      {#snippet row(props)}{@render agentRow(props, h.cli, helperLabel(h), summary(h), isOpen(i))}{/snippet}
      <div class="fields">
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
              h.model = null;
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
        <AgentTuning
          agent={h}
          idPrefix="helper-{i}"
          invalid={slotHasError(slot)}
          describedby="helper-{i}-issues"
          onchange={(c) => tune(h, c)}
        />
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
          <span class="hint" id="helper-{i}-terminal-hint">
            {t(`You see its ${CLI_NAMES[h.cli]} work and can type in it.`, `Kamu melihat ${CLI_NAMES[h.cli]}-nya bekerja dan bisa mengetik di dalamnya.`)}
            {#if h.cli === "agy"}
              {t("There it only reads files, without shell commands such as git diff.", "Di sana ia hanya membaca file, tanpa perintah shell seperti git diff.")}
            {:else if h.cli === "opencode" || h.cli === "omp"}
              {t("There it only reads files. Mandor does not see what a turn costs there.", "Di sana ia hanya membaca file. Mandor tidak melihat biaya satu giliran di sana.")}
            {/if}
          </span>
        </div>
      {/if}
      {#if noProvider && h.auth === "api_key"}
        <p class="hint" id="helper-{i}-provider-hint">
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
              {t("You call it with", "Panggil dengan")} <span class="mention">@{customMention(h.custom.name)}</span>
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
      <div class="end"><Button variant="danger" small aria-label={t(`Delete agent ${i + 2}`, `Hapus agen ${i + 2}`)} onclick={() => removeHelper(i)}>{t("Delete this agent", "Hapus agen ini")}</Button></div>
      </Fold>
      {@render issueList(slot, `helper-${i}-issues`)}
    </fieldset>
  {/each}

  <Button onclick={addHelper} disabled={draft.helpers.length >= MAX_HELPERS}>
    + {t("Add a helper", "Tambah agen pembantu")} ({draft.helpers.length}/{MAX_HELPERS})
  </Button>

  {#if error}<p class="bad" role="alert">{error}</p>{/if}
  <div class="actions">
    <Button onclick={() => onDone(null)}>{t("Go back", "Kembali")}</Button>
    <Button variant="primary" onclick={save} disabled={saving || hasErrors}>
      {#if saving}<Spinner />{/if}{saving ? t("Saving…", "Menyimpan…") : t("Save team", "Simpan Tim")}
    </Button>
  </div>
</div>

<style>
  .editor { display: flex; flex-direction: column; gap: 12px; }
  .editor :global(.field) { color: var(--muted); font-size: var(--text-xs); display: flex; flex-direction: column; gap: 4px; max-width: 360px; }
  fieldset { --field: var(--bg); border: none; border-radius: var(--radius); padding: 0; margin: 0; min-width: 0; background: var(--panel); }
  .editor :global(:where(.agent)) { display: flex; gap: 10px; align-items: center; width: 100%; min-height: 44px; padding: 0 12px 0 14px; background: transparent; border-radius: var(--radius); font-size: var(--text-sm); text-align: left; }
  .who { flex: none; }
  .about { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-size: var(--text-xs); }
  .turn { color: var(--muted); }
  /* What an agent runs with: a name at the left, its list at the right. */
  .fields { padding: 0 14px; }
  .fields :global(.pick), .fields :global(label.other) { flex-direction: row; align-items: center; justify-content: space-between; gap: 12px; min-height: 36px; color: var(--text); font-size: var(--text-sm); }
  .fields :global(label.other input) { flex: 0 1 280px; height: var(--control-h); }
  .fields > .pick { display: flex; }
  fieldset .hint { display: block; margin: 0; }
  .fields ~ :is(.hint, .in-terminal, .custom) { margin: 4px 14px 10px; }
  .fields ~ :global(.how) { margin: 4px 14px 0; font-size: var(--text-sm); }
  .end { display: flex; justify-content: flex-end; padding: 6px 8px 8px; }
  .issues { padding: 0 14px; }
  .issues:has(.issue) { padding-bottom: 12px; }
  .in-terminal { font-size: var(--text-sm); }
  .in-terminal .hint { padding-left: 26px; }
  ol { margin: 6px 0; padding-left: 20px; }
  .custom { display: flex; flex-direction: column; align-items: flex-start; gap: 4px; }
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
