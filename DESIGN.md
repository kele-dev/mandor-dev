---
version: alpha
name: Mandor
description: A desktop workbench for developers who supervise coding agents. Neutral black, thin lines, and one amber that means "your turn".
colors:
  primary: "#f2b233"
  on-primary: "#1a1a1a"
  bg: "#0a0a0a"
  panel: "#121212"
  panel-2: "#1c1c1c"
  line: "#2b2b2b"
  line-strong: "#4a4a4a"
  text: "#ededed"
  muted: "#a3a3a3"
  ok: "#4fbf7f"
  bad: "#ec7269"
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
  tag: 4px
  control: 6px
  box: 8px
  dialog: 10px
spacing:
  xs: 4px
  sm: 8px
  md: 12px
  lg: 16px
  xl: 24px
motion:
  state:
    duration: 120ms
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
    backgroundColor: "{colors.panel}"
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
- Reference: the restraint of T3 Code (neutral surfaces, thin lines, one accent). Not its look: the amber, the words and the
  layout are Mandor's own.
- Dark only. The window is mostly terminals and diffs, and the CLIs that run in it draw for a dark ground.

## Colors

Neutral greys without a tint, so that the only colors on the screen are the ones that mean something and those the
programs draw themselves.

| Token | CSS | For | On `bg` | On `panel-2` |
|---|---|---|---|---|
| `bg` | `--bg` | the page, the conversation, a terminal | | |
| `panel` | `--panel` | sidebar, bars, dialogs, inputs | | |
| `panel-2` | `--panel-2` | a control at rest, a hovered or selected row | | |
| `line` | `--line` | every separator and the edge of a control | | |
| `line-strong` | `--line-strong` | the edge of a hovered or selected control | | |
| `text` | `--text` | text | 16.9 | 14.6 |
| `muted` | `--muted` | what explains, never what decides | 7.8 | 6.8 |
| `primary` | `--accent` | your turn, see below | 10.6 | 9.1 |
| `ok` | `--ok` | done, applied | 8.6 | 7.4 |
| `bad` | `--bad` | failed, refused, about to destroy | 6.8 | 5.8 |
| `data` | `--data` | the bars of a chart, nothing else | 5.8 | 5.0 |

**Amber means "your turn".** It marks the one button that moves the work on, an agent or a change that waits for you, a
warning to read, the keyboard focus, and the place where you type. It never marks hover, a link, a heading, a selected
tab, or something that only runs. If nothing on the screen is amber, nothing needs you.

An agent at work is `text` with a dot and the word "Running" or "Working". Color never stands alone: a word is always
beside it.

Code in a diff keeps the colors of its theme. A changed line lies on 12 % of `ok` or `bad` over `panel` and a changed word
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
- The window is at least 760 x 520. At that size nothing is cut off without an ellipsis and a title, and no page scrolls
  sideways.
- Mouse and keyboard, no touch: controls are at least 24 px high, the main ones 28 to 32.

## Elevation & Depth

Flat. Three greys and thin lines show what lies in what. A dialog has the dimmed window behind it; the right panel has a
shadow only while it lies over the conversation.

## Shapes

4 px for a tag, 6 for a control, 8 for a box, 10 for a dialog. No pills: a round end says nothing here. The only circle is
the status dot.

## Motion

Only a change of state moves, for 120 ms. Nothing pulses, blinks or loops, except the cursor of a terminal; a running
agent shows it by its words and its output. Nothing moves over a terminal. `prefers-reduced-motion` turns all of it off.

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

- **Button.** At most one primary per question that waits for you. A destructive button stays neutral until the pointer or the
  focus is on it, and its name says what it ends.
- **One of several** (`.seg`: tabs, periods, views). The chosen one has a ground and an edge, the others are quiet text.
- **Select** (`ui/Select.svelte`). Holds one value of a list. It is as wide as its longest option.
- **Switch** (`ui/Switch.svelte`) and **Checkbox** (`ui/Checkbox.svelte`). A switch is a setting that is saved at once; a
  checkbox is a choice in a form or a list, which counts when the form is used.
- **Menu** (`ui/Menu.svelte`). Starts something and holds no value.
- **Question** (`ask()` of `ui/ask.svelte.ts`). Asked before something is deleted or allowed. The title is the question, the
  action names what it does, and Cancel has the focus. The program goes on meanwhile: check again after the answer.
- `ui/` is the only place that imports Bits UI. A page uses these components instead of the controls of the browser.
- **Status** (`ui/Badge.svelte`). A word in a 4 px box with a thin line; the line is amber only when it waits for you, and a dot
  comes in front only while something runs.
- **Number beside a folder.** Amber: so many tasks wait for you. Grey: so many are active.
- **Bar of a terminal or worker.** One line: name, what runs, status, then the actions at the right. When it gets narrow, the
  explanations shrink and the name, the status and the actions stay.
- **List with actions** (`.entries`) and **list to pick from** (`.picks`). Rows, not a grid of equal cards: they are read from top to
  bottom, and the name comes first.
- **Dialog.** The title is the question. The text says what happens in each case. The safe choice comes first and has the
  focus; Escape is the same as the safe choice.
- **Icons.** Mandor's own line icons (`ui/Icon.svelte`), only where they replace a word that everybody knows. A button without
  text has a name (`aria-label` and `title`).
- **Focus.** Amber: a 2 px outline around buttons and regions, the border of the field you type in.

## Do's and Don'ts

- Do reuse a token and a class of `app.css`. A new one needs a reason in this file.
- Don't use a browser `<select>`, checkbox or `confirm` on a page: take the component of `ui/`.
- Do try every new view at 760 x 520, with long names, without data, with an error, and with the keyboard only.
- Don't use amber for decoration, or a second color to rank things.
- Don't add gradients, glass, glow, patterns, illustrations or a stripe at the left edge.
- Don't hide a cause or a next step in a tooltip.
