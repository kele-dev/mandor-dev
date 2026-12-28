<script lang="ts">
  // The pictures of the program before and after one task's changes, at the top of the Diff tab.
  import { api, errorText } from "./api";
  import { t } from "./i18n";
  import { store } from "./store.svelte";
  import { tip } from "./ui/tip";
  import { modal } from "./ui/modal";
  import Spinner from "./ui/Spinner.svelte";

  let { taskId, project }: { taskId: string; project: string } = $props();

  /** A saved picture; `url` is null when its bytes cannot be decoded. */
  type Picture = { url: string | null; width: number; height: number };
  type Side = "before" | "after";

  let pictures: Record<Side, Picture | null> = $state({ before: null, after: null });
  let loaded = $state(false);
  let readError: string | null = $state(null);
  let opened: Side | null = $state(null);
  let shownFor: string | null = null;
  let request = 0;

  const run = $derived(store.pictureRuns[project]);
  const working = $derived(run?.running === taskId);
  const busy = $derived(!!run?.running);
  const failure = $derived(run?.error?.taskId === taskId ? run.error.message : null);
  const warnings = $derived(run?.warnings?.taskId === taskId ? run.warnings.list : []);
  const some = $derived(!!(pictures.before || pictures.after));

  function dataUrl(bytes: ArrayBuffer): Promise<string> {
    return new Promise((resolve, reject) => {
      const reader = new FileReader();
      reader.onload = () => resolve(reader.result as string);
      reader.onerror = () => reject(reader.error);
      reader.readAsDataURL(new Blob([bytes], { type: "image/png" }));
    });
  }

  async function read(id: string, after: boolean): Promise<Picture | null> {
    const bytes = await api.taskPicture(id, after);
    if (!bytes.byteLength) return null;
    const url = await dataUrl(bytes);
    const image = new Image();
    image.src = url;
    try {
      await image.decode();
    } catch {
      return { url: null, width: 0, height: 0 };
    }
    return { url, width: image.naturalWidth, height: image.naturalHeight };
  }

  // Read when a task is shown, and again when a run ends.
  $effect(() => {
    const id = taskId;
    void run?.ended;
    if (id !== shownFor) {
      shownFor = id;
      pictures = { before: null, after: null };
      loaded = false;
      opened = null;
    }
    readError = null;
    const mine = ++request;
    Promise.all([read(id, false), read(id, true)])
      .then(([before, after]) => {
        if (mine !== request) return;
        pictures = { before, after };
        loaded = true;
      })
      .catch((e) => {
        if (mine !== request) return;
        readError = errorText(e);
        loaded = true;
      });
  });

  const caption = (side: Side) => (side === "before" ? t("Before", "Sebelum") : t("After", "Sesudah"));
  const alt = (side: Side) =>
    side === "before" ? t("The program before the changes", "Program sebelum perubahan") : t("The program after the changes", "Program sesudah perubahan");
  const openName = (side: Side) =>
    side === "before"
      ? t("Open the picture before at its real size", "Buka gambar sebelum dalam ukuran asli")
      : t("Open the picture after at its real size", "Buka gambar sesudah dalam ukuran asli");

  // `modal` first, so that it remembers the button to give the focus back to.
  function show(node: HTMLDialogElement) {
    const release = modal(node, { onEscape: () => (opened = null) });
    node.showModal();
    return release;
  }
</script>

<section class="pictures" aria-label={t("Pictures before and after", "Gambar sebelum dan sesudah")}>
  {#if some}
    <div class="pair">
      {#each ["before", "after"] as const as side (side)}
        {const picture = $derived(pictures[side])}
        {#if picture}
          <figure>
            <figcaption>{caption(side)}</figcaption>
            {#if picture.url}
              <button class="bare open" aria-label={openName(side)} {@attach tip(openName(side))} onclick={() => (opened = side)}>
                <img src={picture.url} alt={alt(side)} width={picture.width} height={picture.height} />
              </button>
            {:else}
              <div class="bad">{t("This picture cannot be shown: the file is damaged.", "Gambar ini tidak bisa ditampilkan: filenya rusak.")}</div>
            {/if}
          </figure>
        {/if}
      {/each}
    </div>
  {/if}

  {#if readError}
    <div class="bad message" role="alert">{readError}</div>
  {/if}
  {#if failure}
    <div class="bad message" role="alert">{failure}</div>
  {/if}
  {#each warnings as warning, i (i)}
    <div class="muted message">{warning}</div>
  {/each}

  <div class="line" aria-live="polite">
    {#if working}
      <span class="muted"><Spinner />{t("Making the pictures…", "Membuat gambar…")}</span>
      <button class="small" disabled={run?.stopped} onclick={() => store.stopPictures(project)}>{t("Stop", "Hentikan")}</button>
    {:else if loaded}
      {#if !some}
        <span class="muted">{t("No pictures before and after yet.", "Belum ada gambar sebelum dan sesudah.")}</span>
      {/if}
      <button
        class="small"
        disabled={busy}
        {@attach tip(busy
          ? t("Pictures are being made for another task in this folder", "Gambar sedang dibuat untuk tugas lain di folder ini")
          : t("Run the picture command without and with these changes", "Jalankan perintah gambar tanpa dan dengan perubahan ini"))}
        onclick={() => store.makePictures(project, taskId)}
      >
        {some ? t("Make again", "Buat ulang") : t("Make pictures", "Buat gambar")}
      </button>
    {/if}
  </div>
</section>

<!-- The quit and first run dialogs must not end up under this one. -->
{#if opened && pictures[opened]?.url && !store.confirmQuit && !store.showFirstRun}
  {const picture = $derived(pictures[opened!]!)}
  <dialog class="modal full" aria-labelledby="picture-title" oncancel={(e) => e.preventDefault()} {@attach show}>
    <div class="top">
      <h2 id="picture-title">{caption(opened)}</h2>
      <button data-autofocus onclick={() => (opened = null)}>{t("Close", "Tutup")}</button>
    </div>
    <!-- A large picture scrolls, so the area must be reachable by keyboard. -->
    <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
    <div class="scroll" tabindex="0" role="region" aria-label={caption(opened)}>
      <img src={picture.url} alt={alt(opened)} width={picture.width} height={picture.height} />
    </div>
  </dialog>
{/if}

<style>
  .pictures { container-type: inline-size; display: flex; flex-direction: column; gap: 8px; margin-bottom: 16px; font-size: var(--text-sm); }
  .pair { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 8px; align-items: start; }
  @container (max-width: 300px) { .pair { grid-template-columns: minmax(0, 1fr); } }
  figure { margin: 0; display: flex; flex-direction: column; align-items: flex-start; gap: 4px; min-width: 0; }
  figcaption { font-size: var(--text-xs); color: var(--muted); }
  .open { padding: 0; max-width: 100%; height: auto; line-height: 0; }
  .open img { display: block; max-width: 100%; height: auto; border-radius: inherit; }
  .message { white-space: pre-wrap; overflow-wrap: anywhere; }
  .line { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; }
  .small:not(button) { font-size: var(--text-xs); }
  .full { width: max-content; min-width: min(320px, calc(100vw - 48px)); max-width: calc(100vw - 48px); color: var(--text); overflow: hidden; }
  .full[open] { display: flex; flex-direction: column; gap: 12px; }
  .full::backdrop { background: rgba(0, 0, 0, 0.6); }
  .top { display: flex; align-items: center; justify-content: space-between; gap: 16px; }
  .top h2 { margin: 0; }
  .scroll { overflow: auto; min-height: 0; }
  .scroll img { display: block; max-width: none; }
</style>
