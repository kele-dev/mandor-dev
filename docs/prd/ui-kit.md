# One set of controls (Bits UI)

## Goal

Every control of the window looks and behaves the same, because it comes from one place: `app/src/lib/ui/`. Behaviour
(keyboard, focus, screen reader) comes from [Bits UI](https://bits-ui.com) 2.24.4 (MIT); the look stays Mandor's own
(`DESIGN.md`, `app.css`). No Tailwind, no other component library.

This document covers the first part: the components that replace what the browser and Windows draw today.

| Today | Count | Becomes |
|---|---|---|
| `window.confirm` | 8 calls | `ask()` with `ui/Confirm.svelte` |
| `<select>` | 16 | `ui/Select.svelte`; the "+ Terminal" one becomes `ui/Menu.svelte` |
| `<input type="checkbox">` | 8 | `ui/Switch.svelte` (a setting that is saved at once), `ui/Checkbox.svelte` (a choice in a form or list) |
| `role="dialog"` by hand | 2 | `ui/Dialog.svelte` (`FirstRun`, `ConfirmQuit`) |

Not in this part: `Pictures.svelte` (a native full screen `<dialog>`; it keeps `ui/modal.ts`), buttons, tabs, tooltips, text
fields and the layout of the pages. Their shared components come with the pages that use them, so that no component
lies there without a user.

## Decisions

1. **Bits UI directly, not shadcn-svelte.** The latter needs Tailwind and brings its own look, to be overridden in each component.
2. **Only `app/src/lib/ui/` imports `bits-ui`.** The pages know Mandor's components, not the library.
3. **Controlled values.** `value`/`checked` come from the caller, a change only calls `onchange`. A save that fails therefore
   shows the stored value again without extra code. In Bits UI: `bind:value={() => value, (v) => onchange(v)}`.
4. **A dialog is in the page only while it is open** (`{#if}` at the caller). It remembers the focused element when it is created,
   and gives the focus back after it is gone, after a `tick()`, when nothing else has it: the shell is `inert` until then and an inert element refuses focus
   (as `ui/modal.ts` does today).
5. **"+ Terminal" is a menu.** It starts an agent, it does not hold a value. A letter on a closed select picks an entry; on a closed menu it does nothing.
6. **`ask()` does not stop the program**, `window.confirm` did. Each caller checks after the answer that its action is still valid.
7. **A switch is a 4 px box, not a pill** (`DESIGN.md`, Shapes).

## Contracts

`app/package.json` `dependencies`: `"bits-ui": "2.24.4"` and `"@internationalized/date"` (peer dependency of Bits UI), both exact versions. Then `npm run notices`.

```ts
// ui/Select.svelte   (generics="T extends string")
type Option<T> = { value: T; label: string };
type Group<T> = { label: string; options: Option<T>[] };
props: { value: T; options: (Option<T> | Group<T>)[]; onchange: (value: T) => void; label: string;
         id?: string; title?: string; disabled?: boolean; invalid?: boolean; describedby?: string; small?: boolean }

// ui/Switch.svelte and ui/Checkbox.svelte
props: { checked: boolean; onchange: (checked: boolean) => void; disabled?: boolean; describedby?: string; children: Snippet }

// ui/Menu.svelte
props: { text: string; label: string; items: { id: string; label: string }[]; onpick: (id: string) => void; title?: string; disabled?: boolean }

// ui/Dialog.svelte: mounted = open
props: { title: string; level?: 1 | 2; width?: string; onclose: () => void; before?: Snippet; children: Snippet }

// ui/ask.svelte.ts
export interface Question { title: string; text?: string; action: string; danger?: boolean }
export function ask(question: Question): Promise<boolean>;  // a second question while one is open: false at once
export function asking(): boolean;                          // reactive
export function answer(yes: boolean): void;                 // closes the open question; nothing open: no effect
```

**Select.** `Select.Root type="single"`, without the `items` prop (with it a letter changes a closed select). The trigger has
`aria-label={label}`, `aria-invalid`, `aria-describedby`, `id`, `title`. The options are in `Select.Portal`, a chosen one has the `check` icon, a group has its heading
(`Select.Group`, `Select.GroupHeading`). The trigger is as wide as its longest option, like a native select: next to the shown label lies
an `aria-hidden` box with every label, `height: 0; visibility: hidden`. The shown label is in `.ui-value` and gets an ellipsis when there is no room. `small` is 28 px high
with `--text-xs`, else `--control-h` with `--text-md`. A label of the caller never changes the size, weight or color of the text in it.

**Menu.** `DropdownMenu`. `onpick` may move the focus: after a pick the menu does not take it back to its trigger. Escape does.

**Dialog.** `Dialog.Root open` with `Portal`, `Overlay` (class `modal-back`), `Content` (class `modal`), `Title`. The classes stay in `app.css`; `Overlay` and
`Content` are siblings in Bits UI, so `Content` centers itself. `role="dialog"`, `aria-modal="true"`. Escape calls `onclose`; a click beside it does nothing. The focus
goes to `[data-autofocus]`, else to the first control. `preventScroll={false}` (the page never scrolls, and the lock writes styles on `body`). `before` is content above the title (the language choice of `FirstRun`).

**Confirm.** `App.svelte` mounts it once. Title, text (`white-space: pre-line`, scrolls inside when long), then "Cancel"/"Batalkan" with `data-autofocus` and the action: class `danger` with
`danger`, else `primary`.

**Escape and shortcuts.** Escape on an open list, menu or dialog closes only that. It must not reach the `window` listener of `Conversation.svelte`, which cancels the newest running task (twice: opens Undo).
Stop the event in the shared component, not in the listener. `App.svelte` and `Conversation.svelte` ignore their shortcuts while `asking()` too, and the shell is `inert` then. When `store.confirmQuit` or
`store.showFirstRun` becomes true, an open question is answered with no.

**Layers.** Dialog above the right panel (`z-index` 5), list and menu above a dialog.

## Questions

Title and text come from the sentences of today; nothing of what they say is lost.

| Where | Title | Text | Action |
|---|---|---|---|
| `ChangeActions` force | `Apply files outside the scope?` / `Terapkan file di luar scope?` | `N files are outside the scope:` and the list | `Apply all` / `Terapkan semua` |
| `ChangeActions` discard | `Discard these changes?` / `Buang perubahan ini?` | `The patch stays in Mandor's data folder.` / … | `Discard` / `Buang`, danger |
| `Conversation` paths | `Allow edits to these paths?` / `Izinkan perubahan pada path ini?` | folders and quotes sentence, then the paths | `Allow` / `Izinkan` |
| `Conversation` no path | `Allow edits anywhere in the project folder?` / `Izinkan perubahan di seluruh folder proyek?` | `No @path specified.` / `Tidak ada @path.` | `Allow` / `Izinkan` |
| `Providers` delete | `Delete the provider "X"?` / … | `Its stored key is removed too.` / … | `Delete provider` / `Hapus provider`, danger |
| `Providers` key | `Remove the stored key of "X"?` / … | from Credential Manager, needed again | `Remove key` / `Hapus key`, danger |
| `Settings` key | `Remove the stored X key?` / … | the same | `Remove key` / `Hapus key`, danger |
| `Sidebar` forget | `Forget X?` / `Lupakan X?` | history, picks and marks; files on disk | `Forget folder` / `Lupakan folder`, danger |
| `Teams` delete | `Delete team "X"?` / … | the folders that use it, only when there are any | `Delete team` / `Hapus tim`, danger |

After the answer: `ChangeActions` checks the same condition its button is shown and enabled by; `Conversation` stops when `store.current` is no longer the folder of the draft; `Providers` stops when `busy`.

## Tasks

- **T1 Foundation.** Dependencies and notices; `ui/Select`, `Switch`, `Checkbox`, `Menu`, `Dialog`, `Confirm`, `ask.svelte.ts`; `App.svelte`; `FirstRun`, `ConfirmQuit` and `LanguageChoice` on them. `npm run check`, `npm test`, `npm run build`, `npm run notices:check`.
- **T2 Conversion.** `ChangeActions`, `Conversation`, `Providers`, `Settings`, `Sidebar`, `Teams`, `TeamEditor`, `Terminals`, `VerificationPanel`. Unused rules in `app.css` and in the components go.
  A test in `app/tests/design.test.mjs`: no `<select`, `type="checkbox"`, `window.confirm(` or `role="dialog"` in a `.svelte` file outside `lib/ui`, and no `bits-ui` import outside it. `DESIGN.md` (Components) and `CHANGELOG.md` (Unreleased, Changed).

## Acceptance (in Chrome, with the CSP of `tauri.conf.json`)

1. A select opens with Space, Enter, ArrowDown and the mouse; arrows and Enter choose; a letter on a closed one changes nothing; Tab reaches it once.
2. Escape on an open select in the conversation, with a running task, closes the list and calls no `cancel_task`. The same for the menu and for a question.
3. Each of the 9 questions: Cancel has the focus, Escape and Cancel change nothing, the action calls its command once, the focus is back on the opener (or where the caller puts it).
4. The language can be chosen in the first-run dialog with the keyboard; the focus stays in the dialog.
5. `ConfirmQuit` over an open question: the question is gone, the focus is on "Do not quit", and after Escape in the terminal again when it was there.
6. A failed save of a setting shows the stored value again, for a switch and for the language.
7. "+ Terminal": a letter on the closed menu starts nothing; a pick opens one terminal, which has the focus.
8. 760 x 520, both languages, long team names: no page scrolls sideways, a list stays inside the window.
9. No page errors. `npm run check` without warnings; all tests pass.

## Risks

- **Size:** the main script grows by about 130 KB (38 KB compressed). It is read from the disk.
- **WebView2 111** is the oldest supported engine; Bits UI needs nothing newer that we know of. Tried only in the current Chrome.
- **Two focus traps at once** (`ui/modal.ts` and Bits UI) would fight for the focus. `modal.ts` stays only in `Pictures`, where no list or question opens.
