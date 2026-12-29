<script lang="ts" module>
  import type { TaskView } from "./store.svelte";
  import type { TileTask } from "./tiles";

  export interface WorkerTask extends TileTask {
    id: string;
    cli: import("./api").CliId;
    /** "Codex via MCP" for a task a main CLI started. */
    who: string | null;
    since: number;
    view: TaskView;
  }
</script>

<script lang="ts">
  // One helper's tasks, written like a terminal: text, no input. A task's terminal or the CLI's
  // sign-in can take its place.
  import { authLabel, CLI_NAMES, errorText, helperLabel, type CliId, type Effort } from "./api";
  import TuneDialog, { tuneLabel, tuneText } from "./TuneDialog.svelte";
  import ApprovalCard from "./ApprovalCard.svelte";
  import Dialog from "./ui/Dialog.svelte";
  import { mentionLabel, t } from "./i18n";
  import { store } from "./store.svelte";
  import type { TrackedTerminal } from "./taskterm";
  import { signingInAt } from "./termstate.svelte";
  import { clockDuration } from "./tasks";
  import { isActivePhase, loginNeeded, recentTasks, stateWords, tileLines, tileState, type Tile } from "./tiles";
  import Button from "./ui/Button.svelte";
  import { tip } from "./ui/tip";
  import AgentMark from "./ui/AgentMark.svelte";
  import Badge from "./ui/Badge.svelte";
  import Waiting from "./Waiting.svelte";
  import { roleExample, waitingStyle } from "./waiting";
  import IconButton from "./ui/IconButton.svelte";
  import Scroll from "./ui/Scroll.svelte";

  let {
    project,
    tile,
    terminal,
    signIn,
    onClose,
  }: {
    project: string;
    tile: Tile<WorkerTask>;
    terminal?: TrackedTerminal;
    /** The session key of this helper's sign-in. */
    signIn?: number;
    onClose?: () => void;
  } = $props();

  const title = $derived(
    tile.type === "helper"
      ? `@${mentionLabel(tile.mention ?? "")}`
      : tile.type === "other"
        ? t("Other agents", "Agen lain")
        : t("Add an agent", "Tambah agen"),
  );

  let tuning = $state(false);
  // A helper that goes away takes its dialog with it.
  $effect(() => {
    if (!tile.helper) tuning = false;
  });

  const shown = $derived(
    recentTasks(tile.tasks.map((t) => ({ task: t, phase: t.view.info?.phase ?? "done" }))),
  );
  const lines = $derived(
    tileLines(
      shown.map(({ task, phase }) => {
        const info = task.view.info!;
        // A tile of its own helper says who it is; only "Other workers" has to name the agent.
        const who = task.who ?? (tile.type === "other" ? `@${mentionLabel(task.agent)}` : undefined);
        return {
          id: task.id,
          goal: info.goal,
          steps: task.view.steps,
          phase,
          status: info.result?.status ?? task.view.state,
          durationMs: info.result?.duration_ms ?? null,
          who,
        };
      }),
      clockDuration,
    ),
  );

  const helperLine = $derived(
    tile.helper
      ? `${helperLabel(tile.helper)} · ${CLI_NAMES[tile.helper.cli]} · ${authLabel(tile.helper.auth, store.providerName(tile.helper.provider))}`
      : "",
  );

  const running = $derived(tile.tasks.filter((t) => t.view.info?.phase === "running"));
  /** The one Cancel stops: the newest that runs. */
  const active = $derived(running[running.length - 1]);
  const approvals = $derived(
    tile.tasks.flatMap((t) => store.pendingApprovals(t.id).map((request) => ({ taskId: t.id, request }))),
  );
  const summary = $derived.by(() => {
    const last = tile.tasks[tile.tasks.length - 1];
    return tileState({
      approval: approvals.length > 0,
      running: !!active,
      queued: tile.tasks.some((task) => task.view.info?.phase === "queued"),
      login: needsLogin ? (signingAt === tile.mention ? "signing" : "needed") : null,
      last: last && (last.view.info?.result?.status ?? last.view.state),
    });
  });

  // A helper with nothing to do waits. A background one keeps its log after its first task.
  const waiting = $derived(
    !!tile.helper &&
      (!tile.tasks.length || !!tile.helper.in_terminal) &&
      !tile.tasks.some((x) => isActivePhase(x.view.info?.phase)),
  );
  const needsLogin = $derived(loginNeeded(tile.helper, store.detection));
  const signingAt = $derived(needsLogin ? signingInAt(needsLogin) : undefined);
  /** The CLI of the terminal's task, else the helper's. */
  const terminalName = $derived(
    CLI_NAMES[tile.tasks.find((x) => x.id === terminal?.task_id)?.cli ?? tile.helper?.cli ?? "codex"],
  );

  async function startSignIn() {
    const cli = needsLogin;
    if (!cli) return;
    error = null;
    try {
      const { terms } = await import("./terminal.svelte");
      // A second click while the terminal loaded.
      if (signIn !== undefined || signingInAt(cli) !== undefined) return;
      // The button goes away: the terminal takes the focus as soon as it is in the page.
      terms.focus(terms.open(project, tile.mention!, cli));
    } catch (e) {
      error = errorText(e);
    }
  }
  const earlier = $derived.by(() => {
    const last = tile.tasks[tile.tasks.length - 1];
    if (!last?.view.info) return "";
    return `${last.view.info.goal} · ${stateWords(last.view.info.result?.status ?? last.view.state)}`;
  });

  let now = $state(Date.now());
  $effect(() => {
    if (!active) return;
    now = Date.now();
    const t = setInterval(() => (now = Date.now()), 1000);
    return () => clearInterval(t);
  });

  let error: string | null = $state(null);
  async function cancel(taskId: string) {
    error = null;
    try {
      await store.cancel(taskId);
    } catch (e) {
      error = errorText(e);
    }
  }

  // The tile stays at the bottom until the user scrolls up.
  let log: HTMLElement | null = $state(null);
  let follow = $state(true);

  function stick() {
    if (follow && log) log.scrollTop = log.scrollHeight;
  }
  function onScroll() {
    if (log) follow = log.scrollHeight - log.scrollTop - log.clientHeight < 8;
  }
  function toBottom() {
    follow = true;
    stick();
  }

  // After the new lines are in the DOM.
  $effect(() => {
    void lines;
    stick();
  });
  // A smaller tile or a narrower one (lines wrap) moves the bottom without a scroll.
  $effect(() => {
    if (!log) return;
    const observer = new ResizeObserver(stick);
    observer.observe(log);
    return () => observer.disconnect();
  });
</script>

<!-- It takes the focus when the sign-in terminal that had it closes. -->
<section class="tile" aria-label={title} tabindex="-1">
  <header>
    {#if tile.helper}<AgentMark cli={tile.helper.cli} />{/if}
    <strong {@attach tip(helperLine)}>{title}</strong>
    {#if tile.type === "helper" && tile.helper}
      <Button
        small
        class="tune"
        aria-label="{tuneLabel(title)}: {tuneText(tile.helper)}"
        {@attach tip(t("Model and thinking of the next task", "Model dan tingkat berpikir tugas berikutnya"))}
        onclick={() => (tuning = true)}
      >
        <span class="tune-text">{tuneText(tile.helper)}</span>
      </Button>
    {/if}
    {#if tile.type !== "add"}
      {#if tile.type === "helper"}<span class="spacer"></span>{/if}
      <Badge tone={summary.tone}>
        {summary.word}{#if active}{" "}· {clockDuration(Math.max(0, now - (active.view.began ?? active.since)))}{/if}
      </Badge>
    {/if}
    {#if active}
      <Button variant="danger" small class="stop" {@attach tip(active.view.info?.goal)} onclick={() => cancel(active.id)}>{t("Stop", "Hentikan")}</Button>
    {/if}
    {#if onClose}
      <IconButton icon="close" size={14} label={t("Close tile", "Tutup panel")} onclick={onClose} />
    {/if}
  </header>
  {#if tuning && tile.helper}
    <TuneDialog helper={tile.helper} name={title} id={`tile-${tile.key}`} onclose={() => (tuning = false)} />
  {/if}

  {#if terminal}
    <div class="body">
      <!-- Loaded when needed, as the user's terminals are: xterm.js is large. -->
      {#await import("./TaskTerminal.svelte") then m}
        {#key terminal.terminal}<m.default info={terminal} name={terminalName} />{/key}
      {:catch e}
        <div class="bad failed" role="alert">{t("The terminal could not load", "Terminal tidak bisa dimuat")}: {errorText(e)}</div>
      {/await}
    </div>
  {:else if signIn !== undefined}
    <div class="body">
      {#await import("./TerminalView.svelte") then m}
        {#key signIn}<m.default termKey={signIn} name={t("Sign-in", "Proses masuk")} alone={false} />{/key}
      {:catch e}
        <div class="bad failed" role="alert">{t("The terminal could not load", "Terminal tidak bisa dimuat")}: {errorText(e)}</div>
      {/await}
    </div>
  {:else if waiting}
    <div class="body idle">
      {#if earlier}<div class="muted earlier" {@attach tip(earlier)}>{earlier}</div>{/if}
      {#if needsLogin}
        <Scroll fill>
          <div class="login">
            {#if signingAt !== undefined}
              <p>{t(`Signing in at @${mentionLabel(signingAt)}`, `Sedang masuk di @${mentionLabel(signingAt)}`)}</p>
            {:else}
              <p>
                {t(
                  `${CLI_NAMES[needsLogin]} is not signed in on this computer yet.`,
                  `${CLI_NAMES[needsLogin]} belum masuk di komputer ini.`,
                )}
              </p>
              <Button variant="primary" onclick={startSignIn}>{t("Sign in", "Masuk")}</Button>
              <p class="muted">
                {t(
                  `${CLI_NAMES[needsLogin]} opens its own sign-in. Mandor never sees your password.`,
                  `${CLI_NAMES[needsLogin]} membuka halaman masuknya sendiri. Mandor tidak pernah melihat kata sandimu.`,
                )}
              </p>
            {/if}
          </div>
        </Scroll>
      {:else}
        <div class="wait"><Waiting name={title} example={tile.helper ? roleExample(tile.helper.role) : null} style={tile.helper ? waitingStyle(tile.helper.role) : undefined} /></div>
      {/if}
    </div>
  {:else}
  <div class="body">
    <!-- Always a tab stop, so that keyboard users can read back. -->
    <Scroll
      class="logframe"
      bind:viewport={log}
      tabindex={0}
      role="region"
      aria-label={t("Output of the agent", "Keluaran agen")}
      onscroll={onScroll}
      onwheel={(e) => {
        // Before the scroll event: a new line must not pull the view back down.
        if (e.deltaY < 0 && log && log.scrollTop > 0) follow = false;
      }}
    >
      <div class="log mono">
        {#if tile.type === "add"}
          <p class="muted empty">
            {t(
              "This team has only its main agent. Add others on the Team page, then send a task with @role from the Conversation tab.",
              "Tim ini baru punya agen utama. Tambahkan yang lain di halaman Tim, lalu kirim tugas dengan @peran dari tab Percakapan.",
            )}
          </p>
        {:else if !lines.length && tile.type === "other"}
          <p class="muted empty">{t("Tasks that fit no agent of this team show up here.", "Tugas yang tidak cocok dengan agen mana pun di Tim ini tampil di sini.")}</p>
        {/if}
        {#each lines as l (l.key)}<div class={["line", l.kind]}>{l.text}</div>{/each}
      </div>
    </Scroll>
    {#if !follow}
      <Button small class="down" onclick={toBottom}>{t("To the bottom", "Ke bawah")}</Button>
    {/if}
  </div>
  {/if}

  {#if approvals.length}
    <div class="approvals" aria-live="polite">
      <Scroll>
        <div class="cards">
          {#each approvals as a (`${a.taskId}:${a.request.approval_id}`)}
            <ApprovalCard taskId={a.taskId} request={a.request} compact />
          {/each}
        </div>
      </Scroll>
    </div>
  {/if}
</section>

<style>
  .tile { container-type: inline-size; display: flex; flex-direction: column; min-width: 0; min-height: 0; overflow: hidden; background: var(--ground); border-radius: var(--radius); }
  header {
    display: flex;
    flex: none;
    flex-wrap: wrap;
    gap: 2px 8px;
    align-items: center;
    min-height: 38px;
    padding: 6px 8px 4px 12px;
    --control-h-sm: 24px;
    font-size: var(--text-sm);
    white-space: nowrap;
  }
  header > * { flex: none; }
  header > .spacer { flex: 1; }
  header > :global(.tune) { flex: 0 1 auto; min-width: 0; max-width: 220px; padding: 0 6px; }
  /* The narrowest tiles: the name and Close on one line, the rest on a second one. */
  @container (max-width: 340px) {
    header > strong { flex: 1 1 calc(100% - 110px); min-width: 0; overflow: hidden; text-overflow: ellipsis; }
    header > .spacer { display: none; }
    header > :global(.tune) { flex: 1 1 90px; order: 2; max-width: none; padding: 0; text-align: left; }
    header > :global(.badge) { order: 2; }
  }
  .tune-text { display: block; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .failed { padding: 2px 10px; font-size: var(--text-xs); }
  .tile:focus-visible { outline: 2px solid var(--text); outline-offset: -2px; }
  .body { position: relative; flex: 1 1 0; min-height: 0; }
  .idle { display: flex; flex-direction: column; }
  .earlier { flex: none; padding: 4px 16px 0; font-size: var(--text-xs); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .wait { flex: 1; min-height: 0; }
  .login { display: flex; flex-direction: column; gap: 8px; align-items: flex-start; padding: 12px 16px; }
  .login p { margin: 0; }
  .login :global(button) { flex: none; }
  .body > :global(.logframe) { height: 100%; }
  .log { padding: 2px 12px 10px; font-size: calc(var(--term-size, 13px) - 1px); line-height: 1.5; }
  .line { white-space: pre-wrap; overflow-wrap: anywhere; min-height: 1.5em; }
  .goal { color: var(--text); font-weight: 500; }
  .reasoning, .output, .note { color: var(--muted); }
  .add, .ok { color: var(--ok); }
  .del, .bad { color: var(--bad); }
  .warn { color: var(--warn); }
  .empty { margin: 8px 0; font-family: var(--sans); }
  .body :global(:where(.down)) { position: absolute; right: 14px; bottom: 6px; }
  .approvals { display: flex; flex-direction: column; flex: 0 1 auto; min-height: 0; max-height: 80%; }
  .cards { padding: 0 8px 4px; }
</style>
