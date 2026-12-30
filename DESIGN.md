---
version: alpha
name: Mandor
description: A desktop workbench for developers who supervise coding agents. Clean, professional, functional, minimal: grey layers without lines, small quiet controls, and one amber that means "your turn".
colors:
  primary: "#f2f2f3"
  on-primary: "#0d0d0e"
  ground: "#171718"
  bg: "#0d0d0e"
  panel: "#222224"
  panel-2: "#323235"
  line: "#29292c"
  line-input: "#3e3e42"
  line-strong: "#7c7c82"
  text: "#ededee"
  muted: "#a3a3a8"
  ok: "#4cc38a"
  bad: "#ff8396"
  warn: "#f2b233"
  data: "#4a9bf0"
typography:
  title:
    fontFamily: "Inter Variable, Segoe UI Variable, Segoe UI, system-ui"
    fontSize: 16px
    fontWeight: 500
  heading:
    fontFamily: "Inter Variable, Segoe UI Variable, Segoe UI, system-ui"
    fontSize: 13.5px
    fontWeight: 500
  body:
    fontFamily: "Inter Variable, Segoe UI Variable, Segoe UI, system-ui"
    fontSize: 13.5px
    lineHeight: 1.55
  control:
    fontFamily: "Inter Variable, Segoe UI Variable, Segoe UI, system-ui"
    fontSize: 12px
    fontWeight: 450
  caption:
    fontFamily: "Inter Variable, Segoe UI Variable, Segoe UI, system-ui"
    fontSize: 12px
  code:
    fontFamily: "Cascadia Code, Cascadia Mono, Consolas, monospace"
    fontSize: 12px
    fontWeight: 350
rounded:
  row: 5px
  inner: 6px
  frame: 8px
  box: 12px
  dialog: 16px
spacing:
  xs: 4px
  sm: 8px
  md: 12px
  lg: 16px
  xl: 24px
motion:
  state:
    duration: 150ms
    timingFunction: ease-out
components:
  button-primary:
    backgroundColor: "{colors.primary}"
    textColor: "{colors.on-primary}"
    rounded: "{rounded.inner}"
  button:
    backgroundColor: "{colors.panel-2}"
    textColor: "{colors.text}"
    rounded: "{rounded.inner}"
  dialog:
    backgroundColor: "{colors.ground}"
    textColor: "{colors.text}"
    rounded: "{rounded.dialog}"
---

# Mandor design

The values live in `app/src/app.css` as CSS variables; `app/tests/design.test.mjs` keeps this file equal to them. This
file adds what CSS cannot say: what each value is for, and why.

## Overview

**Clean, professional, functional, minimal.** Before anything goes on the screen, ask what the user needs it for right
now. If the answer is "to know that it is there", it waits behind a click, in a tooltip or on its page. A bolder design
takes more away; it does not decorate.

A mandor is the foreman of a building site. One developer hands work to several coding agents, watches them, and decides
about the results. The window is open for hours beside an editor, so it is a workbench and not a showcase: calm, and
clear about one thing, whether an agent needs you.

- Reading: a desktop tool for developers, quiet neutral dark. Energy 1, rhythm 1, motion 1 (of 3).
- Reference: the settings of T3 Code for how smooth it should feel, and Conductor and the Codex app for how small and how
  quiet. What Mandor takes are principles: layers of grey instead of lines, related rows in one rounded box, one line icon
  and a regular word per row, even space, almost no bold. No picture, icon, color or arrangement of theirs is copied.
- What was too much before, so that it does not come back: a top bar of two lines, the model and tokens of a task always
  in view, a frame round every box, buttons of 32 and 40 px, one black for everything.
- Dark only. The window is mostly terminals and diffs, and the CLIs that run in it draw for a dark ground.

## Colors

Neutral greys with hardly a tint, so that the only colors on the screen are the ones that mean something and those the
programs draw themselves. **A layer shows what lies in what, not a line:** the frame of the window (`ground`), the sheet in
it (`bg`), a box on the sheet (`panel`), and what one can press or has chosen (`panel-2`).

| Token | CSS | For | On `bg` | On `panel-2` |
|---|---|---|---|---|
| `ground` | `--ground` | the frame: sidebar, top bar, status line; a terminal, a worker, a dialog | | |
| `bg` | `--bg` | the sheet: the conversation, a page, the right panel; a field and code in a box | | |
| `panel` | `--panel` | a box: rows that belong together, your message, the message box, a list; a field on the sheet | | |
| `panel-2` | `--panel-2` | a button at rest, a hovered or selected row, a mark, a tooltip | | |
| `line` | `--line` | the edge of a dialog, the axis of a chart, a separator in a menu | | |
| `line-input` | `--line-input` | the edge of an open list, the message box you type in, a hovered field, a switch that is off | | |
| `line-strong` | `--line-strong` | the thumb of a scrollbar, the line under a link | | |
| `text` | `--text` | text, the keyboard focus, the edge of the field you type in | 16.6 | 10.9 |
| `muted` | `--muted` | what explains, and an action that can wait | 7.7 | 5.1 |
| `primary` | `--accent` | the one main action, a switch or checkbox that is on, the cursor of a terminal | 17.4 | 11.4 |
| `warn` | `--warn` | your turn and warnings, see below | 10.4 | 6.8 |
| `ok` | `--ok` | the dot of what is ready, installed, done, applied or running; a success message | 8.8 | 5.8 |
| `bad` | `--bad` | failed, refused, about to destroy | 8.3 | 5.4 |
| `data` | `--data` | the bars of a chart, nothing else | 6.7 | 4.4 |

On `ground` and `panel` every text color lies between the two values. `data` colors shapes, not text. `--field` is no color
of its own: it is `panel` on the sheet and `bg` inside a box, so that a field is always one step away from what it lies on.

**Amber means "your turn".** It marks the state "Waiting for you", the number of waiting tasks, a warning to read, and the
logo. It never marks a button, focus, hover, a link, a heading, a selected tab, or something that only runs. If nothing on
the screen is amber, nothing needs you.

Every status has a dot: green for what is ready, installed, done, applied or running, red for what is broken, amber for
what waits for you, grey for what is queued, cancelled, off, not set or unknown. An agent at work is `text` with a green
dot with a ring and the word "Running" or "Working". Color never stands alone: a word is always beside the dot. A finished
task in the sidebar needs no color: a small grey check.

Code in a diff keeps the colors of its theme. A changed line lies on 9 % of `ok` or `bad` over `ground` and a changed word
on as much again, and every color of the code keeps 4.5:1 there: four of them are lighter than in the theme
(`app/src/lib/diff/pierre-themes.ts`), and a test checks all of them.

## Typography

Inter is the font of the window (`@fontsource-variable/inter`, OFL-1.1, one file of Latin letters inside the app): even at 12 to
14 px on every version of Windows. Segoe UI stands in for other scripts. Cascadia is for what a machine reads or wrote: code,
paths, commands, terminals. Never for labels or for what you write to an agent: `@reviewer` is a name, in the font of the
text and a little stronger (`.mention`). Sizes stay close together, from 12 to 16 px. Weight goes from 400 to 550: 450 on a
button, 500 on a name or a title; `muted` and space make the order, not bold. The one large number is the total on the Usage
page, because that page answers "how much". Sentence case everywhere, no uppercase labels.

## Layout

- A grid of 4 px. Things that belong together are 4 or 8 px apart, groups 16 or 24. The space is the separator.
- The window is a frame with a sheet in it. The sidebar, the top bar and the status line lie in the frame; the conversation,
  a page and the right panel are sheets with round corners. On the Terminal tab each terminal is a card of its own, 8 px
  from the next.
- Text to read is at most 46rem wide, a page of forms and lists 760 px, both in the middle of the room they have. A
  terminal or a diff takes all of it.
- The window is at least 760 x 520. At that size nothing is cut off without an ellipsis and a tooltip with the whole text, and no page scrolls
  sideways.
- Mouse and keyboard, no touch. A button or field in a page or dialog is 28 px high; in a bar, a card and as a `.small`
  button 24. A row of a list is 28 px, a row of a box 36, a button that reads as a row at least 24. What looks smaller than
  24 px, such as a switch, a checkbox or a divider, takes the pointer on at least 24 (`::after`).
- The top bar is one row: the folder, its team, its two views. It never names a task: the conversation shows several. How it may write and spend stands in the message box, where
  the task is written; on the Terminal tab, which has no message box, in the top bar. It gets a second row only there and
  only in the smallest windows.
- The status line says only what is so now: what runs, what waits in the queue, what no commit holds yet. Nothing runs, nothing stands there.
  The branch a commit goes to is the one thing that is always so: grey, at the right, and no button.
- The name and logo of Mandor are in the title bar of Windows and at the end of Settings, not a second time in the sidebar. The
  sidebar begins with **Search**, which looks like a field and opens Ctrl+K: there is one search.
- A page answers its one question at the top. What few people look for (the scorecard, the largest tasks, all changes of a
  version) stands below it in a fold, and a column without a value is left out.

## Elevation & Depth

The layers of grey are the depth. Only what floats has a shadow, soft and wide (`--shadow-popover`), and a thin edge: a list,
menu, tip and dialog, and the right panel while it lies over the conversation. A box, a button and the chosen part of `.seg` have
neither. One box has an edge on the page: the question that waits for you, in amber. A dialog has the window behind it
dimmed with 60 % black. Your message to an agent is a filled block; the answer stands on the page itself.

## Shapes

5 px for a key, a checkbox and a row of a list (`--radius-xs`), 6 for a button and a field (`--radius-in`), 8 for a frame
round some of them (`--radius-sm`), 12 for a box, a card and the sheet (`--radius`), 16 for a dialog (`--radius-lg`). What lies
in something has the smaller corner. Round ends only on a switch. The other circles are its thumb, the send button and the
status dot: 8 px, with a ring of 2 px around it while something runs.

## Motion

A change of state moves for 150 ms, ease-out, and a pressed button shrinks to 98 %. A dialog comes in from 95 % of its
size and a list or menu from 4 px above (from below when it opens upwards), both fading in within 150 ms; a page
fades in from 6 px above within 180 ms. A press shows at once, and only the way back takes 150 ms.
A list or menu fades out in 100 ms. A tooltip comes in like a list and goes in 100 ms. A dialog is gone at once, so that it does not hold the focus and the page behind it,
and sidebars and panels do not slide, since each step would resize the terminals. The ground of one of several slides to
the new choice, not when it is first drawn or the window changes its size. A fold opens in height within 150 ms and closes
in 100 ms, and its chevron turns. The suggestions above the message come in like a list. The conversation of a folder comes
in as one piece within 200 ms, from 4 px below; while an agent works, its newest step and then its answer fade in as fast.
Only `opacity`, `transform`, that height and the width of that ground move.

What turns or breathes stands for something that works right now, and a word beside it says what: the ring of
`ui/Spinner.svelte`, the brain of an agent that thinks, the ring round the dot of a running agent, the shape of a conversation that is being read, the bar of a
download of unknown size, and the cursor of a terminal. Nothing else loops, apart from the exception below. Nothing moves over a terminal. All of it stops while the window is hidden
(`.away`) and with `prefers-reduced-motion`, and the still picture says the same.

**An agent that thinks** (`ui/Thinking.svelte`). Mandor's own small brain, 16 px, whose folds light up in turn. It stands before
the words of the running line only while there is no step to show: as soon as the agent reads, edits or runs something, the icon
of that step takes its place. It is nobody's logo, and stays that way: no star, no burst, no color.

One exception, asked for by the owner on 2026-12-27 and varied on 2026-12-29: the card of an agent that waits for a task has a
small picture that moves now and then (`ui/WaitingArt.svelte`) or types its text letter by letter. Which one goes by its role
(`waitingStyle`): a lens for who reviews, a signal for who researches, checks for who tests, a plan that branches for who plans,
shapes for who designs, typing for the others. Each has a rhythm of its own and rests most of the time, so that cards beside each
other do not move in step. It is muted and has a pause button.

## Voice & Content Strategy

- English and Indonesian are written side by side (`t(en, id)`), short and plain; Indonesian says "kamu".
- A button names what it does: "Leave terminals running and quit", not "OK".
- One word has one meaning. **Stop** (Hentikan) ends a task, **Go back** (Kembali) closes a question or a form and changes nothing,
  **Undo** (Urungkan) takes applied changes out again. "Cancel" is not used: it could mean each of them.
- The words for the things in the window. The code, the `mandor` command and the README may use their own names; a text in
  the window does not (`tests/i18n.test.mjs` looks).

  | English | Indonesian | Not |
  | --- | --- | --- |
  | agent, main agent | agen, agen utama | worker, helper, pekerja, pembantu |
  | program | program | worker (for a CLI on this computer) |
  | running | berjalan | jalan |
  | undo | urungkan, diurungkan | di-undo, dibatalkan |
  | the part it may change | bagian yang boleh diubah | scope, cakupan |
  | changes | perubahan | patch |
  | separate copy | salinan terpisah | worktree, private copy |
  | provider, the provider's terms | penyedia, aturan penyedia | provider (in Indonesian), ToS |
  | thinking | tingkat berpikir | effort |
  | from the main agent | dari agen utama | via MCP |
  | beside the clock | di dekat jam | tray |

  A name that a person has to look up stays as it is: `app-server`, `MANDOR_PICTURE`, API key, Git, Diff.
- Short times are `45s 3m 2h 4d` in English and `45 dtk, 3 mnt, 2 jam, 4 hari` in Indonesian, where "1h" reads as an hour.
- An error says what failed and what to do next. An empty place says why it is empty and offers the one thing that fills it.
  While something loads, the line says what.
- Facts only. No numbers without a source, no exclamation marks, no em dash, no emoji, no selling.

## Components

A control comes from `app/src/lib/ui/`, the only place that imports Bits UI, and never straight from the browser:

| For | Take |
|---|---|
| an action | `Button`, `IconButton`, `Toggle` (on or off) |
| a field and its name | `Input`, `Textarea`, `Select`, `Switch`, `Checkbox`, `Label` |
| one of several | `Segments` |
| a list of actions | `Menu`, `ContextMenu` |
| a question or a window over the page | `ask()`, `Confirm`, `Dialog` |
| what opens and closes in its place | `Fold` |
| what scrolls | `Scroll` |
| suggestions for what one types | `Suggestions` |
| a line that parts | `Separator` |
| a web address | `WebLink` |

- **Button.** A small grey block without an edge; the primary one is white. In a bar or a card it is `small`: a quiet word that
  gets its ground under the pointer. A button that reads as a row or a line of text has the class `bare` or `link`. At most one primary per question that waits for
  you. A destructive button stays neutral until the pointer or the focus is on it, and its name says what it ends.
- **One of several** (`ui/Segments.svelte`: tabs, periods, views). One frame around them; the chosen one has a ground that
  slides to the next choice, the others are quiet text. One Tab stop, and the arrow keys, Home and End move inside. Tabs
  select as they move; a choice is taken with Space or Enter. A single setting that is on or off is a `button.toggle`, which
  looks like a chosen one when it is on.
- **Select** (`ui/Select.svelte`). Holds one value of a list, such as the team or how a folder is written. It is as wide as
  its longest option, up to the room it gets. In a bar it is `quiet`: a word and a chevron, and an option may have a `short` name for that place. Every value is in the list: no button that steps to the next one.
- **Fold** (`ui/Fold.svelte`). A chevron and the words, the whole line is the button. For detail that one can do without at first.
- **What scrolls** (`ui/Scroll.svelte`). The bar is 10 px with a round thumb in `line-strong`, no arrow buttons and no track,
  and is there only while there is more to see. A code block or a table that is cut off is a Tab stop with a name while it is.
  Terminals, the frames that hold them, the code of a diff and text fields keep the bar of the browser, with the same look.
- **Suggestions** (`ui/Suggestions.svelte`). Above the message while you type `/`, `@` or a file, one line for each. `/` alone shows
  only what is used often. The focus stays in the
  message, and the highlighted one is always in view.
- **Go to anything** (`Palette.svelte`, Ctrl+K). One field over the page and a list of rows: an icon, the name, a quiet word about it.
  What waits for you comes first. It opens and fills in, and never sends, applies or deletes. It takes no key from a terminal.
- **Switch** (`ui/Switch.svelte`) and **Checkbox** (`ui/Checkbox.svelte`). A switch is a setting that is saved at once; a
  checkbox is a choice in a form or a list, which counts when the form is used.
- **Menu** (`ui/Menu.svelte`). Starts something and holds no value, apart from options of the view that are on or off (`checked`).
  With an icon alone (`⋯`) it holds what is rarely needed, and an item that is not plain has one line of help.
- **Menu on the right button** (`ui/ContextMenu.svelte`; a task and a folder in the sidebar, a file name). Only a shortcut: everything
  in it can also be reached without it (F2 for another name). Never Apply, Undo or Discard in it: those are decided beside the diff. It also opens
  with Shift+F10 and the menu key. A file name has one too. A line parts groups, and what destroys is red only while it is highlighted. Elsewhere the
  right button does nothing: the menu of the browser stays only on a field, selected text, a link and a terminal.
- **Question** (`ask()` of `ui/ask.svelte.ts`). Asked before something is deleted or allowed. The title is the question, the
  action names what it does, and **Go back** has the focus. The program goes on meanwhile: check again after the answer.
- **Status** (`ui/Dot.svelte`, `ui/Badge.svelte`). A dot and a word; the dot is hidden from screen readers. A badge puts
  side by side; only the one that waits for you stands in a box, with an amber line. The word is `text` when all goes
  well, `muted` when nothing happens, and amber or red like its dot. A row of the sidebar has the dot in front, the goal and
  how long ago on the first line, the agent and the word on the second, and no box. The sidebar
  shows what one has to see: what waits, runs, failed, or ended out of sight, which has a dot in `text` colour and a bright title until
  its folder is looked at. Every other task is a single grey line in one fold, History; after 7 days it moves to Archived
  there: out of the way, never deleted. A title in a list leaves out the `@paths` a task starts with
  (`taskTitle()` of `tasks.ts`); the tooltip and the conversation keep them. A task that goes on with another has that one's
  title ("Fix: discounts", "Answer: discounts"), not the words for the agent. Take `store.titleOf()` and `store.statusOf()` for every list.
- **A row that opens** (`Fold` with `row`; an agent in the team editor, a CLI on Workers). Mark, name, a quiet summary, a chevron.
  Closed it says enough to choose; what is changed or looked up is inside. One with a problem is open by itself.
- **First what is used.** Settings shows the programs and keys that are in use or there (`used.ts`), the others in one fold with a name
  that says what is in it. When nothing is in use yet, all of it shows.
- **Ready is not said.** An agent that can start takes no line; one that cannot has a line with the button that solves it (`AgentNeed.svelte`).
- **A new team** (`NewTeam.svelte`). Three places, each a list: main agent, who writes, who checks. Which logins stand there comes from
  Rust (`team::choices`), never from the window. The agents that still need a step stand below; the examples and the editor are behind.
- **Keys and signs** (`Help.svelte`, Ctrl+/). Two short columns, what you press and what it does, without sentences. A new key
  of the window gets a row there. Keys that work without a click leave those of fields, menus, terminals and a button reached
  with Tab alone.
- **Save to Git** (`CommitDialog.svelte`). Stands beside Undo once the changes are in the folder, never before. The dialog names the
  branch and every file, marks a file that holds other changes as well, and says that nothing is sent. The badge of the card is
  "saved in Git" after that, and the button is gone. The words at the right of the status line do it for several tasks
  (`SaveManyDialog.svelte`), one commit each. While a commit holds what was undone here, saving is the white button.
- **Send to GitHub** (`SendDialog.svelte`). Others see what goes, so the question names the repo, the branch and each commit, and
  **Go back** has the focus. Nothing is ever sent without that press, and never by force.
- **Try it** (`TryOut.svelte`). There only when the folder has a command for it. The card says what the program does, opens the
  address it names, and ends it; its output is folded unless it failed.
- **Opening a conversation** shows its last message in the first frame, and it stays there whatever grows, until the user scrolls up.
  What one unfolds stays where it was pressed. Only an older task is a place to go to.
- **Find** (`FindBar.svelte`, Ctrl+F). A bar over the conversation, not a dialog: one reads on while it is open. The place it stands on
  is white on black turned round, the others in the task are grey. The browser's own search never opens.
- **Days and earlier tasks** (`OldTask.svelte`). A grey word and a hairline name the day once there is more than today. A finished
  task of an earlier day is one line with your message, the start of the answer in grey and the time, a failed one with a red dot and its cause once it was seen; only when the folder opens
  is it decided what folds, never under your hands.
- **A failure.** One sentence in plain words on red ground, the step that solves it beside it, and the program's own message folded
  below. Where only the program knows the cause, its first lines are that sentence. Never two messages that say the same.
  Nothing went wrong with a task that you stopped or that never got its turn: then it is a grey sentence without the red ground.
- **A question of an agent.** It is your turn, so the task has the amber word "Needs your answer" and counts like changes that
  wait. What the agent wrote is the question, and **Answer** and **Leave it** stand right below it. While the message in the box is
  the answer, the line under the box says so, with the way to send it as a new task.
- **Points of a review.** Each numbered point of a reviewer has a box to pick it. Once one is picked, one button under the answer names
  the agent that fixes them and how many. It fills the message box and never sends.
- **A selected piece of an answer** (`AskQuote.svelte`). One small button at its end, **Ask about this**, puts it in the message box as a quote.
- **A file name** (`FileMenu.svelte`; in an answer, on a card, in the diff). It looks as before: the right button offers to open it in the
  user's own editor, and Ctrl and a click does it. Never by the type of the file, which could run it.
- **Your message.** Of a long one the first seven lines, and a quiet "Show 113 more lines". One that Mandor wrote on a press of
  yours (`requestLine()` of `tasks.ts`) is one grey line that says what you asked, and opens its words.
- **A line above the message box** (`GitSetup.svelte`, the messages that never got a turn). One sentence and the one button that
  helps. It offers, and nothing in it happens by itself; what can be left alone has a button to close it. Only one of them stands there at a
  time: the check that the project names itself waits for the others.
- **An example in a field** says that it is one ("for example npm test"), or it looks like what was chosen.
- **Task in the conversation.** The mark, the name and the program of the agent, then its answer. How long it took, Copy and
  the details come under the pointer or with Tab; login, model, scope, tokens and steps are in the details. While it runs, one line says
  what it does right now, and opens the steps. While it waits for your permission the card asks, and the line only counts
  the steps so far; before the first step there is none.
- **Changed files.** The card asks: how many files, the state, the list, the buttons. The added and removed lines stand beside
  each file; their sum stands in the heading, of two files or more. While the diff of that task is open in the
  panel, the card is one line and the panel asks, so no button and no list stands twice. While an agent changes them again, the
  state says that in grey, nothing waits for you, and Apply is an ordinary button. Comments that are not sent make sending them
  the one white button. Changes that are in the folder, all of them and with a check that passed, ask nothing any more: one line
  without a card, with a green dot, the name or the number of the files, **Undo**, **Open diff**, and the rest under `⋯`. A press on the
  name opens the list. Once a later task has taken the place of the changes, the card is one grey line that leads to it.
- **Answer of a command.** One at a time, right above the message box, with a button to close it. It goes with the next message;
  a problem with what is in the box goes as soon as that changes. Never in the conversation, which holds tasks.
- **Message box.** The text, and under it how this folder is written, what it may spend, who gets the message, and Send. What
  goes along is in the tooltip of the name, and a press on it opens the model and effort of that agent. The two choices are
  two to four words in full, and their open lists say the rest. Where the room is short the model goes into that tooltip; in
  the smallest windows the icons, "To" and its chevron go too. One line under it says what matters for this message only: what it may
  change, that it answers a question, or that another agent is still writing, with **Send when it is done** beside it. Enter still sends at once.
- **Box for a quick task** (`Quick.svelte`, `quick.rs`). A window of its own, 600 px wide, with one field, the folder, the agent and Send.
  Escape, a click elsewhere, the shortcut and a sent task put it away; what was not sent stays in it. It starts nothing: the main window
  sends what comes from it. What needs a question is asked there, behind **Open in Mandor**.
- **Pictures of a message** (`Thumbs.svelte`). 44 px squares over the text, the same in the box and in the conversation; a press
  shows one in full. While files are dragged over the window the box has a dashed edge and says what letting go does.
- **List of files** (`fileTree()` of `tasks.ts`). By folder. Folders that hold only one folder are joined, and so is a folder with its
  only file; of such a line the folder is `muted` and shortens first.
- **Pick files.** Check marks come before the files only after **Pick files**, in the card and over each file of the diff; the white
  button then counts them. One box over the list is for all files, one before each folder for those in it, and the list is open to
  its end. What was left out stands under the applied files in a quieter tone, and in the diff with a word at its name.
- **Order of a diff** (`diff/order.ts`). What may be wrong comes first: files outside the chosen part, then tests that lost lines, then the
  code, other tests, documentation, lock files. The list on the card stays in the order of the folders.
- **The same change in many files** (`diff/same.ts`). From three files on, when every changed line is the same to the letter. The first
  file stands for the others under a grey line that counts them; "7 other files" opens them. New, deleted, renamed and clashing files are
  never in it, nor tests with code. While files are picked all of them show, because each one is picked by itself.
- **Seen** (`diff/FileMark.svelte`). A check mark at the right of a file's name in the diff folds it. It belongs to that change:
  another version of the file has no mark.
- **Comment on a diff** (`diff/LineComment.svelte`). Under its line, on a grey ground: one field, no frame around it. The + is
  white and only there under the pointer. Enter keeps it. How many wait and who gets them stands in one bar above the diff;
  Ctrl+Enter sends them.
- **Loading** (`ui/Loading.svelte`, `ui/Spinner.svelte`). A turning ring and the words that say what loads. Only a
  conversation also has its faint shape below them (`ui/LoadingTalk.svelte`), because a long one takes a moment and its
  states would jump from unknown to known; elsewhere no skeletons, since everything comes from this computer. The ring shows after 150 ms, so that a quick load does not flash, and its place
  is kept from the start. A button whose action runs has the ring before its words. A place that is already a status region
  takes the ring alone.
- **Progress** (`ui/Progress.svelte`). A 6 px bar for a download, with the numbers in words above it. While the size is
  unknown, a short part travels along it.
- **Tooltip** (`{@attach tip(text)}` of `ui/tip.ts`, shown by `ui/Tips.svelte`; `tip` on a select and a menu). For every
  element, never the `title` of the browser: the name of a button that has only an icon, more about an action, why something
  is disabled, or the whole of a text that is cut off (then only while it is cut off). It comes after 500 ms of the pointer
  (the next ones at once) or with Tab, never with a focus that a script returns, takes no focus and no click, closes on a
  click or an opening list, and the page under a dialog has none. A text that the element does not show or say is also its
  `aria-description`.
- **Number beside a folder.** Amber: so many tasks wait for you. Grey: so many are active.
- **Bar of a terminal or worker.** One line on the card itself: name, what runs, status, then the actions at the right. When it gets narrow, the
  explanations shrink and the name, the status and the actions stay.
- **Box with rows** (`.group` under a `.group-title`). Settings, forms and facts: a small grey heading, then one box; in each row
  the words at the left, the control or the value at the right, and at most one line of help (`.hint`). A value that cannot be kept stays, with a red edge and
  its own reason in red under the words. A table (`table.grid`) is
  the same box. No line between the rows.
- **List with actions** (`.entries`) and **list to pick from** (`.picks`). Rows in one box, not a grid of equal cards: they are read from top to
  bottom, and the name comes first.
- **Dialog.** The title is the question. The text says what happens in each case. The safe choice comes first and has the
  focus; Escape is the same as the safe choice.
- **No question for what can be taken back.** Discard, archive and the like happen at once, and the way back stands in the same
  place. A question is for what is gone for good.
- **A choice for one message or for the team.** What is picked at the message box counts for the next message. What changes
  the team has its own button, which names every folder that uses the team.
- **Installing a program** (`InstallDialog.svelte`). The command stands there before anything runs, with the page it comes
  from. One click starts it, the terminal shows all it says, and Mandor looks for the program itself before it says that it is
  installed. Only a maker's own documented command for the user's account; never admin rights, never a login.
- **Web address** (`ui/WebLink.svelte`). Underlined words that are no real link. A press shows the whole address with the name of
  the site in `text`, and **Copy** and **Open in the browser** below it (`ui/OpenAddress.svelte`). Nothing an agent wrote opens
  with one click, and only http and https can open at all.
- **Steps of a task** (`steps.ts`). An icon for the kind of step, a word for it (Read, Edit, Run) and what it was about, in
  Cascadia when it is a path or a command. The folder of a path is `muted`, so that the name of the file stands out.
- **Marks of the agents** (`ui/AgentMark.svelte`). 20 px, always beside the name of the program and never instead of it, never
  in a button that does something else. It says which program an agent runs and nothing more: never in Mandor's own name,
  icon, installer or pictures of the repository. All of them have one color, that of the text, so that no brand stands out in
  the list. The shape is that of the file: not redrawn, cut or animated, with clear space around it.
  `app/scripts/marks.txt` names the source of each file and whose trademark it is. OpenCode's brand page allows this use;
  its logo keeps its own two greys, as that page asks. The files of Claude Code, Codex and Antigravity come from Lobe Icons, whose license is not a
  permission from the owners of the marks: if one of them objects, that logo goes at once and two letters on `panel-2` take
  its place, as omp has now.
- **Icons.** Mandor's own line icons (`ui/Icon.svelte`), only where they replace a word that everybody knows or stand before a
  word to make a list quick to read. A square button
  with only an icon is `ui/IconButton.svelte`: its name (`aria-label`) also shows in its tooltip.
  An icon that carries meaning alone is an image with a name (`label`) and a tooltip around it.
- **Focus.** White (`--text`): a 2 px outline around buttons and regions, inward on rows and regions, and the edge of the
  field you type in.

## Do's and Don'ts

- Do take something away before you add something. Do reuse a token and a class of `app.css`; a new one needs a reason in this
  file.
- Don't part things with a line, or put a frame round a box, where space or a layer does it.
- Don't use a control of the browser on a page, such as `<button>`, `<select>`, `<details>` or `confirm`: take the component
  of `ui/`. A test holds that.
- Do try every new view at 760 x 520, with long names, without data, with an error, and with the keyboard only.
- Don't use amber for decoration, buttons or focus, or a second color to rank things.
- Don't add gradients, glass, glow, patterns, illustrations or a stripe at the left edge. The exceptions: the pictures of an
  agent that waits, and 20 px above the message
  box, where the conversation fades into the ground instead of being cut through a line of text.
- Don't hide a cause or a next step in a tooltip.
