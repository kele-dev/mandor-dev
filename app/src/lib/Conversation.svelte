<script lang="ts">
  import TuneDialog, { tuneLabel, tuneText } from "./TuneDialog.svelte";
  import { listen } from "@tauri-apps/api/event";
  import { onMount, tick, untrack } from "svelte";
  import type { Attachment } from "svelte/attachments";
  import {
    api,
    authLabel,
    CLI_NAMES,
    errorText,
    helperLabel,
    helperWrites,
    taskAgentLabel,
    WRITE_MODES,
    writeModeLabel,
    type WriteMode,
    type Tune,
  } from "./api";
  import { escapeStep, STOP_MS } from "./escape";
  import { MAX_IMAGES, takesImages, whyNot } from "./images";
  import { alongLine, excerpt, noteIssue } from "./notes";
  import { counted, mentionId, mentionLabel, number, t } from "./i18n";
  import { store, type Entry } from "./store.svelte";
  import ProjectFileBanner from "./ProjectFileBanner.svelte";
  import Starters from "./Starters.svelte";
  import TaskBlock from "./TaskBlock.svelte";
  import TeamSetup from "./TeamSetup.svelte";
  import Thumbs from "./Thumbs.svelte";
  import TerminalTiles from "./TerminalTiles.svelte";
  import { agentState } from "./ready";
  import { withQuote } from "./quote";
  import { fromTerminal, signingInAt } from "./termstate.svelte";
  import Button from "./ui/Button.svelte";
  import { tip } from "./ui/tip";
  import { ask, asking } from "./ui/ask.svelte";
  import { dialogOpen } from "./ui/Dialog.svelte";
  import { commands } from "./commands";
  import FolderChoices from "./FolderChoices.svelte";
  import AskQuote from "./AskQuote.svelte";
  import FileMenu from "./FileMenu.svelte";
  import FindBar from "./FindBar.svelte";
  import SendDialog from "./SendDialog.svelte";
  import OldTask from "./OldTask.svelte";
  import GitSetup from "./GitSetup.svelte";
  import Spinner from "./ui/Spinner.svelte";
  import { backLine, dayLabel, dayOf, isOld, resetTime } from "./tasks";
  import { nearlyFull } from "./usage";
  import Dot from "./ui/Dot.svelte";
  import Icon from "./ui/Icon.svelte";
  import IconButton from "./ui/IconButton.svelte";
  import UndoList from "./UndoList.svelte";
  import Label from "./ui/Label.svelte";
  import Guarded from "./Guarded.svelte";
  import LoadingTalk from "./ui/LoadingTalk.svelte";
  import Suggestions, { suggestionId } from "./ui/Suggestions.svelte";
  import Textarea from "./ui/Textarea.svelte";
  import Toggle from "./ui/Toggle.svelte";
  import Scroll from "./ui/Scroll.svelte";
  import VerificationPanel from "./VerificationPanel.svelte";
  import {
    addPaths,
    asksFirst,
    applyPick,
    cliMentions,
    commandId,
    commandName,
    inspectScope,
    isRemoveWord,
    matchingFiles,
    parseBudget,
    parseLine,
    parseMinutes,
    parseRounds,
    receiver,
    scopeOf,
    toggleReference,
    wordAt,
    type CommandId,
  } from "./recipient";
  import { jump, types } from "./keys";

  let { onPickFolder }: { onPickFolder: () => void } = $props();

  const text = $derived(store.current ? (store.drafts[store.current] ?? "") : "");
  const submitting = $derived(!!store.current && !!store.submitting[store.current]);
  /**
   * What a command answered or what went wrong: one at a time, above the message box. It goes when the
   * next message is sent, or with its button; one about what is in the box also when that changes.
   */
  let answered: { id: number; lines: string[]; error: boolean; about: string | null } | null = $state(null);
  let noteId = 0;
  /** The agent picked with /use for the open folder. */
  let pick: string | null = $state(null);
  /** The time of the last /new in the open folder. */
  const mark = $derived(store.current ? store.markOf(store.current) : 0);
  let caret = $state(0);
  /** The list that Esc closed: shown again only when the word (or the "/" text) changes. */
  let dismissed: string | null = $state(null);
  let files: string[] = $state([]);
  let fileSeq = 0;
  let expandAll = $state(false);
  let suggestIndex = $state(0);
  let historyPos = $state(-1);
  let searching = $state(false);
  let box: HTMLTextAreaElement | undefined = $state();
  let scroller: HTMLElement | null = $state(null);
  /** The first task that is in the page: a long conversation starts with its end, and the rest follows. */
  let first = $state(0);
  /** The day that counts as today. It changes when the folder opens and when the window comes to the front. */
  let today = $state(Date.now());
  function cameBack() {
    if (dayOf(today) !== dayOf(Date.now())) today = Date.now();
    // A commit may have been made elsewhere.
    if (store.current && store.loading === null) void store.checkUnsaved(store.current);
  }
  /** Finished tasks of earlier days, and of a long day all but the last ones: one line each. Picked when the folder opens, so that nothing folds under your hands. */
  let old: Record<string, boolean> = $state.raw({});
  /** Those that were opened again. */
  let opened: Record<string, boolean> = $state({});
  /** Left above a message that a key jumps to. */
  const GAP = 12;
  /** The transcript stays at its end, whatever grows in it, until the user scrolls up. */
  let pinned = $state(true);
  let resultCount = 0;

  const writeMode = $derived<WriteMode>(store.project?.write_mode ?? "auto");
  /** The tasks of this folder are being read; until then nothing is known of them. */
  const loading = $derived(store.current !== null && store.loading === store.current);
  /** What /clear put away is only in the sidebar. */
  const shown = $derived(store.entries.filter((e) => !e.cleared));
  /** The days are named as soon as there is more than today. */
  const days = $derived(shown.some((e) => dayOf(e.created) < dayOf(today)));
  const mentions = $derived(store.team ? store.mentionsOf(store.team.id) : []);
  const live = $derived(store.liveForProject());
  const word = $derived(wordAt(text, caret));
  const receiverName = $derived(receiver({ pick, entries: store.entries, mark, team: mentions }));
  // Who gets the text as it stands: the agent it starts with, else decision 11. A "/" text is a command.
  const byCli = $derived(cliMentions(store.team?.helpers ?? [], mentions));
  const parsed = $derived(parseLine(text.trim(), mentions, byCli));
  // An unknown first word has no receiver. While it is still being typed, the line waits.
  const typingFirst = $derived(word?.start === 0 && word.end === text.length);
  const badWord = $derived(typingFirst ? null : parsed.unknown);
  const target = $derived(
    text.trim().startsWith("/") ? receiverName : badWord !== null ? null : (parsed.agent ?? receiverName),
  );
  const targetHelper = $derived(store.team?.helpers[mentions.indexOf(target ?? "")]);
  /** The question that the message answers: the one that was picked, else the one the conversation ends with. */
  const question = $derived.by(() => {
    if (editing) return null;
    const picked = store.answering[store.current ?? ""];
    const e = picked === undefined ? shown.at(-1) : shown.find((x) => x.task_id === picked);
    return e && e.agent === target && targetHelper && store.asksYou(e.task_id) ? e : null;
  });
  function answerTo(entry: Entry) {
    if (!store.current) return;
    store.answering[store.current] = entry.task_id;
    if (target === entry.agent) void focusBox();
    else addressTo(entry.agent);
  }
  /**
   * Someone still writes in this folder, and an agent that only reads would see it as it is now. Those that write
   * wait for each other by themselves, and changes that wait for the user do not get there by waiting.
   */
  const ahead = $derived.by(() => {
    if (!targetHelper || targetWrites || question || editing || writeMode !== "auto") return null;
    const { cli, auth } = targetHelper;
    const same = (x: (typeof live)[number]) => x.agent === target || (auth === "subscription" && x.auth === auth && x.cli === cli);
    return live.filter((x) => x.apply && !same(x)).at(-1) ?? null;
  });
  /** The model and effort of this message only, when they are not the team's. */
  const once = $derived(store.once[store.current ?? ""]?.[target ?? ""]);
  function setOnce(folder: string, agent: string, tune: Tune | null | undefined) {
    const { [agent]: _, ...rest } = store.once[folder] ?? {};
    store.once[folder] = tune ? { ...rest, [agent]: tune } : rest;
  }
  /** The model and effort of the agent that gets the message are open. */
  let tuning = $state(false);
  $effect(() => {
    if (!targetHelper) tuning = false;
  });
  /** What the receiver still needs before it can work: its task would only fail. */
  // Looked up with the first letters, not at the start: it asks every program for its version.
  $effect(() => {
    if (text.trim() && !store.detection && !store.detecting && !store.detectError) untrack(() => void store.detect());
  });
  const need = $derived.by(() => {
    if (!targetHelper) return null;
    const state = agentState(targetHelper, store.detection, false, store.providers);
    return state && state.need !== "ready" ? state : null;
  });
  /** The plan of the receiver is nearly used up: its task may stop in the middle. */
  const nearly = $derived(targetHelper?.cli === "codex" && targetHelper.auth === "subscription" && store.codexLimits ? nearlyFull(store.codexLimits.windows) : null);
  const NEED_WORDS = $derived({ install: t("not installed", "belum terpasang"), login: t("not signed in", "belum login"), mode: t("not ready", "belum siap"), ready: "" });
  const signing = $derived(need?.need === "login" && targetHelper ? signingInAt(targetHelper.cli) !== undefined : false);
  /** Opens the CLI's own sign-in in the agent's tile of the Terminal tab. */
  async function signIn() {
    const helper = targetHelper, agent = target, folder = store.current;
    if (!helper || !agent || !folder) return;
    try {
      const { terms } = await import("./terminal.svelte");
      if (store.current !== folder) return;
      if (signingInAt(helper.cli) === undefined) terms.focus(terms.open(folder, agent, helper.cli));
      store.centerTab = "terminal";
    } catch (e) {
      if (store.current === folder) note([errorText(e)], true);
    }
  }
  // Someone may have signed in or installed it elsewhere meanwhile.
  $effect(() => {
    if (!need) return;
    const again = () => void (store.detecting || store.detect());
    window.addEventListener("focus", again);
    return () => window.removeEventListener("focus", again);
  });
  const targetWrites = $derived(!!targetHelper && helperWrites(targetHelper));
  const draftScope = $derived(targetWrites && !text.trimStart().startsWith("/") ? inspectScope(parsed.goal, mentions, byCli) : null);
  /** The mode of the folder lets no agent write, and this one does nothing else. */
  const readOnly = $derived(draftScope !== null && writeMode === "read_only");
  const gitNeed = $derived.by(() => {
    const git = store.current ? store.git[store.current] : undefined;
    const matters = writeMode !== "read_only" && store.team?.helpers.some(helperWrites);
    if (git?.state === "gone") return git;
    return matters && git && git.state !== "ready" ? git : undefined;
  });
  const blocked = $derived(readOnly || gitNeed?.state === "gone" || (draftScope !== null && !!gitNeed));
  /** The button that takes away what blocks the message. */
  let wayOut: HTMLElement | null = $state(null);
  /** Changes wait for the user there, so it is the careful way out of "read only". */
  async function allowWriting() {
    setMode("approve");
    await focusBox();
  }
  /** The project names a check and has none here yet. It is offered once agents change files, and alone above the box. */
  const checkIdea = $derived.by(() => {
    const folder = store.current;
    if (!folder || !store.team || store.project?.accept || writeMode === "read_only" || store.projectFile || gitNeed || answered || store.back || waited.length || question) return null;
    return store.checkIdeas[folder] ?? null;
  });
  $effect(() => {
    const folder = store.current;
    if (!folder || loading || !store.entries.some((e) => store.writeOf(e.task_id)?.files.length)) return;
    untrack(() => void store.lookForCheck(folder));
  });
  async function answerCheck(take: boolean) {
    const folder = store.current;
    if (!folder) return;
    try {
      await store.answerCheck(folder, take);
    } catch (e) {
      if (store.current === folder) note([errorText(e)], true);
    }
    void focusBox();
  }
  const asked = $derived(store.entries.reduce((n, e) => n + store.pendingApprovals(e.task_id).length, 0));
  const finishedCount = $derived(store.entries.filter((e) => store.tasks[e.task_id]?.info?.result).length);
  // Earlier tasks that would go along. Rust counts them: tasks of the main agent belong too.
  let earlier = $state({ project: "", mark: 0, count: 0 });
  let earlierAsked = 0;
  $effect(() => {
    const project = store.current;
    const since = mark;
    void store.entries.length;
    void finishedCount;
    // Only the answer to the newest question counts.
    const asked = ++earlierAsked;
    if (!project) return;
    api.topicTasks(project).then(
      (count) => {
        if (asked === earlierAsked) earlier = { project, mark: since, count };
      },
      () => {
        if (asked === earlierAsked) earlier = { project, mark: since, count: 0 };
      },
    );
  });
  const context = $derived(earlier.project === store.current && earlier.mark === mark ? earlier.count : 0);
  const along = $derived(alongLine(context, store.project?.notes?.length ?? 0, commandName("new")));
  /** What goes with a message to `target`, for the tooltip of its name. */
  const about = $derived(
    [
      targetWrites ? t("Writes files", "Menulis file") : t("Reads only", "Hanya membaca"),
      along,
      !targetWrites && live.some((x) => x.phase === "running") && t("tasks still running are not included", "yang masih berjalan tidak ikut"),
    ]
      .filter(Boolean)
      .join(" · "),
  );

  // Suggestions: "/" commands, history while searching, then "@" words. At the start of the
  // text the agents come first, then paths; elsewhere only paths. A word is "word: true".
  const suggestions = $derived.by((): { word: boolean; agent?: boolean; insert: string; label: string; help: string }[] => {
    const typed = text;
    const slash = /^\/(\w*)$/.exec(typed);
    if (slash) {
      const q = (slash[1] ?? "").toLowerCase();
      // The ones that are used often; a typed letter finds all of them.
      return commands().filter((c) => (q ? c.name.startsWith(q) : c.often)).map((c) => ({
        word: false,
        insert: `/${c.name}${c.args ? " " : ""}`,
        label: `/${c.name}${c.args ? ` ${c.args}` : ""}`,
        help: c.help,
      }));
    }
    if (searching) {
      const q = typed.toLowerCase();
      return store
        .history()
        .filter((h) => h.toLowerCase().includes(q))
        .reverse()
        .slice(0, 8)
        .map((h) => ({ word: false, insert: h, label: h, help: "" }));
    }
    if (word) {
      const q = word.text.slice(1).toLowerCase();
      const agents = word.start === 0
        ? mentions
            .filter((m) => mentionLabel(m).startsWith(q))
            .map((m) => ({ word: true, agent: true, insert: mentionLabel(m), label: `@${mentionLabel(m)}`, help: helperHelp(m) }))
        : [];
      return [...agents, ...matchingFiles(files, q).map((f) => ({ word: true, insert: f, label: `@${f}`, help: "" }))];
    }
    return [];
  });

  const listKey = $derived(word ? `@${word.start}${word.text}` : text.startsWith("/") ? text : null);
  // The history search has no word of its own (null), so Esc never dismisses its list this way.
  const listOpen = $derived(suggestions.length > 0 && (listKey === null || listKey !== dismissed));
  // A dismissed list may open again as soon as the word has changed.
  $effect(() => {
    if (dismissed !== null && listKey !== dismissed) dismissed = null;
  });

  // Paths for the "@" word under the caret, asked 120 ms after the last key. An agent's full name asks nothing.
  $effect(() => {
    const cur = store.current;
    const q = word ? word.text.slice(1) : null;
    const seq = ++fileSeq;
    const id = q === null ? "" : mentionId(q);
    if (q === null || !cur || id === "utama" || mentions.includes(id)) {
      files = [];
      return;
    }
    const timer = setTimeout(() => {
      api
        .projectFiles(cur, q)
        .catch(() => [] as string[])
        .then((list) => {
          if (seq === fileSeq && store.current === cur) files = list;
        });
    }, 120);
    return () => clearTimeout(timer);
  });

  function helperHelp(mention: string): string {
    const team = store.team;
    if (!team) return "";
    const i = mentions.indexOf(mention);
    const h = team.helpers[i];
    return h ? `${helperLabel(h)} · ${CLI_NAMES[h.cli]} · ${authLabel(h.auth, store.providerName(h.provider))}` : "";
  }

  /** Where a message to the main agent can go: you paste it there yourself. */
  let toMain: HTMLElement | null = $state(null);
  /** The text that was copied last; another text can be copied again. */
  let copied: string | null = $state(null);
  async function copyMessage() {
    const message = parsed.goal;
    const folder = store.current;
    try {
      await navigator.clipboard.writeText(message);
      if (store.current === folder) copied = message;
    } catch (e) {
      if (store.current === folder) note([errorText(e)], true);
    }
  }

  function note(lines: string[], error: boolean | "box" = false) {
    answered = { id: ++noteId, lines, error: !!error, about: error === "box" ? inBox() : null };
    // It makes the conversation shorter from below.
    if (pinned) void scrollDown();
  }
  /** Capture the sender before an asynchronous command can outlive its folder. */
  function noteFor(folder: string | null) {
    return (lines: string[], error: boolean | "box" = false) => {
      if (store.current === folder) note(lines, error);
    };
  }
  const inBox = () => JSON.stringify([text, attached.map((p) => p.name)]);
  $effect(() => {
    if (answered?.about && answered.about !== inBox()) answered = null;
  });
  function closeAnswer() {
    answered = null;
    void focusBox();
  }

  async function scrollDown() {
    await tick();
    toBottom();
  }
  function toBottom() {
    if (!scroller) return;
    scroller.scrollTop = scroller.scrollHeight;
    seen = { top: scroller.scrollTop, height: scroller.scrollHeight };
  }
  /** Where the last scroll left it. */
  let seen = { top: 0, height: 0 };
  /** Only a move up by the user lets go of the end. What grows moves it as well: a picture, the colors of code, earlier tasks. */
  function scrolled(el: HTMLElement) {
    const { scrollTop: top, scrollHeight: height } = el;
    if (height - top - el.clientHeight < 40) pinned = true;
    else if (top < seen.top - 1 && height >= seen.height) pinned = false;
    seen = { top, height };
  }
  /** Runs after each change of a height and before it is painted, so nothing is seen to jump. */
  const followEnd: Attachment<HTMLElement> = (content) => {
    // What the user unfolds stays where it was pressed.
    let pressed = -Infinity;
    const press = () => (pressed = performance.now());
    content.addEventListener("pointerup", press, true);
    content.addEventListener("keydown", press, true);
    const watch = new ResizeObserver(() => {
      if (!pinned || store.scrollTo || !scroller) return;
      if (performance.now() - pressed > OWN_PRESS) toBottom();
      else if (scroller.scrollHeight - scroller.scrollTop - scroller.clientHeight >= 40) pinned = false;
    });
    watch.observe(content);
    // The message box takes room from it.
    const view = content.closest(".ui-scroll-view");
    if (view) watch.observe(view);
    return () => {
      watch.disconnect();
      content.removeEventListener("pointerup", press, true);
      content.removeEventListener("keydown", press, true);
    };
  };
  /** Longer than a fold takes to open. */
  const OWN_PRESS = 400;

  // What the folder shows after the wait may be another one: nothing is said or emptied there.
  async function newTopic() {
    const folder = store.current;
    if (!folder) return;
    try {
      await store.setMark(folder);
      if (store.current !== folder) return;
      note([
        t(
          "New topic, also for the main agent's tasks. The next task does not take the earlier tasks along",
          "Topik baru, juga untuk tugas dari agen utama. Tugas berikutnya tidak membawa tugas sebelumnya",
        ),
      ]);
    } catch (e) {
      if (store.current === folder) note([errorText(e)], true);
    }
  }

  async function clearFolder() {
    const folder = store.current;
    if (!folder) return;
    const note = noteFor(folder);
    const { gone, stay } = store.clearable(folder);
    if (gone) {
      const kept = stay
        ? t(` ${counted(stay, "task that runs, failed unseen or waits for you stays", "tasks that run, failed unseen or wait for you stay")} here.`, ` ${stay} tugas yang berjalan, gagal dan belum kamu lihat, atau menunggu kamu tetap di sini.`)
        : "";
      const ok = await ask({
        title: t("Empty this conversation?", "Kosongkan percakapan ini?"),
        text: t(`${counted(gone, "task goes", "tasks go")} to Archived in the sidebar. Nothing is deleted.`, `${gone} tugas pindah ke Arsip di sidebar. Tidak ada yang dihapus.`) + kept,
        action: t("Empty", "Kosongkan"),
      });
      await focusBox();
      if (!ok || store.current !== folder) return;
    }
    try {
      await store.clearConversation(folder);
      if (!gone) note([t("There was nothing to put away. The next task starts a new topic", "Tidak ada yang perlu dipindahkan. Tugas berikutnya memulai topik baru")]);
    } catch (e) {
      note([errorText(e)], true);
    }
  }

  function notesCommand(line: string) {
    const folder = store.current;
    if (!folder) return;
    // Not from the split words: a note keeps its line breaks.
    const body = line.replace(/^\/\s*\S+/, "").trim();
    if (!body) {
      store.setPanel(true, "notes");
      return;
    }
    const fail = (message: string) => {
      // The typed text is not lost.
      if (!store.drafts[folder]) store.setDraft(folder, line);
      if (store.current === folder) note([message], true);
    };
    const issue = noteIssue(body, store.project?.notes ?? []);
    if (issue) return fail(issue);
    store
      .addNote(folder, body)
      .then(() => {
        if (store.current === folder) note([t("Note added. Every task in this folder gets it", "Catatan ditambahkan. Semua tugas di folder ini menerimanya")]);
      })
      .catch((e) => fail(errorText(e)));
  }

  function runCommand(line: string) {
    const note = noteFor(store.current);
    const [cmd = "", ...rest] = line.slice(1).trim().split(/\s+/);
    const remove = t("remove", "hapus");
    const arg = rest.join(" ");
    // A command goes to the folder letter by letter: two spaces or a tab in quotes mean something.
    const exact = line.replace(/^\/\s*\S+/, "").trim();
    switch (commandId(cmd)) {
      case "help":
        store.help = true;
        break;
      case "use": {
        const typed = arg.replace(/^@/, "");
        const m = mentionId(typed);
        const use = commandName("use");
        if (!m) {
          setPick(null);
          note([t(`The /${use} pick is removed. Messages without @ follow the usual rule`, `Pilihan /${use} dihapus. Pesan tanpa @ ikut aturan biasa`)]);
        } else if (mentions.includes(m)) {
          setPick(m);
          note([t(`Messages without @ go to @${mentionLabel(m)}`, `Pesan tanpa @ dikirim ke @${mentionLabel(m)}`)]);
        } else {
          const choices = mentions.map((x) => `@${mentionLabel(x)}`).join(", ");
          note(
            [t(`There is no @${typed} in this team. Choices: ${choices}`, `Tidak ada @${typed} di Tim ini. Pilihannya: ${choices}`)],
            true,
          );
        }
        break;
      }
      case "notes":
        notesCommand(line);
        break;
      case "new":
        void newTopic();
        break;
      case "limit": {
        const p = store.project;
        const budget = p?.budget_usd ?? null;
        const limit = commandName("limit");
        if (!arg) {
          note([
            p?.limit_minutes
              ? t(
                  `Time limit of this folder: ${p.limit_minutes} minutes for each task. /${limit} ${remove} removes it`,
                  `Batas waktu folder ini: ${p.limit_minutes} menit untuk tiap tugas. /${limit} ${remove} menghapusnya`,
                )
              : t(`This folder has no time limit yet. Example: /${limit} 90`, `Folder ini belum punya batas waktu. Contoh: /${limit} 90`),
          ]);
        } else if (isRemoveWord(arg)) {
          void store.setLimits(null, budget).then(() => note([t("Time limit removed", "Batas waktu dihapus")]))
            .catch((e) => note([errorText(e)], true));
        } else {
          const n = parseMinutes(arg);
          if (n === null) {
            note([t("The time limit must be a whole number from 1 to 600 minutes", "Batas waktu harus bilangan bulat 1 sampai 600 menit")], true);
          } else {
            void store.setLimits(n, budget)
              .then(() => note([t(`Time limit: ${n} minutes for each task in this folder`, `Batas waktu: ${n} menit untuk tiap tugas di folder ini`)]))
              .catch((e) => note([errorText(e)], true));
          }
        }
        break;
      }
      case "budget": {
        const p = store.project;
        const minutes = p?.limit_minutes ?? null;
        const name = commandName("budget");
        // Without grouping: what is shown can be typed again.
        const plain = { maximumFractionDigits: 6, useGrouping: false };
        if (!arg) {
          const usd = p?.budget_usd ? number(p.budget_usd, plain) : null;
          note([
            usd
              ? t(`Budget of this folder: ${usd} USD per task. /${name} ${remove} removes it`, `Anggaran folder ini: ${usd} USD per tugas. /${name} ${remove} menghapusnya`)
              : t(`This folder has no budget yet. Example: /${name} 2`, `Folder ini belum punya anggaran. Contoh: /${name} 2`),
          ]);
        } else if (isRemoveWord(arg)) {
          void store.setLimits(minutes, null).then(() => note([t("Budget removed", "Anggaran dihapus")]))
            .catch((e) => note([errorText(e)], true));
        } else {
          const usd = parseBudget(arg);
          if (usd === null) {
            note([t("The budget must be a number above 0 in USD, for example 1000 or 0.5", "Anggaran harus angka di atas 0 dalam USD, misalnya 1000 atau 0,5")], true);
          } else {
            const shown = number(usd, plain);
            void store.setLimits(minutes, usd)
              .then(() => note([t(`Budget: ${shown} USD per task in this folder`, `Anggaran: ${shown} USD per tugas di folder ini`)]))
              .catch((e) => note([errorText(e)], true));
          }
        }
        break;
      }
      case "rounds": {
        const p = store.project;
        const check = p?.accept;
        const name = commandName("rounds");
        const checkName = commandName("check");
        const needsCheck = t(
          `Set /${checkName} <command> first: the runs go on until that check passes`,
          `Atur dulu /${checkName} <perintah>: putaran berlanjut sampai cek itu lolos`,
        );
        const about = (n: number, command: string) => [
          t(`At most ${n} runs per task in this folder until this check passes: ${command}`, `Paling banyak ${n} putaran per tugas di folder ini sampai cek ini lolos: ${command}`),
          t("Each run is a full run, and the time limit covers all of them together", "Tiap putaran adalah kerja penuh, dan batas waktu berlaku untuk semuanya sekaligus"),
          t("A budget does not limit a subscription login", "Anggaran tidak membatasi login langganan"),
        ];
        if (!arg) {
          if (!p?.rounds) {
            note([t(`This folder has no rounds yet. Example: /${name} 8`, `Folder ini belum mengatur putaran. Contoh: /${name} 8`)]);
          } else {
            note([
              ...(check ? about(p.rounds, check) : [needsCheck]),
              t(`/${name} ${remove} removes it`, `/${name} ${remove} menghapusnya`),
            ]);
          }
        } else if (isRemoveWord(arg) || parseRounds(arg) === 1) {
          void store.setRounds(null).then(() => note([t("Rounds removed", "Pengaturan putaran dihapus")]))
            .catch((e) => note([errorText(e)], true));
        } else {
          const n = parseRounds(arg);
          if (n === null) {
            note([t("Rounds must be a whole number from 1 to 20", "Putaran harus bilangan bulat 1 sampai 20")], true);
          } else if (!check) {
            note([needsCheck], true);
          } else {
            void store.setRounds(n).then(() => note(about(n, check)))
              .catch((e) => note([errorText(e)], true));
          }
        }
        break;
      }
      case "mode": {
        const team = store.team;
        if (!team) {
          note([t("This folder has no team yet", "Folder ini belum punya Tim")], true);
          break;
        }
        note([
          `${t("Main", "Utama")}: ${CLI_NAMES[team.main.cli]} · ${authLabel(team.main.auth, store.providerName(team.main.provider))}`,
          ...team.helpers.map(
            (h, i) => `@${mentionLabel(mentions[i] ?? "")}: ${helperLabel(h)} · ${CLI_NAMES[h.cli]} · ${authLabel(h.auth, store.providerName(h.provider))}`,
          ),
          t(
            "Change the mode on the Team page; Mandor checks the providers' terms every time a team is saved",
            "Mode diubah di halaman Tim; Mandor memeriksa aturan penyedia setiap kali Tim disimpan",
          ),
        ]);
        break;
      }
      case "tasks":
        note(
          live.length
            ? live.map((x) => `${taskAgentLabel(x)} ${x.phase === "running" ? t("running", "berjalan") : t("queued", "antre")}: ${x.goal.slice(0, 80)}`)
            : [t("No running tasks in this folder", "Tidak ada tugas berjalan di folder ini")],
        );
        break;
      case "cancel":
        store.cancelAllRunning();
        note([
          live.length
            ? t(`Stopping ${counted(live.length, "task", "tasks")}`, `Menghentikan ${live.length} tugas`)
            : t("There are no tasks to stop", "Tidak ada tugas untuk dihentikan"),
        ]);
        break;
      case "workers":
        void store.openPrograms();
        break;
      case "team":
        store.view = "teams";
        break;
      case "config":
        store.view = "settings";
        break;
      case "clear":
        void clearFolder();
        break;
      case "undo":
        store.showUndo = true;
        break;
      case "diff": {
        const last = [...store.entries].reverse().find((e) => store.writeOf(e.task_id)?.files.length);
        if (last) {
          store.openDiff(last.task_id);
        } else {
          note([t("No task in this conversation has changed files yet", "Belum ada tugas yang mengubah file di percakapan ini")]);
        }
        break;
      }
      case "check": {
        const accept = store.project?.accept ?? null;
        const name = commandName("check");
        if (!arg) {
          note([
            accept
              ? t(
                  `Check command of this folder: ${accept}. It runs in a separate copy after an agent that writes finishes.`,
                  `Perintah cek folder ini: ${accept}. Dijalankan di salinan terpisah setelah agen yang menulis selesai.`,
                )
              : t(`This folder has no check command yet. Example: /${name} npm test`, `Folder ini belum punya perintah cek. Contoh: /${name} npm test`),
          ]);
        } else if (isRemoveWord(arg)) {
          void store.setWrite(writeMode, null).then(() => note([t("Check command removed", "Perintah cek dihapus")]))
            .catch((e) => note([errorText(e)], true));
        } else {
          store
            .setWrite(writeMode, exact)
            .then(() =>
              note([
                t(
                  `Check command: ${exact}. Mandor runs it itself in a separate copy, without your API keys, for at most 10 minutes.`,
                  `Perintah cek: ${exact}. Mandor menjalankannya sendiri di salinan terpisah, tanpa API key-mu, maksimal 10 menit.`,
                ),
              ]),
            )
            .catch((e) => note([errorText(e)], true));
        }
        break;
      }
      case "setup": {
        const setup = store.project?.setup ?? null;
        if (!arg) {
          note([
            setup
              ? t(
                  `Setup of this folder: ${setup}. It runs in the separate copy before an agent that writes starts; files it makes are not part of the changes.`,
                  `Persiapan folder ini: ${setup}. Dijalankan di salinan terpisah sebelum agen yang menulis mulai; file yang dibuatnya tidak ikut di perubahan.`,
                )
              : t("This folder has no setup command yet. Example: /setup npm ci", "Folder ini belum punya perintah persiapan. Contoh: /persiapan npm ci"),
          ]);
        } else if (isRemoveWord(arg)) {
          void store.setSetup(null).then(() => note([t("Setup command removed", "Perintah persiapan dihapus")]))
            .catch((e) => note([errorText(e)], true));
        } else {
          store
            .setSetup(exact)
            .then(() =>
              note([
                t(
                  `Setup: ${exact}. Mandor runs it in the separate copy before the agent writes, without your API keys, for at most 10 minutes. If it fails, the task stops.`,
                  `Persiapan: ${exact}. Mandor menjalankannya di salinan terpisah sebelum agen menulis, tanpa API key-mu, maksimal 10 menit. Kalau gagal, tugasnya berhenti.`,
                ),
              ]),
            )
            .catch((e) => note([errorText(e)], true));
        }
        break;
      }
      case "picture": {
        const picture = store.project?.picture ?? null;
        const name = commandName("picture");
        if (!arg) {
          note([
            picture
              ? t(
                  `Picture command of this folder: ${picture}. The Diff tab runs it to show a change before and after.`,
                  `Perintah gambar folder ini: ${picture}. Tab Diff menjalankannya untuk menampilkan perubahan sebelum dan sesudah.`,
                )
              : t(`This folder has no picture command yet. Example: /${name} npm run shot`, `Folder ini belum punya perintah gambar. Contoh: /${name} npm run shot`),
          ]);
        } else if (isRemoveWord(arg)) {
          void store
            .setPicture(null)
            .then(() => note([t("Picture command removed", "Perintah gambar dihapus")]))
            .catch((e) => note([errorText(e)], true));
        } else {
          store
            .setPicture(exact)
            .then(() =>
              note([
                t(
                  `Picture command: ${exact}. Mandor runs it in a copy without and with the changes, without your API keys, for at most 10 minutes each. It must save a PNG at the path in MANDOR_PICTURE.`,
                  `Perintah gambar: ${exact}. Mandor menjalankannya di salinan tanpa dan dengan perubahan, tanpa API key-mu, maksimal 10 menit masing-masing. Perintahnya harus menyimpan gambar PNG di alamat yang ada di MANDOR_PICTURE.`,
                ),
              ]),
            )
            .catch((e) => note([errorText(e)], true));
        }
        break;
      }
      case "permissions":
        cycleMode();
        break;
      case "usage":
        store.view = "usage";
        break;
      default:
        note([t(`Unknown command /${cmd}. Type / for the list`, `Perintah /${cmd} tidak dikenal. Ketik / untuk daftarnya`)], true);
    }
  }

  function toNewest() {
    pinned = true;
    const still = window.matchMedia?.("(prefers-reduced-motion: reduce)").matches ?? false;
    scroller?.scrollTo({ top: scroller.scrollHeight, behavior: still ? "auto" : "smooth" });
    box?.focus({ preventScroll: true });
  }

  function setDraft(value: string, folder = store.current) {
    if (folder) store.setDraft(folder, value);
  }

  function setText(value: string) {
    setDraft(value);
    caret = value.length;
  }

  function setPick(agent: string | null) {
    pick = agent;
    if (store.current) store.setPick(store.current, agent);
  }

  async function focusBox() {
    await tick();
    box?.focus();
  }

  /** Puts an earlier message back in the box; the user sends it with Enter. */
  function reuse(text: string, entry?: Entry) {
    setText(text);
    void focusBox();
    const folder = store.current;
    if (!folder) return;
    delete store.attached[folder];
    // Taken over by hand: nobody has to ask about it any more.
    if (entry && store.unstarted(folder).some((e) => e.task_id === entry.task_id)) store.letGo(folder, [entry.task_id]);
    if (entry?.images) api.attachImagesOf(entry.task_id).then((names) => store.attach(folder, names)).catch((e) => {
      if (store.current === folder) note([errorText(e)], "box");
    });
  }

  /** Messages that waited when Mandor closed. Nothing of them runs before the user says so. */
  const waited = $derived(store.current ? store.unstarted(store.current) : []);
  async function resume(folder: string) {
    try {
      await store.resume(folder);
      if (store.current === folder) void scrollDown();
    } catch (e) {
      if (store.current === folder) note([errorText(e)], true);
    }
  }

  /** A queued message in the box, to be changed; it goes on waiting meanwhile. */
  function edit(entry: Entry, text: string) {
    if (!store.current) return;
    store.editing[store.current] = entry.task_id;
    setOnce(store.current, entry.agent, entry.tune);
    reuse(text, entry);
  }
  const editing = $derived(store.entries.find((e) => e.task_id === store.editing[store.current ?? ""]));
  /** The message in the box can still take the place of the one that waits. */
  const inTime = $derived(!!editing && store.editable(editing));
  function stopEditing() {
    if (!store.current) return;
    if (editing) setOnce(store.current, editing.agent, null);
    delete store.editing[store.current];
    delete store.attached[store.current];
    setText("");
    void focusBox();
  }

  // Pictures and files of the message. A file of the project becomes an @path like a picked one;
  // a picture goes along itself when the agent's CLI takes one.
  const attached = $derived(store.attached[store.current ?? ""] ?? []);
  const noPictures = $derived(attached.length > 0 && !!targetHelper && !takesImages(targetHelper.cli));
  /** Files are being dragged over the window. */
  let dropping = $state(false);
  async function show(folder: string, names: string[]) {
    if (names.length && (await store.attach(folder, names)) && store.current === folder) {
      note([t(`A message takes at most ${MAX_IMAGES} pictures`, `Satu pesan paling banyak membawa ${MAX_IMAGES} gambar`)], "box");
    }
  }
  async function dropped(paths: string[]) {
    const folder = store.current;
    if (!folder || !store.team || !paths.length) return;
    try {
      const all = await api.attachFiles(folder, paths);
      if (store.current !== folder) return;
      const asPicture = !targetHelper || takesImages(targetHelper.cli);
      const pictures = all.filter((f) => f.image && (asPicture || !f.path));
      const files = all.filter((f) => f.path && !pictures.includes(f));
      const refused = all.filter((f) => f.why);
      if (files.length) {
        const r = addPaths(text, box ? Math.min(caret, text.length) : text.length, files.map((f) => f.path!));
        setDraft(r.text);
        caret = r.caret;
        void tick().then(() => box?.setSelectionRange(r.caret, r.caret));
      }
      await show(folder, pictures.map((f) => f.image!));
      if (store.current !== folder) return;
      // Last: it is about what the box holds now.
      if (refused.length) note(refused.map(whyNot), "box");
      box?.focus();
      // The box has grown over the end of the conversation.
      if (pinned) void scrollDown();
    } catch (e) {
      if (store.current === folder) note([errorText(e)], "box");
    }
  }
  async function pasted(e: ClipboardEvent) {
    const files = [...(e.clipboardData?.files ?? [])];
    // A copied table brings a picture of itself too: its text is what one wants.
    if (!files.length || e.clipboardData?.getData("text/plain")) return;
    e.preventDefault();
    const folder = store.current;
    if (!folder) return;
    const note = noteFor(folder);
    const pictures = files.filter((f) => f.type.startsWith("image/"));
    try {
      const names: string[] = [];
      for (const file of pictures) names.push(await api.attachImage(new Uint8Array(await file.arrayBuffer())));
      await show(folder, names);
    } catch (error) {
      note([errorText(error)], "box");
    }
    if (pictures.length < files.length) {
      note([t("Pasted files do not say where they are. Drag them here from their folder, or type @ to pick one.", "File yang ditempel tidak membawa lokasinya. Seret ke sini dari foldernya, atau ketik @ untuk memilih.")], "box");
    }
  }
  onMount(() => {
    // The page itself gets no file from outside: Tauri takes the drop and gives the real paths.
    const ready = [
      listen("tauri://drag-enter", () => (dropping = !!store.team && !!store.current)),
      listen("tauri://drag-leave", () => (dropping = false)),
      listen<{ paths: string[] }>("tauri://drag-drop", (e) => {
        dropping = false;
        void dropped(e.payload.paths);
      }),
    ];
    return () => ready.forEach((stop) => void stop.then((off) => off()));
  });

  async function useExample(value: string) {
    setText(value);
    await focusBox();
    box?.setSelectionRange(value.length, value.length);
  }

  /** Puts the agent in front of the text; a first "@word" still being typed gives way. */
  function addressTo(mention: string) {
    const value = `@${mentionLabel(mention)} ${typingFirst && parsed.unknown !== null ? "" : text.trimStart()}`;
    void useExample(value);
  }

  /** A piece of an answer in the box. An empty one goes to the agent that wrote it. */
  function quote(piece: string, taskId: string) {
    const from = shown.find((e) => e.task_id === taskId);
    const start = text.trim() || !from || !mentions.includes(from.agent) ? text : `@${mentionLabel(from.agent)}`;
    void useExample(withQuote(start, piece));
  }

  // What was picked with Ctrl+K, as soon as the message box is there.
  $effect(() => {
    const picked = store.compose;
    if (!picked || !box) return;
    store.compose = null;
    untrack(() => ("agent" in picked ? addressTo(picked.agent) : void useExample(picked.text)));
  });

  function syncCaret() {
    caret = box?.selectionStart ?? 0;
  }

  /**
   * Enter sends a new task (it waits in the agent's queue while the agent is busy).
   * Ctrl+Enter adds the message to the agent's running task instead, where the worker
   * can take one (Codex through the app server).
   */

  async function submit(steer = false, after?: string) {
    const folder = store.current;
    const line = text.trim();
    if (!folder || submitting || !line) return;
    store.submitting[folder] = "sending";
    try {
      await sendMessage(folder, line, steer, after);
    } finally {
      delete store.submitting[folder];
    }
  }

  async function sendMessage(folder: string, line: string, steer: boolean, after?: string) {
    const note = noteFor(folder);
    searching = false;
    answered = null;
    if (line.startsWith("/")) {
      const [cmd = ""] = line.slice(1).split(/\s+/);
      if (!commandId(cmd)) {
        // It may be a message that begins with a path: what was written stays in the box.
        note([t(`There is no command /${cmd}. Type / for the list, or put a word before it to send it as a message`, `Tidak ada perintah /${cmd}. Ketik / untuk daftarnya, atau taruh satu kata di depannya untuk mengirimnya sebagai pesan`)], "box");
        return;
      }
      setText("");
      runCommand(line);
      return;
    }
    const p = parsed;
    if (p.unknown !== null) {
      const agents = mentions.map((m) => `@${mentionLabel(m)}`).join(", ");
      note(
        [
          t(
            `There is no agent @${p.unknown} in this team. Choices: ${agents}. For a folder, write @${p.unknown}/`,
            `Tidak ada agen @${p.unknown} di Tim ini. Pilihannya: ${agents}. Untuk folder, tulis @${p.unknown}/`,
          ),
        ],
        "box",
      );
      return;
    }
    const name = target;
    if (!name) {
      const example = `@${mentionLabel(mentions[0] ?? "reviewer")} ${line}`;
      const use = commandName("use");
      note(
        [t(`Name the agent first, for example ${example}, or pick an agent with /${use}`, `Sebut agennya dulu, misalnya ${example}, atau pilih agen dengan /${use}`)],
        "box",
      );
      return;
    }
    if (name === "utama") {
      // Only you type to the main agent. The way there is under the box; the message stays in it.
      toMain?.focus();
      return;
    }
    const goal = p.goal;
    // Its task could only fail. The way out is beside the box; the message stays in it.
    if (!steer && blocked) {
      wayOut?.focus();
      return;
    }
    if (steer) {
      if (attached.length) {
        note([t("A running task takes only words. Press Enter to send the pictures with a new task.", "Tugas yang sedang berjalan hanya menerima kata. Tekan Enter untuk mengirim gambarnya dengan tugas baru.")], "box");
        return;
      }
      if (draftScope?.issue || draftScope?.paths.some((p) => p.reference)) {
        note([t(
          "Ctrl+Enter keeps what the running task may change. Send a new task with Enter to protect references.",
          "Ctrl+Enter memakai bagian yang boleh diubah tugas yang sedang berjalan. Kirim tugas baru dengan Enter untuk melindungi referensi.",
        )], "box");
        return;
      }
      // An MCP task's agent is the main CLI's id, not a Tim agent: never a steer target.
      const running = live.find((x) => x.origin !== "mcp" && x.agent === name && x.phase === "running");
      if (!running) {
        note(
          [
            t(
              `@${mentionLabel(name)} is not working in this folder. Press Enter to send it as a new task.`,
              `@${mentionLabel(name)} tidak sedang bekerja di folder ini. Tekan Enter untuk mengirimnya sebagai tugas baru.`,
            ),
          ],
          "box",
        );
        return;
      }
      try {
        if (await store.steer(running.task_id, goal)) {
          if (store.submitting[folder] === "sending") setDraft("", folder);
          if (store.current === folder) {
            historyPos = -1;
            void scrollDown();
          }
        } else {
          note([
            t(
              `@${mentionLabel(name)} cannot take an added message. Only Codex can (Settings > Codex, "app-server"). Press Enter to put it in the queue.`,
              `@${mentionLabel(name)} tidak bisa menerima pesan sisipan. Hanya Codex yang bisa (Pengaturan > Codex, "app-server"). Tekan Enter untuk memasukkannya ke antrean.`,
            ),
          ], "box");
        }
      } catch (e) {
        note([errorText(e)], "box");
      }
      return;
    }
    try {
      // An answer goes on with what the task was allowed to change.
      const answers = question;
      const scope = draftScope ? scopeOf(draftScope) : [];
      if (draftScope && !answers && asksFirst(draftScope)) {
        const paths = scope.join("\n");
        const question = {
          title: t("Allow edits to these paths?", "Izinkan perubahan pada path ini?"),
          text: t(
            `Folders include their contents. Quote spaces like @"my file.txt".\n\n${paths}`,
            `Isi folder termasuk. Apit nama berspasi seperti @"file saya.txt".\n\n${paths}`,
          ),
          action: t("Allow", "Izinkan"),
        };
        if (!(await ask(question))) {
          await tick();
          box?.focus();
          return;
        }
        if (store.current !== folder || store.submitting[folder] !== "sending") return;
      }
      // Rust says whether it is still in time: the task may start in this very moment.
      const replaces = store.editing[folder];
      if (replaces && !inTime) delete store.editing[folder];
      const reply = store.answering[folder];
      const tune = once;
      const submitted = attached;
      const images = submitted.map((p) => p.name);
      await store.send(name, goal, scope, undefined, folder, { replaces: inTime ? replaces : undefined, images, tune, after, ...(answers && { replyTo: answers.task_id, answers: true }) });
      if (store.answering[folder] === reply) delete store.answering[folder];
      if (tune && store.once[folder]?.[name] === tune) setOnce(folder, name, null);
      const pictures = store.attached[folder];
      if (pictures === submitted) delete store.attached[folder];
      else if (pictures && images.length) store.attached[folder] = pictures.filter((p) => !images.includes(p.name));
      if (store.editing[folder] === replaces) delete store.editing[folder];
      if (store.submitting[folder] === "sending") setDraft("", folder);
      if (store.current === folder) {
        store.back = null;
        historyPos = -1;
        void scrollDown();
      }
    } catch (e) {
      note([errorText(e)], "box");
    }
  }

  function accept(i: number) {
    const s = suggestions[i];
    if (!s) return;
    if (s.word && word) {
      const r = applyPick(text, word, s.insert, !s.agent);
      setDraft(r.text);
      caret = r.caret;
      void tick().then(() => box?.setSelectionRange(r.caret, r.caret));
    } else {
      setText(s.insert);
    }
    searching = false;
    suggestIndex = 0;
    box?.focus();
  }

  function onKey(e: KeyboardEvent) {
    const caretAtStart = box ? box.selectionStart === 0 && box.selectionEnd === 0 : false;
    if (listOpen) {
      if (e.key === "ArrowDown") {
        e.preventDefault();
        suggestIndex = (suggestIndex + 1) % suggestions.length;
        return;
      }
      if (e.key === "ArrowUp") {
        e.preventDefault();
        suggestIndex = (suggestIndex - 1 + suggestions.length) % suggestions.length;
        return;
      }
      const chosen = suggestions[suggestIndex];
      // A word that already is the pick: Enter sends.
      const already = chosen !== undefined && (chosen.word
        ? word?.text === `@${chosen.insert}` || word?.text === `@${chosen.insert.replace(/\/$/, "")}`
        : chosen.insert.trim() === text.trim());
      if ((e.key === "Tab" && !e.shiftKey) || (e.key === "Enter" && !e.shiftKey && !already && (searching || word !== null || !text.includes(" ")))) {
        e.preventDefault();
        accept(suggestIndex);
        return;
      }
    }
    if (e.key === "Enter" && !e.shiftKey) {
      e.preventDefault();
      if (!e.repeat) void submit(e.ctrlKey);
      return;
    }
    if (e.ctrlKey && e.key.toLowerCase() === "r") {
      e.preventDefault();
      searching = !searching;
      suggestIndex = 0;
      return;
    }
    if (e.key === "ArrowUp" && !e.ctrlKey && (text === "" || caretAtStart || historyPos >= 0)) {
      const h = store.history();
      if (!h.length) return;
      e.preventDefault();
      historyPos = Math.min(historyPos + 1, h.length - 1);
      setText(h[h.length - 1 - historyPos] ?? "");
      return;
    }
    if (e.key === "ArrowDown" && !e.ctrlKey && historyPos >= 0) {
      e.preventDefault();
      historyPos -= 1;
      const h = store.history();
      setText(historyPos >= 0 ? (h[h.length - 1 - historyPos] ?? "") : "");
    }
  }

  const capital = (s: string) => s.charAt(0).toUpperCase() + s.slice(1);

  function cycleMode() {
    const order = WRITE_MODES.map((m) => m.id);
    setMode(order[(order.indexOf(writeMode) + 1) % order.length] ?? "auto");
  }

  function setMode(next: WriteMode) {
    if (next === writeMode) return;
    const note = noteFor(store.current);
    store
      .setWrite(next, store.project?.accept ?? null)
      .then(() => note([`Mode: ${writeModeLabel(next)}. ${WRITE_MODES.find((m) => m.id === next)?.help ?? ""}`]))
      .catch((err) => note([errorText(err)], true));
  }

  /** Closes the undo list. Focus that was in it goes to the composer; focus elsewhere stays. */
  async function closeUndo() {
    store.showUndo = false;
    await tick();
    if (document.activeElement === document.body) box?.focus();
  }

  /** The newest task that runs in this folder, else the newest that waits. */
  const stoppable = $derived([...live].reverse().find((x) => x.phase === "running") ?? live.at(-1) ?? null);
  /** The task that a second Esc stops. */
  let stopAsked: string | null = $state(null);
  let stopTimer: ReturnType<typeof setTimeout> | undefined;
  function askStop(id: string | null) {
    clearTimeout(stopTimer);
    stopAsked = id;
    if (id) stopTimer = setTimeout(() => (stopAsked = null), STOP_MS);
  }
  const stopping = $derived(stopAsked && stoppable?.task_id === stopAsked ? stoppable : null);

  function handleEscape(repeat: boolean) {
    const step = escapeStep({
      repeat,
      searching,
      list: listOpen,
      editing: !!editing,
      undo: store.showUndo,
      verify: store.verifyFor !== null,
      inBox: !!box && document.activeElement === box,
      task: stoppable?.task_id ?? null,
      asked: stopAsked,
    });
    if (step === "search") searching = false;
    else if (step === "list") dismissed = listKey;
    else if (step === "edit") stopEditing();
    else if (step === "undo") void closeUndo();
    else if (step === "verify") {
      store.verifyFor = null;
      void focusBox();
    } else if (step === "ask") askStop(stoppable!.task_id);
    else if (step === "stop") {
      const id = stopAsked!;
      askStop(null);
      void store.cancel(id);
    }
  }

  const smooth = (e: KeyboardEvent): ScrollBehavior =>
    e.repeat || window.matchMedia?.("(prefers-reduced-motion: reduce)").matches ? "auto" : "smooth";

  /** Ctrl+Up and Ctrl+Down: your message before or after the one at the top. After the last one comes the end. */
  async function jumpMessage(e: KeyboardEvent) {
    if (!scroller) return;
    if (e.key === "ArrowUp" && first > 0) {
      first = 0;
      await tick();
    }
    const top = scroller.getBoundingClientRect().top;
    const mine = [...scroller.querySelectorAll<HTMLElement>("[data-task] > .you, .day")];
    const to = jump(mine.map((el) => el.getBoundingClientRect().top - top - GAP), e.key === "ArrowUp" ? "up" : "down");
    const by = scroller.scrollTop;
    const end = e.key === "ArrowUp" ? 0 : scroller.scrollHeight;
    scroller.scrollTo({ top: to === null ? end : by + mine[to]!.getBoundingClientRect().top - top - GAP, behavior: smooth(e) });
  }

  /** The keys that work wherever the focus is in the conversation, unless a field or a menu has it. */
  function roam(e: KeyboardEvent): boolean {
    if (e.defaultPrevented || store.palette || store.help || store.view !== "conversation" || store.centerTab !== "chat") return false;
    const at = document.activeElement;
    const inBox = !!box && at === box;
    if (!inBox && at?.closest("input, textarea, select, [contenteditable], [role=menu], [role=listbox], [role=tablist], [role=tree], [role=separator], [data-dialog]")) return false;
    if (e.ctrlKey && !e.shiftKey && !e.altKey && (e.key === "ArrowUp" || e.key === "ArrowDown")) {
      void jumpMessage(e);
      return true;
    }
    // A long message scrolls in its own box first.
    if (inBox && !listOpen && !e.ctrlKey && !e.shiftKey && !e.altKey && (e.key === "PageUp" || e.key === "PageDown") && box!.scrollHeight <= box!.clientHeight + 1) {
      scroller?.scrollBy({ top: (e.key === "PageUp" ? -1 : 1) * (scroller.clientHeight - 60), behavior: smooth(e) });
      return true;
    }
    // What is typed goes to the message box. A button that was reached with the keyboard keeps its keys, so
    // that a screen reader's focus stays where it is.
    if (!inBox && box && !box.disabled && (at === document.body || !byKeys) && types({ key: e.key, ctrlKey: e.ctrlKey, altKey: e.altKey, metaKey: e.metaKey, isComposing: e.isComposing, altGraph: e.getModifierState("AltGraph") })) {
      box.focus();
      box.setSelectionRange(box.value.length, box.value.length);
    }
    return false;
  }
  /** The focus was last moved with the keyboard, not with the mouse. */
  let byKeys = false;

  function onGlobalKey(e: KeyboardEvent) {
    if (store.showFirstRun || store.confirmQuit || asking() || dialogOpen()) return;
    if (fromTerminal(e)) return;
    if (e.key === "Tab" || e.key.startsWith("Arrow") || e.key === "F8") byKeys = true;
    if (roam(e)) {
      e.preventDefault();
      return;
    }
    if (e.key === "Escape") {
      // A field or a menu has used it to close itself.
      if (e.defaultPrevented) return;
      e.preventDefault();
      handleEscape(e.repeat);
      return;
    }
    if (e.ctrlKey && !e.shiftKey && !e.altKey && e.key.toLowerCase() === "f" && store.view === "conversation" && store.centerTab === "chat" && store.current && !store.palette && !store.help) {
      e.preventDefault();
      if (store.find) finder?.again();
      else store.find = true;
      return;
    }
    // Everywhere in the conversation, not only in the box.
    if (e.ctrlKey && e.shiftKey && !e.altKey && e.key.toLowerCase() === "m" && store.view === "conversation" && store.centerTab === "chat" && store.current && !store.palette && !store.help) {
      e.preventDefault();
      if (!e.repeat) cycleMode();
      return;
    }
    if (e.ctrlKey && !e.shiftKey && e.key.toLowerCase() === "o") {
      e.preventDefault();
      expandAll = !expandAll;
    }
  }

  $effect(() => {
    // Reset per folder.
    const cur = store.current;
    untrack(() => {
      answered = null;
      // The box shows this folder's draft: nothing about the other one's text stays.
      caret = cur ? (store.drafts[cur]?.length ?? 0) : 0;
      dismissed = null;
      searching = false;
      suggestIndex = 0;
      files = [];
      pick = cur ? store.pickOf(cur) : null;
      historyPos = -1;
      store.showUndo = false;
      pinned = true;
      if (!store.scrollTo) void scrollDown();
    });
  });

  // After the reset above, so that the line stays when the folder was just opened.
  $effect(() => {
    if (!store.arrivedNotes.length) return;
    const folder = store.current;
    untrack(() => {
      for (const added of store.arrivedNotes.splice(0)) {
        const text = excerpt(added.text);
        if (added.project === folder) note([t(`@main added a note: ${text}`, `@utama menambah catatan: ${text}`)]);
      }
    });
  });

  // A finished result and a question of an agent scroll into view, unless the user has scrolled up.
  $effect(() => {
    const count = finishedCount + asked;
    untrack(() => {
      const rose = count > resultCount;
      resultCount = count;
      if (rose && pinned && !store.scrollTo) void scrollDown();
    });
  });

  // The last tasks come first, so that a long conversation is there at once; the earlier ones are
  // added above them, a few per frame.
  const FIRST_TASKS = 12;
  const MORE_TASKS = 24;
  /** So many of today stay open; more of them would only fill the memory. */
  const OPEN_TASKS = 50;
  $effect.pre(() => {
    void store.current;
    void today;
    if (loading) return;
    old = untrack(() => {
      const now = Date.now();
      const early = new Set(shown.slice(0, Math.max(0, shown.length - OPEN_TASKS)).map((e) => e.task_id));
      return Object.fromEntries(shown.filter((e) => store.tasks[e.task_id] && !store.unseen.includes(e.task_id) && isOld(e.created, store.statusOf(e.task_id), now, early.has(e.task_id))).map((e) => [e.task_id, true]));
    });
  });
  $effect.pre(() => {
    void store.current;
    if (loading) return;
    first = untrack(() => (store.scrollTo ? 0 : Math.max(0, shown.length - FIRST_TASKS)));
  });
  $effect(() => {
    if (loading || first === 0) return;
    let timer: ReturnType<typeof setTimeout>;
    const frame = requestAnimationFrame(() => {
      timer = setTimeout(() => {
        first = Math.max(0, first - MORE_TASKS);
        if (pinned && !store.scrollTo) void scrollDown();
      });
    });
    return () => {
      cancelAnimationFrame(frame);
      clearTimeout(timer);
    };
  });

  // The conversation has been read: its end is what you left.
  $effect(() => {
    if (loading) return;
    untrack(() => {
      if (pinned && !store.scrollTo) void scrollDown();
    });
  });

  let finder: FindBar | null = $state(null);
  /** For Ctrl+F: the task in the page and unfolded; the bar itself scrolls to the words in it. */
  async function unfoldTask(id: string): Promise<HTMLElement | null> {
    pinned = false;
    first = 0;
    if (old[id]) opened[id] = true;
    await tick();
    return scroller?.querySelector<HTMLElement>(`[data-task="${CSS.escape(id)}"]`) ?? null;
  }

  // Opening a conversation shows its last message, also when it was open already or lay behind the terminals.
  $effect.pre(() => {
    void store.toEnd;
    if (store.centerTab !== "chat") return;
    untrack(() => {
      if (store.scrollTo) return;
      pinned = true;
      void scrollDown();
    });
  });

  // A task picked in the sidebar or the Diff panel: scroll to it.
  $effect(() => {
    const id = store.scrollTo;
    if (!id || !scroller) return;
    pinned = false;
    first = 0;
    if (old[id]) opened[id] = true;
    void tick().then(() => {
      const el = scroller?.querySelector<HTMLElement>(`[data-task="${CSS.escape(id)}"]`);
      const inCard = store.scrollFocus ? el?.querySelector<HTMLElement>("[data-answer]") : null;
      // F8 is for the buttons: in a low window they go before the top of the task.
      const low = !!el && !!inCard && !!scroller && inCard.getBoundingClientRect().bottom - el.getBoundingClientRect().top > scroller.clientHeight - 40;
      (low ? inCard : el)?.scrollIntoView({ block: low ? "end" : "start" });
      store.scrollTo = null;
      if (store.scrollFocus) {
        store.scrollFocus = false;
        const answer = inCard ?? document.querySelector<HTMLElement>(`[data-changes="${CSS.escape(id)}"] [data-answer]`);
        answer?.focus({ preventScroll: true });
      }
    });
  });

  $effect(() => {
    void text;
    suggestIndex = 0;
  });

  // The team was removed and the folder's last terminal is closed.
  $effect(() => {
    if (store.centerTab === "terminal" && !store.terminalReady) store.centerTab = "chat";
  });

  // Returning from the Terminal tab puts the caret back in the composer. The panel state is
  // not read here: closing the panel must leave focus on its toggle.
  $effect(() => {
    if (store.centerTab === "chat") void tick().then(() => box?.focus());
  });
</script>

<svelte:window onkeydown={onGlobalKey} onpointerdown={() => (byKeys = false)} onfocus={cameBack} />

{#if store.sending}<SendDialog folder={store.sending} onclose={() => (store.sending = null)} />{/if}

{#if !store.current && store.starting}
  <div class="column opening"><LoadingTalk text={t("Opening the last conversation…", "Membuka percakapan terakhir…")} /></div>
{:else if !store.current}
  <div class="empty">
    <h2>{t("Open a project folder", "Buka folder proyek")}</h2>
    <p class="muted">
      {t(
        "The agents work in the folder you open. You choose at the message box: their changes wait for your approval, or go in at once and can be undone.",
        "Para agen bekerja di folder yang kamu buka. Kamu yang memilih di kotak pesan: perubahan mereka menunggu persetujuanmu, atau langsung masuk dan bisa diurungkan.",
      )}
    </p>
    <Button variant="primary" data-after-forget onclick={onPickFolder}>{t("Choose a folder", "Pilih folder")}</Button>
  </div>
{:else}
  <div class="conv">
    {#if store.centerTab === "terminal" && store.terminalReady && store.current}
      {#key store.current}
        <div class="termarea" role="tabpanel" id="center-panel-terminal" aria-labelledby="center-tab-terminal"><TerminalTiles project={store.current} /></div>
      {/key}
    {:else}
    {#if store.find}<FindBar bind:this={finder} entries={shown} show={unfoldTask} onclose={() => { store.find = false; void focusBox(); }} />{/if}
    <Scroll
      over
      bind:viewport={scroller}
      role="tabpanel"
      id="center-panel-chat"
      aria-labelledby="center-tab-chat"
      onscroll={(e) => scrolled(e.currentTarget)}
    >
      <FileMenu>
      {#snippet children(props)}
      <div {...props} class="transcript" {@attach followEnd}>
        <div class="column">
        {#if !store.team}
          {#key store.current}<TeamSetup onDone={focusBox} />{/key}
        {:else}
          <ProjectFileBanner />
          {#if !shown.length}
            <Starters team={store.team} {mentions} onPick={useExample} onArrive={() => box?.focus()} />
          {/if}
        {/if}
        {#if loading}
          <LoadingTalk text={t("Loading the conversation…", "Memuat percakapan…")} />
        {:else}
          {#key store.current}
            <div class="talk">
              {#each shown.slice(first) as entry, i (entry.task_id)}
                {const id = $derived(entry.task_id)}
                {const before = $derived(shown[first + i - 1])}
                {#if days && (!before || dayOf(before.created) !== dayOf(entry.created))}
                  <h2 class="day">{dayLabel(entry.created, today)}</h2>
                {/if}
                <Guarded what={() => t(`the task "${store.titleOf(entry).title}"`, `tugas "${store.titleOf(entry).title}"`)}>
                {#if old[id]}
                  <OldTask {entry} bind:open={() => !!opened[id], (on) => (opened[id] = on)}><div class="reopened"><TaskBlock {entry} {expandAll} onreuse={reuse} onedit={edit} onanswer={answerTo} /></div></OldTask>
                {:else}
                  <TaskBlock {entry} {expandAll} onreuse={reuse} onedit={edit} onanswer={answerTo} />
                {/if}
                </Guarded>
              {/each}
            </div>
          {/key}
        {/if}
        </div>
      </div>
      {/snippet}
      </FileMenu>
    </Scroll>
    <AskQuote onquote={quote} />

    {#if store.showUndo}
      <UndoList onClose={closeUndo} />
    {:else if store.verifyFor !== null}
      {#key store.verifyFor}<VerificationPanel project={store.current} taskId={store.verifyFor} onClose={() => { store.verifyFor = null; void focusBox(); }} />{/key}
    {/if}

    <div class={["inputwrap", { fades: !store.showUndo && store.verifyFor === null }]}>
      {#if !pinned && !store.showUndo && store.verifyFor === null}
        <div class="newest"><IconButton icon="down" label={t("To the newest message", "Ke pesan terbaru")} onclick={toNewest} /></div>
      {/if}
      <div class="column composer">
      {#if listOpen}
        <Suggestions
          id="suggest"
          label={t("Suggestions", "Saran")}
          title={searching ? t("Search history (Esc closes)", "Cari riwayat (Esc menutup)") : undefined}
          items={suggestions}
          index={suggestIndex}
          onpick={accept}
        />
      {/if}
      {#each answered ? [answered] : [] as a (a.id)}
        <div class="answer">
          <Scroll class="said" label={t("Answer of the command", "Jawaban perintah")}>
            <div class={{ bad: a.error }} role={a.error ? "alert" : "status"}>{#each a.lines as l, i (i)}<div>{l}</div>{/each}</div>
          </Scroll>
          <IconButton icon="close" size={14} label={t("Close", "Tutup")} onclick={closeAnswer} />
        </div>
      {/each}
      {#if store.back}
        <div class="answer back" role="status">
          <Button variant="bare" class="go" {@attach tip(t("Go to it", "Buka tugasnya"))} onclick={() => void store.goBack()}>{backLine(store.back.count)}</Button>
          <IconButton icon="close" size={14} label={t("Close", "Tutup")} onclick={() => (store.back = null)} />
        </div>
      {/if}
      {#if store.current && waited.length}
        {const folder = $derived(store.current)}
        {const busy = $derived(!!store.resuming[folder])}
        <div class="answer back" role="status">
          <span class="grow">{t(`${counted(waited.length, "message", "messages")} never got a turn, because Mandor was closed`, `${waited.length} pesan belum sempat dimulai karena Mandor tertutup`)}</span>
          <Button small disabled={busy} onclick={() => void resume(folder)}>{#if busy}<Spinner />{/if}{t("Go on", "Lanjutkan")}</Button>
          <IconButton icon="close" size={14} label={t("Close", "Tutup")} onclick={() => store.letGo(folder)} />
        </div>
      {/if}
      {#if gitNeed && store.current}
        {#key store.current}<GitSetup folder={store.current} need={gitNeed} bind:button={wayOut} onnote={note} ondone={() => void focusBox()} />{/key}
      {/if}
      {#if checkIdea}
        <div class="answer back" role="status">
          <span class="grow">
            {t("This project has", "Proyek ini punya")} <code>{checkIdea.check}</code>{#if checkIdea.about} <span class="muted">({checkIdea.about})</span>{/if}{t(". Run it after every change?", ". Jalankan setelah tiap perubahan?")}
            {#if checkIdea.setup && !store.project?.setup}<span class="muted">{t("Its packages are installed first with", "Paketnya dipasang dulu dengan")} <code>{checkIdea.setup}</code>.</span>{/if}
            {#if checkIdea.hooks?.length}<span class="muted">{t("Also runs:", "Juga menjalankan:")} {#each checkIdea.hooks as hook, i}{#if i > 0}, {/if}<code>{hook}</code>{/each}.</span>{/if}
          </span>
          <Button small onclick={() => void answerCheck(true)}>{t("Use", "Pakai")}</Button>
          <IconButton icon="close" size={14} label={t("Not in this folder", "Tidak di folder ini")} onclick={() => void answerCheck(false)} />
        </div>
      {/if}
      <div class={["box", { dropping }]}>
        {#if editing}
          <div class="editing" role="status">
            <Icon name="edit" size={14} />
            <span>{inTime ? t("Changing a message that waits. It keeps its place.", "Mengubah pesan yang masih antre. Tempat antrenya tetap.") : t("That task has started. Enter sends this as a new one.", "Tugas itu sudah mulai. Enter mengirim ini sebagai tugas baru.")}</span>
            <IconButton icon="close" size={14} label={t("Leave the message as it was (Esc)", "Biarkan pesannya seperti semula (Esc)")} onclick={stopEditing} />
          </div>
        {/if}
        {#if dropping}
          <div class="editing" role="status">{t("Let go to add it to the message", "Lepas untuk menambahkannya ke pesan")}</div>
        {/if}
        {#if attached.length}
          <Scroll class="draft-pictures" label={t("Attached pictures", "Gambar terlampir")}>
            <div class="previews">
              <Thumbs urls={attached.map((p) => p.url)} onremove={(i) => (store.attached[store.current!] = attached.filter((_, n) => n !== i))} />
            </div>
          </Scroll>
        {/if}
        <Label class="sr-only" for="message">{t("Message", "Pesan")}</Label>
        <Textarea
          bind:ref={box}
          id="message"
          role="combobox"
          aria-autocomplete="list"
          aria-expanded={listOpen}
          aria-controls="suggest"
          aria-activedescendant={listOpen ? suggestionId("suggest", suggestIndex) : undefined}
          bind:value={() => text, (v) => setDraft(v)}
          rows={Math.min(8, Math.max(1, text.split("\n").length))}
          placeholder={store.team
            ? question
              ? t(`Your answer to @${mentionLabel(question.agent)}…`, `Jawabanmu untuk @${mentionLabel(question.agent)}…`)
              : `@${mentionLabel(receiverName ?? mentions[0] ?? t("role", "peran"))} ${t("your task…  (/ for commands)", "tugasnya…  (/ untuk perintah)")}`
            : t("Choose a team first", "Pilih Tim dulu")}
          disabled={!store.team}
          onkeydown={onKey}
          oninput={syncCaret}
          onpaste={(e) => void pasted(e)}
          onclick={syncCaret}
          onkeyup={syncCaret}
        />
        {#if store.team}
          <div class="tools">
            <FolderChoices />
            <span class="spacer"></span>
            {#if target && target !== "utama" && badWord === null}
              {#if targetHelper}
                {const name = $derived(`@${mentionLabel(target)}`)}
                <Button small class="to" aria-label="{t("To", "Ke")} {name}. {tuneLabel(name)}: {tuneText(once ?? targetHelper)}{once ? `. ${t("Only this message", "Hanya pesan ini")}` : ""}" {@attach tip(`${tuneText(once ?? targetHelper)} · ${about} · ${t("press to change the model", "tekan untuk mengganti model")}`)} onclick={() => (tuning = true)}>
                  <span class="muted toward">{t("To", "Ke")}</span> <span class="mention">{name}</span> {#if need}<Dot tone="bad" /> <span class="model bad">{NEED_WORDS[need.need]}</span>{:else}<span class={["model", { muted: !once, once }]}>{tuneText(once ?? targetHelper)}{#if once}<span class="muted">{" · "}{t("only this message", "hanya pesan ini")}</span>{/if}</span>{/if}<Icon name="chevronDown" size={14} />
                </Button>
              {:else}
                <span class="muted to" {@attach tip(about)}>{t("To", "Ke")} <span class="mention">@{mentionLabel(target)}</span></span>
              {/if}
            {/if}
            {#if submitting}<span role="status"><Spinner /><span class="sr-only">{t("Sending…", "Mengirim…")}</span></span>{/if}
            <IconButton icon="send" size={15} class="send" label={t("Send (Enter)", "Kirim (Enter)")} disabled={submitting || !text.trim()} onclick={() => void submit()} />
          </div>
        {/if}
      </div>
      {#if tuning && targetHelper}
        <TuneDialog helper={targetHelper} name={`@${mentionLabel(target ?? "")}`} id="message" {once} ononce={(tune) => store.current && target && setOnce(store.current, target, tune)} onclose={() => (tuning = false)} />
      {/if}
      {#if store.team}
        <!-- One line at a time: that the agent cannot work yet goes before the word on its paths. -->
        {#if readOnly && parsed.goal && !searching}
          <div class="small need" role="status" onkeydowncapture={(e) => e.repeat && e.preventDefault()}>
            <span class="muted">{t(`@${mentionLabel(target ?? "")} writes files, and this folder is read only.`, `@${mentionLabel(target ?? "")} menulis file, dan folder ini dalam mode baca saja.`)}</span>
            <Button small bind:ref={wayOut} onclick={() => void allowWriting()}>{t("Switch to write with approval", "Ganti ke tulis dengan persetujuan")}</Button>
          </div>
        {:else if question && parsed.goal && !searching && !need}
          <div class="small need" role="status">
            <span class="muted">{t(`This answers the question of @${mentionLabel(question.agent)}, which then goes on.`, `Ini menjawab pertanyaan @${mentionLabel(question.agent)}, lalu tugasnya berlanjut.`)}</span>
            <Button small onclick={() => (store.answering[store.current!] = null, void focusBox())}>{t("Send as a new task", "Kirim sebagai tugas baru")}</Button>
          </div>
        {:else if ahead && parsed.goal && !searching && !need && !text.trimStart().startsWith("/")}
          <div class="small need" role="status">
            <span class="muted">{t(`${taskAgentLabel(ahead)} is not done yet, so @${mentionLabel(target ?? "")} sees the folder as it is now.`, `${taskAgentLabel(ahead)} belum selesai, jadi @${mentionLabel(target ?? "")} hanya melihat keadaan sekarang.`)}</span>
            <Button small disabled={submitting} onclick={() => void submit(false, ahead?.task_id)}>{t("Send when it is done", "Kirim setelah selesai")}</Button>
          </div>
        {:else if draftScope && parsed.goal && !searching && (!need || draftScope.issue || draftScope.paths.length)}
          <Scroll class="scopes" role="group" aria-label={t("What the new task may change", "Bagian yang boleh diubah tugas baru")}>
            <div class="scope small">
              {#if draftScope.paths.length}
                <span class="muted">{t("What the new task may change", "Bagian yang boleh diubah tugas baru")}</span>
                {#each draftScope.paths as entry, i (i)}
                  <Toggle
                    class="small"
                    aria-label={t(`Reference only: ${entry.path}`, `Hanya referensi: ${entry.path}`)}
                    pressed={entry.reference}
                    {@attach tip(entry.reference ? t("Allow edits", "Izinkan perubahan") : t("Use as reference only", "Gunakan hanya sebagai referensi"))}
                    onchange={() => setText(toggleReference(text, parsed.goal, entry))}
                  >
                    <code>{entry.path}</code>
                    {entry.reference ? t("Reference only", "Hanya referensi") : t("Editable", "Bisa diubah")}
                  </Toggle>
                {/each}
              {:else if !draftScope.issue}
                <span class="muted">{writeMode === "auto"
                  ? t("No @path: edits can cover the whole folder, and you can undo them.", "Tanpa @path: seluruh folder bisa diubah, dan bisa kamu urungkan.")
                  : t("No @path: edits can cover the whole folder, and wait for you.", "Tanpa @path: seluruh folder bisa diubah, dan hasilnya menunggu kamu.")}</span>
              {/if}
              {#if draftScope.issue}
                <span class="bad" role="status">{draftScope.issue}</span>
              {/if}
            </div>
          </Scroll>
        {/if}
        {#if noPictures && targetHelper}
          <div class="bad small" role="status">{t(`${CLI_NAMES[targetHelper.cli]} takes no pictures. Remove them or pick another agent.`, `${CLI_NAMES[targetHelper.cli]} tidak menerima gambar. Hapus gambarnya atau pilih agen lain.`)}</div>
        {:else if stopping}
          <div class="small ask" role="status">{t(`Press Esc again to stop ${taskAgentLabel(stopping)}`, `Tekan Esc sekali lagi untuk menghentikan ${taskAgentLabel(stopping)}`)}</div>
        {:else if need && !readOnly && targetHelper && text.trim() && !text.trimStart().startsWith("/")}
          <div class="small need" role="status">
            <Dot tone="bad" />
            <span>{t(`${CLI_NAMES[targetHelper.cli]} is ${NEED_WORDS[need.need]}, so this task would fail.`, `${CLI_NAMES[targetHelper.cli]} ${NEED_WORDS[need.need]}, jadi tugas ini akan gagal.`)}{#if need.text}{" "}<span class="muted">{need.text}</span>{/if}</span>
            {#if need.need === "login"}
              <Button small onclick={signIn}>{signing ? t("Go to the sign-in", "Lanjutkan masuk") : t("Sign in", "Masuk")}</Button>
            {:else if need.need === "install" && store.installable(targetHelper.cli)}
              <Button small onclick={() => (store.installing = targetHelper.cli)}>{t("Install", "Pasang")}</Button>
            {:else}
              <Button small onclick={() => (need?.need === "install" ? void store.openPrograms() : (store.view = "settings"))}>{need.need === "install" ? t("Open Programs", "Buka Program") : t("Open Settings", "Buka Pengaturan")}</Button>
            {/if}
          </div>
        {:else if nearly}
          <div class="small ask" role="status">{t(`${Math.round(nearly.used_percent)}% of your Codex subscription is used.`, `Langganan Codex-mu sudah terpakai ${Math.round(nearly.used_percent)}%.`)}{#if nearly.resets_unix}{" "}{t(`Resets: ${resetTime(nearly.resets_unix)}.`, `Pulih: ${resetTime(nearly.resets_unix)}.`)}{/if}</div>
        {/if}
        {#if badWord !== null}
          <div class="muted small">
            <span class="mention">@{badWord}</span> {t("is not an agent of this team. For a folder, write", "bukan agen Tim ini. Untuk folder, tulis")} <code>@{badWord}/</code>
          </div>
        {:else if target === "utama"}
          <div class="muted small who" role="status">
            {t("The main agent reads what you type yourself in the Terminal tab.", "Agen utama membaca yang kamu ketik sendiri di tab Terminal.")}
            <Button bind:ref={toMain} small disabled={!store.terminalReady} onclick={() => (store.centerTab = "terminal")}>{t("Open the Terminal", "Buka Terminal")}</Button>
            {#if parsed.goal}
              <Button small onclick={copyMessage}>{copied === parsed.goal ? t("Copied", "Tersalin") : t("Copy the message", "Salin pesannya")}</Button>
            {/if}
          </div>
        {:else if !target && text.trim()}
          <div class="muted small who">
            {t("Who should do it?", "Siapa yang mengerjakan?")}
            {#each mentions as m (m)}
              <Button small onclick={() => addressTo(m)}>@{mentionLabel(m)}</Button>
            {/each}
          </div>
        {/if}
      {/if}
      </div>
    </div>
    {/if}
  </div>
{/if}

<style>
  .empty { max-width: 440px; margin: 20vh auto 0; padding: 0 16px; text-align: center; text-wrap: balance; }
  .conv { position: relative; display: grid; grid-template-rows: 1fr auto auto; height: 100%; min-height: 0; container-type: size; }
  .opening { padding: 0 20px; }
  /* The conversation of a folder comes in as one piece. */
  .talk { animation: list-in-up 200ms ease-out; }
  .column { max-width: var(--content-w); margin: 0 auto; width: 100%; }
  /* The top bar may wrap at high zoom. Shrink the draft, not its controls, in the remaining space. */
  .composer { position: relative; container-type: inline-size; display: flex; flex-direction: column; max-height: calc(100cqh - 28px); }
  .termarea { grid-row: 1 / -1; min-height: 0; }
  .transcript { padding: 8px 24px 28px; }
  .answer { display: flex; align-items: flex-start; gap: 4px; margin-bottom: 6px; padding: 5px 5px 5px 14px; background: var(--panel); border-radius: var(--radius); font-size: var(--text-sm); animation: list-in-up 150ms ease-out; }
  .answer > :global(.said) { flex: 1; max-height: min(240px, 34vh); padding: 3px 0; }
  .answer > .grow { flex: 1; align-self: center; min-width: 0; }
  .answer > :global(.go) { flex: 1; padding: 2px 0; background: transparent; min-width: 0; min-height: 24px; text-align: left; font-weight: 400; }
  .day { display: flex; align-items: center; gap: 12px; margin: 28px 0 8px; color: var(--muted); font-size: var(--text-xs); font-weight: 400; }
  .day::after { content: ""; flex: 1; height: 1px; background: var(--line); }
  .day:first-child { margin-top: 12px; }
  .talk :global(:where(.old)) {
    display: flex;
    align-items: center;
    gap: 8px;
    width: 100%;
    min-height: 28px;
    padding: 4px 8px;
    border-radius: var(--radius-in);
    background: transparent;
    font-size: var(--text-sm);
    line-height: 18px;
    text-align: left;
  }
  .talk :global(.block + :where(.old)) { margin-top: 20px; }
  .talk :global(:where(.old):hover) { background: var(--panel); }
  .reopened { margin-bottom: 20px; padding-bottom: 4px; }
  /* The conversation fades out under it instead of being cut. */
  .inputwrap { position: relative; padding: 0 24px 12px; }
  @container (max-width: 320px) {
    .inputwrap { padding-inline: 10px; }
  }
  /* Beside the column, where no card has a button; in a narrow window that is the edge. */
  .newest { position: absolute; z-index: 1; top: -34px; right: max(0px, calc(50% - var(--content-w) / 2 - 36px)); animation: list-in-up 150ms ease-out; }
  .newest > :global(button) { width: 24px; height: 24px; border-radius: 50%; background: var(--panel-2); color: var(--text); box-shadow: var(--shadow-popover); }
  .editing { display: flex; align-items: center; gap: 7px; color: var(--muted); font-size: var(--text-xs); }
  .editing > span { flex: 1; min-width: 0; }
  .fades::before {
    content: "";
    position: absolute;
    inset: -20px 12px auto 0;
    height: 20px;
    background: linear-gradient(transparent, var(--bg));
    pointer-events: none;
  }
  .box { display: flex; flex-direction: column; min-height: 0; gap: 8px; border: 1px solid transparent; border-radius: var(--radius); padding: 11px 8px 7px 14px; background: var(--panel); transition: border-color 150ms ease-out; }
  .box > :global(.draft-pictures) { flex: none; max-height: 60px; margin: -8px 0 -8px -4px; }
  .previews { padding: 8px 8px 8px 4px; }
  .box.dropping { border: 1px dashed var(--muted); }
  .box:focus-within { border-color: var(--line-input); }
  .box :global(textarea) {
    resize: none;
    border: none;
    background: transparent;
    padding: 0;
    font-size: var(--text-md);
    line-height: 21px;
    min-width: 0;
    field-sizing: content; /* wrapped lines count too; rows is for a browser without it */
    min-height: 21px;
    max-height: 168px; /* eight lines */
  }
  .tools { display: flex; min-width: 0; gap: 8px; align-items: center; margin-left: -4px; font-size: var(--text-xs); }
  .spacer { flex: 1; }
  .to { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .tools > :global(button.to) { display: flex; flex: 0 1 auto; align-items: center; min-width: 0; gap: 5px; }
  .tools > :global(button.to .icon) { flex: none; color: var(--muted); }
  .tools :global(.to .mention) { min-width: 0; overflow: hidden; text-overflow: ellipsis; }
  .model { min-width: 0; max-width: 16rem; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-weight: 400; }
  /* The words are there in full or not at all: the model goes first, and its tooltip still names it. */
  @container (max-width: 560px) { .model:not(.once) { display: none; } }
  @container (max-width: 660px) { .tools:has(:global(.pick + .pick)) .model:not(.once, .bad) { display: none; } }
  @container (max-width: 560px) { .tools:has(:global(.pick + .pick)) .toward { display: none; } }
  @container (max-width: 480px) {
    .tools:has(:global(.pick + .pick)) { gap: 4px; }
    .tools:has(:global(.pick + .pick)) > :global(button.to) { padding-inline: 4px; }
    .tools:has(:global(.pick + .pick)) > :global(button.to .icon) { display: none; }
  }
  @container (max-width: 320px) {
    .tools { flex-wrap: wrap; gap: 4px; }
    .tools > :global(.choices) { flex-basis: 100%; }
    .tools .spacer { display: none; }
    .tools > :global(button.to), .tools > .to { flex: 1; }
  }
  .tools :global(.send) { flex: none; border-radius: 50%; background: var(--accent); color: var(--on-accent); }
  .tools :global(.send:hover:not(:disabled)) { background: color-mix(in srgb, var(--accent) 88%, transparent); color: var(--on-accent); }
  .tools :global(.send:disabled) { background: var(--panel-2); color: var(--muted); }
  .composer > :global(.ui-suggest) { position: absolute; bottom: 100%; left: 0; right: 0; }
  .composer > :global(.scopes) { max-height: 9rem; }
  .scope { display: flex; flex-wrap: wrap; gap: 4px 6px; align-items: center; overflow-wrap: anywhere; }
  .scope :global(button) { max-width: 100%; white-space: normal; }
  .scope :global(button[aria-pressed="true"]) { border-color: var(--line-strong); }
  .scope .bad { width: 100%; }
  .need { display: flex; flex-wrap: wrap; gap: 6px 8px; align-items: center; }
  .who { display: flex; flex-wrap: wrap; gap: 6px; align-items: center; }
  .small:not(button) { font-size: var(--text-xs); padding: 6px 0 0; }
</style>
