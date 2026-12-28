# Every control from Bits UI

The fifth part, after `ui-rest.md`. The owner decided on 2026-12-28: "Harus full Bits UI". So every control of the window comes
from Bits UI 2.24.4 wherever it has one, through a component of `app/src/lib/ui/`; no page writes a native control.

## Status (2026-12-28)

- Batch 1: done. 154 of 154 tests, no error of `npm run check`, the photos of all pages are the same. The main chunk grew from
  611.55 to 635.33 kB. A conversation with 200 tasks opens 50 to 70 ms later than before (350 to 410 ms before); scrolling and typing are the same.
- Batch 2: done, with all tests and `npm run check`. Its behaviour was tried in jsdom, which has no layout: the browser checks, the photos
  and the speed (points 2 to 4 of Acceptance) are still to be done on Windows.
- Batch 3: done in the same way. Still with the scrollbar of the browser, which looks the same: the three frames that hold terminals
  (`.terminals`, `.tiles`, `.workers`), because a terminal takes its size from them and that has to be seen in the real window first.
- Batch 4: done in the same way. The words, names and roles of all pages, in both languages, are the same as before batch 2, but for
  two that are meant: the suggestions now have a name of their own, and the scrolling text of a dialog is a `div` with the role region instead of a `section`.
- Over the limit: the main chunk is now 696.25 kB, 85 kB more than before batch 1 instead of less than 60 (batch 2: 8, batch 3: 31, batch 4: 22).
- Speed, limit 100 ms for that conversation in all batches together: not measured in a real window. In jsdom it takes 40 to 45 % more time to
  build than after batch 1, most of it for the folds, buttons and tooltips of its tasks, so measure this first on Windows.
- Then: DESIGN.md and CHANGELOG.md (see Documents), an installer, and a try in the real window (WebView2), where nothing of the
  UI work after `f7ec151` has been seen yet.
- Bits UI refuses to bind `undefined`: give a state behind `bind:ref` or `bind:value` a start value.

## Map

| Now | Bits UI | Component of ours |
|---|---|---|
| `<button>`, 118 in 37 files | Button | `ui/Button.svelte` |
| `<input>` 11, `<textarea>` 8 | Input, Textarea | `ui/Input.svelte`, `ui/Textarea.svelte` |
| `<label>` 20 | Label | `ui/Label.svelte` |
| "Wrap", "Reference only" (`aria-pressed`) | Toggle | `ui/Toggle.svelte` |
| the question before something is deleted | Alert Dialog | `ui/Confirm.svelte` |
| the picture on the full window (`<dialog>`) | Dialog | `ui/Dialog.svelte` |
| `<hr>` | Separator | `ui/Separator.svelte` |
| `<details>` 9, folds of the sidebar, "Done", steps, "Show all" | Collapsible | `ui/Fold.svelte` |
| 29 places that scroll | Scroll Area | `ui/Scroll.svelte` |
| suggestions above the message | Command | `ui/Suggestions.svelte` |

Already there: Checkbox, Context Menu, Dialog, Dropdown Menu, Progress, Select, Switch, Tabs, Toggle Group, Tooltip.

Bits UI has none for: the dividers one drags, the terminal (xterm draws itself, its scrollbar too), the code of a diff, tables, charts,
status dots, spinner, `<fieldset>`. They stay. No use in Mandor for: accordion (our folds are independent), aspect ratio, avatar,
calendar, date and time, link preview, menubar, meter, navigation menu, pagination, PIN, popover, radio group (Toggle Group does it),
rating, slider, toolbar.

## Rules for all batches

- Nothing changes for the user in look, size, words, keys, focus or what a screen reader hears, unless it is named here.
- A component passes on `class`, attributes, events and attachments (`tip()`), and gives its element as a bindable `ref`.
- Styles in a page do not reach into a child component: `.box :global(.x)` below an element of that page, never a bare
  `:global(.x)`. After each batch look for rules that match nothing any more.
- Bits UI writes `tabindex="0"` on a Button and ids of its own. A plain button of ours has no `tabindex` (the rule
  `[tabindex="0"]:focus-visible` is for areas), and an `id` given by the page wins.
- Never import `bits-ui/experimental/agent`: it would let a script press every control. A test holds that.

## Batch 1: buttons, fields, toggles, dialogs, separator

1. `Button`: `variant?: "primary" | "danger" | "ghost" | "bare" | "link"`, `small?: boolean`, `type` is "button" unless given. The variant and the size become the
   classes of today, so `app.css` stays. `IconButton`, `Segments`, `Menu`, `ContextMenu` keep what they have; `IconButton` uses `Button`.
2. `Input`, `Textarea`: `bind:value` and the function binding of today (`bind:value={() => a, (v) => b(v)}`) both work; the composer keeps
   its `role="combobox"`, selection, caret and key handling to the letter; input methods (composition) are not disturbed.
3. `Label`: also when it goes round its field.
4. `Toggle`: `pressed`, `onchange`; "Reference only" keeps its words and names.
5. `Confirm`: Alert Dialog, so `role="alertdialog"` with the text as its description; Cancel has the focus, Escape is Cancel, a click beside does
   nothing. All that `ui/Dialog.svelte` learned (Escape stopped on the body, who gets the focus back, no tooltip behind) stays true: share it, do
   not copy it.
6. `Pictures`: the picture opens in `Dialog` with the size it has now (as large as it fits, scrolls inside). `ui/modal.ts` goes when nothing uses it.
7. Test in `tests/design.test.mjs`: outside `lib/ui` no `<button`, `<input`, `<textarea`, `<label`, `<dialog`, `<hr`; nowhere `experimental/agent`.
   Exceptions by name with the reason: the dividers.

## Batch 2: Collapsible

`Fold`: `{ open?: bindable, title: string | Snippet, ... }` and the content. The look of today's `<summary>`: the chevron that turns, words; now a button with
`aria-expanded` and `aria-controls`. The height opens in 150 ms and closes in 100 ms with `--bits-collapsible-content-height`, in every browser, so
the rules for `details` and `interpolate-size` go. A form for headings that are a row of their own (sidebar, "Done", steps) that takes the
trigger's props on the row's button. The transcript must not jump when a fold in it opens. The content of a closed fold is not in the page (as
`{#if}` today) where it was so, and is there but hidden where it was a `<details>`. Test: no `<details`, no hand-written `aria-expanded` for a fold.
A task that moves into "Done" gets a new row there, so a menu that is open on it at that moment closes.

## Batch 3: Scroll Area

`Scroll`: `{ label?: string, axis?: "y" | "both", viewport: bindable ref, ... }`, type "auto" (the bar is there only while the content is larger), 10 px, the look
of today's scrollbar. The viewport is what scrolls: `scrollTop`, `scrollIntoView`, `onscroll`, the pinned end of the transcript and of a worker's log,
and "to the bottom" work on it. `scrollable()` (a tab stop only while it overflows, with a name) moves into it.
- Bits UI puts the content in a `display: table` box: ellipses, `max-width` and wrapping break in it. Set it to `block` with
  `min-width: 0` for `axis="y"`.
- Space for the bar: text does not lie under it; the transcript, the box of the message and the bar above keep their common edges.
- A block with a `label` (code, a table, the output of a check) gets the parts of Bits UI when it overflows for the first time: an answer has
  many of them and most never do.
- The lists of Select, Menu and Context Menu, and the dialog, scroll with it too, if arrow keys still bring the item into view.
- Not the terminal (`.xterm`), not the frames that hold terminals, not the diff viewer's own code, not a `<textarea>`: for them the rule `::-webkit-scrollbar` stays.
- Test: outside `lib/ui` no `overflow: auto` or `scroll`, with these exceptions by name.

## Batch 4: Command

`Suggestions`: Command with `shouldFilter={false}`, List, Viewport and Item; the matching stays ours. The focus stays in the message; the textarea keeps
`aria-controls`, `aria-expanded` and `aria-activedescendant`, which must name the element of the item that is highlighted. Keys as today
(arrows, Tab, Enter, Escape first closes the list). The highlighted item is brought into view.

## Documents

DESIGN.md: the map in Components, short, as the rule "a control comes from lib/ui"; no history. CHANGELOG.md, Unreleased, Changed: one entry at the
end for what a user notices (folds that open smoothly in every browser, scrollbars, a question read as an alert).

## Acceptance for each batch

1. `npm run check`, `npm test`, `npm run build` pass; no test is weakened. The main chunk grows by less than 60 kB in all.
2. All browser checks pass. A check that looks for a native element may be adapted and is then named; none is dropped.
3. Photos of all pages before and after are the same but for what is named here.
4. A conversation with 200 tasks opens and scrolls as fast as before (measured before batch 1 and after each one).
