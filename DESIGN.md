---
version: alpha
name: Mandor
description: A desktop workbench for developers who supervise coding agents. Neutral black and white, round corners, and one amber that means "your turn".
colors:
  primary: "#f5f5f5"
  on-primary: "#0d0d0d"
  bg: "#0d0d0d"
  panel: "#141414"
  panel-2: "#27272a"
  line: "#262626"
  line-input: "#343434"
  line-strong: "#6a6a6a"
  text: "#f2f2f2"
  muted: "#b3b3b3"
  ok: "#4fbf7f"
  bad: "#f55b75"
  warn: "#f2b233"
  data: "#338ced"
typography:
  title:
    fontFamily: "Segoe UI Variable, Segoe UI, system-ui"
    fontSize: 18px
    fontWeight: 600
  heading:
    fontFamily: "Segoe UI Variable, Segoe UI, system-ui"
    fontSize: 15px
    fontWeight: 600
  body:
    fontFamily: "Segoe UI Variable, Segoe UI, system-ui"
    fontSize: 14px
    lineHeight: 1.5
  control:
    fontFamily: "Segoe UI Variable, Segoe UI, system-ui"
    fontSize: 13px
  caption:
    fontFamily: "Segoe UI Variable, Segoe UI, system-ui"
    fontSize: 12px
  code:
    fontFamily: "Cascadia Code, Cascadia Mono, Consolas, monospace"
    fontSize: 13px
rounded:
  row: 5px
  inner: 7px
  control: 9px
  box: 12px
  dialog: 20px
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
    rounded: "{rounded.control}"
  button:
    backgroundColor: "{colors.panel-2}"
    textColor: "{colors.text}"
    rounded: "{rounded.control}"
  dialog:
    backgroundColor: "{colors.bg}"
    textColor: "{colors.text}"
    rounded: "{rounded.dialog}"
---

# Mandor design

The values live in `app/src/app.css` as CSS variables; `app/tests/design.test.mjs` keeps this file equal to them. This
file adds what CSS cannot say: what each value is for, and why.

## Overview

A mandor is the foreman of a building site. One developer hands work to several coding agents, watches them, and decides
about the results. The window is open for hours beside an editor, so it is a workbench and not a showcase: calm, dense, and
clear about one thing, whether an agent needs you.

- Reading: a desktop tool for developers, quiet neutral black. Energy 1, rhythm 1, motion 1 (of 3).
- Reference: the dark version of the examples on bits-ui.com: neutral black and white, round corners, small hard shadows,
  large controls. Its values are used in `app.css`; the amber, the words and the layout are Mandor's own.
- Dark only. The window is mostly terminals and diffs, and the CLIs that run in it draw for a dark ground.

## Colors

Neutral greys without a tint, so that the only colors on the screen are the ones that mean something and those the
programs draw themselves.

| Token | CSS | For | On `bg` | On `panel-2` |
|---|---|---|---|---|
| `bg` | `--bg` | the page, the conversation, a terminal, fields, lists, dialogs | | |
| `panel` | `--panel` | sidebar, bars, boxes | | |
| `panel-2` | `--panel-2` | a button at rest, a hovered or selected row, the edge of a list | | |
| `line` | `--line` | separators and the edge of a box | | |
| `line-input` | `--line-input` | the edge of a field, a list to open, a checkbox, a tag | | |
| `line-strong` | `--line-strong` | the edge of a hovered field | | |
| `text` | `--text` | text, the keyboard focus, the edge of the field you type in | 17.4 | 13.3 |
| `muted` | `--muted` | what explains, never what decides | 9.3 | 7.1 |
| `primary` | `--accent` | the primary button, a switch or checkbox that is on, the prompt sign, the cursor of a terminal | 17.8 | 13.7 |
| `warn` | `--warn` | your turn and warnings, see below | 10.4 | 7.9 |
| `ok` | `--ok` | the dot of what is ready, installed, done, applied or running; a success message | 8.4 | 6.4 |
| `bad` | `--bad` | failed, refused, about to destroy | 6.1 | 4.7 |
| `data` | `--data` | the bars of a chart, nothing else | 5.7 | 4.3 |

On `panel` every text color lies between the two values. `data` colors shapes, not text.

**Amber means "your turn".** It marks the state "Waiting for you", the number of waiting tasks, a warning to read, and the
logo. It never marks a button, focus, hover, a link, a heading, a selected tab, or something that only runs. If nothing on
the screen is amber, nothing needs you.

Every status has a dot: green for what is ready, installed, done, applied or running, red for what is broken, amber for
what waits for you, grey for what is queued, cancelled, off, not set or unknown. An agent at work is `text` with a green
dot with a ring and the word "Running" or "Working". Color never stands alone: a word is always beside the dot.

Code in a diff keeps the colors of its theme. A changed line lies on 11 % of `ok` or `bad` over `panel` and a changed word
on as much again, and every color of the code keeps 4.5:1 there: four of them are lighter than in the theme
(`app/src/lib/diff/pierre-themes.ts`), and a test checks all of them.

## Typography

Segoe UI Variable is the font of Windows: nothing to download, sharp at 12 to 14 px, at home beside other programs. Cascadia
is for what a machine reads or wrote: code, paths, commands, terminals. Never for labels or for what you write to an agent.
Sizes stay close together, from 12 to 18 px; weight and `muted` make the order. The one large number is the total on the
Usage page, because that page answers "how much". Sentence case everywhere, no uppercase labels.

## Layout

- A grid of 4 px. Things that belong together are 4 or 8 px apart, groups 16 or 24. The space is the separator; a line comes
  only where two surfaces scroll on their own.
- Text to read is at most 46rem wide, a page of forms and lists 860 px. A terminal or a diff takes all the room there is.
- The window is at least 760 x 520. At that size nothing is cut off without an ellipsis and a tooltip with the whole text, and no page scrolls
  sideways.
- Mouse and keyboard, no touch. A button or field in a page or dialog is 40 px high; in a bar and as a `.small` button 32;
  in the bar of a terminal or worker 28. A row of a list is 36 px, a button that reads as a row at least 24. The top bar is
  48 px.

## Elevation & Depth

Three greys, thin lines and small hard shadows show what lies in what. A button and the chosen part of `.seg` have
`--shadow-mini`, a box that stands alone in a page `--shadow-card`, a list, menu, tip and dialog `--shadow-popover`, and a
switch that is off `--shadow-inset`. A dialog has the window behind it dimmed with 80 % black. The right panel has a shadow
only while it lies over the conversation.

## Shapes

5 px for a tag, a key, a checkbox and a row of a list (`--radius-xs`), 7 for what lies in a control and for small buttons
(`--radius-in`), 9 for a control (`--radius-sm`), 12 for a box or list (`--radius`), 20 for a dialog (`--radius-lg`). Round
ends only on a switch. The other circles are its thumb and the status dot: 8 px, with a ring of 2 px around it
while something runs.

## Motion

A change of state moves for 150 ms, ease-out, and a pressed button shrinks to 98 %. A dialog comes in from 95 % of its
size and a list or menu from 4 px above (from below when it opens upwards), both fading in within 150 ms; a page fades in.
A list or menu fades out in 100 ms. A tooltip comes in like a list and goes in 100 ms. A dialog is gone at once, so that it does not hold the focus and the page behind it,
and sidebars and panels do not slide, since each step would resize the terminals. The ground of one of several slides to
the new choice, not when it is first drawn or the window changes its size. A fold opens in height within 150 ms and closes
in 100 ms, and its chevron turns. The suggestions above the message come in like a list. Only `opacity`, `transform`, that height and the width of that ground
move.

What turns or breathes stands for something that works right now, and a word beside it says what: the ring of
`ui/Spinner.svelte`, the ring round the dot of a running agent, the bar of a download of unknown size, and the cursor of a
terminal. Nothing else loops. Nothing moves over a terminal. `prefers-reduced-motion` stops all of it, and the still picture
says the same.

One exception, asked for by the owner on 2026-12-27: the tile of an agent that waits for a task types its text letter by
letter, to make the wait more lively. It is muted, has a pause button, stops when the window is hidden, and stands still
with `prefers-reduced-motion`.

## Voice & Content Strategy

- English and Indonesian are written side by side (`t(en, id)`), short and plain; Indonesian says "kamu".
- A button names what it does: "Leave terminals running and quit", not "OK".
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

- **Button.** Grey without a visible edge; the primary one is white. A button that reads as a row or a line of text has
  the class `bare` or `link` and no size, shadow or weight of its own. At most one primary per question that waits for
  you. A destructive button stays neutral until the pointer or the focus is on it, and its name says what it ends.
- **One of several** (`ui/Segments.svelte`: tabs, periods, views). One frame around them; the chosen one has a ground that
  slides to the next choice, the others are quiet text. One Tab stop, and the arrow keys, Home and End move inside. Tabs
  select as they move; a choice is taken with Space or Enter. A single setting that is on or off is a `button.toggle`, which
  looks like a chosen one when it is on.
- **Select** (`ui/Select.svelte`). Holds one value of a list, such as the team or how a folder is written. It is as wide as
  its longest option, up to the room it gets. Every value is in the list: no button that steps to the next one.
- **Fold** (`ui/Fold.svelte`). A chevron and the words, the whole line is the button. For detail that one can do without at first.
- **What scrolls** (`ui/Scroll.svelte`). The bar is 10 px with a round thumb in `line-strong`, no arrow buttons and no track,
  and is there only while there is more to see. A code block or a table that is cut off is a Tab stop with a name while it is.
  Terminals, the frames that hold them, the code of a diff and text fields keep the bar of the browser, with the same look.
- **Suggestions** (`ui/Suggestions.svelte`). Above the message while you type `/`, `@` or a file. The focus stays in the
  message, and the highlighted one is always in view.
- **Switch** (`ui/Switch.svelte`) and **Checkbox** (`ui/Checkbox.svelte`). A switch is a setting that is saved at once; a
  checkbox is a choice in a form or a list, which counts when the form is used.
- **Menu** (`ui/Menu.svelte`). Starts something and holds no value.
- **Menu on the right button** (`ui/ContextMenu.svelte`; a task and a folder in the sidebar). Only a shortcut: everything
  in it can also be reached without it. Never Apply, Undo or Discard in it: those are decided beside the diff. It also opens
  with Shift+F10 and the menu key. A line parts groups, and what destroys is red only while it is highlighted. Elsewhere the
  right button does nothing: the menu of the browser stays only on a field, selected text, a link and a terminal.
- **Question** (`ask()` of `ui/ask.svelte.ts`). Asked before something is deleted or allowed. The title is the question, the
  action names what it does, and Cancel has the focus. The program goes on meanwhile: check again after the answer.
- **Status** (`ui/Dot.svelte`, `ui/Badge.svelte`). A dot and a word; the dot is hidden from screen readers. A badge puts
  both in a 5 px box with a thin line, which is amber only when it waits for you. The word is `text` when all goes well,
  `muted` when nothing happens, and amber or red like its dot.
- **Loading** (`ui/Loading.svelte`, `ui/Spinner.svelte`). A turning ring and the words that say what loads; no skeletons,
  since everything comes from this computer. The ring shows after 150 ms, so that a quick load does not flash, and its place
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
- **Bar of a terminal or worker.** One line: name, what runs, status, then the actions at the right. When it gets narrow, the
  explanations shrink and the name, the status and the actions stay.
- **List with actions** (`.entries`) and **list to pick from** (`.picks`). Rows, not a grid of equal cards: they are read from top to
  bottom, and the name comes first.
- **Dialog.** The title is the question. The text says what happens in each case. The safe choice comes first and has the
  focus; Escape is the same as the safe choice.
- **Icons.** Mandor's own line icons (`ui/Icon.svelte`), only where they replace a word that everybody knows. A square button
  with only an icon is `ui/IconButton.svelte`: its name (`aria-label`) also shows in its tooltip.
  An icon that carries meaning alone is an image with a name (`label`) and a tooltip around it.
- **Focus.** White (`--text`): a 2 px outline around buttons and regions, inward on rows and regions, and the edge of the
  field you type in.

## Do's and Don'ts

- Do reuse a token and a class of `app.css`. A new one needs a reason in this file.
- Don't use a control of the browser on a page, such as `<button>`, `<select>`, `<details>` or `confirm`: take the component
  of `ui/`. A test holds that.
- Do try every new view at 760 x 520, with long names, without data, with an error, and with the keyboard only.
- Don't use amber for decoration, buttons or focus, or a second color to rank things.
- Don't add gradients, glass, glow, patterns, illustrations or a stripe at the left edge.
- Don't hide a cause or a next step in a tooltip.
