<script lang="ts">
  // The left column: folders with their tasks and each task's status, newest first.
  // Tasks that wait for you or are running stay on top; finished ones fold under
  // "Done", and the old ones under "Archived". Team, Workers, Usage, Settings and About sit at the bottom.
  import { AnswerSearch } from "./answers.svelte";
  import { tick, untrack, type ComponentProps } from "svelte";
  import { api, errorText, folderName, taskAgentLabel } from "./api";
  import { mentionLabel, t } from "./i18n";
  import { SIDEBAR_MAX, SIDEBAR_MIN, SIDEBAR_WIDTH, store, type Entry, type View } from "./store.svelte";
  import Grip from "./ui/Grip.svelte";
  import { ago, leaf, since, taskStatus, taskTitle, type Status } from "./tasks";
  import Button from "./ui/Button.svelte";
  import Fold from "./ui/Fold.svelte";
  import { tip } from "./ui/tip";
  import Dot from "./ui/Dot.svelte";
  import Icon, { type IconName } from "./ui/Icon.svelte";
  import { ask } from "./ui/ask.svelte";
  import Spinner from "./ui/Spinner.svelte";
  import IconButton from "./ui/IconButton.svelte";
  import ContextMenu from "./ui/ContextMenu.svelte";
  import Input from "./ui/Input.svelte";
  import Label from "./ui/Label.svelte";
  import Scroll from "./ui/Scroll.svelte";

  let { onPickFolder, inert = false }: { onPickFolder: () => void; inert?: boolean } = $props();

  /** Finished tasks shown per folder before the "Done" fold. */
  const DONE_VISIBLE = 3;
  const FOLD_KEY = "mandor.sidebar.folded";

  let query = $state("");
  let now = $state(Date.now());
  let folded: Record<string, boolean> = $state(readFolded());
  let openDone: Record<string, boolean> = $state({});
  let openArchive: Record<string, boolean> = $state({});
  let openBtn: HTMLElement | null = $state(null);
  const answers = new AnswerSearch();
  /** Answers are still being searched for the present query. */
  const searchPending = $derived(answers.pending(query));

  $effect(() => {
    const t = setInterval(() => (now = Date.now()), 15000);
    return () => clearInterval(t);
  });

  $effect(() => {
    const typed = query;
    untrack(() => answers.ask(typed));
    return () => answers.stop();
  });

  function readFolded(): Record<string, boolean> {
    try {
      return JSON.parse(localStorage.getItem(FOLD_KEY) ?? "{}") as Record<string, boolean>;
    } catch {
      return {};
    }
  }
  /** Esc empties the search and does nothing else. */
  function onSearchKey(e: KeyboardEvent) {
    if (e.key !== "Escape") return;
    e.preventDefault();
    query = "";
  }
  function toggleFold(path: string) {
    folded[path] = !folded[path];
    localStorage.setItem(FOLD_KEY, JSON.stringify(folded));
  }

  interface Row {
    entry: Entry;
    status: Status;
    archived: boolean;
    /** The matching line of the answer, for the present query. */
    line?: string;
    /** Ended while its conversation was not in sight. */
    fresh: boolean;
  }

  /** A failure nobody has read yet stays on top. */
  const failed = (r: Row) => r.fresh && r.status.tone === "bad";

  function rowsOf(path: string): { top: Row[]; done: Row[]; archived: Row[] } {
    const q = query.trim().toLowerCase();
    const rows = [...(store.allEntries[path] ?? [])]
      .reverse()
      .filter(
        (e) =>
          !q ||
          [e.goal, e.agent, mentionLabel(e.agent)].some((x) => x.toLowerCase().includes(q)) ||
          !!answers.line(q, e.task_id),
      )
      .map((entry) => ({
        entry,
        fresh: store.unseen.includes(entry.task_id),
        archived: store.isArchived(entry, now),
        line: answers.line(q, entry.task_id),
        status: taskStatus(
          store.tasks[entry.task_id]?.state,
          store.writeOf(entry.task_id),
          undefined,
          undefined,
          store.pendingApprovals(entry.task_id).length > 0,
        ),
      }));
    const rank = { needs_you: 0, active: 1, done: 2 } as const;
    const place = (r: Row) => (failed(r) ? 0.5 : rank[r.status.group]);
    const above = (r: Row) => r.status.group !== "done" || failed(r);
    const top = rows.filter((r) => above(r) && !r.archived).sort((a, b) => place(a) - place(b));
    const done = rows.filter((r) => !above(r) && !r.archived).sort((a, b) => Number(b.fresh) - Number(a.fresh));
    return { top, done, archived: rows.filter((r) => r.archived) };
  }

  const groups = $derived(
    store.projects.map((p) => {
      const rows = rowsOf(p.path);
      const waiting = rows.top.filter((r) => r.status.group === "needs_you").length;
      const broken = rows.top.filter(failed).length;
      const active = rows.top.length - waiting - broken;
      return { p, rows, waiting, broken, active, fresh: [...rows.done, ...rows.archived].filter((r) => r.fresh).length, isOpen: !folded[p.path] || !!query.trim() };
    }),
  );

  async function forget(path: string) {
    const name = folderName(path);
    const sure = await ask({
      title: t(`Forget ${name}?`, `Lupakan ${name}?`),
      text: t(
        "Its local conversation history, picks and marks will be deleted. Your files on disk are not touched.",
        "Riwayat percakapan lokal, pilihan dan tandanya akan dihapus. File di disk tidak disentuh.",
      ),
      action: t("Forget folder", "Lupakan folder"),
      danger: true,
    });
    if (!sure) return;
    try {
      await store.forgetProject(path);
    } catch (e) {
      store.error = errorText(e);
      return;
    }
    await tick();
    (document.querySelector<HTMLElement>("[data-after-forget]") ?? openBtn)?.focus();
  }

  type Items = ComponentProps<typeof ContextMenu>["items"];

  /** The rule of the Stop button in TaskBlock: queued or running. */
  function live(id: string) {
    const view = store.tasks[id];
    return (view?.info?.phase ?? (view?.state === "queued" || view?.state === "running" ? view.state : "done")) !== "done";
  }

  /** As Changes.svelte: there is a diff to open when a file changed. */
  const hasDiff = (id: string) => !!store.writeOf(id)?.files.length;

  function copy(text: string) {
    navigator.clipboard.writeText(text).catch(() => {
      store.error = t("Could not copy to the clipboard. Try again.", "Gagal menyalin ke clipboard. Coba lagi.");
    });
  }

  function taskItems(r: Row): Items {
    const id = r.entry.task_id;
    const items: Items = [{ id: "show", label: t("Show in the conversation", "Tampilkan di percakapan") }];
    if (hasDiff(id)) items.push({ id: "diff", label: t("Open the diff", "Buka diff") });
    items.push({ id: "copy", label: t("Copy the task", "Salin tugasnya") });
    if (r.archived) items.push({ id: "restore", label: t("Bring back from the archive", "Kembalikan dari arsip") });
    else if (store.isFinished(r.entry)) items.push({ id: "archive", label: t("Archive", "Arsipkan") });
    if (live(id)) items.push("line", { id: "cancel", label: t("Stop", "Hentikan"), danger: true });
    return items;
  }

  // The task may have changed since the menu opened.
  async function onTask(pick: string, project: string, entry: Entry) {
    const id = entry.task_id;
    if (pick === "show") await store.selectTask(project, id);
    else if (pick === "diff") {
      await store.selectTask(project, id);
      if (hasDiff(id)) store.openDiff(id);
    } else if (pick === "copy") copy(entry.goal);
    else if (pick === "archive" && store.isFinished(entry)) store.setArchived(id, true);
    else if (pick === "restore") store.setArchived(id, false);
    else if (pick === "cancel" && live(id)) await store.cancel(id);
  }

  function folderItems(path: string): Items {
    const items: Items = [{ id: "open", label: t("Open the folder's conversation", "Buka percakapan folder ini") }];
    if (!query.trim()) items.push({ id: "fold", label: folded[path] ? t("Unfold", "Buka lipatan") : t("Fold", "Lipat") });
    items.push(
      { id: "settings", label: t("Folder settings", "Setelan folder") },
      { id: "copy", label: t("Copy the path", "Salin path-nya") },
      "line",
      { id: "forget", label: t("Forget the folder", "Lupakan folder"), danger: true },
    );
    return items;
  }

  function onFolder(pick: string, path: string) {
    if (pick === "open") void store.selectProject(path);
    else if (pick === "settings") void store.selectProject(path).then(() => (store.view = "folder"));
    else if (pick === "fold") toggleFold(path);
    else if (pick === "copy") copy(path);
    else if (pick === "forget") void forget(path);
  }

  const nav = $derived<{ id: View; label: string; icon: IconName }[]>([
    { id: "teams", label: t("Team", "Tim"), icon: "team" },
    { id: "workers", label: t("Programs", "Program"), icon: "workers" },
    { id: "usage", label: t("Usage", "Pemakaian"), icon: "usage" },
    { id: "settings", label: t("Settings", "Pengaturan"), icon: "settings" },
  ]);
</script>

{#snippet taskRow(r: Row, project: string)}
  <ContextMenu label={t("Task", "Tugas")} items={taskItems(r)} onpick={(id) => onTask(id, project, r.entry)}>
    {#snippet children(props)}
      <Button
        {...props}
        variant="bare" class={["task", { on: store.focusTask === r.entry.task_id && store.view === "conversation" }]}
        {@attach tip(`${r.entry.goal} · ${taskAgentLabel(r.entry)}`)}
        onclick={() => store.selectTask(project, r.entry.task_id)}
      >
        <!-- One line for what is over; a second one says why the others matter now. -->
        {const name = $derived(taskTitle(r.entry.goal))}
        {const known = $derived(!!store.tasks[r.entry.task_id])}
        {const over = $derived(r.status.group === "done" && r.status.tone !== "bad")}
        <span class={["lead", { over, fresh: r.fresh }]}>{#if over && r.fresh}<span class="news"></span>{:else if over}{#if known && r.status.tone === "ok"}<Icon name="check" size={12} />{:else if known}<Dot tone="muted" />{/if}{:else}<Dot tone={r.status.tone} />{/if}</span>
        <span class={["goal", { over, fresh: r.fresh }]}>{name.title || t("(untitled)", "(tanpa judul)")}</span>
        <span class="when"><span aria-hidden="true">{since(r.entry.created, now)}</span><span class="sr-only">{ago(r.entry.created, now)}{#if over && known}, {r.status.label}{/if}{#if r.fresh}, {t("new", "baru")}{/if}</span></span>
        {#if !over}
          <span class="meta"><span class={r.status.tone === "warn" || r.status.tone === "bad" ? r.status.tone : ""}>{r.status.label}</span> · {taskAgentLabel(r.entry)}{#if name.paths[0]}{" · "}{leaf(name.paths[0])}{/if}</span>
        {/if}
        {#if r.line}
          <span class="found muted" {@attach tip(r.line)}>{r.line}</span>
        {/if}
      </Button>
    {/snippet}
  </ContextMenu>
{/snippet}

<aside class="sidebar" {inert}>
  <Grip
    side="right"
    value={store.sidebarWidth}
    label={t("Change the sidebar width (drag, or left and right arrows)", "Ubah lebar sidebar (seret, atau panah kiri dan kanan)")}
    about={t("Drag to change the width, double click to put it back", "Seret untuk mengubah lebar, klik dua kali untuk mengembalikan")}
    onmove={(w) => (store.sidebarWidth = Math.min(SIDEBAR_MAX, Math.max(SIDEBAR_MIN, w)))}
    onend={(w) => store.setSidebarWidth(w)}
    onreset={() => store.setSidebarWidth(SIDEBAR_WIDTH)}
  />
  <div class="top">
    <div class="brand">
      <img src="/logo.svg" alt="" width="20" height="20" />
      <span>Mandor</span>
    </div>
    <IconButton bind:ref={openBtn} icon="plus" label={t("Open a project folder", "Buka folder proyek")} onclick={onPickFolder} />
    <IconButton icon="sidebar" label={t("Close the sidebar (Ctrl+B)", "Tutup sidebar (Ctrl+B)")} onclick={() => store.toggleSidebar()} />
  </div>

  <div class="find">
  <Label class="search">
    <Icon name="search" size={14} />
    <Input type="search" aria-label={t("Search tasks and answers", "Cari tugas dan jawaban")} placeholder={t("Search tasks", "Cari tugas")} bind:value={query} onkeydown={onSearchKey} />
  </Label>
  {#if !query}
    <Button small class="jump" aria-label={t("Go to anything (Ctrl+K)", "Lompat ke mana saja (Ctrl+K)")} {@attach tip(t("Go to a task, folder, agent, page or command", "Lompat ke tugas, folder, agen, halaman, atau perintah"))} onclick={() => (store.palette = true)}>{t("Ctrl K", "Ctrl K")}</Button>
  {/if}
  </div>

  <Scroll fill>
    <div class="list">
      {#each groups as { p, rows, waiting, broken, active, fresh, isOpen } (p.path)}
        <div class="project">
          <Fold bind:open={() => isOpen, () => toggleFold(p.path)} disabled={!!query.trim()}>
            {#snippet row(fold)}
              <ContextMenu label={t("Folder", "Folder")} items={folderItems(p.path)} onpick={(id) => onFolder(id, p.path)}>
                {#snippet children(props)}
                  <div {...props} class={["phead", { on: store.current === p.path && store.view === "conversation" }]}>
                    <Button {...fold} variant="bare" class="fold" {@attach tip(isOpen ? t("Fold", "Lipat") : t("Unfold", "Buka"))}>
                      <span class={["turn", { open: isOpen }]}><Icon name="chevronRight" size={14} /></span>
                    </Button>
                    <Button variant="bare" class="pname" {@attach tip(p.path)} onclick={() => store.selectProject(p.path)}>
                      <Icon name="folder" size={14} />
                      <span>{folderName(p.path)}</span>
                    </Button>
                    {#if fresh && !isOpen}
                      {const words = $derived(t(`${fresh} finished, not seen yet`, `${fresh} selesai, belum kamu lihat`))}
                      <span class="pcount" {@attach tip(words)}><span class="news" aria-hidden="true"></span><span class="sr-only">{words}</span></span>
                    {/if}
                    {#if rows.top.length}
                      <!-- The number is what matters most: what waits for you, then what failed, then what runs. -->
                      {const words = $derived(
                        [
                          waiting && t(`${waiting} waiting for you`, `${waiting} menunggu kamu`),
                          broken && t(`${broken} failed`, `${broken} gagal`),
                          active && t(`${active} active`, `${active} aktif`),
                        ]
                          .filter(Boolean)
                          .join(", "),
                      )}
                      <span class={["pcount", waiting ? "warn" : broken ? "bad" : "muted"]} {@attach tip(words)}><span aria-hidden="true">{waiting || broken || active}</span><span class="sr-only">{words}</span></span>
                    {/if}
                    <IconButton
                      icon="close"
                      size={14}
                      class="forget"
                      label={t(`Forget folder ${folderName(p.path)}`, `Lupakan folder ${folderName(p.path)}`)}
                      tip={t("Forget this folder and delete its local history", "Lupakan folder ini dan hapus riwayat lokalnya")}
                      onclick={() => forget(p.path)}
                    />
                  </div>
                {/snippet}
              </ContextMenu>
            {/snippet}
            <!-- One list down to the fold: a task that ends keeps its row, and with it an open menu. -->
            {#each [...rows.top, ...rows.done.slice(0, DONE_VISIBLE)] as r (r.entry.task_id)}
              {@render taskRow(r, p.path)}
            {/each}
            {#if rows.done.length > DONE_VISIBLE}
              <Fold bind:open={() => !!openDone[p.path] || !!query.trim(), (open) => (openDone[p.path] = open)} above>
                {#snippet row(props)}
                  {#if !query.trim()}
                    <Button {...props} variant="bare" class="more">
                      <span class={["turn", { open: openDone[p.path] }]}><Icon name="chevronRight" size={12} /></span>
                      {const hidden = $derived(rows.done.slice(DONE_VISIBLE))}
                      {const bad = $derived(hidden.filter((r) => r.status.tone === "bad").length)}
                      {openDone[p.path]
                        ? t("Show fewer", "Ringkas")
                        : bad
                          ? t(`${hidden.length} more, ${bad} failed`, `${hidden.length} lagi, ${bad} gagal`)
                          : t(`Done (${hidden.length} more)`, `Selesai (${hidden.length} lagi)`)}
                    </Button>
                  {/if}
                {/snippet}
                {#each rows.done.slice(DONE_VISIBLE) as r (r.entry.task_id)}
                  {@render taskRow(r, p.path)}
                {/each}
              </Fold>
            {/if}
            {#if rows.archived.length}
              <Fold bind:open={() => !!openArchive[p.path] || !!query.trim(), (open) => (openArchive[p.path] = open)}>
                {#snippet row(props)}
                  {#if query.trim()}
                    <p class="muted hint">{t("Archived", "Arsip")}</p>
                  {:else}
                    <Button {...props} variant="bare" class="more">
                      <span class={["turn", { open: openArchive[p.path] }]}><Icon name="chevronRight" size={12} /></span>
                      {t(`Archived (${rows.archived.length})`, `Arsip (${rows.archived.length})`)}
                    </Button>
                  {/if}
                {/snippet}
                {#each rows.archived as r (r.entry.task_id)}
                  {@render taskRow(r, p.path)}
                {/each}
              </Fold>
            {/if}
            {#if !rows.top.length && !rows.done.length && !rows.archived.length}
              <p class="muted hint">
                {#if searchPending}<Spinner />{/if}{searchPending
                  ? t("Searching the answers…", "Mencari di jawaban…")
                  : query.trim()
                    ? t("Nothing matches.", "Tidak ada yang cocok.")
                    : t("No tasks yet.", "Belum ada tugas.")}
              </p>
            {/if}
          </Fold>
        </div>
      {:else}
        {#if !store.starting}
        <div class="empty">
          <p class="muted hint">{t("No folders yet. Open a project folder to start.", "Belum ada folder. Buka folder proyek untuk mulai.")}</p>
          <Button small onclick={onPickFolder}>{t("Choose a folder", "Pilih folder")}</Button>
        </div>
        {/if}
      {/each}
    </div>
  </Scroll>

  <nav>
    {#each nav as item (item.id)}
      <Button variant="bare" class={["navitem", { on: store.view === item.id }]} aria-current={store.view === item.id ? "page" : undefined} onclick={() => (store.view = item.id)}>
        <Icon name={item.icon} size={15} />
        <span>{item.label}</span>
      </Button>
    {/each}
    <IconButton
      icon="info"
      size={15}
      class={["about", { on: store.view === "about" }]}
      label={t("About", "Tentang")}
      aria-current={store.view === "about" ? "page" : undefined}
      onclick={() => (store.view = "about")}
    />
  </nav>
</aside>

<style>
  .sidebar {
    position: relative;
    display: flex;
    flex-direction: column;
    min-height: 0;
    height: 100%;
  }
  .top { display: flex; align-items: center; gap: 2px; min-height: 44px; padding: 0 8px 0 16px; }
  .brand { display: flex; align-items: center; gap: 8px; font-weight: 500; flex: 1; }
  .sidebar :global(.search) {
    display: flex;
    align-items: center;
    gap: 7px;
    margin: 2px 8px 10px;
    padding: 0 9px;
    height: 28px;
    border-radius: var(--radius-in);
    background: var(--panel);
    color: var(--muted);
  }
  .find { position: relative; }
  .find > :global(.jump) { position: absolute; top: 4px; right: 10px; }
  .sidebar :global(.search:focus-within) { outline: 1px solid var(--line-strong); }
  .sidebar :global(.search input) { flex: 1; height: auto; border: none; background: transparent; padding: 0; min-width: 0; }
  .list { padding: 0 8px 8px; }
  .project { margin-bottom: 12px; }
  .phead { display: flex; align-items: center; gap: 2px; border-radius: var(--radius-sm); }
  .phead[data-state="open"] { background: var(--panel-2); }
  .phead :global(:where(.fold)), .phead :global(:where(.pname)) { background: transparent; border-color: transparent; color: var(--muted); }
  .phead :global(:where(.fold)) { padding: 4px; display: grid; place-items: center; }
  .phead :global(:where(.pname)) {
    flex: 1;
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 4px 4px;
    text-align: left;
    min-width: 0;
    font-size: var(--text-xs);
  }
  .phead.on :global(:where(.pname)) { color: var(--text); }
  .phead :global(:where(.pname) span) { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .pcount {
    /* Holds the sr-only text: without it that text would stretch the page below a long list. */
    position: relative;
    margin-right: 4px;
    font-size: var(--text-xs);
    font-variant-numeric: tabular-nums;
  }
  .phead :global(.forget) { flex: none; opacity: 0; }
  .phead:hover :global(.forget), .phead :global(.forget:focus-visible) { opacity: 1; }
  .project :global(:where(.task)) {
    /* `relative` holds the text for screen readers. */
    position: relative;
    display: grid;
    grid-template-columns: 14px minmax(0, 1fr) auto;
    gap: 0 6px;
    align-items: center;
    width: 100%;
    text-align: left;
    background: transparent;
    border-color: transparent;
    border-radius: var(--radius-in);
    min-height: 28px;
    padding: 4px 8px;
  }
  .project :global(.on:where(.task)), .project :global([data-state="open"]:where(.task)) { background: var(--panel-2); }
  .lead { display: grid; place-items: center; }
  .lead.over { color: var(--muted); opacity: 0.7; }
  .goal.over { color: var(--muted); }
  .goal.fresh { color: var(--text); font-weight: 550; }
  .lead.fresh { opacity: 1; }
  .news { display: inline-block; width: 7px; height: 7px; border-radius: 50%; background: var(--text); }
  .goal { font-size: var(--text-sm); line-height: 18px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .when { font-size: var(--text-xs); color: var(--muted); font-variant-numeric: tabular-nums; }
  .meta { grid-column: 2 / -1; font-size: var(--text-xs); line-height: 16px; color: var(--muted); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .found { grid-column: 2 / -1; display: block; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-size: var(--text-xs); }
  .project :global(:where(.more)) {
    display: flex;
    align-items: center;
    gap: 4px;
    background: transparent;
    border-color: transparent;
    color: var(--muted);
    font-size: var(--text-xs);
    padding: 2px 8px 2px 11px;
  }
  .hint { font-size: var(--text-xs); margin: 2px 0 6px 28px; }
  .empty { padding: 8px; }
  .empty .hint { margin: 0 0 8px; }
  nav { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)) auto; gap: 1px; padding: 6px 8px 8px; }
  .sidebar :global(:where(.navitem)) {
    display: flex;
    align-items: center;
    gap: 7px;
    min-width: 0;
    min-height: 26px;
    text-align: left;
    background: transparent;
    border-color: transparent;
    color: var(--muted);
    font-size: var(--text-xs);
    padding: 2px 6px;
  }
  .sidebar :global(.about) { grid-column: 3; grid-row: 1 / 3; align-self: end; }
  .sidebar :global(:where(.navitem):hover:not(:disabled)) { color: var(--text); }
  .sidebar :global(.on:where(.navitem)) { color: var(--text); background: var(--panel-2); }
</style>
