<script lang="ts">
  // Ctrl+K: one field that goes to a task, folder, agent, page or command. It opens and fills in; it
  // never sends, applies or deletes by itself.
  import { tick, untrack } from "svelte";
  import { AnswerSearch } from "./answers.svelte";
  import { folderName, taskAgentLabel } from "./api";
  import { commands } from "./commands";
  import { mentionLabel, t } from "./i18n";
  import { findPlaces, type Place } from "./palette";
  import { typedNames } from "./recipient";
  import { store, type PanelTab, type View } from "./store.svelte";
  import { since } from "./tasks";
  import Dialog from "./ui/Dialog.svelte";
  import type { IconName } from "./ui/Icon.svelte";
  import Input from "./ui/Input.svelte";
  import Spinner from "./ui/Spinner.svelte";
  import Suggestions, { suggestionId } from "./ui/Suggestions.svelte";

  let { onPickFolder }: { onPickFolder: () => void } = $props();

  interface Item extends Place {
    /** Only of a task. */
    task?: string;
    icon: IconName;
    go: () => unknown;
  }

  const LIST = "palette-list";
  const label = $derived(t("Go to anything", "Lompat ke mana saja"));
  const now = Date.now();

  let typed = $state("");
  let index = $state(0);

  function view(id: View, icon: IconName, name: string, words: string): Item {
    return { label: name, words, icon, start: true, go: () => (store.view = id) };
  }
  function panel(tab: PanelTab, icon: IconName, name: string, words: string, hint: string): Item {
    return {
      label: name, words, icon, hint,
      go: () => {
        store.view = "conversation";
        store.setPanel(true, tab);
      },
    };
  }
  function toBox(what: NonNullable<typeof store.compose>) {
    store.view = "conversation";
    store.centerTab = "chat";
    store.compose = what;
  }

  const tasks = $derived.by((): Item[] => {
    const list = Object.entries(store.allEntries).flatMap(([project, entries]) =>
      entries.map((e) => {
        const status = store.statusOf(e.task_id);
        const waits = status.group === "needs_you";
        return {
          created: e.created,
          waits,
          label: store.titleOf(e).title || t("(untitled)", "(tanpa judul)"),
          hint: [waits ? status.label : store.isArchived(e, now) ? t("Archived", "Diarsipkan") : "", folderName(project), since(e.created, now)].filter(Boolean).join(" · "),
          words: `${taskAgentLabel(e)} ${e.agent} ${e.goal}`,
          icon: "message" as const,
          task: e.task_id,
          start: waits,
          go: () => store.selectTask(project, e.task_id),
        };
      }),
    );
    return list.sort((a, b) => Number(b.waits) - Number(a.waits) || b.created - a.created);
  });

  const items = $derived.by((): Item[] => {
    const here = store.current;
    const list: Item[] = [...tasks];
    for (const p of store.projects) {
      list.push({ label: folderName(p.path), hint: p.path === here ? t("Open now", "Sedang dibuka") : t("Folder", "Folder"), words: p.path, icon: "folder", start: p.path !== here, go: () => store.selectProject(p.path) });
    }
    if (here && store.team) {
      for (const m of store.mentionsOf(store.team.id)) {
        list.push({ label: `@${mentionLabel(m)}`, hint: t("Write a task", "Tulis tugas"), words: m, icon: "edit", start: true, go: () => toBox({ agent: m }) });
      }
    }
    if (here && store.terminalReady) {
      const terminal = store.centerTab === "terminal";
      list.push({
        label: terminal ? t("Conversation", "Percakapan") : "Terminal", hint: "Ctrl+`", icon: terminal ? "message" : "run", start: true,
        go: () => {
          store.view = "conversation";
          store.centerTab = terminal ? "chat" : "terminal";
        },
      });
    }
    list.push(
      view("teams", "team", t("Team", "Tim"), t("agents roles", "agen peran")),
      { label: t("Programs", "Program"), hint: t("Settings", "Pengaturan"), words: "cli install login", icon: "workers", go: () => void store.openPrograms() },
      view("usage", "usage", t("Usage", "Pemakaian"), "token"),
      view("settings", "settings", t("Settings", "Pengaturan"), t("api key language archive", "api key bahasa arsip")),
      { label: t("About", "Tentang"), hint: t("Settings", "Pengaturan"), words: t("version update release notes", "versi update catatan rilis"), icon: "info", go: () => void store.openAbout() },
    );
    if (here && store.github[here]?.repo) {
      list.push({
        label: t("Send to GitHub", "Kirim ke GitHub"), hint: store.github[here].repo, words: "push commit", icon: "up",
        go: () => {
          store.view = "conversation";
          store.sending = here;
        },
      });
    }
    if (here && store.canVerify) {
      list.push({
        label: t("Verify the changes", "Verifikasi perubahan"), words: t("check several together", "cek beberapa sekaligus uji"), icon: "verify",
        go: () => {
          store.view = "conversation";
          store.openVerification();
        },
      });
    }
    if (here) {
      list.push(
        view("folder", "folder", t("Folder settings", "Setelan folder"), t("check setup picture time budget rounds costs", "cek persiapan gambar waktu anggaran putaran biaya")),
        panel("diff", "diff", t("Diff panel", "Panel Diff"), t("changes", "perubahan"), "Ctrl+Shift+D"),
        panel("notes", "file", t("Notes", "Catatan"), "", ""),
      );
    }
    list.push({ label: t("Keys and signs", "Tombol dan tanda"), hint: "Ctrl+/", words: t("help shortcuts", "bantuan pintasan"), icon: "info", go: () => (store.help = true) });
    list.push({ label: t("Open a project folder", "Buka folder proyek"), icon: "plus", go: onPickFolder });
    // Into the message box, to be read before Enter; never over a text that is being written.
    if (here && store.team && !store.drafts[here]?.trim()) {
      for (const c of commands()) list.push({ label: `/${c.name}`, hint: c.help, words: typedNames(c.id), icon: "tool", go: () => toBox({ text: `/${c.name}${c.args ? " " : ""}` }) });
    }
    return list;
  });
  const answers = new AnswerSearch();
  $effect(() => {
    const text = typed;
    untrack(() => answers.ask(text));
    return () => answers.stop();
  });
  // After the names: the tasks whose answer holds the words, with the line that does.
  const found = $derived.by((): Item[] => {
    const named = findPlaces(items, typed);
    const have = new Set(named.map((i) => i.task));
    const inside = tasks.flatMap((i) => {
      const line = !i.task || have.has(i.task) ? undefined : answers.line(typed, i.task);
      return line ? [{ ...i, icon: "search" as const, hint: line }] : [];
    });
    return [...named, ...inside.slice(0, 20)];
  });
  const searching = $derived(answers.pending(typed));
  const at = $derived(Math.min(index, found.length - 1));

  const close = () => (store.palette = false);

  async function pick(i: number) {
    const item = found[i];
    if (!item) return;
    close();
    // The page behind is inert until the dialog is gone.
    await tick();
    await item.go();
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.isComposing || !found.length) return;
    if (e.key === "ArrowDown") index = (at + 1) % found.length;
    else if (e.key === "ArrowUp") index = (at - 1 + found.length) % found.length;
    else if (e.key === "Enter") void pick(at);
    else return;
    e.preventDefault();
  }
</script>

<Dialog title={label} class="palette" width="min(600px, calc(100vw - 48px))" scrolls={false} onclose={close}>
  <Input
    data-autofocus
    role="combobox"
    aria-label={label}
    aria-autocomplete="list"
    aria-expanded={found.length > 0}
    aria-controls={LIST}
    aria-activedescendant={found.length ? suggestionId(LIST, at) : undefined}
    placeholder={t("Task, answer, folder, agent, page or command", "Tugas, jawaban, folder, agen, halaman, atau perintah")}
    autocomplete="off"
    spellcheck={false}
    bind:value={() => typed, (v) => { typed = v; index = 0; }}
    {onkeydown}
  />
  {#if found.length}
    <Suggestions id={LIST} {label} items={found.map((f) => ({ label: f.label, help: f.hint ?? "", icon: f.icon }))} index={at} onpick={(i) => void pick(i)} />
  {:else}
    <p class="muted none" role="status">{#if searching}<Spinner />{t("Searching the answers…", "Mencari di jawaban…")}{:else}{t("Nothing found.", "Tidak ada yang cocok.")}{/if}</p>
  {/if}
</Dialog>

<style>
  .none { margin: 0; padding: 4px 16px 16px; }
</style>
