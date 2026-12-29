<script lang="ts">
  import { tick, untrack } from "svelte";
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
    type SpendingMode,
    type WriteMode,
  } from "./api";
  import { alongLine, excerpt, noteIssue } from "./notes";
  import { counted, mentionId, mentionLabel, number, t } from "./i18n";
  import { store } from "./store.svelte";
  import ProjectFileBanner from "./ProjectFileBanner.svelte";
  import Starters from "./Starters.svelte";
  import TaskBlock from "./TaskBlock.svelte";
  import TeamSetup from "./TeamSetup.svelte";
  import TerminalTiles from "./TerminalTiles.svelte";
  import { fromTerminal } from "./termstate.svelte";
  import Button from "./ui/Button.svelte";
  import { tip } from "./ui/tip";
  import { ask, asking } from "./ui/ask.svelte";
  import Select from "./ui/Select.svelte";
  import UndoList from "./UndoList.svelte";
  import Label from "./ui/Label.svelte";
  import LoadingTalk from "./ui/LoadingTalk.svelte";
  import Suggestions, { suggestionId } from "./ui/Suggestions.svelte";
  import Textarea from "./ui/Textarea.svelte";
  import Toggle from "./ui/Toggle.svelte";
  import Scroll from "./ui/Scroll.svelte";
  import VerificationPanel from "./VerificationPanel.svelte";
  import {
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

  let { onPickFolder }: { onPickFolder: () => void } = $props();

  const text = $derived(store.current ? (store.drafts[store.current] ?? "") : "");
  let notes: { id: number; lines: string[]; error?: boolean }[] = $state([]);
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
  /** The transcript follows new results only while the user has not scrolled up. */
  let pinned = true;
  let resultCount = 0;
  let lastEsc = 0;

  const writeMode = $derived<WriteMode>(store.project?.write_mode ?? "auto");
  const spending = $derived<SpendingMode>(store.project?.spending ?? "automatic");

  async function changeSpending(choice: SpendingMode) {
    try {
      await store.setSpending(choice);
    } catch (e) {
      store.error = errorText(e);
    }
  }

  /** The tasks of this folder are being read; until then nothing is known of them. */
  const loading = $derived(store.current !== null && store.loading === store.current);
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
  const targetWrites = $derived(!!targetHelper && helperWrites(targetHelper));
  const draftScope = $derived(targetWrites && !text.trimStart().startsWith("/") ? inspectScope(parsed.goal, mentions, byCli) : null);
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

  /** The commands in the chosen language; a function, so that they follow it. */
  function commands(): { id: CommandId; name: string; args?: string; help: string }[] {
    const remove = t("remove", "hapus");
    const limit = commandName("limit");
    const budget = commandName("budget");
    const rounds = commandName("rounds");
    const check = commandName("check");
    const picture = commandName("picture");
    const list: { id: CommandId; args?: string; help: string }[] = [
      { id: "help", help: t("List of commands and keys", "Daftar perintah dan tombol") },
      {
        id: "use",
        args: t("<role>", "<peran>"),
        help: t(
          `Pick the agent for messages without @ (for example /use reviewer)`,
          `Pilih agen untuk pesan tanpa @ (misalnya /pakai reviewer)`,
        ),
      },
      { id: "new", help: t("New topic, also for the main agent's tasks: the next task does not take the earlier tasks along", "Topik baru, juga untuk tugas dari agen utama: tugas berikutnya tidak membawa tugas sebelumnya") },
      {
        id: "limit",
        args: t("<minutes>", "<menit>"),
        help: t(
          `Time limit of each task in this folder, for example /${limit} 90 (/${limit} ${remove} removes it)`,
          `Batas waktu tiap tugas di folder ini, misalnya /${limit} 90 (/${limit} ${remove} menghapusnya)`,
        ),
      },
      {
        id: "budget",
        args: "<usd>",
        help: t(
          `Cost limit of each task in USD, for example /${budget} 2 (/${budget} ${remove} removes it)`,
          `Batas biaya tiap tugas dalam USD, misalnya /${budget} 2 (/${budget} ${remove} menghapusnya)`,
        ),
      },
      {
        id: "rounds",
        args: t("<number>", "<jumlah>"),
        help: t(
          `Let an agent go on until /check passes, at most this many runs, for example /${rounds} 8 (/${rounds} ${remove} removes it)`,
          `Biarkan agen lanjut sampai /cek lolos, paling banyak sekian putaran, misalnya /${rounds} 8 (/${rounds} ${remove} menghapusnya)`,
        ),
      },
      { id: "mode", help: t("Login mode of each agent in the team and its ToS status", "Mode login tiap agen Tim dan status ToS-nya") },
      { id: "tasks", help: t("Running and queued tasks of this folder", "Tugas yang berjalan dan antre di folder ini") },
      { id: "cancel", help: t("Cancel all tasks of this folder", "Batalkan semua tugas folder ini") },
      { id: "workers", help: t("Open the Workers page", "Buka halaman Pekerja") },
      { id: "team", help: t("Open the Team page", "Buka halaman Tim") },
      { id: "config", help: t("Open Settings", "Buka Pengaturan") },
      { id: "clear", help: t("Empty this folder's conversation and start a new topic (the tasks stay recorded)", "Kosongkan percakapan folder ini dan mulai topik baru (tugas tetap tercatat)") },
      { id: "undo", help: t("List of changes you can undo (also Esc twice)", "Daftar perubahan yang bisa di-undo (juga Esc dua kali)") },
      { id: "diff", help: t("Open the diff of the last task that changed files in the right panel", "Buka diff tugas terakhir yang mengubah file di panel kanan") },
      {
        id: "check",
        args: t("<command>", "<perintah>"),
        help: t(
          `Check command for tasks that write, for example /${check} npm test (/${check} ${remove} removes it)`,
          `Perintah cek untuk tugas yang menulis, misalnya /${check} npm test (/${check} ${remove} menghapusnya)`,
        ),
      },
      {
        id: "setup",
        args: t("<command>", "<perintah>"),
        help: t(
          `Setup in the repo copy before the agent writes, for example /setup npm ci (/setup ${remove} removes it)`,
          `Persiapan di salinan repo sebelum agen menulis, misalnya /setup npm ci (/setup ${remove} menghapusnya)`,
        ),
      },
      {
        id: "picture",
        args: t("<command>", "<perintah>"),
        help: t(
          `Command that makes a picture before and after a change, for example /${picture} npm run shot (/${picture} ${remove} removes it)`,
          `Perintah pembuat gambar sebelum dan sesudah perubahan, misalnya /${picture} npm run shot (/${picture} ${remove} menghapusnya)`,
        ),
      },
      { id: "permissions", help: t("Change the write mode (also Shift+Tab)", "Ganti mode tulis (juga Shift+Tab)") },
      {
        id: "notes",
        args: t("[text]", "[teks]"),
        help: t("Notes that every task of this folder gets: opens the tab, or adds the text", "Catatan yang diterima semua tugas folder ini: membuka tab, atau menambah teksnya"),
      },
      { id: "usage", help: t("Open the Usage page: tokens per model, day and task", "Buka halaman Pemakaian: token per model, hari dan tugas") },
    ];
    return list.map((c) => ({ ...c, name: commandName(c.id) }));
  }

  // Suggestions: "/" commands, history while searching, then "@" words. At the start of the
  // text the agents come first, then paths; elsewhere only paths. A word is "word: true".
  const suggestions = $derived.by((): { word: boolean; agent?: boolean; insert: string; label: string; help: string }[] => {
    const typed = text;
    const slash = /^\/(\w*)$/.exec(typed);
    if (slash) {
      const q = (slash[1] ?? "").toLowerCase();
      return commands().filter((c) => c.name.startsWith(q)).map((c) => ({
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

  function note(lines: string[], error = false) {
    notes = [...notes, { id: ++noteId, lines, error }];
    void scrollDown();
  }

  async function scrollDown() {
    await tick();
    scroller?.scrollTo({ top: scroller.scrollHeight });
  }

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
      note([errorText(e)], true);
    }
  }

  async function clearFolder() {
    const folder = store.current;
    try {
      await store.clearConversation();
      if (store.current === folder) notes = [];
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
      if (!store.drafts[folder]) store.drafts[folder] = line;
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
    const [cmd = "", ...rest] = line.slice(1).trim().split(/\s+/);
    const remove = t("remove", "hapus");
    const arg = rest.join(" ");
    switch (commandId(cmd)) {
      case "help":
        note([
          t(
            "Send a task: @role and then the task, for example @reviewer check the changes in src/auth",
            "Kirim tugas: @peran lalu tugasnya, misalnya @reviewer cek perubahan di src/auth",
          ),
          t(
            "The coder and the tester work in a copy of the repo (worktree). Add @folder or @file to limit the scope, for example @coder @src/auth fix the login",
            "Penulis kode dan penguji bekerja di salinan repo (worktree). Tambah @folder atau @file untuk membatasi scope, misalnya @penulis @src/auth perbaiki login",
          ),
          t(
            'Choose Editable or Reference only below the message. Quote spaces like @"my file.txt". Ctrl+Enter cannot change a running task’s scope.',
            'Pilih Bisa diubah atau Hanya referensi di bawah pesan. Apit nama berspasi seperti @"file saya.txt". Ctrl+Enter tidak bisa mengubah cakupan tugas yang sedang berjalan.',
          ),
          ...commands().map((c) => `/${c.name}${c.args ? ` ${c.args}` : ""}: ${c.help}`),
          t(
            "Ctrl+Enter adds a message to the running task of an agent (Codex through app-server); plain Enter puts it in the queue",
            "Ctrl+Enter menyisipkan pesan ke tugas agen yang sedang berjalan (Codex lewat app-server); Enter biasa memasukkannya ke antrean",
          ),
          t(
            "Enter sends, Shift+Enter starts a new line, Esc closes the suggestion list first, Esc cancels the last running task, Esc twice opens undo, Shift+Tab changes the write mode",
            "Enter mengirim, Shift+Enter baris baru, Esc menutup daftar saran dulu, Esc membatalkan tugas terakhir yang berjalan, Esc dua kali membuka undo, Shift+Tab mengganti mode tulis",
          ),
          t("Up arrow: history, Ctrl+R: search history, Ctrl+O: full transcript", "Panah atas: riwayat, Ctrl+R: cari riwayat, Ctrl+O: transkrip lengkap"),
          t(
            "Ctrl+B: sidebar, Ctrl+J: right panel, Ctrl+Shift+D: Diff, Ctrl+T: Workers",
            "Ctrl+B: sidebar, Ctrl+J: panel kanan, Ctrl+Shift+D: Diff, Ctrl+T: Pekerja",
          ),
        ]);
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
        } else if (isRemoveWord(arg)) {
          void store.setRounds(null).then(() => note([t("Rounds removed", "Pengaturan putaran dihapus")]))
            .catch((e) => note([errorText(e)], true));
        } else {
          const n = parseRounds(arg);
          if (n === null) {
            note([t("Rounds must be a whole number from 2 to 20", "Putaran harus bilangan bulat 2 sampai 20")], true);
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
            "Change the mode on the Team page; Mandor checks the ToS every time a team is saved",
            "Mode diubah di halaman Tim; Mandor memeriksa ToS setiap kali Tim disimpan",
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
            ? t(`Cancelling ${counted(live.length, "task", "tasks")}`, `Membatalkan ${live.length} tugas`)
            : t("There are no tasks to cancel", "Tidak ada tugas untuk dibatalkan"),
        ]);
        break;
      case "workers":
        store.view = "workers";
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
                  `Check command of this folder: ${accept}. It runs in the worktree after the coder or tester finishes.`,
                  `Perintah cek folder ini: ${accept}. Dijalankan di worktree setelah penulis kode atau penguji selesai.`,
                )
              : t(`This folder has no check command yet. Example: /${name} npm test`, `Folder ini belum punya perintah cek. Contoh: /${name} npm test`),
          ]);
        } else if (isRemoveWord(arg)) {
          void store.setWrite(writeMode, null).then(() => note([t("Check command removed", "Perintah cek dihapus")]));
        } else {
          store
            .setWrite(writeMode, arg)
            .then(() =>
              note([
                t(
                  `Check command: ${arg}. Mandor runs it itself in the worktree, without your API keys, for at most 10 minutes.`,
                  `Perintah cek: ${arg}. Mandor menjalankannya sendiri di worktree, tanpa API key-mu, maksimal 10 menit.`,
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
                  `Setup of this folder: ${setup}. It runs in the repo copy before the coder or tester starts; files it makes are not part of the diff.`,
                  `Persiapan folder ini: ${setup}. Dijalankan di salinan repo sebelum penulis kode atau penguji mulai; file yang dibuatnya tidak ikut di diff.`,
                )
              : t("This folder has no setup command yet. Example: /setup npm ci", "Folder ini belum punya perintah persiapan. Contoh: /setup npm ci"),
          ]);
        } else if (isRemoveWord(arg)) {
          void store.setSetup(null).then(() => note([t("Setup command removed", "Perintah persiapan dihapus")]));
        } else {
          store
            .setSetup(arg)
            .then(() =>
              note([
                t(
                  `Setup: ${arg}. Mandor runs it in the repo copy before the agent writes, without your API keys, for at most 10 minutes. If it fails, the task stops.`,
                  `Persiapan: ${arg}. Mandor menjalankannya di salinan repo sebelum agen menulis, tanpa API key-mu, maksimal 10 menit. Kalau gagal, tugasnya berhenti.`,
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
            .setPicture(arg)
            .then(() =>
              note([
                t(
                  `Picture command: ${arg}. Mandor runs it in a copy without and with the changes, without your API keys, for at most 10 minutes each. It must save a PNG at the path in MANDOR_PICTURE.`,
                  `Perintah gambar: ${arg}. Mandor menjalankannya di salinan tanpa dan dengan perubahan, tanpa API key-mu, maksimal 10 menit masing-masing. Perintahnya harus menyimpan PNG di path pada MANDOR_PICTURE.`,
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
        note([t(`Unknown command /${cmd}. Type /help`, `Perintah /${cmd} tidak dikenal. Ketik /help`)], true);
    }
  }

  function setDraft(value: string, folder = store.current) {
    if (folder) store.drafts[folder] = value;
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
  function reuse(text: string) {
    setText(text);
    void focusBox();
  }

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

  function syncCaret() {
    caret = box?.selectionStart ?? 0;
  }

  /**
   * Enter sends a new task (it waits in the agent's queue while the agent is busy).
   * Ctrl+Enter adds the message to the agent's running task instead, where the worker
   * can take one (Codex through the app server).
   */

  async function submit(steer = false) {
    const line = text.trim();
    // The folder may change while the message is on its way: only its own draft is emptied.
    const folder = store.current;
    if (!line || !folder) return;
    searching = false;
    if (line.startsWith("/")) {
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
        true,
      );
      return;
    }
    const name = target;
    if (!name) {
      const example = `@${mentionLabel(mentions[0] ?? "reviewer")} ${line}`;
      const use = commandName("use");
      note(
        [t(`Name the agent first, for example ${example}, or pick an agent with /${use}`, `Sebut agennya dulu, misalnya ${example}, atau pilih agen dengan /${use}`)],
        true,
      );
      return;
    }
    if (name === "utama") {
      note([t("The main agent is in the Terminal tab. Write your message there.", "Agen utama ada di tab Terminal. Tulis pesanmu di sana.")], true);
      return;
    }
    const goal = p.goal;
    if (steer) {
      if (draftScope?.issue || draftScope?.paths.some((p) => p.reference)) {
        note([t(
          "Ctrl+Enter keeps the running task’s scope. Send a new task with Enter to protect references.",
          "Ctrl+Enter memakai cakupan tugas yang sedang berjalan. Kirim tugas baru dengan Enter untuk melindungi referensi.",
        )], true);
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
          true,
        );
        return;
      }
      try {
        if (await store.steer(running.task_id, goal)) {
          setDraft("", folder);
          historyPos = -1;
          void scrollDown();
        } else {
          note([
            t(
              `@${mentionLabel(name)} cannot take an added message. Only Codex through app-server (Settings > Codex) can. Press Enter to put it in the queue.`,
              `@${mentionLabel(name)} tidak bisa menerima pesan sisipan. Hanya Codex lewat app-server (Pengaturan > Codex) yang bisa. Tekan Enter untuk memasukkannya ke antrean.`,
            ),
          ], true);
        }
      } catch (e) {
        note([errorText(e)], true);
      }
      return;
    }
    try {
      const scope = draftScope ? scopeOf(draftScope) : [];
      if (draftScope?.confirm) {
        const paths = scope.join("\n");
        const question = scope.length
          ? {
              title: t("Allow edits to these paths?", "Izinkan perubahan pada path ini?"),
              text: t(
                `Folders include their contents. Quote spaces like @"my file.txt".\n\n${paths}`,
                `Isi folder termasuk. Apit nama berspasi seperti @"file saya.txt".\n\n${paths}`,
              ),
            }
          : {
              title: t("Allow edits anywhere in the project folder?", "Izinkan perubahan di seluruh folder proyek?"),
              text: t("No @path specified.", "Tidak ada @path."),
            };
        if (!(await ask({ ...question, action: t("Allow", "Izinkan") }))) {
          await tick();
          box?.focus();
          return;
        }
        // Another folder may be open by now.
        if (store.current !== folder) return;
      }
      await store.send(name, goal, scope);
      setDraft("", folder);
      historyPos = -1;
      void scrollDown();
    } catch (e) {
      note([errorText(e)], true);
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
      void submit(e.ctrlKey);
      return;
    }
    if (e.key === "Tab" && e.shiftKey) {
      e.preventDefault();
      cycleMode();
      return;
    }
    if (e.ctrlKey && e.key.toLowerCase() === "r") {
      e.preventDefault();
      searching = !searching;
      suggestIndex = 0;
      return;
    }
    if (e.key === "ArrowUp" && (text === "" || caretAtStart || historyPos >= 0)) {
      const h = store.history();
      if (!h.length) return;
      e.preventDefault();
      historyPos = Math.min(historyPos + 1, h.length - 1);
      setText(h[h.length - 1 - historyPos] ?? "");
      return;
    }
    if (e.key === "ArrowDown" && historyPos >= 0) {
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

  function handleEscape() {
    if (searching) {
      searching = false;
      return;
    }
    // An open list is closed first and Esc does nothing else.
    if (listOpen) {
      dismissed = listKey;
      return;
    }
    if (store.showUndo) {
      void closeUndo();
      return;
    }
    if (store.verifyFor !== null) {
      store.verifyFor = null;
      void focusBox();
      return;
    }
    const now = Date.now();
    if (now - lastEsc < 600) {
      lastEsc = 0;
      store.showUndo = true;
      return;
    }
    lastEsc = now;
    const newest = [...live].reverse().find((t) => t.phase === "running") ?? live[live.length - 1];
    if (newest) void store.cancel(newest.task_id);
  }

  function onGlobalKey(e: KeyboardEvent) {
    if (store.showFirstRun || store.confirmQuit || asking()) return;
    if (fromTerminal(e)) return;
    if (e.key === "Escape") {
      e.preventDefault();
      handleEscape();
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
      notes = [];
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
        if (added.project === folder) note([t(`@main added a note: ${text}`, `@main menambah catatan: ${text}`)]);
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
  $effect.pre(() => {
    void store.current;
    if (loading) return;
    first = untrack(() => (store.scrollTo ? 0 : Math.max(0, store.entries.length - FIRST_TASKS)));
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

  // A task picked in the sidebar or the Diff panel: scroll to it.
  $effect(() => {
    const id = store.scrollTo;
    if (!id || !scroller) return;
    pinned = false;
    first = 0;
    void tick().then(() => {
      const el = scroller?.querySelector<HTMLElement>(`[data-task="${CSS.escape(id)}"]`);
      const reduced = window.matchMedia?.("(prefers-reduced-motion: reduce)").matches ?? false;
      el?.scrollIntoView({ block: "start", behavior: reduced ? "auto" : "smooth" });
      store.scrollTo = null;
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

<svelte:window onkeydown={onGlobalKey} />

{#if !store.current && store.starting}
  <div class="column opening"><LoadingTalk text={t("Opening the last conversation…", "Membuka percakapan terakhir…")} /></div>
{:else if !store.current}
  <div class="empty">
    <h2>{t("Open a project folder", "Buka folder proyek")}</h2>
    <p class="muted">
      {t(
        "Each folder can use its own team, and the last team of a folder is remembered. Mandor writes nothing into the repo.",
        "Tiap folder bisa memakai Tim yang berbeda, dan Tim terakhir untuk folder itu diingat. Mandor tidak menulis apa pun ke repo.",
      )}
    </p>
    <Button variant="primary" data-after-forget onclick={onPickFolder}>{t("Choose a folder", "Pilih folder")}</Button>
  </div>
{:else}
  <div class="conv">
    <div class="teambar">
      <div class="pick clear">
        <span>{t("Team", "Tim")}</span>
        <Select
          small
          quiet
          label={t("Team", "Tim")}
          tip={store.team?.name}
          value={store.project?.team_id ?? ""}
          options={[
            { value: "", label: t("Not chosen", "Belum dipilih") },
            ...store.teams.teams.map((team) => ({ value: team.id, label: team.name })),
          ]}
          onchange={(id) => store.setTeam(id || null)}
        />
      </div>
      {#if store.team}
        <span class="muted names" {@attach tip(mentions.map((m) => `@${mentionLabel(m)}`).join(" "))}>
          {#each mentions as m, i (m)}<span class="mention">@{mentionLabel(m)}</span>{i < mentions.length - 1 ? " " : ""}{/each}
          {#if pick}· {t("picked", "pilihan")} <span class="mention">@{mentionLabel(pick)}</span>{/if}
        </span>
      {:else}
        <Button small onclick={() => { store.view = "teams"; store.editTeam = "new:claude-codex"; }}>{t("Set up a team", "Susun Tim")}</Button>
      {/if}
      <div class="pick" {@attach tip(t("Applies to new helper tasks in this folder, including MCP and retries. Known costs come from subscriptions, Claude Code or catalog prices.", "Berlaku untuk tugas pembantu baru di folder ini, termasuk MCP dan percobaan ulang. Biaya diketahui dari langganan, Claude Code, atau harga katalog."))}>
        <span>{t("Spending Guard", "Penjaga Biaya")}</span>
        <Select
          small
          quiet
          label={t("Spending Guard", "Penjaga Biaya")}
          value={spending}
          disabled={store.savingSpending}
          options={[
            { value: "automatic", label: t("Automatic", "Otomatis") },
            { value: "subscription_only", label: t("Subscription only", "Hanya langganan") },
            { value: "known_cost_only", label: t("Known cost only", "Hanya biaya yang diketahui") },
            { value: "ask_before_paid", label: t("Ask before paid work", "Tanya sebelum memakai API berbayar") },
          ]}
          onchange={changeSpending}
        />
      </div>
      <div class="pick writing clear">
        <span>{t("Writing", "Penulisan")}</span>
        <Select
          small
          quiet
          label={t("Writing", "Penulisan")}
          tip={`${WRITE_MODES.find((m) => m.id === writeMode)?.help ?? ""} (Shift+Tab)`}
          value={writeMode}
          options={WRITE_MODES.map((m) => ({ value: m.id, label: capital(m.label) }))}
          onchange={setMode}
        />
      </div>
      {#if store.team}
        <Button small class="verify" aria-expanded={store.verifyFor !== null && store.centerTab === "chat"} onclick={() => store.openVerification()}>{t("Verify", "Verifikasi")}</Button>
      {/if}
    </div>

    {#if store.centerTab === "terminal" && store.terminalReady && store.current}
      {#key store.current}
        <div class="termarea" role="tabpanel" id="center-panel-terminal" aria-labelledby="center-tab-terminal"><TerminalTiles project={store.current} /></div>
      {/key}
    {:else}
    <Scroll
      over
      bind:viewport={scroller}
      role="tabpanel"
      id="center-panel-chat"
      aria-labelledby="center-tab-chat"
      onscroll={(e) => {
        const el = e.currentTarget;
        pinned = el.scrollHeight - el.scrollTop - el.clientHeight < 40;
      }}
    >
      <div class="transcript">
        <div class="column">
        {#if !store.team}
          {#key store.current}<TeamSetup onDone={focusBox} />{/key}
        {:else}
          <ProjectFileBanner />
          {#if !store.entries.length && !notes.length}
            <Starters team={store.team} {mentions} onPick={useExample} />
          {/if}
        {/if}
        {#if loading}
          <LoadingTalk text={t("Loading the conversation…", "Memuat percakapan…")} />
        {:else}
          {#key store.current}
            <div class="talk">
              {#each store.entries.slice(first) as entry (entry.task_id)}
                <TaskBlock {entry} {expandAll} onreuse={reuse} />
              {/each}
            </div>
          {/key}
        {/if}
        {#each notes as n (n.id)}
          <div class={["note", { bad: n.error }]} role={n.error ? "alert" : "status"}>
            {#each n.lines as l, i (i)}<div>{l}</div>{/each}
          </div>
        {/each}
        </div>
      </div>
    </Scroll>

    {#if store.showUndo}
      <UndoList onClose={closeUndo} />
    {:else if store.verifyFor !== null}
      {#key store.verifyFor}<VerificationPanel project={store.current} taskId={store.verifyFor} onClose={() => { store.verifyFor = null; void focusBox(); }} />{/key}
    {/if}

    <div class={["inputwrap", { fades: !store.showUndo && store.verifyFor === null }]}>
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
      <div class="box">
        <Label class="prompt" for="message"><span aria-hidden="true">›</span><span class="sr-only">{t("Message", "Pesan")}</span></Label>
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
            ? `@${mentionLabel(receiverName ?? mentions[0] ?? t("role", "peran"))} ${t("your task…  (/ for commands)", "tugasnya…  (/ untuk perintah)")}`
            : t("Choose a team first", "Pilih Tim dulu")}
          disabled={!store.team}
          onkeydown={onKey}
          oninput={syncCaret}
          onclick={syncCaret}
          onkeyup={syncCaret}
        />
      </div>
      {#if store.team}
        {#if draftScope && parsed.goal && !searching}
          <Scroll class="scopes" role="group" aria-label={t("New task scope", "Cakupan tugas baru")}>
            <div class="scope small">
              {#if draftScope.paths.length}
                <span class="muted">{t("New task scope", "Cakupan tugas baru")}</span>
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
                <span class="muted">{t("No @path: edits can cover the whole folder. Enter asks first.", "Tanpa @path: seluruh folder bisa diubah. Enter akan meminta konfirmasi.")}</span>
              {/if}
              {#if draftScope.issue}
                <span class="bad" role="status">{draftScope.issue}</span>
              {/if}
            </div>
          </Scroll>
        {/if}
        <div class="recv muted small">
          {#if badWord !== null}
            <span class="mention">@{badWord}</span> {t("is not an agent of this team. For a folder, write", "bukan agen Tim ini. Untuk folder, tulis")} <code>@{badWord}/</code>
          {:else if target === "utama"}
            {t("The main agent is in the Terminal tab", "Agen utama ada di tab Terminal")}
          {:else if target}
            {t("To", "Ke")} <span class="mention">@{mentionLabel(target)}</span> ({targetWrites ? t("writes files", "menulis file") : t("reads only", "hanya membaca")}){#if along}{" "}· {along}{/if}{#if !targetWrites && live.some((x) => x.phase === "running")}{" "}· {t("tasks still running are not included", "yang masih berjalan tidak ikut")}{/if}
          {:else}
            <span class="who">
              {t("Who should do it?", "Siapa yang mengerjakan?")}
              {#each mentions as m (m)}
                <Button small onclick={() => addressTo(m)}>@{mentionLabel(m)}</Button>
              {/each}
            </span>
          {/if}
        </div>
      {/if}
      </div>
    </div>
    {/if}
  </div>
{/if}

<style>
  .empty { max-width: 560px; margin: 64px auto; padding: 0 16px; }
  .conv { display: grid; grid-template-rows: auto 1fr auto auto; height: 100%; min-height: 0; }
  .opening { padding: 0 20px; }
  /* The conversation of a folder comes in as one piece. */
  .talk { animation: list-in-up 200ms ease-out; }
  .column { max-width: var(--content-w); margin: 0 auto; width: 100%; }
  .composer { position: relative; }
  .termarea { grid-row: 2 / -1; min-height: 0; }
  .teambar {
    container-type: inline-size;
    display: flex;
    flex-wrap: wrap;
    gap: 4px 10px;
    align-items: center;
    padding: 0 10px 6px 16px;
    --control-h: var(--control-h-sm);
    border-bottom: 1px solid var(--line);
    font-size: var(--text-xs);
  }
  .pick { display: flex; gap: 0; align-items: center; color: var(--muted); }
  .teambar :global(button:not(:where(.ui-select))) { white-space: nowrap; }
  .pick :global(.ui-select) { max-width: 12rem; }
  /* The modes are sentences, and what the folder may write must be read in full. */
  .writing :global(.ui-select) { max-width: 17rem; }
  .teambar :global(:where(.verify)) { margin-left: auto; }
  /* Takes what is left and never a second row; the line under the box names the receiver anyway. */
  .names { flex: 1 1 0; min-width: 0; max-width: max-content; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  /* One row for as long as possible: the names of the agents go first, then the words that the values explain. */
  @container (max-width: 700px) { .names { display: none; } .clear > span { display: none; } }
  @container (max-width: 520px) { .pick > span { display: none; } }
  /* The 20px of .inputwrap, so that text and box have the same edges. The scrollbar lies in them. */
  .transcript { padding: 4px 20px 24px; }
  .note { margin: 12px 0; padding: 8px 12px; background: var(--panel); border: 1px solid var(--line); border-radius: var(--radius-sm); font-size: var(--text-sm); }
  /* The conversation fades out under it instead of being cut. */
  .inputwrap { position: relative; padding: 4px 20px 12px; }
  .fades::before {
    content: "";
    position: absolute;
    inset: -16px 12px auto 0;
    height: 16px;
    background: linear-gradient(transparent, var(--bg));
    pointer-events: none;
  }
  .box {
    display: flex;
    gap: 8px;
    align-items: flex-start;
    border: 1px solid var(--line-input);
    border-radius: var(--radius);
    padding: 10px 12px;
    background: var(--panel);
    transition: border-color 150ms ease-out;
  }
  .box:focus-within { border-color: var(--line-strong); }
  .box :global(.prompt) { color: var(--muted); font-weight: 700; line-height: 22px; }
  .box:focus-within :global(.prompt) { color: var(--accent); }
  .box :global(textarea) {
    flex: 1;
    resize: none;
    border: none;
    background: transparent;
    padding: 0;
    font-size: var(--text-md);
    line-height: 22px;
    min-width: 0;
    field-sizing: content; /* wrapped lines count too; rows is for a browser without it */
    max-height: 176px; /* eight lines */
  }
  .composer > :global(.ui-suggest) { position: absolute; bottom: 100%; left: 0; right: 0; }
  .composer > :global(.scopes) { max-height: 9rem; }
  .scope { display: flex; flex-wrap: wrap; gap: 4px 6px; align-items: center; overflow-wrap: anywhere; }
  .scope :global(button) { max-width: 100%; white-space: normal; }
  .scope :global(button[aria-pressed="true"]) { border-color: var(--line-strong); }
  .scope .bad { width: 100%; }
  .who { display: flex; flex-wrap: wrap; gap: 6px; align-items: center; }
  .small:not(button) { font-size: var(--text-xs); padding: 6px 0 0; }
</style>
