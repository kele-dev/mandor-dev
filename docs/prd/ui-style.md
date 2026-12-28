# The look of the Bits UI site in Mandor

## Goal

Every page of the window takes the look of the examples on bits-ui.com, in its dark version: neutral black and white,
rounder corners, small hard shadows, larger controls. The owner chose this on 2026-12-28. Source of the values:
`docs/src/lib/styles/app.css` and `docs/src/lib/components/demos/*` of huntabyte/bits-ui (MIT), commit `43734b6`.

## Not in this part

- No light theme: the terminals and diffs are drawn for a dark ground.
- No new font. The site uses Inter and JetBrains Mono from Google Fonts; Mandor loads nothing from the internet.
- No change of behavior, texts, order or layout of a page, apart from what the new sizes need.
- No Tailwind and no copied components: only values, in `app.css`.

## Decisions

1. **Amber stays only for "your turn"**: the state "Waiting for you", the number of waiting tasks, a warning to read, and
   the logo. The primary button, the keyboard focus, the field you type in and the cursor of a terminal become white.
   So `--accent` becomes white and `--warn` gets the amber as its own value.
2. **Sizes are the smaller ones of the site.** Its large controls are 48 px; at 760 x 520 that leaves no room. Forms use its
   smaller size, 40 px. Bars and `.small` buttons use 32 px, bars of terminals and workers 28 px.
3. **`bad` is lighter than on the site** (`#f43e5c` there): as text on `panel-2` that has a contrast of 4.05, and 4.5 is needed.
4. **Changed lines in a diff** lie on 11 % instead of 12 %, because `panel` is lighter: with 12 % one color of the code
   falls to 4.39.

## Tokens (`app/src/app.css`, `:root`)

| Token | Now | New | On the site |
|---|---|---|---|
| `--bg` | `#0a0a0a` | `#0d0d0d` | background |
| `--panel` | `#121212` | `#141414` | background-alt |
| `--panel-2` | `#1c1c1c` | `#27272a` | muted |
| `--line` | `#2b2b2b` | `#262626` | border-card, on `bg` and `panel` |
| `--line-input` | (new) | `#343434` | border-input: the edge of a field, a list, a checkbox, a tag |
| `--line-strong` | `#4a4a4a` | `#6a6a6a` | border-input-hover |
| `--text` | `#ededed` | `#f2f2f2` | foreground |
| `--muted` | `#a3a3a3` | `#b3b3b3` | foreground-alt |
| `--accent` | `#f2b233` | `#f5f5f5` | dark: the primary button |
| `--on-accent` | `#1a1a1a` | `#0d0d0d` | background |
| `--warn` | `var(--accent)` | `#f2b233` | (Mandor's own) |
| `--ok`, `--data` | | unchanged | |
| `--bad` | `#ec7269` | `#f55b75` | destructive, lighter |
| `--radius-xs` | (new) | `5px` | radius-button: tag, key, row of a list |
| `--radius-in` | (new) | `7px` | what lies in a control, and `.small` buttons |
| `--radius-sm` | `6px` | `9px` | radius-input: controls |
| `--radius` | `8px` | `12px` | rounded-xl: boxes, lists, menus |
| `--radius-lg` | (new) | `20px` | radius-card-lg: dialogs |
| `--control-h` | `32px` | `40px` | spacing-input-sm |
| `--control-h-sm` | (new) | `32px` | |
| `--shadow-mini` | (new) | `0 1px 0 1px rgba(0, 0, 0, 0.3)` | shadow-mini |
| `--shadow-inset` | (new) | `inset 0 1px 0 0 rgba(0, 0, 0, 0.5)` | shadow-mini-inset |
| `--shadow-card` | (new) | `0 2px 0 1px rgba(0, 0, 0, 0.4)` | shadow-card |
| `--shadow-popover` | (new) | `0 7px 12px 3px rgba(0, 0, 0, 0.3)` | shadow-popover |

`app/src-tauri/tauri.conf.json` `backgroundColor` and the fallbacks in `app/src/lib/terminal.svelte.ts` follow `--bg`, `--text` and
`--accent`. `DiffViewer.svelte`: the four shares become 11 %.

## Controls

- **Button**: `panel-2`, no visible edge (`border-color: transparent`), `radius-sm`, `shadow-mini`, weight 500, height
  `control-h`. Hover: `color-mix(in srgb, var(--text) 10%, var(--panel-2))`. Pressed: `transform: scale(0.98)` in place of the
  brightness. Changes take 150 ms.
- **`.small`**: `control-h-sm`, `radius-in`, `text-sm`. In the bar of a terminal or worker 28 px.
- **`.primary`**: `accent` with `on-accent`, weight 600; hover 95 % of `accent`.
- **`.danger`**: as today: neutral, `bad` as text and edge on hover and focus.
- **`.ghost`, `.icon-btn`, `.link`**: no shadow; hover `panel-2`. An icon button is 32 px, in a terminal bar 28.
- **Field, `.ui-select`**: `bg`, edge `line-input`, `radius-sm`, padding 0 12px, height `control-h`, no shadow. Hover
  `line-strong`, focus edge `text`. A text area keeps its own height and gets 8px 12px.
- **`.seg`** (tabs, periods, views): one container with `bg`, edge `line-input`, `radius-sm`, padding 3px. Inside:
  `radius-in`, weight 600, `muted`; the chosen one `panel-2`, `text`, `shadow-mini`, no edge.
- **List and menu**: `bg`, edge `panel-2`, `radius`, `shadow-popover`, padding 6px 4px. A row is 36 px high (28 in `.ui-heading`),
  `radius-xs`, padding 0 8px 0 12px; the highlighted one `panel-2` without an edge.
- **Switch**: 44 x 26 px, round. Off: `color-mix(in srgb, var(--text) 10%, var(--bg))` with `shadow-inset`; on: `accent`. The thumb
  is a circle of 20 px, `text` when off and `on-accent` when on.
- **Checkbox**: 20 px, `radius-xs`, edge `line-input`, ground `bg`; on: `accent` with an `on-accent` tick.
- **Focus**: `outline: 2px solid var(--text); outline-offset: 2px` on buttons, `-2px` on regions as today. Where a scrolling
  container cuts it off, give the container room or use `-2px`.
- **Dialog**: `bg`, edge `line-input`, `radius-lg`, `shadow-popover`, padding 24px, title 18px. The window behind is dimmed with 80 %
  black. The content may not run over the round corners when it scrolls.
- **Boxes** (team, changes, approval, project file, task bubble, picks, fieldset, composer): `radius`, `panel`, edge
  `line`, `shadow-card` on those that stand alone in a page. The rows of `.picks` hover to `panel-2`.
- **Badge, tag, key**: `radius-xs`, edge `line-input`. `Kbd` gets the shadow `0 2px 0 0 rgba(255, 255, 255, 0.07)` in place of its
  thicker lower edge.
- **Rows of the sidebar**: `radius-sm`; the chosen one `panel-2`.

## Motion

A dialog and a list come in within 150 ms: `opacity` from 0 and `transform` from `scale(0.95)` (dialog) or
`translateY(-4px)` (list, menu; upwards when it opens above). Nothing on the way out. `prefers-reduced-motion` stays as it is.

## Files

`app/src/app.css` carries nearly everything. In the components: replace own corners (`4px` to `radius-xs`), own heights and
own borders by the tokens, and remove what `app.css` now does. `DESIGN.md`: front matter, Overview (the reference is now the
Bits UI site), Colors with the measured contrasts, Layout (heights), Elevation, Shapes (round ends only on a switch), Motion,
Components (Button, Focus), Don'ts; it must describe the new state, without history. `CHANGELOG.md`, Unreleased, Changed.

## Acceptance

1. `npm run check`, `npm test`, `npm run build` pass; no test is weakened.
2. Amber is only on what waits for the user, on warnings and in the logo.
3. At 760 x 520 no page scrolls sideways, no text is cut off without an ellipsis, the composer is visible, and a terminal has at
   least 80 px of height below its bar.
4. Every focus outline is visible on all four sides.
5. Text has a contrast of at least 4.5 on every ground it lies on.
6. The browser checks of the UI kit still pass.
