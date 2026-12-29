<script lang="ts">
  import { authLabel, CLI_NAMES, taskAgentLabel, type AgentEvent, type CliId } from "./api";
  import ApprovalCard from "./ApprovalCard.svelte";
  import Changes from "./Changes.svelte";
  import Markdown from "./Markdown.svelte";
  import { counted, mentionLabel, number, t } from "./i18n";
  import { clockDuration, resetTime, taskStatus } from "./tasks";
  import { store, type Entry } from "./store.svelte";
  import { pathParts, stepLine, withoutResult, type StepKind, type StepLine } from "./steps";
  import Button from "./ui/Button.svelte";
  import Fold from "./ui/Fold.svelte";
  import { tip } from "./ui/tip";
  import Badge from "./ui/Badge.svelte";
  import Icon, { type IconName } from "./ui/Icon.svelte";
  import AgentMark from "./ui/AgentMark.svelte";
  import CopyButton from "./ui/CopyButton.svelte";
  import Spinner from "./ui/Spinner.svelte";

  let { entry, expandAll, onreuse }: { entry: Entry; expandAll: boolean; onreuse?: (text: string) => void } = $props();

  let open = $state(false);
  let closed = $state(false);
  const view = $derived(store.tasks[entry.task_id]);
  const info = $derived(view?.info ?? null);
  const result = $derived(info?.result ?? null);
  const phase = $derived(info?.phase ?? (view?.state === "queued" || view?.state === "running" ? view.state : "done"));
  const status = $derived(result?.status ?? view?.state ?? "?");
  const showSteps = $derived(expandAll ? !closed : open);
  $effect(() => {
    void expandAll;
    closed = false;
  });
  function toggleSteps() {
    if (expandAll) closed = !closed;
    else open = !open;
  }
  const write = $derived(store.writeOf(entry.task_id));
  /** A task a main CLI started through MCP names its CLI, not a mention. */
  const who = $derived(taskAgentLabel(entry));

  const approvals = $derived(store.pendingApprovals(entry.task_id));
  const badge = $derived(taskStatus(result?.status ?? view?.state, null, undefined, undefined, approvals.length > 0));
  /** Messages you added to the running task (Ctrl+Enter). */
  const steered = $derived(
    (view?.steps ?? []).filter((e): e is Extract<AgentEvent, { type: "steered" }> => e.type === "steered"),
  );

  const lines = $derived(
    (view?.steps ?? []).map(stepLine).filter((l): l is StepLine => !!l),
  );
  /** Beside the fold. The answer of a finished task stands right below it, so a message would only repeat it. */
  const lastLine = $derived((phase === "done" ? lines.filter((l) => !l.full) : lines).at(-1));
  const toolCount = $derived(view?.tools ?? 0);
  const ICONS: Record<StepKind, IconName> = {
    read: "file",
    search: "search",
    edit: "edit",
    run: "run",
    web: "web",
    tool: "tool",
    message: "message",
    thought: "thought",
    permission: "permission",
    retry: "retry",
    start: "start",
    error: "error",
  };
  /** The answer came while you watched: it fades in. One that was there already does not. */
  let watched = $state(false);
  $effect.pre(() => {
    if (phase !== "done") watched = true;
  });

  // "Working 2m 14s": how long the worker has run, ticking while it runs.
  let now = $state(Date.now());
  $effect(() => {
    if (phase !== "running") return;
    now = Date.now();
    const t = setInterval(() => (now = Date.now()), 1000);
    return () => clearInterval(t);
  });
  const worked = $derived(
    result ? clockDuration(result.duration_ms) : phase === "running" ? clockDuration(Math.max(0, now - (view?.began ?? entry.created))) : null,
  );

  // Looks at the clock until the limit resets: one long timer would be late after the computer slept.
  const resetUnix = $derived(result?.error?.kind === "limit_reached" ? (result.error.resets_unix ?? null) : null);
  const resetFuture = $derived(resetUnix != null && resetUnix * 1000 > now);
  $effect(() => {
    if (!resetFuture) return;
    now = Date.now();
    const timer = setInterval(() => (now = Date.now()), 30_000);
    return () => clearInterval(timer);
  });
  const isApp = $derived((info?.origin ?? entry.origin ?? "app") !== "mcp");
  const resetWhen = $derived(resetUnix != null ? resetTime(resetUnix, now) : "");
  /** A date brings a space; a clock alone does not. */
  const resetDated = $derived(resetWhen.includes(" "));
  const resetLine = $derived.by(() => {
    const first = resetDated
      ? t(`Resets on ${resetWhen}.`, `Pulih pada ${resetWhen}.`)
      : t(`Resets at ${resetWhen}.`, `Pulih pukul ${resetWhen}.`);
    if (!isApp || store.info?.settings.mute_notifications === true) return first;
    return `${first} ${t("Mandor reminds you then if it is open or in the tray.", "Mandor mengingatkanmu saat itu kalau terbuka atau ada di tray.")}`;
  });
  const boxFull = $derived((store.drafts[store.current ?? ""] ?? "").trim() !== "");
  const reuseText = $derived(`@${mentionLabel(entry.agent)} ${entry.goal}`);

  // Plain words for the errors people meet most; others keep the runner's message.
  function plainError(kind: string): string | null {
    switch (kind) {
      case "cancelled":
        return t("Cancelled. The worker and its child processes were stopped; the output so far is kept.", "Dibatalkan. Pekerja dan proses turunannya dihentikan; keluaran sejauh ini tetap tersimpan.");
      case "auth_missing":
        return t("There is no API key yet. Save it in Settings, or set it in the environment.", "API key belum ada. Simpan di Pengaturan, atau set di environment.");
      case "cli_not_found":
        return t("The CLI is not on PATH. Install it first, then check the Workers page.", "CLI-nya tidak ada di PATH. Pasang dulu, lalu cek di halaman Pekerja.");
      case "subscription_busy":
        return t("Another subscription task of this CLI is running; Mandor runs them one at a time.", "Tugas langganan lain untuk CLI ini sedang berjalan; Mandor menjalankannya satu per satu.");
      case "limit_reached":
        return t("This login or key reached its usage limit. That says nothing about the worker; try again after the reset, or use another CLI.", "Login atau key ini sudah mencapai batas pemakaian. Ini bukan kesalahan pekerja; coba lagi setelah batasnya pulih, atau pakai CLI lain.");
      case "accept_failed":
        return t("The check failed, so the changes are held. See its output below.", "Cek gagal, jadi perubahannya ditahan. Lihat keluaran ceknya di bawah.");
      case "accept_broken":
        return t("The check failed, but it also fails without these changes. They are held. See its output below.", "Cek gagal, tetapi tanpa perubahan ini pun cek itu gagal. Perubahannya ditahan. Lihat keluaran ceknya di bawah.");
      case "setup_failed":
        return t("The setup command (/setup) failed, so the agent was not run. See its output below.", "Perintah persiapan (/setup) gagal, jadi agen tidak dijalankan. Lihat keluarannya di bawah.");
      case "out_of_scope":
        return t("The worker changed files outside the scope, so the changes are held.", "Pekerja mengubah file di luar scope, jadi perubahannya ditahan.");
      case "budget_exceeded":
        return t("The budget of this task is used up, so the worker was stopped. The changes are held.", "Anggaran tugas ini habis, jadi pekerja dihentikan. Perubahannya ditahan.");
      default:
        return null;
    }
  }
  function errorLine(e: { kind: string; message: string }): string {
    const plain = plainError(e.kind);
    if (e.kind === "cancelled") return plain ?? e.message;
    return plain ? `${plain} (${e.message})` : e.message;
  }

  /** The worker's answer, or its summary. */
  function answer(): string {
    return withoutResult(result?.final_text ?? "") || result?.summary || "";
  }

  const usd = (n: number) => number(n, { minimumFractionDigits: 4, maximumFractionDigits: 4 });

  function tokens(): string | null {
    const u = result?.usage;
    if (!u) return null;
    const parts: string[] = [];
    if (u.input_tokens != null) parts.push(`${number(u.input_tokens)} ${t("in", "masuk")}`);
    if (u.output_tokens != null) parts.push(`${number(u.output_tokens)} ${t("out", "keluar")}`);
    if (u.cost_usd != null) parts.push(`USD ${usd(u.cost_usd)}`);
    return parts.length ? parts.join(" · ") : null;
  }

  const cliName = $derived(info ? (CLI_NAMES[info.cli as CliId] ?? info.cli_name) : "");
  /** What runs, beside the name of the agent. */
  const about = $derived(
    info
      ? [
          cliName,
          authLabel(info.auth, info.provider),
          info.model,
          info.effort && `effort ${info.effort}`,
          info.earlier && t(`with ${counted(info.earlier, "earlier task", "earlier tasks")}`, `membawa ${info.earlier} tugas sebelumnya`),
        ]
          .filter(Boolean)
          .join(" · ")
      : "",
  );
</script>

<div class={["block", { focused: store.focusTask === entry.task_id }]} data-task={entry.task_id}>
<div class="you">
  <div class="bubble"><span class="mention">{who}</span> {entry.goal}</div>
</div>

<div class={["task", phase]}>
  <div class="head">
    {#if info}<AgentMark cli={info.cli as CliId} />{/if}
    <span class="mention">{who}</span>
    {#if info}<span class="muted about" {@attach tip(about)}>{about}</span>{/if}
    <span class="spacer"></span>
    <Badge tone={badge.tone}>{badge.label}</Badge>
    {#if phase !== "done"}
      <Button variant="danger" small onclick={() => store.cancel(entry.task_id)} {@attach tip(t("Cancel (Esc)", "Batalkan (Esc)"))}>{t("Cancel", "Batalkan")}</Button>
    {/if}
  </div>

  {#if lines.length}
    <Fold bind:open={() => showSteps, toggleSteps}>
      {#snippet row(props)}
        <Button {...props} variant="bare" class="fold">
          <span class={["turn", { open: showSteps }]}><Icon name="chevronRight" size={14} /></span>
          <span class="count">{#if phase === "running"}<Spinner />{/if}{phase === "running" ? t("Working", "Bekerja") : t("Worked", "Dikerjakan")}{worked ? ` ${worked}` : ""} · {t(counted(toolCount, "step", "steps"), `${toolCount} langkah`)}</span>
          {#if !showSteps && lastLine}
            <!-- A new step fades in, so that you see the agent go on. -->
            {#key lines.length}
              <span class={["last", { fresh: phase === "running" }]} {@attach tip(lastLine.text)}>
                <Icon name={ICONS[lastLine.kind]} size={13} />
                <span class="words">{#if lastLine.verb}{lastLine.verb}{" "}{/if}{lastLine.text}</span>
              </span>
            {/key}
          {/if}
        </Button>
      {/snippet}
      <div class="steps">
        {#each lines as l, i (i)}
          <div class={["step", l.kind, { full: l.full }]}>
            <Icon name={ICONS[l.kind]} size={13} />
            <span>
              {#if l.verb}<span class="verb">{l.verb}</span>{" "}{/if}{#if l.code}{const path = $derived(l.kind === "read" || l.kind === "edit" ? pathParts(l.text) : { folder: "", name: l.text })}<code><span class="folder">{path.folder}</span>{path.name}</code>{:else}{l.text}{/if}
            </span>
          </div>
        {/each}
      </div>
    </Fold>
  {:else if phase === "running"}
    <div class="muted first"><Spinner />{t("Working", "Bekerja")} {worked} · {t("waiting for the first output…", "menunggu keluaran pertama…")}</div>
  {:else if phase === "queued"}
    <div class="muted">
      {store.counts.paused
        ? t("The queue is paused from the tray.", "Antrean dijeda dari tray.")
        : info?.auth === "subscription"
          ? t("Queued: tasks with this subscription login run one at a time.", "Antre: tugas dengan login langganan ini jalan satu per satu.")
          : t("Queued: this agent is working on another task.", "Antre: agen ini sedang mengerjakan tugas lain.")}
    </div>
  {:else if status === "detached"}
    <div class="muted">{t("This window does not follow this task.", "Jendela ini tidak mengikuti tugas ini.")}</div>
  {/if}

  {#each steered as s, i (i)}
    <div class="you steer">
      <div class={["bubble", { refused: !s.accepted }]}>
        <span class="muted small">{s.accepted ? t("added", "disisipkan") : `${t("refused", "ditolak")}${s.message ? `: ${s.message}` : ""}`}</span>
        {s.text}
      </div>
    </div>
  {/each}

  {#if approvals.length}
    <div aria-live="polite">
      {#each approvals as request (request.approval_id)}
        <ApprovalCard taskId={entry.task_id} {request} />
      {/each}
    </div>
  {/if}

  {#if result}
    {#if result.error}
      <div class={result.status === "cancelled" ? "muted" : "bad"} role={result.status === "cancelled" ? "status" : "alert"}>{errorLine(result.error)}</div>
    {/if}
    {#if result.error?.kind === "limit_reached"}
      {#if resetFuture}
        <div class="muted">{resetLine}</div>
      {:else if resetUnix != null}
        <div class="muted">{t("The limit should have reset by now.", "Batasnya seharusnya sudah pulih.")}</div>
      {/if}
      {#if !resetFuture && isApp && !entry.verification && onreuse}
        <div>
          <Button small disabled={boxFull} {@attach tip(boxFull ? t("Send or clear the message in the box first", "Kirim atau kosongkan dulu pesan di kotak") : undefined)} onclick={() => onreuse?.(reuseText)}>{t("Put back in the message box", "Taruh lagi di kotak pesan")}</Button>
        </div>
      {/if}
    {/if}
    {#if answer()}
      <div class={["final", { fresh: watched }]}><Markdown text={answer()} /></div>
    {/if}
    {#each result.warnings as w (w)}<div class="warn">{t("Warning", "Peringatan")}: {w}</div>{/each}
    {#if write}<Changes taskId={entry.task_id} {write} />{/if}
    <div class="muted meta">
      {#if answer()}<CopyButton text={answer()} label={t("Copy the answer", "Salin jawaban")} />{/if}
      <span>{number(result.duration_ms / 1000, { minimumFractionDigits: 1, maximumFractionDigits: 1 })} {t("s", "dtk")}{#if tokens()}{" "}· {tokens()}{/if}{#if result.attempts?.length}{" "}· {t(counted(result.attempts.length, "attempt", "attempts"), `${result.attempts.length} percobaan`)}{/if}{#if result.total_cost_usd != null}{" "}· total USD {usd(result.total_cost_usd)}{/if}</span>
    </div>
  {/if}
</div>
</div>

<style>
  .block { scroll-margin-top: 12px; border-radius: var(--radius); }
  .you { display: flex; justify-content: flex-end; margin: 28px 0 14px; }
  .bubble {
    max-width: 85%;
    white-space: pre-wrap;
    word-break: break-word;
    background: var(--panel-2);
    border-radius: var(--radius);
    padding: 7px 12px;
    transition: box-shadow 150ms ease-out;
  }
  /* The task picked in the sidebar. */
  .focused .bubble { box-shadow: 0 0 0 1px var(--line-strong); }
  .steer { margin: 8px 0 4px; }
  .steer .bubble { font-size: var(--text-sm); }
  .steer .small { display: block; font-size: var(--text-xs); }
  .bubble.refused { opacity: 0.65; }
  .head { display: flex; gap: 8px; align-items: center; min-height: var(--control-h-sm); }
  .head .mention { flex: none; max-width: 50%; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .about { min-width: 0; font-size: var(--text-sm); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .spacer { flex: 1; }
  .block :global(:where(.fold)) {
    background: transparent;
    border: none;
    padding: 2px 6px 2px 2px;
    margin-left: -2px;
    min-height: 26px;
    color: var(--muted);
    font-size: var(--text-sm);
    display: flex;
    gap: 6px;
    align-items: center;
    max-width: 100%;
    min-width: 0;
    text-align: left;
  }
  .count { flex: none; white-space: nowrap; font-variant-numeric: tabular-nums; }
  .last { display: flex; align-items: center; gap: 6px; min-width: 0; margin-left: 6px; }
  .words { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .fresh { animation: fade-in 200ms ease-out; }
  .first { padding: 3px 0; font-size: var(--text-sm); font-variant-numeric: tabular-nums; }
  .steps { display: flex; flex-direction: column; gap: 3px; margin: 2px 0 6px; padding: 2px 0 2px 21px; font-size: var(--text-sm); }
  .step { display: flex; gap: 8px; color: var(--muted); white-space: pre-wrap; word-break: break-word; }
  .step > :global(.icon) { margin-top: 3px; }
  .step > span { min-width: 0; }
  .step code { color: var(--text); font-size: 12px; }
  .step .folder { color: var(--muted); }
  .step.error { color: var(--bad); }
  .final { margin: 8px 0 6px; }
  /* `relative` holds the text for screen readers of ui/CopyButton. */
  .meta { position: relative; display: flex; align-items: center; gap: 4px; min-height: 26px; font-size: var(--text-xs); font-variant-numeric: tabular-nums; }
  .meta :global(.copy) { margin-left: -7px; }
</style>
