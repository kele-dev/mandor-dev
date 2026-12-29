<script lang="ts">
  import { onMount, untrack } from "svelte";
  import { helperWrites, taskAgentLabel, type AcceptOutcome } from "./api";
  import { t, mentionLabel } from "./i18n";
  import { store } from "./store.svelte";
  import Button from "./ui/Button.svelte";
  import Fold from "./ui/Fold.svelte";
  import Checkbox from "./ui/Checkbox.svelte";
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
  let mode = $state<"blind" | "patch" | "group">(untrack(() => taskId ? "patch" : "blind"));
  const selected = $derived(chosen.filter((id) => pending.some((e) => e.task_id === id)));
  const reader = $derived(reviewers.includes(reviewer) ? reviewer : reviewers[0] ?? "");
  const writer = $derived(coders.includes(coder) ? coder : coders[0] ?? "");
  const author = $derived(testers.includes(tester) ? tester : testers[0] ?? "");
  const split = (paths: string) => paths.split("\n").map((s) => s.trim()).filter(Boolean);
  const canCheck = $derived(writable && !!folder?.accept);
  const report = $derived(!taskId || run.report?.tasks.includes(taskId) ? run.report : null);
  const review = $derived(run.reviewId && (!taskId || run.participants.includes(taskId)) ? store.tasks[run.reviewId]?.info?.result : null);
  onMount(() => root?.focus());

  const options = (items: string[]) => items.map((item) => ({ value: item, label: `@${mentionLabel(item)}` }));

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

<div class="verification">
  <Scroll bind:viewport={root} tabindex={-1} role="region" aria-labelledby="verification-title">
    <div class="pad">
      <div class="row">
        <strong id="verification-title">{t("Verify before applying", "Verifikasi sebelum menerapkan")}</strong>
        <Button small class="right" onclick={onClose}>{t("Close (Esc)", "Tutup (Esc)")}</Button>
      </div>
      {#if run.busy}
        <div class="row">
          <span role="status"><Spinner />{run.cancelled && (run.stage === "checking" || run.stage === "culprit" || run.stage === "proof") ? t("Stopping the check…", "Menghentikan cek…") : run.stage === "checking" ? t("Checking the private copy…", "Memeriksa salinan terpisah…") : run.stage === "review" ? t("Review in progress…", "Review berjalan…") : run.stage === "culprit" ? t("Looking for the change that broke the check…", "Mencari perubahan yang merusak cek…") : run.stage === "proof" ? t("Running the check without each file…", "Menjalankan cek tanpa tiap file…") : t("Waiting for workers…", "Menunggu pekerja…")}</span>
          <Button variant="danger" small onclick={() => run.cancel()}>{t("Cancel verification", "Batalkan verifikasi")}</Button>
        </div>
        <div class="muted">{t("You can close this panel. Answer worker permissions in the conversation.", "Panel boleh ditutup. Jawab izin pekerja di percakapan.")}</div>
      {:else}
        <div class="row">
          <div class="pick">
            <span>{t("Action", "Aksi")}</span>
            <Select
              small
              label={t("Action", "Aksi")}
              value={mode}
              options={[
                ...(taskId ? [{ value: "patch" as const, label: t("Review or revise", "Review atau revisi") }] : []),
                { value: "blind", label: t("Blind cross-validation", "Validasi silang independen") },
                { value: "group", label: t("Integration rehearsal", "Simulasi penggabungan") },
              ]}
              onchange={(v) => (mode = v)}
            />
          </div>
          {#if (mode !== "group" || compare) && reviewers.length}
            <div class="pick">
              <span>Reviewer</span>
              <Select small label="Reviewer" value={reader} options={options(reviewers)} onchange={(v) => (reviewer = v)} />
            </div>
          {/if}
          {#if mode !== "group" && coders.length}
            <div class="pick">
              <span>{t("Editor", "Penulis")}</span>
              <Select small label={t("Editor", "Penulis")} value={writer} options={options(coders)} onchange={(v) => (coder = v)} />
            </div>
          {/if}
        </div>
        {#if (mode !== "group" || compare) && !reader}
          <p class="warn">{t("Add a Reviewer to this team for independent review.", "Tambahkan Reviewer ke Tim untuk review independen.")}</p>
        {/if}
        {#if mode !== "patch"}
          {#if !writable}
            <p class="warn">{t("This folder is read only.", "Folder ini hanya bisa dibaca.")}</p>
          {:else if !folder?.accept}
            <p class="warn">{t("Set the trusted test command first with /check.", "Atur dulu perintah tes tepercaya dengan /cek.")}</p>
          {:else}
            <p class="muted">{t("In a temporary copy only:", "Hanya dalam salinan sementara:")} {#if folder.setup}<code>{folder.setup}</code> · {/if}<code>{folder.accept}</code></p>
          {/if}
        {/if}
        {#if !team}<p class="warn">{t("Choose a team first.", "Pilih Tim dulu.")}</p>{/if}
        {#if mode === "blind"}
          {#if !writer || !author}
            <p class="warn">{t("Choose a team with a Tester and a code-writing helper.", "Pilih Tim berisi Penguji dan pembantu penulis kode.")}</p>
          {:else}
            <div class="pick">
              <span>{t("Tester", "Penguji")}</span>
              <Select small label={t("Tester", "Penguji")} value={author} options={options(testers)} onchange={(v) => (tester = v)} />
            </div>
            <p>{t("Two separate tasks get the same bug description without chat history. A third task reviews only if the expected failure turns into a pass. Each has its own spending limit.", "Dua tugas terpisah mendapat deskripsi bug yang sama tanpa riwayat percakapan. Tugas ketiga mereview hanya jika kegagalan yang dicari berubah menjadi lulus. Batas biaya berlaku per tugas.")}</p>
            <Label class="field">{t("Bug and expected behavior", "Bug dan perilaku yang diharapkan")}<Textarea rows="2" bind:value={run.form.goal} /></Label>
            <div class="paths">
              <Label class="field">{t("Code paths, one per line", "Jalur kode, satu per baris")}<Textarea rows="1" bind:value={run.form.code} placeholder="src/auth.rs" /></Label>
              <Label class="field">{t("Test paths, one per line", "Jalur tes, satu per baris")}<Textarea rows="1" bind:value={run.form.tests} placeholder="tests/login.rs" /></Label>
            </div>
            <Label class="field">{t("Expected text near the end of the failing test output", "Teks yang dicari di akhir keluaran tes gagal")}<Input bind:value={run.form.marker} placeholder={t("Example: expired_token ... FAILED", "Contoh: expired_token ... FAILED")} /></Label>
            <Button variant="primary" disabled={!canCheck || !reader || !run.form.goal.trim() || !run.form.code.trim() || !run.form.tests.trim() || !run.form.marker.trim()} onclick={startBlind}>{t("Start independent tasks", "Mulai tugas independen")}</Button>
          {/if}
        {:else if mode === "patch"}
          {#if !selectedPatch}
            <div class="muted">{t("This patch is no longer pending.", "Patch ini tidak lagi menunggu.")}</div>
          {:else}
            <p><span class="mention">{taskAgentLabel(selectedPatch)}</span> {selectedPatch.goal}</p>
            <div class="row">
              <Button variant="primary" disabled={!reader} onclick={() => run.run(() => run.review([taskId], reader))}>{lastReview ? t("Review again", "Review ulang") : t("Review patch", "Review patch")}</Button>
              {#if lastReview}<Button small onclick={() => store.scrollTo = lastReview!.task_id}>{t("Show last review", "Lihat review terakhir")}</Button>{/if}
            </div>
            {#if writer && writable}
              <Label class="field">{t("Feedback for a new patch (the original stays pending)", "Masukan untuk patch baru (patch awal tetap menunggu)")}<Textarea rows="2" bind:value={() => feedback, (v) => (run.feedback[taskId] = v)} /></Label>
              <Button disabled={!feedback.trim() && !lastReview} onclick={() => run.run(() => run.revise(taskId, writer, feedback.trim(), lastReview))}>{t("Request revision", "Minta perbaikan")}</Button>
            {/if}
          {/if}
        {:else}
          <p>{t("Select 2 to 4 pending patches. They are tested in selection order. Nothing is applied.", "Pilih 2 sampai 4 patch yang menunggu. Patch diuji sesuai urutan pilihan, tanpa diterapkan.")}</p>
          {#each pending as entry (entry.task_id)}
            <Checkbox
              checked={selected.includes(entry.task_id)}
              disabled={selected.length >= 4 && !selected.includes(entry.task_id)}
              onchange={(on) => (chosen = on ? [...selected, entry.task_id] : selected.filter((id) => id !== entry.task_id))}
            >
              {#if selected.includes(entry.task_id)}{selected.indexOf(entry.task_id) + 1}.{/if}
              <span class="mention">{taskAgentLabel(entry)}</span> {entry.goal}
            </Checkbox>
          {/each}
          <Checkbox checked={compare} onchange={(on) => (compare = on)}>
            {t("Compare before and after: select the test first, then the fix", "Bandingkan sebelum dan sesudah: pilih tes dulu, lalu perbaikan")}
          </Checkbox>
          {#if compare}<Label class="field">{t("Expected failure text", "Teks kegagalan yang dicari")}<Input bind:value={run.form.marker} /></Label>{/if}
          <Button variant="primary" disabled={!canCheck || selected.length < 2 || selected.length > 4 || (compare && (!run.form.marker.trim() || selected.length !== 2 || !reader))} onclick={() => run.run(() => run.rehearse(selected, compare ? run.form.marker.trim() : null, reader))}>{t("Test together", "Uji gabungan")}</Button>
        {/if}
      {/if}
      <div {@attach reveal}>
        {#if run.error}<div class="bad" role="alert">{run.error}</div>{/if}
        {#if report}
          <div class="evidence">
            <strong role="status" class={report.after?.passed ? "ok" : "warn"}>
              {report.after?.passed ? (report.before ? t("Expected failure reproduced, then passed", "Kegagalan yang dicari muncul, lalu lulus") : t("Combined check passed", "Cek gabungan lulus")) : report.after ? t("Combined check failed", "Cek gabungan gagal") : t("Expected failure not demonstrated. No pass claimed.", "Kegagalan yang dicari tidak terbukti. Belum bisa dinyatakan lulus.")}
            </strong>
            {#each report.tasks as id (id)}<Button small onclick={() => store.openDiff(id)}>{t("Patch", "Patch")} {id.slice(-8)}</Button>{/each}
            {#each report.warnings as warning}<div class="warn">{warning}</div>{/each}
            {#if report.before}{@render checkResult(t("Test only", "Tes saja"), report.before)}{/if}
            {#if report.after}{@render checkResult(t("Together", "Gabungan"), report.after)}{/if}
            {#if report.tree}<div class="muted">{t("Checked snapshot", "Snapshot yang diuji")} <code>{report.tree}</code></div>{/if}
            {#if !run.busy && report.before && report.after && !report.after.passed && report.tasks[1]}
              <Button onclick={() => store.openVerification(report!.tasks[1])}>{t("Revise the fix", "Revisi perbaikan")}</Button>
            {/if}
          </div>
        {/if}
        {#if review}
          <Button small onclick={() => store.scrollTo = run.reviewId}>{t("Show review", "Lihat review")}</Button> {review.summary}
        {/if}
      </div>
    </div>
  </Scroll>
</div>

<style>
  .verification { display: flex; flex-direction: column; max-height: 48vh; overflow-wrap: anywhere; background: var(--panel); border-top: 1px solid var(--line); font-size: var(--text-sm); }
  .pad { padding: 10px 16px; }
  .row { display: flex; flex-wrap: wrap; gap: 6px 12px; align-items: center; margin-bottom: 8px; }
  .pick { display: flex; flex-wrap: wrap; gap: 6px; align-items: center; max-width: 100%; }
  .row :global(:where(.right)) { margin-left: auto; }
  p { margin: 6px 0; }
  .verification :global(.field) { display: grid; gap: 3px; min-width: 0; max-width: 100%; margin: 6px 0; }
  .paths { display: grid; grid-template-columns: repeat(auto-fit, minmax(min(190px, 100%), 1fr)); gap: 8px; }
  .verification :global(textarea), .verification :global(input) { min-width: 0; resize: vertical; }
  .paths :global(textarea) { field-sizing: content; }
  .verification :global(.ui-toggle) { margin: 6px 0; }
  .evidence { border-top: 1px solid var(--line); padding-top: 8px; margin: 8px 0; }
  .evidence > :global(button) { margin-left: 8px; }
  .bad, .evidence :global(.result) { margin-top: 6px; }
  .evidence :global(.tail) { max-height: 10rem; margin: 1em 0; }
  pre { margin: 0; white-space: pre-wrap; }
</style>
