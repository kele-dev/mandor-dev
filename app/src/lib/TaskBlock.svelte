<script lang="ts">
  import { authLabel, CLI_NAMES, taskAgentLabel, type AgentEvent, type CliId } from "./api";
  import ApprovalCard from "./ApprovalCard.svelte";
  import Changes from "./Changes.svelte";
  import Markdown from "./Markdown.svelte";
  import { counted, mentionLabel, number, t } from "./i18n";
  import { clockDuration, resetTime, taskStatus } from "./tasks";
  import { store, type Entry } from "./store.svelte";
  import { decisionWords } from "./tiles";
  import Button from "./ui/Button.svelte";
  import Fold from "./ui/Fold.svelte";
  import { tip } from "./ui/tip";
  import Badge from "./ui/Badge.svelte";
  import Icon from "./ui/Icon.svelte";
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

  /** Without the closing <mandor-result> block, which is for Mandor and not for people. */
  const plain = (text: string) => text.replace(/<mandor-result>[\s\S]*?<\/mandor-result>/g, "").trim();
  /** One folded line per event; messages and reasoning only in the full view. */
  function line(e: AgentEvent): { icon: string; text: string; full: boolean } | null {
    switch (e.type) {
      case "tool_call":
        return { icon: "›", text: e.detail ? `${e.name}: ${e.detail}` : e.name, full: false };
      case "file_change":
        return { icon: "±", text: `${e.change} ${e.path}`, full: false };
      case "message": {
        const text = plain(e.text);
        return text ? { icon: "·", text, full: true } : null;
      }
      case "reasoning":
        return { icon: "∴", text: e.text, full: true };
      case "error":
        return { icon: "!", text: e.message, full: false };
      case "approval_request":
        return {
          icon: "?",
          text: `${t("asks permission", "minta izin")}: ${e.command ?? (e.kind === "file_change" ? t("write a file", "menulis file") : t("command", "perintah"))}`,
          full: false,
        };
      case "approval_resolved":
        return {
          icon: "?",
          text: `${t("permission", "izin")}: ${decisionWords(e.decision) ?? t("not answered before the task ended", "tidak dijawab sebelum tugas selesai")}`,
          full: false,
        };
      case "next_run":
        return { icon: "↻", text: `${t("Attempt", "Percobaan")} ${e.number}: ${e.worker}. ${e.reason}`, full: false };
      case "started":
        return e.model ? { icon: "○", text: `${t("started, model", "mulai, model")} ${e.model}`, full: false } : null;
      default:
        return null;
    }
  }

  const approvals = $derived(store.pendingApprovals(entry.task_id));
  const badge = $derived(taskStatus(result?.status ?? view?.state, null, undefined, undefined, approvals.length > 0));
  /** Messages you added to the running task (Ctrl+Enter). */
  const steered = $derived(
    (view?.steps ?? []).filter((e): e is Extract<AgentEvent, { type: "steered" }> => e.type === "steered"),
  );

  const lines = $derived(
    (view?.steps ?? []).map(line).filter((l): l is NonNullable<ReturnType<typeof line>> => !!l),
  );
  /** Beside the fold. The answer of a finished task stands right below it, so a message would only repeat it. */
  const lastLine = $derived((phase === "done" ? lines.filter((l) => !l.full) : lines).at(-1));
  const toolCount = $derived(view?.tools ?? 0);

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
    return plain(result?.final_text ?? "") || result?.summary || "";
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
</script>

<div class={["block", { focused: store.focusTask === entry.task_id }]} data-task={entry.task_id}>
<div class="you">
  <div class="bubble"><code>{who}</code> {entry.goal}</div>
</div>

<div class={["task", phase]}>
  <div class="head">
    <span>
      <strong>{who}</strong>
      {#if info}<span class="muted">{cliName} · {authLabel(info.auth, info.provider)}{info.model ? ` · ${info.model}` : ""}{info.effort ? ` · effort ${info.effort}` : ""}{info.earlier ? ` · ${t(`with ${counted(info.earlier, "earlier task", "earlier tasks")}`, `membawa ${info.earlier} tugas sebelumnya`)}` : ""}</span>{/if}
    </span>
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
          <span class="count">{phase === "running" ? t("Working", "Bekerja") : t("Worked", "Dikerjakan")}{worked ? ` ${worked}` : ""} · {t(counted(toolCount, "step", "steps"), `${toolCount} langkah`)}{phase === "running" ? "…" : ""}</span>
          {#if !showSteps && lastLine}
            <span class="muted last" {@attach tip(lastLine.text)}>{lastLine.text}</span>
          {/if}
        </Button>
      {/snippet}
      <div class="steps mono">
        {#each lines as l, i (i)}
          <div class={["step", { full: l.full }]}><span class="icon">{l.icon}</span><span>{l.text}</span></div>
        {/each}
      </div>
    </Fold>
  {:else if phase === "running"}
    <div class="muted"><Spinner />{t("Working", "Bekerja")} {worked} · {t("waiting for the first output…", "menunggu keluaran pertama…")}</div>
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
      <div class="final"><Markdown text={answer()} /></div>
    {/if}
    {#each result.warnings as w (w)}<div class="warn">{t("Warning", "Peringatan")}: {w}</div>{/each}
    {#if write}<Changes taskId={entry.task_id} {write} />{/if}
    <div class="muted meta">
      {number(result.duration_ms / 1000, { minimumFractionDigits: 1, maximumFractionDigits: 1 })} {t("s", "dtk")}{#if tokens()}{" "}· {tokens()}{/if}{#if result.attempts?.length}{" "}· {t(counted(result.attempts.length, "attempt", "attempts"), `${result.attempts.length} percobaan`)}{/if}{#if result.total_cost_usd != null}{" "}· total USD {usd(result.total_cost_usd)}{/if}
    </div>
  {/if}
</div>
</div>

<style>
  .block { scroll-margin-top: 12px; border-radius: var(--radius); }
  .you { display: flex; justify-content: flex-end; margin: 24px 0 12px; }
  .bubble {
    max-width: 85%;
    white-space: pre-wrap;
    word-break: break-word;
    background: var(--panel);
    border: 1px solid var(--line);
    box-shadow: var(--shadow-card);
    border-radius: var(--radius);
    padding: 6px 12px;
  }
  .focused .bubble { border-color: var(--line-strong); }
  .steer { margin: 8px 0 4px; }
  .steer .bubble { font-size: var(--text-sm); }
  .steer .small { display: block; font-size: var(--text-xs); }
  .bubble.refused { opacity: 0.65; }
  .task { padding: 2px 0; }
  .head { display: flex; flex-wrap: wrap; gap: 8px; align-items: center; }
  .head .muted { margin-left: 6px; }
  .spacer { flex: 1; }
  .block :global(:where(.fold)) {
    background: transparent;
    border: none;
    padding: 2px 0;
    min-height: 24px;
    color: var(--muted);
    display: flex;
    gap: 6px;
    align-items: center;
    max-width: 100%;
    min-width: 0;
    text-align: left;
  }
  .count { flex: none; white-space: nowrap; }
  .last { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .steps { font-size: 12px; padding: 4px 0; }
  .step { display: flex; gap: 6px; white-space: pre-wrap; word-break: break-word; }
  .step.full { color: var(--muted); }
  .icon { color: var(--muted); width: 12px; flex: none; }
  .final { margin: 6px 0; line-height: 1.55; }
  .meta { font-size: 12px; }
</style>
