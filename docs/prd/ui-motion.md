# Motion, loading and tooltips

The third part of the look of the Bits UI site (after `ui-kit.md` and `ui-style.md`). The owner asked on 2026-12-28 to check
whether the remaining components, such as animation and loading, are in the app, and to go on with them.

## What the check found

| Part | Now | After |
|---|---|---|
| Loading | words only ("Loading…"), in 15 places with 4 different markups | one `Loading` with a turning ring and the words |
| A button that works | its word changes | a ring in the button too |
| Download of an update | "42% (3 of 13 MB)" as text | also a bar |
| Tooltip | the grey one of the browser | the one of Bits UI on icon buttons |
| Lists and menus | come in, vanish at once | fade out too |
| `<details>` | the triangle of the browser, jumps open | a chevron that turns, opens smoothly |
| Pages | change at once | fade in |
| Running agent | a still ring round the dot | the ring breathes |

Not in this part, on purpose:
- Tabs of Bits UI: ours already have the look, the roles and the keys; the change would not be visible.
- Skeletons: everything loads from this computer in well under a second; a grey page that flashes is worse than a word.
- An animation when a dialog closes: it would keep the focus and the dead page behind it for longer.
- Moving sidebars and panels: each step would resize the terminals.

## Rules

- 150 ms ease-out on the way in, 100 ms on the way out. Only `opacity` and `transform` (and the height of a `<details>`).
- What turns or breathes stands for something that works right now, and a word beside it says what.
- `prefers-reduced-motion` stops everything (the global rule in `app.css` does it); the still picture must make sense.
- A ring appears only after 150 ms, so that a quick load does not flash. Its place is kept from the start.
- Nothing changes in what a key does, in the focus, or in what a screen reader hears.

## Batch 1: loading and motion

1. `ui/Spinner.svelte`, no properties. An inline-block ring of 14 px, border 2 px in `currentColor` at 25 %, one quarter in full
   `currentColor`; one turn in 800 ms, linear; `aria-hidden="true"`; fades in after 150 ms. It has no margin.
2. `ui/Loading.svelte`: `{ text: string }`. `<p class="muted" role="status">` with the Spinner, a gap of 8 px and the text.
   A place that has `role="status"` around it already gets no second one: then use the Spinner directly.
   Use it, or the Spinner, at every text in the page that says that something loads or works: Settings, Teams, TeamSetup, Workers,
   Usage, Terminals, TerminalTiles, WorkerTile (its loading terminal, if it shows a text), DiffPanel, diff/DiffViewer, FirstRun,
   AgentRows ("Checking…"; there it takes the place of the grey dot), UndoList (loading, searching), Pictures, Proof,
   VerificationPanel (busy), Sidebar ("Searching the answers…"), TaskBlock ("waiting for the first output…").
   Not in the text of a worker tile (`tiles.ts`) or the bar of a task terminal: these are lines of a terminal.
3. Buttons: while the action of this button runs, a Spinner stands before its words (gap 6 px): ApprovalCard, ProjectFileBanner,
   Providers, TeamEditor, TeamSetup, UndoList, UpdateBanner, About, Workers, ConfirmQuit. "Check again" in FirstRun and
   AgentRows also changes its word to "Checking…" like in Workers. ChangeActions: only the pressed button shows the
   Spinner, its word stays; the others are disabled as today.
4. `ui/Progress.svelte` with `Progress` of Bits UI: `{ value: number | null; label: string }`, 0 to 100, null when unknown. A track
   of 6 px, `panel-2`, round ends; the filled part `--accent`, moved by `transform: translateX`, 150 ms. Unknown: a part of 30 %
   that travels along the track in 1.4 s (still and full width at 30 % opacity with reduced motion). In UpdateBanner under the text while it downloads. The words stay.
5. `app.css`:
   - `.ui-list[data-state="closed"]` fades out in 100 ms (`list-out`). Bits UI waits for the end of the animation by itself; check it.
   - `.page` fades in within 150 ms (opacity only).
   - `summary`: no marker of the browser; a chevron before the words, drawn with two borders in `currentColor`, that turns by 90° when
     open. The content opens in height with `::details-content` and `interpolate-size: allow-keywords`; a browser without them opens it at
     once. A focus outline inside an open one must not be cut.
   - The comment "Only on the way in" goes away.
6. `ui/Dot.svelte`: the ring of `work` breathes: its opacity goes 1 → 0.35 → 1 in 2 s, ease-in-out, for ever, on a pseudo element, so that only
   the compositor works. The dot itself stands still. With reduced motion the ring is there, still.

## Batch 2: tooltips

1. `ui/IconButton.svelte`: `{ icon: IconName; label: string; size?: number; onclick; class?; disabled?; ...rest }` and a bindable `ref`. A
   `button.icon-btn` with `aria-label={label}` and a tooltip of Bits UI with the same text (hidden from screen readers, because the name
   is said already). No `title`. It takes the place of all eight `.icon-btn` (App 2, RightPanel, Sidebar 3, TerminalView, WorkerTile).
   When the tooltip says more than the name (Sidebar "Forget this folder and delete its local history"), a property `tip`.
2. One `Tooltip.Provider` in App.svelte through `ui/TooltipProvider.svelte` (only `lib/ui` imports bits-ui): 500 ms before the first,
   the next ones at once.
3. Look: `bg`, edge `line-input`, `radius-in`, `shadow-popover`, `text-xs`, 4 x 10 px, max 280 px, above lists (`z-index`), 6 px from
   its button, comes in like a list, goes in 100 ms, `pointer-events: none`.
4. Escape does in the window what it does today; it may close the tooltip as well, but never instead. A click closes the
   tooltip. The tooltip never takes the focus and never makes the page inert.
5. `title` stays where it shows the whole of a text that is cut off, or says why something is disabled.

## Documents and tests

- DESIGN.md, Motion: the new rules in place of "nothing moves on the way out" and "Nothing pulses, blinks or loops"; the exception of
  the waiting tile stays. Components: Loading, Progress, Tooltip. No history. CHANGELOG.md, Unreleased, Changed: one entry.
- `tests/design.test.mjs`, new: outside `lib/ui` no `.svelte` file has `class="icon-btn"` without IconButton, and `infinite`
  stands only in `app.css` and `lib/ui`.

## Acceptance

1. `npm run check`, `npm test` and `npm run build` pass; no test is weakened.
2. The browser checks of the UI kit still pass, and with reduced motion nothing moves for longer than a frame.
3. At 760 x 520 nothing is cut off; no button jumps to a second line because of its ring.
