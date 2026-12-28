# The controls that were still those of the browser

The fourth part of the look, after `ui-kit.md`, `ui-style.md` and `ui-motion.md`. The owner asked on 2026-12-28 to check again
which components are not in the app yet.

## What the check found

| Place | Now | After |
|---|---|---|
| Scrollbars | wide, with arrow buttons, of Windows | thin and round, like Scroll Area of Bits UI |
| 40 texts and buttons with `title` | the grey tooltip of the browser, next to ours on icon buttons | our tooltip everywhere |
| Tabs, "Unified / Split", time range | made by hand three times; the last two know no arrow keys | one `Segments`, with a ground that slides |
| Write mode | a button that goes to the next mode; the others are hidden | a `Select`, like Team and Spending Guard beside it |
| Suggestions above the message | appear at once | come in like every list |
| Tooltip of the charts in Usage | its own look | the look of the tooltip |
| Chevrons in the sidebar | one icon is swapped for another | one that turns, as in `<details>` |

Good as they are: text fields (they have the look; Bits UI has none), the dividers between terminals, the confirmation of
"Copied" in its button, the full screen picture (needs the top layer of a native dialog).

Not needed: accordion, avatar, breadcrumb, calendar and dates, navigation menu, pagination, PIN, rating, slider.

New features, not part of the look; the owner decides: a menu on the right mouse button, a command palette.

## 1. Scrollbars (`app.css`)

`::-webkit-scrollbar` 10 px, no buttons, track transparent; thumb `line-strong` at 60 %, round, with 2 px of air (transparent border and
`background-clip: padding-box`), at 100 % on hover. `scrollbar-color` must go for browsers that know the pseudo element, because
it wins over it: keep it in `@supports not selector(::-webkit-scrollbar)`. Terminals (xterm) included; the terminal must still
fill its box and no column may lie under the bar.

## 2. One tooltip

- `ui/tip.ts`: an attachment, `{@attach tip(text)}`, `text: string | null | undefined`. It keeps the text for its element and, when the
  element does not already show or say this text, sets `aria-description`. Nothing for an empty text.
- `ui/Tips.svelte`, mounted once by `TooltipProvider`: one Tooltip of Bits UI for all of these elements, anchored to the one under
  the pointer or the one Tab reached. All that `IconButton` learned stays true: 500 ms and then the next ones at once,
  only Tab opens it by focus, Escape does in the window what it does without a tooltip, a click closes it, none under a dialog's
  page, none that takes a click.
- When the text is what the element itself shows (a name, a path, a goal), it appears only if that text is cut off.
- A disabled button that says why must show it too.
- An element that goes away takes its tooltip with it.
- `IconButton` uses the same attachment, so that one mechanism is left. Its tests by hand (`tooltip.mjs`) must still pass.
- `Select` and `Menu`: their property `title` becomes `tip`. The tooltip closes when the list opens.
- Every `title=` outside `lib/ui` becomes this, except the property `title` of `Dialog` and of the icon that is an image
  (WorkerTable: a screen reader needs its name; it gets the tooltip on the `<span>` around it and keeps the name in another way).
- Terminals: a tooltip of a bar may lie over a terminal; it does not move it.

## 3. `ui/Segments.svelte`

`{ items: { id: T; label: string; tip?: string }[]; value: T; onchange: (id: T) => void; label: string; kind: "tabs" | "choice"; disabled ids;
item?: Snippet<[item]> for an icon, a number or a dot; ids of the tab and of its panel }`.
- `tabs`: Tabs of Bits UI; the ids `center-tab-*`, `center-panel-*`, `panel-tab-*`, `panel-panel-*`, the roles, `aria-controls`, arrow keys, Home
  and End stay exactly as they are now, and so does what happens at a disabled tab. The panels stay where they are in the page.
- `choice`: Toggle Group of Bits UI, single; one is always chosen (a press on the chosen one changes nothing); one Tab stop, arrow keys
  move, and what a screen reader hears is "one of several".
- The ground of the chosen one is one element that slides in 150 ms (`transform` and width). At the first drawing and when the
  window changes its size it does not slide. It is right when the row wraps, the language changes, or a number appears in a tab.
- Used by CenterTabs, RightPanel, DiffPanel (view) and Usage (range). "Wrap" in DiffPanel is on or off: a plain button with
  `aria-pressed` in the look of a chosen segment.

## 4. Write mode

In the bar of a conversation a `Select` with the label "Writing" / "Penulisan" before it, like "Team". Options: the three modes in the
order of `WRITE_MODES`, first letter large. Choosing does what the button did (`setWrite` with the same check, the same note in the
conversation). Shift+Tab still goes to the next mode. Tooltip: the help of the chosen mode and "(Shift+Tab)".

## 5. Small ones

- `.suggest` comes in like a list that opens upwards. Only when it opens, not at every letter.
- The tooltip of the charts: the same class as `.ui-tip`, so that color, corners and size come from one rule.
- Sidebar: one chevron, turned by 90° in 150 ms when the folder or "Done" is open.

## Documents and tests

DESIGN.md: Components (one of several, tooltip, select), Motion, Don'ts if a rule changed; no history. CHANGELOG.md, Unreleased, Changed.
`tests/design.test.mjs`: outside `lib/ui` no `title=` on an element of HTML, no `role="tab"`, and no `class="seg"`.

## Acceptance

1. `npm run check`, `npm test`, `npm run build` pass; no test is weakened.
2. The browser checks pass; a check that looks for a `title` or for the old button of the write mode is adapted, not dropped.
3. At 760 x 520, in Indonesian too, nothing is cut off or scrolls sideways, and the bar above the conversation is not higher than now.
