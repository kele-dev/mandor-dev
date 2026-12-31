<script lang="ts">
  import { onMount, tick, untrack } from "svelte";
  import { helperWrites, taskAgentLabel, type AcceptOutcome } from "./api";
  import { t, mentionLabel } from "./i18n";
  import { store } from "./store.svelte";
  import Button from "./ui/Button.svelte";
  import Fold from "./ui/Fold.svelte";
  import Checkbox from "./ui/Checkbox.svelte";
  import IconButton from "./ui/IconButton.svelte";
  import Menu from "./ui/Menu.svelte";
  import Select from "./ui/Select.svelte";
  import Spinner from "./ui/Spinner.svelte";
  import Input from "./ui/Input.svelte";
  import Label from "./ui/Label.svelte";
  import Textarea from "./ui/Textarea.svelte";
  import Scroll from "./ui/Scroll.svelte";

  let { project, taskId, onClose }: { project: string; taskId: string; onClose: () => void } = $props();
  const run = $derived(store.verification[project]!);
  const folder = $derived(store.project);
  const team = $derived(store.team);
  const names = $derived(team ? store.mentionsOf(team.id) : []);
  const reviewers = $derived(names.filter((_, i) => team?.helpers[i]?.role === "reviewer"));
  const testers = $derived(names.filter((_, i) => team?.helpers[i]?.role === "tester"));
  const coders = $derived(names.filter((_, i) => {
    const h = team?.helpers[i];
    return h && helperWrites(h) && h.role !== "tester";
  }));
  const pending = $derived(store.entries.filter((e) => {
    const w = store.writeOf(e.task_id);
    return w?.state === "pending" && w.files.length && w.files.every((f) => f.in_scope);
  }));
  const lastReview = $derived([...store.entries].reverse().find((e) => {
    const v = e.verification;
    return v && "review" in v && v.review.tasks.includes(taskId) && store.tasks[e.task_id]?.state === "ok";
  }));
  const selectedPatch = $derived(pending.find((e) => e.task_id === taskId));
  const writable = $derived(folder?.write_mode !== "read_only");
  let root: HTMLElement | null = $state(null);
  let reviewer = $state("");
  let tester = $state("");
  let coder = $state("");
  const feedback = $derived(run.feedback[taskId] ?? "");
  let compare = $state(false);
  let chosen = $state<string[]>(untrack(() => taskId ? [taskId] : []));
  let mode = $state<"blind" | "patch" | "group">(untrack(() => (taskId ? "patch" : "group")));
  const selected = $derived(chosen.filter((id) => pending.some((e) => e.task_id === id)));
  const reader = $derived(reviewers.includes(reviewer) ? reviewer : reviewers[0] ?? "");
  const writer = $derived(coders.includes(coder) ? coder : coders[0] ?? "");
  const author = $derived(testers.includes(tester) ? tester : testers[0] ?? "");
  const split = (paths: string) => paths.split("\n").map((s) => s.trim()).filter(Boolean);
  const canCheck = $derived(writable && !!folder?.accept);
  // Only a single-patch view is scoped to the task that opened the panel.
  const report = $derived(mode !== "patch" || run.report?.tasks.includes(taskId) ? run.report : null);
  const review = $derived(run.reviewId && (report || (mode === "patch" && run.participants.includes(taskId))) ? store.tasks[run.reviewId]?.info?.result : null);
  onMount(() => root?.focus());

  type Mode = "patch" | "group" | "blind";
  /** Each way with its name; the title says which one is open, the menu holds the others. */
  const MODES = $derived<Record<Mode, { name: string; help: string }>>({
    patch: { name: t("Check these changes", "Periksa perubahan ini"), help: t("Another agent looks for mistakes. Nothing is applied.", "Agen lain mencari kesalahannya. Tidak ada yang diterapkan.") },
    group: { name: t("Test several changes together", "Uji beberapa perubahan bersama"), help: t("Runs the folder's check with all of them in a separate copy.", "Menjalankan cek folder dengan semuanya di salinan terpisah.") },
    blind: { name: t("Prove a bug fix", "Buktikan perbaikan bug"), help: t("One agent writes the test, another the fix, and neither sees the other's work.", "Satu agen menulis tes, satu lagi perbaikannya, tanpa saling melihat.") },
  });
  const usable = $derived<Mode[]>([
    ...(taskId && reader ? ["patch" as const] : []),
    ...(canCheck && pending.length > 1 ? ["group" as const] : []),
    ...(canCheck && reader && writer && author ? ["blind" as const] : []),
  ]);
  $effect(() => {
    if (!usable.includes(mode) && usable[0]) mode = usable[0];
  });

  const options = (items: string[]) => items.map((item) => ({ value: item, label: `@${mentionLabel(item)}` }));

  /** The words for the writer are asked for once they are needed. */
  let writing = $state(false);
  let more = $state<HTMLTextAreaElement | null>(null);
  const asksForMore = $derived(!!writer && writable && (!!lastReview || !!feedback || writing));
  /** Something is written for the writer: sending that is what comes next. */
  const words = $derived(asksForMore && !!feedback.trim());
  function fix() {
    if (asksForMore) return void run.run(() => run.revise(taskId, writer, feedback.trim(), lastReview));
    writing = true;
    void tick().then(() => more?.focus());
  }

  const groupNeeds = $derived([
    !canCheck && t("Set a check command and allow writes in this folder.", "Atur perintah cek dan izinkan penulisan di folder ini."),
    compare && !reader && t("Add a Reviewer to the team for a comparison.", "Tambahkan Reviewer ke Tim untuk membandingkan."),
    compare && selected.length !== 2 && t("Select exactly two changes: the test, then the fix.", "Pilih tepat dua perubahan: tes, lalu perbaikan."),
    compare && !run.form.marker.trim() && t("Enter the expected failure text.", "Isi teks kegagalan yang dicari."),
    !compare && (selected.length < 2 || selected.length > 4) && t("Select two to four changes.", "Pilih dua sampai empat perubahan."),
  ].filter(Boolean).join(" "));
  const blindNeeds = $derived(!run.form.goal.trim() || !run.form.code.trim() || !run.form.tests.trim() || !run.form.marker.trim());
  function startBlind() {
    const plan = { goal: run.form.goal.trim(), tester: author, coder: writer, reviewer: reader, testPaths: split(run.form.tests), codePaths: split(run.form.code), failure: run.form.marker.trim() };
    void run.run(() => run.blind(plan));
  }

  /** The outcome stands below a form that can be higher than the panel: show it when a run ends. */
  const reveal = (el: HTMLElement) => {
    if (!run.busy && el.childElementCount) el.scrollIntoView({ block: "nearest" });
  };
</script>

{#snippet checkResult(label: string, result: AcceptOutcome)}
  <Fold class="result" open={!result.passed}>
    {#snippet title()}{label}: {result.timed_out ? t("Timed out", "Waktu habis") : result.passed ? t("Passed", "Lulus") : t("Failed", "Gagal")} · {t("exit", "kode")} {result.exit_code ?? "?"}{/snippet}
    <code>{result.command}</code>
    {#if result.output_tail}<Scroll class="tail" axis="both" {label}><pre>{result.output_tail}</pre></Scroll>{/if}
  </Fold>
{/snippet}

{#snippet who(label: string, names: string[], value: string, pick: (name: string) => void)}
  {#if names.length > 1}
    <div class="pick"><span class="muted">{label}</span><Select small {label} {value} options={options(names)} onchange={pick} /></div>
  {/if}
{/snippet}

<div class="verification sheet">
  <Scroll bind:viewport={root} tabindex={-1} role="region" aria-labelledby="verification-title">
    <div class="pad">
      <div class="row head">
        <strong id="verification-title">{MODES[mode].name}</strong>
        <span class="spacer"></span>
        {#if !run.busy && usable.some((m) => m !== mode)}
          <Menu
            small
            text={t("Other ways", "Cara lain")}
            label={t("Other ways to verify", "Cara lain untuk memverifikasi")}
            items={usable.filter((m) => m !== mode).map((m) => ({ id: m, label: MODES[m].name, help: MODES[m].help }))}
            onpick={(m) => (mode = m as Mode)}
          />
        {/if}
        <IconButton icon="close" label={t("Close (Esc)", "Tutup (Esc)")} onclick={onClose} />
      </div>
      {#if run.busy}
        <div class="row">
          <span role="status"><Spinner />{run.cancelled && (run.stage === "checking" || run.stage === "culprit" || run.stage === "proof") ? t("Stopping the check…", "Menghentikan cek…") : run.stage === "checking" ? t("Checking the separate copy…", "Memeriksa salinan terpisah…") : run.stage === "review" ? t(`@${mentionLabel(reader)} is checking…`, `@${mentionLabel(reader)} sedang memeriksa…`) : run.stage === "culprit" ? t("Looking for the change that broke the check…", "Mencari perubahan yang merusak cek…") : run.stage === "proof" ? t("Running the check without each file…", "Menjalankan cek tanpa tiap file…") : t("Waiting for the agents…", "Menunggu agen…")}</span>
          <Button variant="danger" small onclick={() => run.cancel()}>{t("Stop", "Hentikan")}</Button>
        </div>
        <div class="muted">{t("You can close this panel. Answer permission requests in the conversation.", "Panel boleh ditutup. Jawab permintaan izin di percakapan.")}</div>
      {:else if !usable.length}
        <p class="muted">{t("Verification needs a Reviewer in this team, or a check in the folder settings and two changes that wait.", "Verifikasi butuh Reviewer di Tim ini, atau perintah cek di Setelan folder dan dua perubahan yang menunggu.")}</p>
      {:else}
        <p class="muted">{MODES[mode].help}</p>
        {#if mode !== "patch" && folder?.accept}
          <p class="muted">{t("In the copy:", "Di salinannya:")} {#if folder.setup}<code>{folder.setup}</code>{" · "}{/if}<code>{folder.accept}</code></p>
        {/if}
        {#if mode === "blind"}
            <div class="row">
              {@render who(t("Tester", "Penguji"), testers, author, (v) => (tester = v))}
              {@render who(t("Writer", "Penulis"), coders, writer, (v) => (coder = v))}
              {@render who("Reviewer", reviewers, reader, (v) => (reviewer = v))}
            </div>
            <Label class="field">{t("What goes wrong, and what should happen", "Apa yang salah, dan seharusnya bagaimana")}<Textarea rows="2" bind:value={run.form.goal} /></Label>
            <div class="paths">
              <Label class="field">{t("Files with the code, one per line", "File kodenya, satu per baris")}<Textarea rows="1" bind:value={run.form.code} placeholder="src/auth.rs" /></Label>
              <Label class="field">{t("Files with the tests, one per line", "File tesnya, satu per baris")}<Textarea rows="1" bind:value={run.form.tests} placeholder="tests/login.rs" /></Label>
            </div>
            <Label class="field">{t("Words that show the test failed because of this bug", "Kata yang muncul kalau tes gagal karena bug ini")}<Input bind:value={run.form.marker} placeholder={t("Example: expired_token ... FAILED", "Contoh: expired_token ... FAILED")} /></Label>
            {#if blindNeeds}<p class="muted" id="blind-needs">{t("Fill in the bug description, both file lists and the failure text.", "Isi deskripsi bug, kedua daftar file, dan teks kegagalan.")}</p>{/if}
            <Button variant="primary" disabled={!canCheck || !reader || blindNeeds} aria-describedby={blindNeeds ? "blind-needs" : undefined} onclick={startBlind}>{t(`Start with @${mentionLabel(author)} and @${mentionLabel(writer)}`, `Mulai dengan @${mentionLabel(author)} dan @${mentionLabel(writer)}`)}</Button>
        {:else if mode === "patch"}
          {#if !selectedPatch}
            <div class="muted">{t("These changes no longer wait.", "Perubahan ini tidak lagi menunggu.")}</div>
          {:else}
            <p><span class="mention">{taskAgentLabel(selectedPatch)}</span> {store.titleOf(selectedPatch).title}</p>
            {#if asksForMore}
              <Label class="field">{t("What should be different (the first version keeps waiting)", "Yang harus diperbaiki (versi pertama tetap menunggu)")}<Textarea bind:ref={more} rows="2" bind:value={() => feedback, (v) => (run.feedback[taskId] = v)} /></Label>
              {#if !lastReview && !feedback.trim()}<p class="muted" id="fix-needs">{t("Describe the fix or ask for a review first.", "Jelaskan perbaikannya atau minta review dulu.")}</p>{/if}
            {/if}
            <div class="row">
              <Button variant={lastReview || words ? undefined : "primary"} onclick={() => run.run(() => run.review([taskId], reader))}>{lastReview ? t(`Ask @${mentionLabel(reader)} again`, `Minta @${mentionLabel(reader)} memeriksa lagi`) : t(`Ask @${mentionLabel(reader)} to check`, `Minta @${mentionLabel(reader)} memeriksa`)}</Button>
              {#if writer && writable}
                {const needsFeedback = $derived(asksForMore && !words && !lastReview)}
                <Button variant={lastReview || words ? "primary" : undefined} disabled={needsFeedback} aria-describedby={needsFeedback ? "fix-needs" : undefined} onclick={fix}>{t(`Ask @${mentionLabel(writer)} for a fix`, `Minta @${mentionLabel(writer)} memperbaiki`)}</Button>
              {/if}
              {#if lastReview}
                <Button onclick={() => store.scrollTo = lastReview!.task_id}>{t("Show the last answer", "Lihat jawaban terakhir")}</Button>
              {/if}
              {@render who("Reviewer", reviewers, reader, (v) => (reviewer = v))}
              {#if asksForMore}{@render who(t("Writer", "Penulis"), coders, writer, (v) => (coder = v))}{/if}
            </div>
          {/if}
        {:else}
          <p>{t("Pick 2 to 4, in the order in which they go together.", "Pilih 2 sampai 4, sesuai urutan digabungkannya.")}</p>
          {#each pending as entry (entry.task_id)}
            <Checkbox
              checked={selected.includes(entry.task_id)}
              disabled={selected.length >= 4 && !selected.includes(entry.task_id)}
              onchange={(on) => (chosen = on ? [...selected, entry.task_id] : selected.filter((id) => id !== entry.task_id))}
            >
              {#if selected.includes(entry.task_id)}{selected.indexOf(entry.task_id) + 1}.{/if}
              <span class="mention">{taskAgentLabel(entry)}</span> {store.titleOf(entry).title}
            </Checkbox>
          {/each}
          <Checkbox checked={compare} onchange={(on) => (compare = on)}>
            {t("Compare before and after: select the test first, then the fix", "Bandingkan sebelum dan sesudah: pilih tes dulu, lalu perbaikan")}
          </Checkbox>
          {#if compare}<Label class="field">{t("Expected failure text", "Teks kegagalan yang dicari")}<Input bind:value={run.form.marker} /></Label>{/if}
          {#if groupNeeds}<p id="group-needs" role="status" class="muted">{groupNeeds}</p>{/if}
          <Button variant="primary" disabled={!!groupNeeds} aria-describedby={groupNeeds ? "group-needs" : undefined} onclick={() => run.run(() => run.rehearse(selected, compare ? run.form.marker.trim() : null, reader))}>{t("Test together", "Uji bersama")}</Button>
        {/if}
      {/if}
      <div {@attach reveal}>
        {#if run.error}<div class="bad" role="alert">{run.error}</div>{/if}
        {#if report}
          <div class="evidence">
            <strong role="status" class={report.after?.passed ? "ok" : "warn"}>
              {report.after?.passed ? (report.before ? t("Expected failure reproduced, then passed", "Kegagalan yang dicari muncul, lalu lulus") : t("Combined check passed", "Cek gabungan lulus")) : report.after ? t("Combined check failed", "Cek gabungan gagal") : t("Expected failure not demonstrated. No pass claimed.", "Kegagalan yang dicari tidak terbukti. Belum bisa dinyatakan lulus.")}
            </strong>
            <div class="muted">{t("Tested changes, in order:", "Urutan perubahan yang diuji:")}</div>
            {#each report.tasks as id, i (id)}
              {const entry = $derived(store.entries.find((e) => e.task_id === id))}
              <Button variant="link" small class="tested" onclick={() => store.openDiff(id)}>{i + 1}. {entry ? store.titleOf(entry).title : t("Changes", "Perubahan")} · {id.slice(-8)}</Button>
            {/each}
            {#each report.warnings as warning}<div class="warn">{warning}</div>{/each}
            {#if report.before}{@render checkResult(t("Test only", "Tes saja"), report.before)}{/if}
            {#if report.after}{@render checkResult(t("Together", "Bersama"), report.after)}{/if}
            {#if report.tree}<div class="muted">{t("Tested version", "Versi yang diuji")} <code>{report.tree}</code></div>{/if}
            {#if !run.busy && report.before && report.after && !report.after.passed && report.tasks[1]}
              <Button onclick={() => store.openVerification(report!.tasks[1])}>{t("Go on with the fix", "Lanjutkan perbaikannya")}</Button>
            {/if}
          </div>
        {/if}
        {#if review}
          <Button small onclick={() => store.scrollTo = run.reviewId}>{t("Show the answer", "Lihat jawabannya")}</Button> {review.summary}
        {/if}
      </div>
    </div>
  </Scroll>
</div>

<style>
  .verification { max-height: 48vh; overflow-wrap: anywhere; font-size: var(--text-sm); }
  .pad { padding: 8px 8px 12px 14px; }
  .pad > :global(:not(.head)) { margin-right: 6px; }
  .row { display: flex; flex-wrap: wrap; gap: 6px 8px; align-items: center; }
  .spacer { flex: 1; }
  .pick { display: flex; gap: 6px; align-items: center; max-width: 100%; }
  p { margin: 4px 0 8px; }
  .verification :global(.field) { display: grid; gap: 4px; min-width: 0; margin: 0 0 8px; }
  .paths { display: grid; grid-template-columns: repeat(auto-fit, minmax(min(190px, 100%), 1fr)); gap: 0 8px; }
  .verification :global(textarea), .verification :global(input) { min-width: 0; resize: vertical; }
  .paths :global(textarea) { field-sizing: content; }
  .verification :global(.ui-toggle) { margin: 6px 0; }
  .evidence { padding-top: 8px; margin: 8px 0; }
  .evidence > :global(.tested) { display: block; max-width: 100%; white-space: normal; text-align: left; }
  .bad, .evidence :global(.result) { margin-top: 6px; }
  .evidence :global(.tail) { max-height: 10rem; margin: 1em 0; }
  pre { margin: 0; white-space: pre-wrap; }
</style>
