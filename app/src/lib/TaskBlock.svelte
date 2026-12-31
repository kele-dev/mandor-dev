<script lang="ts">
  import { tick } from "svelte";
  import { api, authLabel, CLI_NAMES, helperWrites, taskAgentLabel, type AgentEvent, type CliId } from "./api";
  import ApprovalCard from "./ApprovalCard.svelte";
  import Changes from "./Changes.svelte";
  import MadeRequest from "./MadeRequest.svelte";
  import Markdown from "./Markdown.svelte";
  import { parse } from "./markdown";
  import { findings, fixPoints, pointAt } from "./quote";
  import { counted, mentionLabel, number, t } from "./i18n";
  import { dataUrl } from "./images";
  import Thumbs from "./Thumbs.svelte";
  import { ANSWERED, ASKS, clockDuration, receiptFacts, receiptIds, requestLine, resetTime, shownWarnings, taskStatus } from "./tasks";
  import { store, type Entry } from "./store.svelte";
  import { pathParts, stepLine, withoutResult, type StepKind, type StepLine } from "./steps";
  import Button from "./ui/Button.svelte";
  import Fold from "./ui/Fold.svelte";
  import { cause, failure } from "./failure";
  import YourWords from "./YourWords.svelte";
  import { tip } from "./ui/tip";
  import Badge from "./ui/Badge.svelte";
  import Icon, { type IconName } from "./ui/Icon.svelte";
  import AgentMark from "./ui/AgentMark.svelte";
  import CopyButton from "./ui/CopyButton.svelte";
  import IconButton from "./ui/IconButton.svelte";
  import Thinking from "./ui/Thinking.svelte";

  let { entry, expandAll, onreuse, onedit, onanswer }: { entry: Entry; expandAll: boolean; onreuse?: (text: string, entry: Entry) => void; onanswer?: (entry: Entry) => void; onedit?: (entry: Entry, text: string) => void } = $props();

  let open = $state(false);
  let closed = $state(false);

  async function leaveIt(e: MouseEvent) {
    const block = (e.currentTarget as HTMLElement | null)?.closest<HTMLElement>(".task");
    store.letBe(entry);
    await tick();
    if (document.activeElement === document.body) {
      const target =
        block?.querySelector<HTMLElement>("button:not(:disabled), [tabindex='0']") ??
        document.querySelector<HTMLElement>(".composer textarea");
      target?.focus();
    }
  }
  const view = $derived(store.tasks[entry.task_id]);
  const info = $derived(view?.info ?? null);
  const result = $derived(info?.result ?? null);
  const phase = $derived(info?.phase ?? (view?.state === "queued" || view?.state === "running" ? view.state : "done"));
  const status = $derived(store.stateOf(entry.task_id) ?? "?");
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

  /** A message that Mandor wrote, in one line. */
  const request = $derived(requestLine(entry, who));
  const sought = $derived(store.finding?.id === entry.task_id ? store.finding.words : "");

  const approvals = $derived(store.pendingApprovals(entry.task_id));
  const badge = $derived(taskStatus(status, null, undefined, undefined, approvals.length > 0));
  /** Messages you added to the running task (Ctrl+Enter). */
  const steered = $derived(
    (view?.steps ?? []).filter((e): e is Extract<AgentEvent, { type: "steered" }> => e.type === "steered"),
  );

  const lines = $derived(
    (view?.steps ?? []).map(stepLine).filter((l): l is StepLine => !!l),
  );
  /**
   * What the agent does right now: the step it has started and not finished. Null while it thinks, which
   * is also before its first output and between two steps.
   */
  const doing = $derived.by(() => {
    const newest = (view?.steps ?? []).filter((e) => e.type !== "usage" && e.type !== "model_usage" && e.type !== "other").at(-1);
    if (newest?.type === "tool_call" || newest?.type === "file_change") return lines.filter((l) => !l.full).at(-1) ?? null;
    return null;
  });
  const toolCount = $derived(view?.tools ?? 0);
  /** While the task waits for your permission, its card asks. The line above it only leads to the steps. */
  const waits = $derived(approvals.length > 0);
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
    // One that was lost has no time.
    result ? (result.duration_ms ? clockDuration(result.duration_ms) : null) : phase === "running" ? clockDuration(Math.max(0, now - (view?.began ?? entry.created))) : null,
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
    return `${first} ${t("Mandor reminds you then if it is open or beside the clock.", "Mandor mengingatkanmu saat itu kalau terbuka atau ada di dekat jam.")}`;
  });
  const boxFull = $derived((store.drafts[store.current ?? ""] ?? "").trim() !== "");
  const reuseText = $derived(`@${mentionLabel(entry.agent)} ${entry.goal}`);

  /** The pictures the message took along; one that is gone is left out. */
  let pictures: string[] = $state([]);
  $effect(() => {
    const count = entry.images ?? 0;
    if (!count) return;
    const id = entry.task_id;
    void Promise.all(Array.from({ length: count }, (_, i) => api.taskImage(id, i)))
      .then((all) => Promise.all(all.filter((b) => b.byteLength).map((b) => dataUrl(b))))
      .then((urls) => (pictures = urls), () => {});
  });

  /** It stopped with a question, and what it wrote is the question. */
  const asks = $derived(status === ASKS || status === ANSWERED);
  /** Nothing went wrong: the user stopped it, or it never got its turn. */
  const calm = $derived(asks || result?.status === "cancelled" || result?.status === "unstarted");
  const failed = $derived(result?.error && !(asks && answer()) ? failure(result.error.kind, result.error.message) : null);
  /** The program's own message. */
  const original = $derived(result?.error && result.error.kind !== "cancelled" ? result.error.message : "");
  /** It was to look at what another agent made, and that one made nothing. */
  const alone = $derived(result?.status === "cancelled" && entry.after && !store.waitsFor(entry) && store.stateOf(entry.after) !== "ok" ? store.entries.find((e) => e.task_id === entry.after) : undefined);
  const why = $derived(
    alone ? { text: t(`Not started, because ${taskAgentLabel(alone)} did not finish well.`, `Tidak dimulai, karena ${taskAgentLabel(alone)} tidak selesai dengan baik.`), more: "" }
      : failed ? cause(failed, original) : null,
  );
  const PAGES = $derived({
    settings: t("Open Settings", "Buka Pengaturan"),
    programs: t("Open Programs", "Buka Program"),
    teams: t("Open Team", "Buka Tim"),
    folder: t("Folder settings", "Setelan folder"),
  });
  /** A failure loses its mark when it has been on the screen, not when its folder is opened. */
  const unread = $derived(store.failedUnseen(entry.task_id));
  const id = $derived(entry.task_id);
  function seen(node: HTMLElement) {
    const target = node.querySelector(".problem") ?? node;
    // A moment on the screen counts, not a glimpse while the list scrolls past.
    let timer: ReturnType<typeof setTimeout> | undefined;
    const watch = new IntersectionObserver((all) => {
      clearTimeout(timer);
      if (all.at(-1)?.isIntersecting) timer = setTimeout(() => store.sawTask(id), 1000);
    });
    watch.observe(target);
    // It may have been in place while the window was hidden: look again.
    const again = () => (watch.unobserve(target), watch.observe(target));
    document.addEventListener("visibilitychange", again);
    return () => {
      clearTimeout(timer);
      watch.disconnect();
      document.removeEventListener("visibilitychange", again);
    };
  }
  const canReuse = $derived(isApp && !entry.verification && !!onreuse);

  /** The worker's answer, or its summary. */
  function answer(): string {
    return withoutResult(result?.final_text ?? "") || result?.summary || "";
  }

  // A reviewer's numbered points can go to the agent that writes: picked here, sent by the user.
  let picked: number[] = $state([]);
  const pickPoint = (line: number, on: boolean) => (picked = on ? [...picked, line].sort((a, b) => a - b) : picked.filter((n) => n !== line));
  const role = $derived(store.team?.helpers[store.mentionsOf(store.team.id).indexOf(entry.agent)]?.role);
  /** Who would fix them: the agent that wrote last in this folder, else the first that writes. */
  const fixer = $derived.by(() => {
    const team = store.team;
    if (status !== "ok" || !isApp || !team || (role !== "reviewer" && role !== "security") || store.project?.write_mode === "read_only") return null;
    if (!findings(parse(answer())).length) return null;
    const writers = store.mentionsOf(team.id).filter((_, i) => team.helpers[i] && helperWrites(team.helpers[i]!) && team.helpers[i]!.role !== "tester");
    return store.entries.filter((e) => writers.includes(e.agent)).at(-1)?.agent ?? writers[0] ?? null;
  });
  function handOver() {
    if (!fixer || !picked.length) return;
    const points = picked.map((line) => pointAt(answer(), line));
    const words = fixPoints(t(`Fix this, which ${who} found:`, `Betulkan ini, temuan dari ${who}:`), points);
    store.compose = { text: `@${mentionLabel(fixer)} ${words}` };
    picked = [];
  }

  const usd = (n: number) => number(n, { minimumFractionDigits: 4, maximumFractionDigits: 4 });

  const cliName = $derived(info ? (CLI_NAMES[info.cli as CliId] ?? info.cli_name) : "");
  /** For the details: what it ran with, and what it used. */
  const facts = $derived.by((): [string, string][] => {
    const u = result?.usage;
    const list: [string, string | null | undefined | false][] = [
      [t("Login", "Login"), info && authLabel(info.auth, info.provider)],
      [t("Model", "Model"), info?.model],
      [t("Thinking", "Tingkat berpikir"), info?.effort],
      [t("Earlier tasks", "Tugas sebelumnya"), !!info?.earlier && number(info.earlier)],
      [t("May change", "Boleh diubah"), write?.scope.join(", ")],
      [t("Time", "Waktu"), worked],
      [t("Steps", "Langkah"), !!toolCount && number(toolCount)],
      [t("Attempts", "Percobaan"), !!result?.attempts?.length && number(result.attempts.length)],
      [t("Tokens in", "Token masuk"), u?.input_tokens != null && number(u.input_tokens)],
      [t("Tokens out", "Token keluar"), u?.output_tokens != null && number(u.output_tokens)],
      [t("Cost", "Biaya"), result?.total_cost_usd != null ? `USD ${usd(result.total_cost_usd)}` : u?.cost_usd != null && `USD ${usd(u.cost_usd)}`],
    ];
    return list.filter((f): f is [string, string] => !!f[1]);
  });
</script>

{#snippet details()}
  <dl class="facts">
    {#each facts as [name, value] (name)}<div><dt>{name}</dt><dd>{value}</dd></div>{/each}
  </dl>
  {#if result?.receipt}
    <strong class="receipt">{t("Task receipt", "Bukti tugas")}</strong>
    <dl class="facts">
      {#each receiptFacts(result.receipt, write) as [name, value] (name)}<div><dt>{name}</dt><dd>{value}</dd></div>{/each}
    </dl>
    <Fold title={t("Task ID, commits and hashes", "ID tugas, commit, dan hash")}>
      <dl class="facts">
        {#each receiptIds(result.receipt, write) as [name, value] (name)}<div><dt>{name}</dt><dd>{value}</dd></div>{/each}
      </dl>
    </Fold>
  {/if}
  {#if lines.length}
    <div class="steps">
      {#each lines as l, i (i)}
        <div class={["step", l.kind]}>
          <Icon name={ICONS[l.kind]} size={13} />
          <span>
            {#if l.verb}<span class="verb">{l.verb}</span>{" "}{/if}{#if l.code}{const path = $derived(l.kind === "read" || l.kind === "edit" ? pathParts(l.text) : { folder: "", name: l.text })}<code><span class="folder">{path.folder}</span>{path.name}</code>{:else}{l.text}{/if}
          </span>
        </div>
      {/each}
    </div>
  {/if}
{/snippet}

<div class={["block", { focused: store.focusTask === entry.task_id }]} data-task={entry.task_id} {@attach unread ? seen : undefined}>
<div class="you">
  {#if pictures.length}<Thumbs urls={pictures} />{/if}
  {#if request}
    <MadeRequest line={request} text={entry.goal} words={sought} />
  {:else}
    <div class="bubble"><YourWords text={entry.goal} words={sought} /></div>
  {/if}
</div>

<div class={["task", phase]}>
  <div class="head">
    {#if info}<AgentMark cli={info.cli as CliId} />{/if}
    <span class="mention">{who}</span>
    {#if info}<span class="muted cli">{cliName}</span>{/if}
    <span class="spacer"></span>
    {#if phase === "done"}
      <span class="muted quiet">{worked ?? ""}</span>
      {#if answer()}<CopyButton text={answer()} label={t("Copy the answer", "Salin jawaban")} />{/if}
      <!-- What it ran with, what it cost and its steps: for who asks. It opens below the line. -->
      <Fold bind:open={() => showSteps, toggleSteps}>
        {#snippet row(props)}
          <IconButton {...props} icon="more" size={15} class={["quiet", { on: showSteps }]} label={t("Details and steps", "Rincian dan langkah")} />
        {/snippet}
        {@render details()}
      </Fold>
      <!-- Last, so that it stands at the edge: the buttons before it only show under the pointer. -->
      {#if badge.tone !== "ok"}<Badge tone={badge.tone}>{alone ? t("Not started", "Belum dimulai") : badge.label}</Badge>{/if}
    {:else}
      {#if badge.tone === "warn"}<Badge tone={badge.tone}>{badge.label}</Badge>{/if}
      {#if onedit && store.editable(entry) && store.editing[store.current ?? ""] !== entry.task_id}
        <Button small disabled={boxFull} {@attach tip(boxFull ? t("Send or clear the message in the box first", "Kirim atau kosongkan dulu pesan di kotak") : t("Change the message while it waits; it keeps its place", "Ubah pesannya selagi antre; tempat antrenya tetap"))} onclick={() => onedit(entry, reuseText)}>{t("Edit", "Ubah")}</Button>
      {/if}
      <Button variant="danger" small onclick={() => store.cancel(entry.task_id)} {@attach tip(t("Stop this task (Esc twice in the message box)", "Hentikan tugas ini (Esc dua kali di kotak pesan)"))}>{t("Stop", "Hentikan")}</Button>
    {/if}
  </div>

  {#if phase === "running" && (!waits || toolCount || showSteps)}
    <Fold bind:open={() => showSteps, toggleSteps}>
      {#snippet row(props)}
        <Button {...props} variant="bare" class="fold">
          <span class="slot">{#if waits}<Icon name="more" size={15} />{:else if doing}<Icon name={ICONS[doing.kind]} size={15} />{:else}<Thinking />{/if}</span>
          <!-- A new step fades in, so that you see the agent go on. -->
          {#key waits ? -1 : doing ? lines.length : 0}
            <span class="last fresh" {@attach tip(waits ? undefined : doing?.text)}>
              {#if waits}{toolCount ? t(`${counted(toolCount, "step", "steps")} so far`, `${toolCount} langkah sejauh ini`) : t("Details and steps", "Rincian dan langkah")}{:else if doing}{#if doing.verb}{doing.verb}{" "}{/if}{doing.text}{:else}{lines.length ? t("Thinking", "Berpikir") : t("Thinking, no output yet", "Berpikir, belum ada keluaran")}{/if}
            </span>
          {/key}
          <span class="muted time">{worked}</span>
          <span class={["turn", { open: showSteps }]}><Icon name="chevronRight" size={13} /></span>
        </Button>
      {/snippet}
      {@render details()}
    </Fold>
  {:else if phase === "queued"}
    <div class="muted">
      {const first = $derived(store.waitsFor(entry))}
      {first
        ? t(`Queued: starts when ${taskAgentLabel(first)} is done.`, `Antre: mulai setelah ${taskAgentLabel(first)} selesai.`)
        : store.counts.paused
        ? t("The queue is paused from the icon beside the clock.", "Antrean dijeda dari ikon di dekat jam.")
        : info?.auth === "subscription"
          ? t("Queued: tasks with this subscription login run one at a time.", "Antre: tugas dengan login langganan ini berjalan satu per satu.")
          : t("Queued: this agent is working on another task.", "Antre: agen ini sedang mengerjakan tugas lain.")}
    </div>
  {:else if status === "detached"}
    <div class="muted">{t("This window does not follow this task.", "Jendela ini tidak mengikuti tugas ini.")}</div>
  {/if}

  {#each steered as s, i (i)}
    <div class="you steer">
      <div class={["bubble", { refused: !s.accepted }]}>
        <span class="muted small">{s.accepted ? t("added", "disisipkan") : `${t("refused", "ditolak")}${s.message ? `: ${s.message}` : ""}`}</span>
        <YourWords text={s.text} />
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
    {#if failed && why}
      <div class={calm ? "stopped muted" : "problem"} role={calm ? "status" : "alert"}>
        <span class="why">
          {why.text}
          {#if resetFuture}{" "}{resetLine}{:else if result.error?.kind === "limit_reached" && resetUnix != null}{" "}{t("The limit should have reset by now.", "Batasnya seharusnya sudah pulih.")}{/if}
        </span>
        {#if failed.page}
          {const page = $derived(failed.page)}
          <Button small onclick={() => (page === "programs" ? void store.openPrograms() : (store.view = page))}>{PAGES[page]}</Button>
        {/if}
        {#if canReuse && (failed.retry || (result.error?.kind === "limit_reached" && !resetFuture))}
          <Button small disabled={boxFull} {@attach tip(boxFull ? t("Send or clear the message in the box first", "Kirim atau kosongkan dulu pesan di kotak") : t("Puts the task back in the message box", "Menaruh tugasnya lagi di kotak pesan"))} onclick={() => onreuse?.(reuseText, entry)}>{t("Edit and send again", "Ubah dan kirim lagi")}</Button>
        {/if}
      </div>
      {#if why.more}
        <Fold class="original" title={failed.own ? t("The whole message", "Pesan lengkapnya") : t("The program's message", "Pesan dari programnya")}><div class="muted message">{why.more}</div></Fold>
      {/if}
    {/if}
    {#if answer()}
      <div class={["final", { fresh: watched }]} data-quote={entry.task_id}><Markdown text={answer()} picked={fixer ? picked : undefined} onpick={pickPoint} /></div>
      {#if fixer && picked.length}
        <div class="reply">
          <Button variant="primary" small disabled={boxFull} {@attach tip(boxFull ? t("Send or clear the message in the box first", "Kirim atau kosongkan dulu pesan di kotak") : t("Puts them in the message box; you send it", "Menaruhnya di kotak pesan; kamu yang mengirim"))} onclick={handOver}>
            {t(`Ask @${mentionLabel(fixer)} to fix ${picked.length}`, `Minta @${mentionLabel(fixer)} membetulkan ${picked.length}`)}
          </Button>
        </div>
      {/if}
    {/if}
    {#if status === ASKS && onanswer}
      <div class="reply" data-answer tabindex="-1">
        <Button variant="primary" small onclick={() => onanswer(entry)}>{t("Answer", "Jawab")}</Button>
        <Button small onclick={leaveIt} {@attach tip(t("It no longer waits for you", "Tidak lagi menunggu kamu"))}>{t("Leave it", "Biarkan")}</Button>
      </div>
    {/if}
    {#each shownWarnings(result) as w, i (i)}<div class="warn">{t("Warning", "Peringatan")}: {w}</div>{/each}
    {#if write}<Changes taskId={entry.task_id} {write} />{/if}
  {/if}
</div>
</div>

<style>
  .block { scroll-margin-top: 12px; }
  .you { display: flex; flex-direction: column; align-items: flex-end; gap: 6px; margin: 32px 0 16px; }
  .block:first-child .you { margin-top: 12px; }
  .bubble {
    max-width: 80%;
    white-space: pre-wrap;
    word-break: break-word;
    background: var(--panel);
    border-radius: var(--radius);
    padding: 7px 13px;
    transition: background-color 150ms ease-out;
  }
  /* The task picked in the sidebar. */
  .focused .bubble { background: var(--panel-2); }
  .steer { margin: 8px 0 4px; }
  .steer .bubble { font-size: var(--text-sm); }
  .steer .small { display: block; font-size: var(--text-xs); }
  .bubble.refused { opacity: 0.65; }
  .head { position: relative; display: flex; flex-wrap: wrap; gap: 0 8px; align-items: center; min-height: var(--control-h-sm); }
  .cli, .quiet { font-size: var(--text-xs); font-variant-numeric: tabular-nums; }
  .spacer { flex: 1; }
  /* The details open under the whole line. */
  .head > :global(.ui-fold-content) { order: 1; flex: 0 0 100%; min-width: 0; }
  .head > :global(:is(.quiet, .copy)) { margin-left: -6px; }
  /* Tools of an answer: there when the pointer or the focus is on it. */
  .quiet, .head > :global(.quiet), .head > :global(.copy) { opacity: 0; transition: opacity 150ms ease-out; }
  .task:is(:hover, :focus-within) .quiet, .task:is(:hover, :focus-within) .head > :global(:is(.quiet, .copy)), .head > :global(.quiet.on) { opacity: 1; }
  .block :global(:where(.fold)) {
    display: flex;
    gap: 8px;
    align-items: center;
    width: fit-content;
    max-width: 100%;
    min-width: 0;
    min-height: 26px;
    padding: 0 6px 0 2px;
    background: transparent;
    font-size: var(--text-sm);
    text-align: left;
  }
  .slot { display: grid; flex: none; place-items: center; width: 16px; }
  .last { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .time { flex: none; font-size: var(--text-xs); font-variant-numeric: tabular-nums; }
  .block :global(.fold .turn) { color: var(--muted); opacity: 0; transition: opacity 150ms ease-out, transform 150ms ease-out; }
  .block :global(.fold:is(:hover, :focus-visible, [data-state="open"]) .turn) { opacity: 1; }
  .fresh { animation: fade-in 200ms ease-out; }
  .facts { display: flex; flex-wrap: wrap; gap: 8px 24px; margin: 8px 0; padding: 10px 14px; background: var(--panel); border-radius: var(--radius-sm); font-size: var(--text-xs); }
  .receipt { font-size: var(--text-sm); }
  .facts dt { color: var(--muted); }
  .facts dd { margin: 0; overflow-wrap: anywhere; font-variant-numeric: tabular-nums; }
  .steps { display: flex; flex-direction: column; gap: 4px; margin: 8px 0; padding: 0 0 4px 3px; font-size: var(--text-xs); }
  .step { display: flex; gap: 9px; color: var(--muted); white-space: pre-wrap; word-break: break-word; }
  .step > :global(.icon) { margin-top: 3px; }
  .step > span { min-width: 0; }
  .step code { color: var(--text); }
  .step .folder { color: var(--muted); }
  .step.error { color: var(--bad); }
  .problem, .stopped { display: flex; flex-wrap: wrap; align-items: center; gap: 2px 6px; margin: 6px 0; font-size: var(--text-sm); overflow-wrap: anywhere; }
  .why { flex: 1 1 14rem; min-width: 0; white-space: pre-line; }
  .problem { padding: 6px 8px 6px 14px; min-height: 36px; background: color-mix(in srgb, var(--bad) 10%, var(--bg)); border-radius: var(--radius-sm); }
  .problem .why { color: var(--bad); }
  .block :global(.original) { margin: 2px 0 6px; padding-left: 12px; font-size: var(--text-xs); }
  .block :global(.original > .ui-fold-title) { color: var(--muted); }
  .message { padding: 2px 0 4px 16px; white-space: pre-wrap; overflow-wrap: anywhere; }
  .final { margin: 4px 0 6px; }
  .reply { display: flex; gap: 6px; margin: 8px 0 6px; outline: none; scroll-margin-bottom: 28px; }
</style>
