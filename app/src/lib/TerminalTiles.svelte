<script lang="ts">
  // The Terminal tab: the folder's terminals and the worker tiles beside them. The
  // layout changes with CSS only, so that the terminals keep their place in the DOM.
  import { onMount } from "svelte";
  import { CLI_NAMES, errorText, taskAgentLabel, type CliId } from "./api";
  import { mentionLabel, t } from "./i18n";
  import { store } from "./store.svelte";
  import { tileTerminal, withOtherTile } from "./taskterm";
  import { stepSize, wheelSteps } from "./termsize";
  import { signInKey, signingInAt, taskTerms } from "./termstate.svelte";
  import {
    clampSizes,
    idleTiles,
    isActivePhase,
    loginNeeded,
    moveDivider,
    NARROW_W,
    openTiles,
    shownTiles,
    TILE_MIN_H,
    TILE_MIN_W,
    tileIsActive,
    tilesOf,
    tileState,
    workerColumns,
    type Tile,
  } from "./tiles";
  import Button from "./ui/Button.svelte";
  import { tip } from "./ui/tip";
  import Dot from "./ui/Dot.svelte";
  import WorkerTile, { type WorkerTask } from "./WorkerTile.svelte";
  import Spinner from "./ui/Spinner.svelte";

  let { project }: { project: string } = $props();

  const DIVIDER = 8;
  const STEP = 0.02;

  /**
   * Ctrl and the wheel change the size of the letters, as in Windows Terminal. In the capture phase:
   * xterm would scroll, or send the wheel to the program. No key does it, because Ctrl and minus is
   * undo for some programs.
   */
  function zoom(node: HTMLElement) {
    let left = 0;
    const onWheel = (e: WheelEvent) => {
      if (!e.ctrlKey) return;
      e.preventDefault();
      e.stopPropagation();
      const turn = wheelSteps(left, e.deltaY);
      left = turn.left;
      if (turn.step) store.setTermSize(stepSize(store.termSize, turn.step));
    };
    node.addEventListener("wheel", onWheel, { capture: true, passive: false });
    return () => node.removeEventListener("wheel", onWheel, { capture: true });
  }

  let width = $state(0);
  let columnHeight = $state(0);
  let main = $state(store.tileMain);
  let rows: number[] = $state(store.tileRows);
  let pinned = $derived(store.tilePins(project));

  const narrow = $derived(width > 0 && width < NARROW_W);

  /** The folder's tasks this window follows, oldest first. Steps are not read here. */
  const tasks = $derived(
    Object.values(store.tasks)
      .flatMap((view): WorkerTask[] => {
        const info = view.info;
        if (view.since === null || !info || info.project !== project) return [];
        const { origin, agent, cli, kind } = info;
        const who = origin === "mcp" ? taskAgentLabel({ agent: CLI_NAMES[agent as CliId] ?? agent, origin }) : null;
        return [{ id: info.task_id, origin, agent, cli, kind, who, since: view.since, view }];
      })
      .sort((a, b) => a.since - b.since),
  );
  const tiles = $derived(
    withOtherTile(
      tilesOf(store.team?.helpers ?? [], store.team ? store.mentionsOf(store.team.id) : [], tasks),
      Object.values(taskTerms),
      project,
    ),
  );
  const activeTask = (task: WorkerTask) => isActivePhase(task.view.info?.phase);
  const tileActive = (tile: Tile<WorkerTask>) => tileIsActive(tile, activeTask);
  const terminalOf = (tile: Tile<WorkerTask>) => tileTerminal(Object.values(taskTerms), project, tiles, tile);
  const signInOf = (tile: Tile<WorkerTask>) => (tile.type === "helper" ? signInKey(project, tile.key) : undefined);
  // A tile with a terminal is open like a pinned one, also before the window knows its task.
  const shownKeys = $derived(
    shownTiles(tiles, pinned, (tile) => !!terminalOf(tile) || signInOf(tile) !== undefined),
  );

  function pin(key: string, open: boolean) {
    pinned = { ...pinned, [key]: open };
    store.setTilePins(project, pinned);
  }
  const open = $derived(openTiles(tiles, activeTask, shownKeys));
  const strip = $derived(idleTiles(tiles, activeTask, shownKeys));

  /** The user may have signed in elsewhere, such as in the main terminal, and comes back from the browser. */
  function recheckLogin() {
    const missing = store.detection?.clis.filter((c) => c.saved_login === false).map((c) => c.cli) ?? [];
    if (!store.detecting && tiles.some((tile) => tile.helper && missing.includes(tile.helper.cli))) void store.detect();
  }

  onMount(() => {
    // A tile offers Sign in only when detection knows that no login is saved.
    if (!store.detection && !store.detecting) void store.detect();
    void import("./terminal.svelte")
      .then((m) => m.terms.watchTasks())
      .catch((e) => (store.error = errorText(e)));
  });

  const across = $derived(Math.max(0, width - DIVIDER));
  const sides = $derived(clampSizes([main, 1 - main], across, TILE_MIN_W));
  const workerWidth = $derived((sides[1] ?? 0) * across);
  const columnCount = $derived(workerColumns(open.length, workerWidth));

  const columns = $derived(
    narrow
      ? ""
      : open.length
        ? `grid-template-columns: minmax(${TILE_MIN_W}px, ${sides[0]}fr) ${DIVIDER}px minmax(${TILE_MIN_W}px, ${sides[1]}fr)`
        : "grid-template-columns: minmax(0, 1fr)",
  );
  const down = $derived(Math.max(0, columnHeight - DIVIDER * Math.max(0, open.length - 1)));
  // A wrapped header and the 90px control bar must still leave room for terminal output.
  const rowMin = $derived(Object.values(taskTerms).some((term) => term.project === project) ? 220 : TILE_MIN_H);
  const shares = $derived(
    clampSizes(
      rows.length === open.length ? rows : open.map(() => 1 / open.length),
      down,
      rowMin,
    ),
  );
  /** A worker that asks for permission is high enough for the whole card, when the column has the room. */
  const ASKING_H = 252;
  const asking = (tile: Tile<WorkerTask> | undefined) => !!tile?.tasks.some((task) => task.view.asks.length > 0);
  const least = (index: number) => (asking(open[index]) ? `max(${rowMin}px, min(${ASKING_H}px, 60%))` : `${rowMin}px`);
  const workerTracks = $derived(
    narrow
      ? `grid-template-columns: repeat(${Math.max(1, open.length)}, minmax(${TILE_MIN_W}px, 1fr))`
      : columnCount === 2
        ? `grid-template-columns: repeat(2, minmax(${TILE_MIN_W}px, 1fr))`
        : `grid-template-rows: ${shares.map((s, i) => `minmax(${least(i)}, ${s}fr)`).join(` ${DIVIDER}px `)}`,
  );

  /** A divider: -1 is the one beside the main agent, else the one under that worker tile. */
  function move(index: number, from: number[], delta: number) {
    if (index < 0) main = moveDivider(from, 0, delta, across, TILE_MIN_W)[0]!;
    else rows = moveDivider(from, index, delta, down, rowMin);
  }

  function save() {
    store.setTiles(main, $state.snapshot(rows));
  }

  function drag(e: PointerEvent, index: number) {
    if (e.button !== 0) return;
    // No text selection, and the terminal keeps the focus.
    e.preventDefault();
    const el = e.currentTarget as HTMLElement;
    el.setPointerCapture(e.pointerId);
    const at = (p: PointerEvent) => (index < 0 ? p.clientX : p.clientY);
    const origin = at(e);
    const from = index < 0 ? sides : shares;
    const total = index < 0 ? across : down;
    let moved = false;
    const follow = (p: PointerEvent) => {
      if (!total || (!moved && at(p) === origin)) return;
      moved = true;
      move(index, from, (at(p) - origin) / total);
    };
    el.addEventListener("pointermove", follow);
    el.addEventListener(
      "lostpointercapture",
      () => {
        el.removeEventListener("pointermove", follow);
        if (moved) save();
      },
      { once: true },
    );
  }

  function key(e: KeyboardEvent, index: number) {
    const [less, more] = index < 0 ? ["ArrowLeft", "ArrowRight"] : ["ArrowUp", "ArrowDown"];
    if (e.key !== less && e.key !== more) return;
    e.preventDefault();
    move(index, index < 0 ? sides : shares, e.key === less ? -STEP : STEP);
    save();
  }

  /** The place of a divider as percentages, for screen readers. */
  function values(sizes: number[], index: number, total: number, min: number) {
    const pair = (sizes[index] ?? 0) + (sizes[index + 1] ?? 0);
    const floor = total > 0 ? Math.min(pair / 2, min / total) : 0;
    const percent = (x: number) => Math.round(x * 100);
    return {
      "aria-valuenow": percent(sizes[index] ?? 0),
      "aria-valuemin": percent(floor),
      "aria-valuemax": percent(pair - floor),
    };
  }

  function tileTitle(tile: Tile<WorkerTask>): string {
    return tile.type === "helper"
      ? `@${mentionLabel(tile.mention ?? "")}`
      : tile.type === "other"
        ? t("Other agents", "Agen lain")
        : t("Add an agent", "Tambah agen");
  }

  function stripCli(tile: Tile<WorkerTask>): string {
    if (tile.helper) return CLI_NAMES[tile.helper.cli];
    const last = tile.tasks[tile.tasks.length - 1];
    return last ? (last.who ?? last.cli) : "";
  }

  /** A tile in the strip has no active task. */
  function stripState(tile: Tile<WorkerTask>) {
    const last = tile.tasks[tile.tasks.length - 1];
    const cli = loginNeeded(tile.helper, store.detection);
    return tileState({
      login: cli ? (signingInAt(cli) === tile.mention ? "signing" : "needed") : null,
      last: last && (store.stateOf(last.id) ?? last.view.state),
    });
  }
</script>

<svelte:window onfocus={recheckLogin} />

{#snippet divider(index: number, label: string)}
  <!-- A focusable separator is a widget in ARIA; the check does not know that. -->
  <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
  <div
    class={["divider", index < 0 ? "side" : "row"]}
    role="separator"
    tabindex="0"
    aria-label={label}
    aria-orientation={index < 0 ? "vertical" : "horizontal"}
    {...index < 0 ? values(sides, 0, across, TILE_MIN_W) : values(shares, index, down, rowMin)}
    onpointerdown={(e) => drag(e, index)}
    onkeydown={(e) => key(e, index)}
  ></div>
{/snippet}

<div class="terminal-tab" style:--term-size={`${store.termSize}px`} {@attach zoom}>
  <div class={["tiles", { narrow, empty: !open.length, asking: open.some(asking) }]} style={columns} bind:clientWidth={width}>
    <div class="main">
      {#await import("./Terminals.svelte")}
        <div class="muted loading"><Spinner />{t("Loading the terminal…", "Memuat terminal…")}</div>
      {:then m}
        <m.default {project} />
      {:catch e}
        <div class="bad loading" role="alert">{t("The terminal could not load", "Terminal tidak bisa dimuat")}: {errorText(e)}</div>
      {/await}
    </div>
    {#if open.length}
      {@render divider(-1, t("Width of the terminals", "Lebar terminal"))}
      <div
        class={["workers", { "two-cols": !narrow && columnCount === 2 }]}
        style={workerTracks}
        style:--row-min="{rowMin}px"
        bind:clientHeight={columnHeight}
      >
        {#each open as tile, i (tile.key)}
          {#if !narrow && columnCount === 1 && i > 0}
            {@render divider(i - 1, t(`Divider between panels ${i} and ${i + 1}`, `Batas tinggi panel ${i} dan ${i + 1}`))}
          {/if}
          {const terminal = $derived(terminalOf(tile))}
          {const signIn = $derived(signInOf(tile))}
          <WorkerTile
            {project}
            {tile}
            {terminal}
            {signIn}
            onClose={tileActive(tile) || terminal || signIn !== undefined ? undefined : () => pin(tile.key, false)}
          />
        {/each}
      </div>
    {/if}
  </div>
  {#if strip.length}
    <div class="strip" role="group" aria-label={t("Idle agents", "Agen yang menganggur")}>
      {#each strip as tile (tile.key)}
        {const state = $derived(stripState(tile))}
        <Button variant="bare" class="strip-row" onclick={() => pin(tile.key, true)} {@attach tip(tileTitle(tile))}>
          {#if tile.type !== "add"}<Dot tone={state.tone} />{/if}
          <strong>{tileTitle(tile)}</strong>
          {#if stripCli(tile)}<span class="muted">{stripCli(tile)}</span>{/if}
          {#if tile.type !== "add"}<span class="muted">{state.word}</span>{/if}
        </Button>
      {/each}
    </div>
  {/if}
</div>

<style>
  .terminal-tab { padding: 8px; display: flex; flex-direction: column; height: 100%; min-height: 0; }
  .tiles {
    display: grid;
    grid-template-rows: minmax(0, 1fr);
    flex: 1;
    min-height: 0;
    overflow: auto;
  }
  .main { display: flex; flex-direction: column; min-width: 0; min-height: 120px; overflow: hidden; }
  .workers { display: grid; grid-template-columns: minmax(0, 1fr); min-width: 0; min-height: 0; overflow: auto; }
  .workers.two-cols {
    grid-auto-rows: minmax(var(--row-min), 1fr);
    gap: 8px;
  }
  .loading { padding: 16px; }
  .divider { position: relative; min-height: 0; padding: 0; background: transparent; box-shadow: none; transform: none; touch-action: none; }
  /* The space between two cards. A short grip shows in it while the pointer is there. */
  .divider::before { content: ""; position: absolute; inset: 0; margin: auto; border-radius: 2px; background: transparent; transition: background-color 150ms ease-out; }
  /* The pointer gets 24 px: into the empty edge of the panel beside or above it, not over a scrollbar. */
  .divider::after { content: ""; position: absolute; z-index: 1; }
  .divider.side { cursor: col-resize; }
  .divider.side::before { width: 3px; height: 40px; }
  .divider.side::after { inset: 0 -12px 0 -4px; }
  .divider.row { cursor: row-resize; }
  .divider.row::before { width: 40px; height: 3px; }
  .divider.row::after { inset: -12px 0 -4px; }
  .divider:hover::before, .divider:active::before { background: var(--line-strong); }
  .divider:focus-visible::before { background: var(--text); }
  .divider:focus-visible { outline: 2px solid var(--text); outline-offset: -2px; }
  .strip {
    display: flex;
    flex-wrap: wrap;
    gap: 0 4px;
    align-items: center;
    padding: 3px 8px;
    font-size: var(--text-xs);
  }
  .strip :global(:where(.strip-row)) {
    display: inline-flex;
    gap: 6px;
    align-items: center;
    min-height: 24px;
    padding: 2px 8px;
    background: transparent;
    font-size: var(--text-xs);
  }
  /* In a low window the two bars of a worker would leave its terminal one line: it gets what one main terminal (160px and a line) does not need. */
  .narrow { grid-template-columns: minmax(0, 1fr); grid-template-rows: minmax(120px, 55fr) minmax(clamp(120px, 100% - 161px, 220px), 45fr); }
  /* Above it the terminal keeps its bar and a few lines: the question is what one has to read now. */
  .narrow.asking { grid-template-rows: minmax(0, 1fr) min(264px, 100% - 56px); }
  .narrow.asking .main { min-height: 0; }
  .narrow.empty { grid-template-rows: minmax(0, 1fr); }
  .narrow .divider { display: none; }
  .narrow { row-gap: 8px; }
  .narrow .workers { grid-template-rows: minmax(var(--row-min), 1fr); column-gap: 8px; }
</style>
