# Design refresh: a neutral workbench with one accent

## Goal

The whole window looks and reads like one tool: neutral black, thin lines, and Mandor's amber with a single meaning, "your
turn". The user chose this direction on 2026-12-26 ("B seperti t3 code"): the restraint of T3 Code, not its look. Every screen
changes; what the window can do stays the same.

What is wrong today, seen in 14 pictures of the running app (1120 x 760):

1. Amber marks ten different things: running tasks, waiting tasks, the write mode, the selected page, links, hover, goals in
   a tile. A task that waits for you looks like one that only runs.
2. The bar over the conversation takes two rows, with "Forget folder" (deletes local history) beside everyday controls.
3. "Worked 0s · 1 step" breaks into three lines in every task.
4. The status line takes two rows and repeats the team, which the bar above already shows.
5. The Team page shows nine equal cards first and your own teams last. API keys are a table that scrolls sideways in a narrow
   window, with lines that do not meet.
6. Round pills, colored stripes at the left edge, a blinking dot, and symbols (✓ ✕ ⓘ ⚠ ●) in place of words.
7. Placeholders have a contrast of about 3.7:1.

## Non-goals

A light theme, new features, a new logo, other fonts, a change of wording that is not listed here, the CLI.

## Decisions

- **D1. `DESIGN.md` in the root** says what each value is for; `app/tests/design.test.mjs` keeps it equal to `app.css`. Reason: the
  next view must not need this PRD.
- **D2. Amber means "your turn"** and nothing else: the primary button, what waits for the user, a warning to read, the keyboard
  focus, the place where the user types. `--warn` is the same amber.
- **D3. What runs is plain text with a dot.** New tone `work` replaces `accent` in `Tone`.
- **D4. A chosen one of several** (tabs, periods, views) has a ground and an edge: global class `.seg`.
- **D5. The two views of a folder (Conversation, Terminal) move into the header**, which has room; the bar below keeps only
  what applies to new tasks and fits in one row at 1120 x 760 in both languages. The header loses its line there, so both read as
  one bar.
- **D6. "Forget folder" moves to the folder's row in the sidebar**, as an icon button with the same question before it acts.
  Reason: it is about a folder, it is rare, and it deletes.
- **D7. The number beside a folder** is amber when tasks wait there. Otherwise a folded folder would hide that the user is needed.
- **D8. The status line** shows what runs and today's tokens. The team is in the bar, the version and the date of the ToS table are
  in Settings under About.
- **D9. Rows instead of cards and tables** where a list is read from top to bottom: templates, API keys.
- **D10. The window is dark from its first frame**: `theme` and `backgroundColor` in `tauri.conf.json`.
- **D11. A pressed button gets brighter through `filter`**, because many components set their own background for hover and would
  hide a pressed background.

## Rules for every task

- Reuse the tokens and classes of `app.css`. No color, no `11px` and no radius outside 4, 6, 8, 10 px in a component (50% for the dot).
- Texts in both languages with `t(en, id)`, no em dash.
- When a file is edited, delete rules that the base now has (`summary { cursor: pointer; }`, `border-radius: 8px` that equals
  `var(--radius)`), and CSS that nothing uses any more.
- Do not change behavior, names of commands, or tests, except where a task says so.
- Verification of each task: `cd app && npm run check && npm test && npm run build`.

## Tasks

### DR1. Base

Files: `DESIGN.md` (new), `app/src/app.css`, `app/tests/design.test.mjs` (new), `app/src/lib/terminal.svelte.ts`,
`app/src-tauri/tauri.conf.json`.

1. `DESIGN.md`: a copy of the prepared file named in the brief, unchanged.
2. `app.css`, `:root`: a first comment line `/* What each value is for: DESIGN.md. A test keeps the two equal. */`, then the new
   values, everything else as it is:

   ```css
   --bg: #0a0a0a;
   --panel: #121212;
   --panel-2: #1c1c1c;
   --line: #2b2b2b;
   --line-strong: #4a4a4a;
   --text: #ededed;
   --muted: #a3a3a3;
   /* "Your turn", nothing else. */
   --accent: #f2b233;
   --on-accent: #1a1a1a;
   --ok: #4fbf7f;
   --bad: #ec7269;
   --warn: var(--accent);
   /* Every bar of a chart. */
   --data: #338ced;
   ```

   and at the end of `:root`, after `color-scheme: dark;`: `scrollbar-color: var(--line-strong) transparent;`.
3. `app.css`, controls. In `button`: `border-radius: var(--radius-sm)` and
   `transition: background-color 120ms ease-out, border-color 120ms ease-out, color 120ms ease-out;`. Then, in this order:

   ```css
   button:hover:not(:disabled) { border-color: var(--line-strong); }
   /* Not the background: many components set their own for hover, and the press must still show. */
   button:active:not(:disabled) { filter: brightness(1.6); }
   button:disabled { opacity: 0.5; }
   button:disabled, select:disabled { cursor: not-allowed; }

   input, select, textarea { /* as today, with border-radius: var(--radius-sm) */ }
   ::placeholder { color: var(--muted); opacity: 1; }
   select:enabled, summary, label[for], label:has(> input[type="checkbox"]:enabled), input[type="checkbox"]:enabled { cursor: pointer; }
   [aria-invalid="true"] { border-color: var(--bad); }
   input:enabled:hover, select:enabled:hover, textarea:enabled:hover { border-color: var(--line-strong); }
   input:enabled:focus, select:enabled:focus, textarea:enabled:focus { outline: none; border-color: var(--accent); }
   input[type="checkbox"]:focus-visible { outline: 2px solid var(--accent); outline-offset: 1px; }
   ```

   The old rules `button:hover…`, `select:enabled`, `input:focus…` go away.
4. `app.css`, tones and buttons: `.work { color: var(--text); }` before `.ok`. `button.small { padding: 2px 8px; font-size: var(--text-xs); }`.
   Primary and danger:

   ```css
   button.primary { background: var(--accent); color: var(--on-accent); border-color: var(--accent); font-weight: 600; }
   button.primary:hover:not(:disabled) { border-color: var(--accent); filter: brightness(1.08); }
   button.primary:active:not(:disabled) { filter: brightness(0.88); }
   button.danger:hover:not(:disabled), button.danger:focus-visible { border-color: var(--bad); color: var(--bad); }
   ```

   After the `icon-btn` rules, the new classes:

   ```css
   /* A button that reads as a link in a line of text. */
   button.link {
     padding: 0;
     background: transparent;
     border: none;
     font-size: inherit;
     text-decoration: underline var(--line-strong);
     text-underline-offset: 3px;
   }
   button.link:hover:not(:disabled) { text-decoration-color: currentColor; }
   /* One of several, side by side: the chosen one has a ground and an edge, the others are quiet. */
   .seg { display: inline-flex; flex-wrap: wrap; gap: 2px; }
   .seg > button { background: transparent; border-color: transparent; color: var(--muted); }
   .seg > button:hover:not(:disabled) { color: var(--text); }
   .seg > button[aria-selected="true"], .seg > button[aria-pressed="true"] {
     background: var(--panel-2);
     border-color: var(--line-strong);
     color: var(--text);
   }
   /* A list with its actions at the right; they go below when it gets narrow. */
   .entries { list-style: none; margin: 0 0 8px; padding: 0; }
   .entries > li {
     display: flex;
     flex-wrap: wrap;
     gap: 6px 12px;
     justify-content: space-between;
     align-items: flex-start;
     padding: 8px 0;
     border-bottom: 1px solid var(--line);
   }
   .entries .info { flex: 1 1 18rem; min-width: 0; overflow-wrap: anywhere; }
   .entries .buttons { display: flex; flex-wrap: wrap; gap: 6px; align-items: center; }
   /* A list to pick from, one per row. */
   .picks { display: flex; flex-direction: column; gap: 8px; margin-bottom: 12px; }
   .picks > button { display: flex; flex-wrap: wrap; gap: 2px 12px; align-items: baseline; text-align: left; padding: 8px 12px; }
   ```

   `summary` joins `button:focus-visible`. After `.page`: `.page > * { max-width: 860px; }`. `.modal-back` 0.6 instead of 0.55.
   `.tag`: `font-size: var(--text-xs)`; the three rules `.tag.warn/.ok/.bad` become `.tag.warn { border-color: currentColor; }`.
5. `terminal.svelte.ts`: the fallbacks in `colors()` are `#ededed` and `#0a0a0a`;
   `selectionBackground: color("--line-strong", "#4a4a4a")`.
6. `tauri.conf.json`, the window: `"theme": "Dark"`, `"backgroundColor": "#0a0a0a"`.
7. `design.test.mjs` (`node:test`, reads the files with `readFileSync(new URL(…, import.meta.url), "utf8")`):
   - the colors in the front matter of `DESIGN.md` (block `colors:`, lines `  name: "#rrggbb"`, `\r?\n` line ends) equal the custom
     properties of `app.css` whose value is `#rrggbb`, where `primary` is `accent` and `on-primary` is `on-accent`;
   - text, muted, accent, ok and bad have a WCAG contrast of at least 4.5 on bg, panel and panel-2, and on-accent on accent.

Extra check: `cargo check -p mandor-dev --locked -j 2` (the window config is read at build time).

### DR2. Tones, sidebar, header, bar, status line

Files: `app/src/lib/tasks.ts`, `agentstatus.ts`, `tiles.ts`, `ui/Badge.svelte`, `Sidebar.svelte`, `CenterTabs.svelte` (new),
`Conversation.svelte`, `StatusLine.svelte`, `app/src/App.svelte`, `app/tests/agentstatus.test.mjs`.

1. `Tone` is `"work" | "ok" | "bad" | "warn" | "muted"`. `tasks.ts:34` and `agentstatus.ts:117` return `work`; the test at
   `agentstatus.test.mjs:92` expects it. `tasks.ts:49`: the label is `t("Unknown", "Tidak diketahui")`. `tiles.ts:413`: a cancelled task is
   a `note`, not a `warn` (the user did it).
2. `Badge.svelte`: the color comes from the global class of the tone, so the five color rules go away. The box has
   `border: 1px solid var(--line); border-radius: 4px; padding: 0 6px;`; `.badge.warn { border-color: currentColor; }` with the comment
   that only what waits for the user has an edge in its color.
3. `Sidebar.svelte`:
   - `dot={r.status.tone === "work"}`.
   - `groups` also has `waiting`, the number of its `top` rows whose group is `needs_you`. The number shown is `waiting || rows.top.length`,
     class `warn` or `muted`; `title` and an `sr-only` text say `N waiting for you` / `N menunggu kamu` or `N active` / `N aktif`, and the bare
     number is `aria-hidden`. `.pcount` has no box: `margin-right: 4px; font-size: var(--text-xs); font-variant-numeric: tabular-nums;`.
   - After the number an icon button `close` (size 14, classes `icon-btn forget`), `aria-label` `Forget folder NAME` / `Lupakan folder NAME`,
     `title` as the old button. It calls `forget(path)`: the function `forgetCurrent` of `Conversation.svelte:716-731` moves here, for a path, and
     its question names the folder: `Forget NAME? Its local conversation history, picks and marks will be deleted. Your files on disk are
     not touched.` / `Lupakan NAME? Riwayat percakapan lokal, pilihan dan tandanya akan dihapus. File di disk tidak disentuh.` Afterwards the
     focus goes to `[data-after-forget]`, or to the "Open a project folder" button when that is not in the page.
   - The button is seen on the current folder, on hover and with the focus:
     `.forget { opacity: 0; } .phead:hover .forget, .phead.on .forget, .forget:focus-visible { opacity: 1; }`.
   - `nav` is a grid of two columns; `.navitem` is a row (icon, then the label at the left), `gap: 8px; padding: 4px 8px;
     font-size: var(--text-sm);`. `.navitem.on` is `var(--text)` on `panel-2`.
   - `.meta` is 12 px (`var(--text-xs)`).
4. `CenterTabs.svelte`: the tab list of `Conversation.svelte:892-915` with its key handler (`centerTabKey`), `report` and `terminalTitle`. The
   list has the class `seg`, the buttons are 28 px high with `padding: 0 10px; font-size: var(--text-sm);` and lose the class `on`. The dot has
   the class of the tone (`report ? reportTone(report) : "work"`) and `background: currentColor` instead of the inline style.
5. `App.svelte`: `<CenterTabs />` in the header between the title and the panel button, inside the same `{#if}`. The header gets the class
   `joined` while the conversation of a folder is shown: `.joined { border-bottom-color: transparent; }`.
6. `Conversation.svelte`:
   - The bar, in this order: Team select, the names (class `names`) or "Set up a team", Spending Guard, write mode, Verify. "Forget
     folder" and the tab list are gone. The Team select has `title={store.team?.name}`. The write mode starts with a capital letter.
   - Its CSS replaces the rules of `.mode`, `.seg`, `.dot`, `.right` and `.teambar`:

     ```css
     .teambar {
       container-type: inline-size;
       display: flex;
       flex-wrap: wrap;
       gap: 6px 12px;
       align-items: center;
       padding: 0 16px 8px;
       border-bottom: 1px solid var(--line);
       font-size: var(--text-xs);
     }
     .teambar label { display: flex; gap: 6px; align-items: center; color: var(--muted); }
     .teambar select, .teambar button { height: 28px; white-space: nowrap; }
     .teambar select { max-width: 12rem; padding-block: 0; text-overflow: ellipsis; }
     .verify { margin-left: auto; }
     /* The line under the box names the receiver, so the names give way first. */
     @container (max-width: 870px) { .names { display: none; } }
     ```
   - The prompt sign becomes the visible label of the box: `<label class="prompt" for="message"><span aria-hidden="true">›</span><span
     class="sr-only">Message / Pesan</span></label>`, and the textarea has `id="message"` instead of its `aria-label`.
   - `.box` has `border-radius: var(--radius)`. The textarea uses the font of the window (delete `font-family` and `font-size`).
   - `.scope button[aria-pressed="true"]`: only `border-color: var(--line-strong)`.
7. `StatusLine.svelte`: without the team, the main agent, the version and the class `mono`. Texts start with a capital letter: `Running`,
   `Queued`, `Queue paused`, `Codex subscription slot`, `Tokens today` (`Berjalan`, `Antre`, `Antrean dijeda`, `Slot Codex langganan`, `Token hari ini`).
   Running has the class `work` or `muted`. The usage button has the classes `link muted`. The footer has `font-size: var(--text-xs)` and
   `font-variant-numeric: tabular-nums`.

### DR3. Tasks, tiles, right panel

Files: `app/src/lib/TaskBlock.svelte`, `Changes.svelte`, `WorkerTile.svelte`, `ApprovalCard.svelte`, `TerminalTiles.svelte`, `RightPanel.svelte`,
`WorkersPanel.svelte`, `DiffPanel.svelte`, `diff/DiffViewer.svelte`, `ui/Kbd.svelte`, `Markdown.svelte`.

1. `TaskBlock.svelte`:
   - The head: `who` (strong), the agent (muted), a spacer, a `Badge`, Cancel. The badge comes from
     `taskStatus(result?.status ?? view?.state, null, undefined, undefined, approvals.length > 0)`, with a dot for the tone `work`. The dot `●`, the
     words at the right and `statusWords` go away. `.head` may wrap.
   - No line at the left of a task and no blink. `.bubble` has `border-radius: var(--radius)`, `.focused .bubble` the edge `--line-strong`,
     `.you` `margin: 24px 0 12px`.
   - The fold button: `Icon` `chevronDown` or `chevronRight` (14) instead of `▾▸`, then `Worked 0s · 1 step` in one span that never
     wraps or shrinks, then the last line, which shrinks with an ellipsis (`min-width: 0`, no `max-width`). `align-items: center; min-height: 24px`.
   - A task in the state `detached` without steps says `This window does not follow this task.` / `Jendela ini tidak mengikuti tugas ini.`
     (muted), as the last branch of the chain that starts with `lines.length`.
   - The message of a cancelled task is `muted`, not `warn`. A warning reads `Warning: …` / `Peringatan: …` instead of `⚠`.
   - `.steer .small` uses `var(--text-xs)`.
2. `Changes.svelte`: `.card.focused` has the edge `--line-strong`; `.open` has no color of its own; the badge of a conflict is `warn`, like in the
   sidebar.
3. `WorkerTile.svelte`: the header is `strong` title, one span `muted who` with "helper · CLI · login" (also as `title`, empty without a helper), a
   `Badge` (`warn` with an approval, else `work` with a dot while one runs, else `muted`), Cancel, close. `.who { flex: 1 1 0; min-width: 0; }` with
   an ellipsis; everything else `flex: none`; the header still wraps when that does not fit. The rules of `.state` and `.spacer` go away. The
   close button is an `icon-btn` with `<Icon name="close" size={14} />`. `.goal` is `var(--text)` with `font-weight: 600`.
4. `ApprovalCard.svelte`: `.compact .actions button { padding: 2px 6px; }`.
5. `TerminalTiles.svelte`, `RightPanel.svelte`: a divider under the pointer or while it is dragged is `--line-strong`; with the focus it stays amber.
6. `RightPanel.svelte`: the tabs alone are the `tablist`, in an inner `div class="seg"` (label and key handler move with the role); the spacer, the
   key hint and the close button are beside it. `.tab` keeps only its layout; the class `on` goes away. `.count` is plain text with
   `font-variant-numeric: tabular-nums`.
7. `WorkersPanel.svelte`: the local rule of `.link` goes away; `.goal` under the pointer is underlined.
8. `DiffPanel.svelte`: `.seg` is the global one, "Wrap" sits in a `seg` of its own, the class `on` and the rules of `.seg` and `button.on` go away.
   The local rule of `.link` keeps only alignment, weight and ellipsis.
9. `DiffViewer.svelte`: `.hunk` is `--muted`; the `CSS` string gets `--diffs-bg-separator-override: var(--panel-2);`.
10. `Kbd.svelte` and `.code-head` in `Markdown.svelte`: `var(--text-xs)`.

### DR4. Pages, forms, small views

Files: `app/src/lib/Teams.svelte`, `Starters.svelte`, `Settings.svelte`, `Providers.svelte`, `Usage.svelte`, `WorkerTable.svelte`, `ui/Icon.svelte`,
`AgentRows.svelte`, `FirstRun.svelte`, `TeamEditor.svelte`, `UpdateBanner.svelte`, `ProjectFileBanner.svelte`, `TerminalView.svelte`,
`app/tests/design.test.mjs`.

1. `Teams.svelte`: "Your teams" comes before "Start from a template"; without a team it says `No teams yet. Choose a template below.` /
   `Belum ada Tim. Pilih template di bawah.` The templates are a `div class="picks"`; in a button `strong { flex: 1 1 20rem; }` and
   `.muted { flex: 2 1 24rem; }`. `.team` uses `var(--radius)`.
2. `Starters.svelte`: `list` becomes the global `picks`; its two rules go away.
3. `Settings.svelte`: the table of keys becomes `ul class="entries"`. In `info`: a `label for` the field with the variable in `code` (only `code` when the
   system has no key store), its tags or `not set`, and below, muted and small, `Used by: …` / `Dipakai: …`. In `buttons`: the field (220 px wide, no
   `aria-label`), Save, Delete. While `keys` is empty and there is no error: `Loading…` / `Memuat…` with `role="status"`. The rules of
   `.key-actions` go away.
4. `Providers.svelte`: the list uses `entries`; its rules for `ul`, `li`, `.info` and `.buttons` go away.
5. `Usage.svelte`: `periods` becomes `seg`; its two rules go away.
6. `Icon.svelte`: `check: "M5 12.5l4.5 4.5L19 7.5"`. It replaces `✓` in `AgentRows.svelte`, `FirstRun.svelte` and `WorkerTable.svelte` (size 14); `✕` in
   `WorkerTable.svelte` is the icon `close`. There both icons have a `title`: `Can be used` / `Bisa dipakai`, `Cannot be used` / `Tidak bisa dipakai`.
7. `WorkerTable.svelte`: the tag "experimental" is neutral, with the class `ok` only when it is on.
8. `TeamEditor.svelte`: each field in `.row` gets a visible `label` around it (`CLI`, `Login`, `Model`, for a helper first `Role` / `Peran`) and loses its
   `aria-label`; `.row label { display: flex; flex-direction: column; gap: 2px; color: var(--muted); font-size: var(--text-xs); }`, the fields
   in it 14 px, the label of the model grows like its field did, `.row { align-items: flex-end; }`. An issue starts with the word `Problem:` / `Masalah:` or
   `Note:` / `Catatan:` in `strong` instead of `✕` and `ⓘ`.
9. `UpdateBanner.svelte`, `ProjectFileBanner.svelte`: no stripe at the left.
10. `TerminalView.svelte`: the button in the bar is hidden (class `waiting`) also when the terminal failed, because the box below has its own; so the
    label is "Run again" only for `exited`.
11. `design.test.mjs`, a third test: no `.svelte` file under `app/src` has a `#rgb` or `#rrggbb` color or the text `11px;` for a font size.

### DR5. Documents

Files: `README.md`, `CHANGELOG.md`.

1. README, "Three columns": after the sentence that ends with "sit at the bottom of the sidebar." one new sentence: *The × on a folder forgets it: its
   local history goes, your files stay.* The sentence "The middle column is the conversation." becomes *The middle column is the conversation;
   Conversation and Terminal at its top right switch the view.*
2. CHANGELOG, Unreleased, Changed: one entry, in the style of its neighbors: *The window has a new look (`DESIGN.md`): neutral black, and amber only for
   what needs you. The bar over the conversation fits in one row, "Forget folder" is the × on the folder in the sidebar, your teams come before the
   templates, and templates and API keys are rows. The status line shows only what runs and today's tokens; the version is in Settings under About.*

### DR6. Corrections after the first pictures

Found in 60 pictures and by measuring them (1120 x 760 and 760 x 520, both languages, hover, pressed and focus of every control). Each rule was
tried in the running window first. Where a point differs from a task above, this one counts.

Part A, files: `app/src/app.css`, `app/src/App.svelte`, and in `app/src/lib`: `Conversation.svelte`, `TaskBlock.svelte`, `UpdateBanner.svelte`,
`ApprovalCard.svelte`, `ui/Icon.svelte`, `UndoList.svelte`, `ConfirmQuit.svelte`, `Terminals.svelte`, `Changes.svelte`, `WorkersPanel.svelte`, `DiffPanel.svelte`.

1. `app.css`:
   - `button:disabled, select:disabled, input:disabled, textarea:disabled { cursor: not-allowed; }` (a disabled message box showed an arrow).
   - After that block: `summary { padding: 3px 0; }` (24 px high) and
     `summary:hover { text-decoration: underline; text-underline-offset: 3px; }` (it had no hover).
   - `input[type="checkbox"] { margin-left: 0; }`, so that a box lines up with the text above it.
   - After `.page > *`: `.page > :first-child { margin-top: 0; }`, so that every page starts at the same height.
2. `App.svelte` `.banner` and `UpdateBanner.svelte` `.update`: `margin-bottom: 8px;`. The bar of the conversation has no space above it, because it joins the
   header; with a banner in between its fields touched the line of the banner. In `UpdateBanner.svelte` the `summary` uses `var(--text-xs)`.
3. `Conversation.svelte`:
   - The names of the agents show whenever there is room and shrink instead of taking a second row. They get
     `title={mentions.map((m) => `@${mentionLabel(m)}`).join(" ")}` and replace the container rule:

     ```css
     /* Takes what is left and never a second row; the line under the box names the receiver anyway. */
     .names { flex: 1 1 0; min-width: 0; max-width: max-content; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
     @container (max-width: 700px) { .names { display: none; } }
     ```
   - One left and one right edge for the bubbles, the answers and the message box:
     `.transcript { overflow: auto; scrollbar-gutter: stable both-edges; padding: 4px 5px 16px; min-height: 0; }` with the comment
     `/* The gutter on both sides and 5px are the 20px of .inputwrap, so that text and box have the same edges. */`, and `.recv { padding: 4px 0 0; }`.
   - The prompt sign is amber only while the box has the focus: `.prompt { color: var(--muted); … }` and `.box:focus-within .prompt { color: var(--accent); }`.
   - The list of commands and names has two columns: `.sug > .mono:not(:only-child) { flex: 0 0 10rem; }`
     (earlier prompts and file paths have no help text and keep the whole row).
4. `TaskBlock.svelte`: `.task { padding: 2px 0; }` without a margin; the span `last` gets `title={lines[lines.length - 1]?.text}`.
5. `ApprovalCard.svelte`: the icon in front of the title goes away with its rule (an empty square says nothing; the edge and the words do). In
   `ui/Icon.svelte` the path `stop`, which nothing else uses, goes away too.
6. `UndoList.svelte`: `.small { font-size: var(--text-xs); }` without a padding (it moved the last line to the right); `13px` is `var(--text-sm)`.
7. `ConfirmQuit.svelte`: 600px instead of 560px, so that the three buttons fit in one row.
8. At least 24 px high: `Terminals.svelte` `.add { height: 24px; padding: 0 4px; … }`; `Changes.svelte` `.file, .dir { min-height: 24px; }`.
9. `WorkersPanel.svelte`: `.goal` gets `min-height: 24px;`, and `.goal:hover:not(:disabled) { text-decoration: underline; }` without a color. The empty text is
   `No task is running or queued. Tasks that you send from the conversation show here.` /
   `Tidak ada tugas yang berjalan atau antre. Tugas yang kamu kirim dari percakapan muncul di sini.`
10. `DiffPanel.svelte`: the rule `.link:hover…` with the amber color goes away.

Part B, files: in `app/src/lib`: `diff/DiffViewer.svelte`, `diff/pierre-themes.ts`, `WorkerTable.svelte`, `Workers.svelte`, `AgentRows.svelte`, `FirstRun.svelte`,
`TeamEditor.svelte`, `Settings.svelte`, `Usage.svelte`; `app/tests/design.test.mjs`; `DESIGN.md`; `README.md`, `CHANGELOG.md` (DR5).

11. `DiffViewer.svelte`, in the `:host` rule of `CSS`, with the comment that every color of the code must keep 4.5:1 on them and that a test checks it (the
    comment outside the string). The library's own grounds gave 1.96:1:

    ```css
    --diffs-addition-color-override: var(--ok);
    --diffs-deletion-color-override: var(--bad);
    --diffs-bg-addition-override: color-mix(in srgb, var(--ok) 12%, var(--panel));
    --diffs-bg-deletion-override: color-mix(in srgb, var(--bad) 12%, var(--panel));
    --diffs-bg-addition-emphasis-override: color-mix(in srgb, var(--ok) 12%, transparent);
    --diffs-bg-deletion-emphasis-override: color-mix(in srgb, var(--bad) 12%, transparent);
    --diffs-fg-number-override: var(--muted);
    --diffs-bg-separator-override: var(--panel-2);
    ```
12. `pierre-themes.ts`: four colors of the dark theme are too dark on a changed line, so they are replaced while the theme loads:

    ```ts
    // These colors of the theme are too dark on a changed line of a diff (2:1 to 4.2:1).
    const LIGHTER: Record<string, string> = { "#636363": "#a3a3a3", "#737373": "#a3a3a3", "#9d6afb": "#b08cfc", "#d568ea": "#dc7fee" };
    ```

    `"pierre-dark"` loads the theme and returns a copy in which every string that is one of these keys is its value (for example `JSON.parse` with a reviver
    over `JSON.stringify`). `pierre-light` stays as it is.
13. `design.test.mjs`, two tests:
    - The one of DR4 point 11: no `.svelte` file under `app/src` has a color `#rgb` or `#rrggbb` in its `<style>` or in a `style` attribute, or a `font-size: 11px`.
    - Every `settings.foreground` of `themes.getTheme("pierre-dark").load()` has a contrast of at least 4.5 on a changed word: the ground of the word is the emphasis
      over the ground of the line over `panel`, for `ok` and `bad`, with the shares read from `DiffViewer.svelte`.
14. `WorkerTable.svelte`: on 760 px the page scrolled sideways, and the icons sat too high.

    ```css
    /* Fixed, so that a long path gets cut and the page never scrolls sideways. */
    table { table-layout: fixed; }
    th:nth-child(1) { width: 24%; }
    th:nth-child(2) { width: 32%; }
    .name { display: flex; flex-wrap: wrap; gap: 2px 6px; align-items: center; }
    .name .tag { margin-left: 0; }
    .mode { display: flex; gap: 6px; }
    .mode > :first-child { flex: none; display: grid; align-items: center; height: 1lh; }
    .path { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
    ```

    `div class="name"` holds the name and the tag.
15. `Workers.svelte`: `.bar button { flex: none; }`.
16. `AgentRows.svelte`: `.sign { position: absolute; left: 0; top: 4px; display: grid; align-items: center; height: 1lh; font-weight: 700; }`.
17. `FirstRun.svelte`: `li { display: flex; flex-wrap: wrap; gap: 2px 6px; align-items: center; }` (the icon stood on a line of its own); the rule
    `summary { cursor: pointer; }` goes away.
18. `TeamEditor.svelte`: `.row :is(select, input, button) { height: var(--control-h); }`, "Delete" without `small`, the radius of `fieldset` is `var(--radius)`, and
    `14px`, `13px` and `12px` are `var(--text-md)`, `var(--text-sm)` and `var(--text-xs)`.
19. `Settings.svelte`: `label for` only when `store.info?.key_store` (without it there is no field), otherwise only the `code`; Save and Delete of a key without `small`, so
    that they are as high as the field.
20. `Usage.svelte`: `button.goal { … min-height: 24px; }`; `cursor: pointer` of `summary` goes away.

21. `DESIGN.md`, Colors, after the paragraph "An agent at work…": *Code in a diff keeps the colors of its theme. A changed line lies on 12 % of `ok` or `bad`
    over `panel` and a changed word on as much again, and every color of the code keeps 4.5:1 there: four of them are lighter than in the theme
    (`app/src/lib/diff/pierre-themes.ts`), and a test checks all of them.*

Part C, found by clicking every control (`UndoList.svelte`, `Sidebar.svelte`, `App.svelte`):

22. `UndoList.svelte`: `.right { flex: none; margin-left: auto; }`. On 760 px "Close (Esc)" broke into two lines.
23. `Sidebar.svelte`: the fold button of a folder gets `disabled={!!query.trim()}`, because a search shows every folder open and the button did nothing.
24. `App.svelte`, the effect that moves the focus with the right panel: on close the toggle gets the focus only when the browser dropped it
    (`document.activeElement === document.body`). "Review / verify" in the Diff panel lost the focus of its form to the toggle, and Ctrl+J took it out of
    the message box.

## Acceptance

1. `verify.sh` passes.
2. Pictures of all screens at 1120 x 760 and 760 x 520, English and Indonesian: no page scrolls sideways, nothing leaves its box, the bar has one row at
   1120 x 760 also with the longest texts in both languages.
3. Measured in the window: every text, also placeholders and the code in a diff, has at least 4.5:1; amber is only on what D2 names.
4. Every control has a name, a visible label if it is a field, `cursor: pointer` (or `not-allowed`), its own look for hover, pressed and disabled, and a visible
   focus; every control is clicked once, and the list is in the report.
5. The real-window tests of the terminal work pass again, adapted only where a control moved (Forget folder, tab list).
6. The Delivery Gate of antislop for all screens has no FAIL.

## Risks

- A wrong specificity hides hover, focus or the chosen state: checked in the window for each kind of control.
- `container-type` on the bar: its width no longer comes from its content; it is a full-width row, so nothing changes.
- `theme: "Dark"` also sets the title bar on Windows 10 and 11; older Windows is not supported by Mandor.
