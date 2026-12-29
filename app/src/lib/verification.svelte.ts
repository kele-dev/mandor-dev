import { api, errorText, type CulpritSearch, type ProofMap, type Rehearsal, type WorkerResult } from "./api";
import { t } from "./i18n";
import { store, type Entry } from "./store.svelte";

export interface BlindPlan {
  goal: string;
  tester: string;
  coder: string;
  reviewer: string;
  testPaths: string[];
  codePaths: string[];
  failure: string;
}

// Keep a running check when the panel is closed, another folder opens or the user answers an approval.
export class VerificationRun {
  busy = $state(false);
  stage = $state<"workers" | "checking" | "review" | "culprit" | "proof" | null>(null);
  error = $state("");
  report = $state<Rehearsal | null>(null);
  /** The answer of the last search for the change that broke the check, or why there is none. */
  search = $state<CulpritSearch | string | null>(null);
  /** Which files of one change the check does not need, or why there is no answer; null while it runs or after a stop. */
  proof = $state<{ taskId: string; answer: ProofMap | string | null } | null>(null);
  reviewId = $state("");
  participants = $state<string[]>([]);
  /** What was typed in the panel, so that closing it (Esc) loses nothing. */
  form = $state({ goal: "", code: "", tests: "", marker: "" });
  /** The feedback typed for each pending patch. */
  feedback = $state<Record<string, string>>({});
  private running: string[] = [];
  cancelled = $state(false);
  private outdated = false;
  private teamId: string | null = null;
  private check: string | null = null;
  private setup: string | null = null;

  constructor(readonly project: string) {}

  async cancel() {
    this.cancelled = true;
    if (this.stage === "checking" || this.stage === "culprit" || this.stage === "proof") await api.cancelRehearsal(this.project);
    await Promise.all(this.running.map((id) => store.cancel(id)));
  }

  private checkCurrent() {
    if (this.cancelled) throw new Error(t("Verification stopped", "Verifikasi dihentikan"));
    const folder = store.projects.find((p) => p.path === this.project);
    if (!folder || folder.team_id !== this.teamId || folder.accept !== this.check || (folder.setup ?? null) !== this.setup) {
      throw new Error(t("The team or check changed. Start again.", "Tim atau cek berubah. Mulai lagi."));
    }
  }

  async run(operation: () => Promise<void>) {
    if (this.busy) return;
    this.busy = true;
    this.teamId = store.project?.team_id ?? null;
    this.check = store.project?.accept ?? null;
    this.setup = store.project?.setup ?? null;
    this.cancelled = false;
    this.error = "";
    this.report = null;
    this.reviewId = "";
    this.participants = [];
    try {
      this.checkCurrent();
      await operation();
    } catch (e) {
      this.error = errorText(e);
    } finally {
      this.running = [];
      this.busy = false;
      this.stage = null;
    }
  }

  async blind(plan: BlindPlan) {
    this.stage = "workers";
    const launch = async (agent: string, instruction: string, paths: string[], other: string[]) => {
      const id = await store.send(agent, `${instruction}\n${plan.goal}`, paths, { blind: { other_scope: other } }, this.project);
      this.running.push(id);
      this.participants = [...this.running];
      if (this.cancelled) await store.cancel(id);
      return id;
    };
    const starts = await Promise.allSettled([
      launch(plan.tester, t("Write a failing regression test for this bug. Do not fix it.", "Tulis tes regresi yang gagal untuk bug ini. Jangan perbaiki bugnya."), plan.testPaths, plan.codePaths),
      launch(plan.coder, t("Fix this bug independently. Do not change tests.", "Perbaiki bug ini secara mandiri. Jangan ubah tes."), plan.codePaths, plan.testPaths),
    ]);
    const failed = starts.find((s) => s.status === "rejected");
    if (failed) {
      await this.cancel();
      throw failed.reason;
    }
    const ids = starts.flatMap((s) => s.status === "fulfilled" ? [s.value] : []);
    this.participants = ids;
    const results = await Promise.all(ids.map((id) => store.finished(id)));
    this.running = [];
    this.checkCurrent();
    if (!results.every(usablePatch)) {
      throw new Error(t("Both agents must finish and change only what they may. See their task cards.", "Kedua agen harus selesai dan hanya mengubah bagian yang diizinkan. Lihat kartu tugasnya."));
    }
    await this.rehearse(ids, plan.failure, plan.reviewer);
  }

  async rehearse(ids: string[], failure: string | null, reviewer: string) {
    this.stage = "checking";
    this.participants = ids;
    const result = await api.rehearse(this.project, ids, failure);
    this.report = result;
    if (result.after?.passed && failure && reviewer) {
      this.checkCurrent();
      await this.review(ids, reviewer, result.tree);
    }
  }

  async review(ids: string[], reviewer: string, tree: string | null = null) {
    this.stage = "review";
    this.participants = ids;
    const goal = t(`Review the waiting changes before they are applied: ${ids.join(", ")}. Check the actual diff and its callers.`, `Periksa perubahan ini sebelum diterapkan: ${ids.join(", ")}. Baca diff yang sebenarnya dan kode yang memanggilnya.`);
    const id = await store.send(reviewer, goal, [], { review: { tasks: ids, expected_tree: tree } }, this.project);
    this.running = [id];
    this.reviewId = id;
    if (this.cancelled) await store.cancel(id);
    const result = await store.finished(id);
    if (result.status !== "ok") throw new Error(result.error?.message ?? t("Review failed", "Review gagal"));
  }

  /** A change of the folder was applied or undone: an answer about it is old. */
  folderChanged() {
    this.outdated = true;
    this.search = null;
    if (this.stage !== "proof") this.proof = null;
  }

  async findCulprit() {
    if (this.busy) return;
    this.busy = true;
    this.stage = "culprit";
    this.cancelled = false;
    this.outdated = false;
    this.search = null;
    const answer = await api.findCulprit(this.project).catch((e) => (this.cancelled ? null : errorText(e)));
    this.search = this.outdated && !this.cancelled ? t("The folder changed during the search. Search again.", "Folder berubah saat pencarian berjalan. Cari lagi.") : answer;
    this.busy = false;
    this.stage = null;
  }

  async prove(taskId: string) {
    if (this.busy) return;
    this.busy = true;
    this.stage = "proof";
    this.cancelled = false;
    this.outdated = false;
    this.proof = { taskId, answer: null };
    const answer = await api.proveChanges(this.project, taskId).catch((e) => (this.cancelled ? null : errorText(e)));
    this.proof = { taskId, answer: this.outdated && !this.cancelled ? t("The folder changed during the check. Start again.", "Folder berubah saat cek berjalan. Mulai lagi.") : answer };
    this.busy = false;
    this.stage = null;
  }

  async revise(id: string, agent: string, feedback: string, review?: Entry) {
    this.stage = "workers";
    this.participants = [id];
    const goal = t(`Revise the waiting changes ${id} in the separate copy. Address this feedback and any supplied review:`, `Perbaiki perubahan ${id} di salinan terpisah. Tanggapi masukan dan hasil pemeriksaan yang disertakan:`);
    const next = await store.send(agent, `${goal}\n${feedback}`, [], { revise: { task_id: id, review: review?.task_id ?? null } }, this.project);
    this.running = [next];
    if (this.cancelled) await store.cancel(next);
    const result = await store.finished(next);
    if (!usablePatch(result)) throw new Error(result.error?.message ?? t("No new version came out. See the new task.", "Tidak ada versi baru. Lihat tugas baru."));
    delete this.feedback[id];
    if (store.current === this.project && store.verifyFor === id) store.verifyFor = next;
  }
}

function usablePatch(result: WorkerResult) {
  return result.status === "ok" && result.write?.state === "pending" && result.write.files.length > 0 && result.write.files.every((f) => f.in_scope);
}
