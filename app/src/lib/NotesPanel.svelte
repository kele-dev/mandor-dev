<script lang="ts">
  // The Notes tab of the right panel: what every task of the open folder is told.
  import { tick } from "svelte";
  import { errorText, type Note } from "./api";
  import { number, t } from "./i18n";
  import { excerpt, noteIssue, NOTES_MAX, usedChars } from "./notes";
  import { store } from "./store.svelte";
  import { ago } from "./tasks";
  import Button from "./ui/Button.svelte";
  import IconButton from "./ui/IconButton.svelte";
  import Label from "./ui/Label.svelte";
  import Textarea from "./ui/Textarea.svelte";
  import Scroll from "./ui/Scroll.svelte";

  let now = $state(Date.now());
  $effect(() => {
    const timer = setInterval(() => (now = Date.now()), 30_000);
    return () => clearInterval(timer);
  });

  const notes = $derived(store.project?.notes ?? []);
  const draft = $derived(store.current ? (store.noteDrafts[store.current] ?? "") : "");
  const addIssue = $derived(noteIssue(draft, notes));
  let editing = $state<{ id: number; text: string } | null>(null);
  const editIssue = $derived(editing ? noteIssue(editing.text, notes, editing.id) : null);
  let error: string | null = $state(null);
  let busy = false;
  let body: HTMLDivElement | undefined = $state();

  $effect(() => {
    void store.current;
    editing = null;
    error = null;
  });

  // Shown is looked at.
  $effect(() => {
    if (store.current && store.unseenNotes[store.current]) delete store.unseenNotes[store.current];
  });

  async function focus(selector: string) {
    await tick();
    body?.querySelector<HTMLElement>(selector)?.focus();
  }

  async function run(change: (folder: string) => Promise<void>) {
    const folder = store.current;
    if (!folder || busy) return;
    busy = true;
    error = null;
    try {
      await change(folder);
    } catch (e) {
      if (store.current === folder) error = errorText(e);
    } finally {
      busy = false;
    }
  }

  function add() {
    const text = draft;
    if (!text.trim() || addIssue) return;
    void run(async (folder) => {
      await store.addNote(folder, text.trim());
      // Kept when it was typed on while the note was saved.
      if (store.noteDrafts[folder] === text) delete store.noteDrafts[folder];
      void focus("#note-new");
    });
  }

  function startEdit(n: Note) {
    error = null;
    editing = { id: n.id, text: n.text };
    void focus("#note-edit");
  }

  function cancelEdit() {
    const id = editing?.id;
    editing = null;
    error = null;
    void focus(`[data-edit="${id}"]`);
  }

  function save() {
    const change = editing;
    if (!change || !change.text.trim() || editIssue) return;
    void run(async (folder) => {
      await store.editNote(folder, change.id, change.text.trim());
      if (editing?.id === change.id) cancelEdit();
    });
  }

  function remove(n: Note, i: number) {
    void run(async (folder) => {
      await store.removeNote(folder, n.id);
      // Edit, not Remove: a second Enter must not delete another note.
      const next = notes[i] ?? notes[i - 1];
      void focus(next ? `[data-edit="${next.id}"]` : "#note-new");
    });
  }

  // Escape in here is not the Escape that stops a running task.
  function onEscape(e: KeyboardEvent, then?: () => void) {
    if (e.key !== "Escape") return;
    e.preventDefault();
    e.stopPropagation();
    then?.();
  }
</script>

<Scroll fill>
  <div class="body" bind:this={body}>
    <p class="hint">{t("Every task in this folder gets these notes, also at other providers.", "Semua tugas di folder ini menerima catatan ini, juga di penyedia lain.")}</p>
    {#if error}<p class="bad" role="alert">{error}</p>{/if}
    {#if notes.length}
      <ul class="entries">
        {#each notes as n, i (n.id)}
          <li>
            {#if editing?.id === n.id}
              <Textarea
                id="note-edit"
                rows="3"
                aria-label={t("Text of the note", "Isi catatan")}
                aria-describedby={editIssue ? "note-edit-issue" : undefined}
                bind:value={editing.text}
                onkeydown={(e) => onEscape(e, cancelEdit)}
              />
              {#if editIssue}<span class="bad small" id="note-edit-issue">{editIssue}</span>{/if}
              <div class="buttons">
                <Button small disabled={!editing.text.trim() || !!editIssue} onclick={save} onkeydown={(e) => onEscape(e, cancelEdit)}>{t("Save", "Simpan")}</Button>
                <Button small onclick={cancelEdit} onkeydown={(e) => onEscape(e, cancelEdit)}>{t("Cancel", "Batalkan")}</Button>
              </div>
            {:else}
              <div class="info">
                <div class="text">{n.text}</div>
                <div class="muted small">{n.by === "main" ? t("@main", "@utama") : t("you", "kamu")} · {ago(n.at_unix * 1000, now)}</div>
              </div>
              <div class="buttons tools">
                <IconButton icon="edit" size={14} data-edit={n.id} label={t(`Edit note: ${excerpt(n.text, 60)}`, `Ubah catatan: ${excerpt(n.text, 60)}`)} onclick={() => startEdit(n)} />
                <IconButton icon="close" size={14} class="danger" label={t(`Remove note: ${excerpt(n.text, 60)}`, `Hapus catatan: ${excerpt(n.text, 60)}`)} onclick={() => remove(n, i)} />
              </div>
            {/if}
          </li>
        {/each}
      </ul>
    {/if}
    <div class="box">
    <Label class="sr-only" for="note-new">{t("New note", "Catatan baru")}</Label>
    <Textarea
      id="note-new"
      rows="2"
      placeholder={t("What every agent must know, for example: we use Postgres, not SQLite", "Yang harus diketahui semua agen, misalnya: kita pakai Postgres, bukan SQLite")}
      aria-describedby={addIssue ? "note-new-issue" : undefined}
      bind:value={
        () => draft,
        (v) => {
          if (store.current) store.noteDrafts[store.current] = v;
        }
      }
      onkeydown={(e) => onEscape(e)}
    />
    {#if addIssue}<span class="bad small" id="note-new-issue">{addIssue}</span>{/if}
    <div class="foot">
      <span class="muted small">{#if usedChars(notes) > NOTES_MAX * 0.8}{t(`${number(usedChars(notes))} of ${number(NOTES_MAX)} characters used`, `${number(usedChars(notes))} dari ${number(NOTES_MAX)} karakter terpakai`)}{/if}</span>
      <Button small disabled={!draft.trim() || !!addIssue} onclick={add}>{t("Add note", "Tambah catatan")}</Button>
    </div>
    </div>
  </div>
</Scroll>

<style>
  .body { display: flex; padding: 12px 12px 16px; flex-direction: column; gap: 10px; }
  p, .entries { margin: 0; }
  .hint { padding: 0 2px; }
  .body :global(textarea) { resize: none; flex-shrink: 0; field-sizing: content; max-height: 14rem; }
  .entries :global(textarea) { width: 100%; }
  .entries > li { flex-wrap: nowrap; }
  .entries > li:has(:global(textarea)) { flex-wrap: wrap; }
  .text { white-space: pre-wrap; font-size: var(--text-sm); }
  /* There when the pointer or the focus is on the note. */
  .tools { gap: 0; opacity: 0; transition: opacity 150ms ease-out; }
  li:is(:hover, :focus-within) .tools { opacity: 1; }
  .box { display: flex; flex-direction: column; gap: 4px; padding: 10px 6px 6px 14px; background: var(--panel); border: 1px solid transparent; border-radius: var(--radius); transition: border-color 150ms ease-out; }
  .box:focus-within { border-color: var(--line-input); }
  .box :global(textarea) { padding: 0; background: transparent; border: none; }
  .foot { display: flex; gap: 12px; align-items: center; justify-content: space-between; }
  .small:not(button) { font-size: var(--text-xs); }
</style>
