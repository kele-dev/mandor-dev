<script lang="ts">
  // The Usage page: the tokens and cost of worker runs, per day, model and task.
  import { untrack } from "svelte";
  import { ALL_CLIS, api, authLabel, CLI_NAMES, errorText, folderName, type CliId, type UsageReport } from "./api";
  import { counted, t } from "./i18n";
  import { store } from "./store.svelte";
  import CodexLimits from "./CodexLimits.svelte";
  import Button from "./ui/Button.svelte";
  import Fold from "./ui/Fold.svelte";
  import Toggle from "./ui/Toggle.svelte";
  import { tip as attachTip } from "./ui/tip";
  import AgentMark from "./ui/AgentMark.svelte";
  import Loading from "./ui/Loading.svelte";
  import Segments from "./ui/Segments.svelte";
  import Scroll from "./ui/Scroll.svelte";
  import {
    addTokens,
    buckets,
    formatCost,
    formatCostTotal,
    formatDay,
    formatRate,
    formatTokens,
    PERIODS,
    type Bucket,
    type Period,
  } from "./usage";

  const PERIOD_KEY = "mandor.usage.period";
  /** Height of the largest column of "All CLIs"; every row uses this scale. */
  const TOTAL_H = 72;
  const CLI_H = 36;
  /** The number of tasks a full report lists. */
  const TASKS = 20;

  function readPeriod(): Period {
    const saved = localStorage.getItem(PERIOD_KEY);
    return PERIODS.find((p) => p.id === saved)?.id ?? "7";
  }

  let period: Period = $state(readPeriod());
  /** The report on screen, with the period it was asked for. */
  let shown = $state<{ period: Period; report: UsageReport } | null>(null);
  let error: string | null = $state(null);
  let loading = $state(false);
  let request = 0;

  let chartEl: HTMLDivElement | undefined = $state();
  let chartW = $state(0);
  let viewport = $state<HTMLElement | null>(null);
  let tipW = $state(0);
  let tipH = $state(0);
  let tip: { bucket: Bucket; slot: HTMLElement } | null = $state(null);
  let tipX = $state(0);
  let tipY = $state(0);

  async function load(p: Period) {
    const mine = ++request;
    loading = true;
    error = null;
    try {
      const report = await api.usageReport(PERIODS.find((x) => x.id === p)?.days ?? null);
      if (mine !== request) return;
      tip = null;
      shown = { period: p, report };
    } catch (e) {
      if (mine !== request) return;
      shown = null;
      error = errorText(e);
    }
    loading = false;
  }

  $effect(() => {
    const p = period;
    void store.usageTick;
    untrack(() => void load(p));
    return () => {
      request++;
    };
  });

  function choose(p: Period) {
    period = p;
    localStorage.setItem(PERIOD_KEY, p);
  }

  const report = $derived(shown?.report ?? null);
  const chart = $derived(report && shown?.period !== "today" ? buckets(report) : null);
  const ran = $derived(ALL_CLIS.filter((c) => report?.clis.some((r) => r.cli === c)));
  const scale = $derived.by(() => {
    const max = Math.max(0, ...(chart?.list.map((b) => b.total ?? 0) ?? []));
    return max > 0 ? TOTAL_H / max : 0;
  });
  const withYear = $derived(!!chart && chart.list[0]?.from.slice(0, 4) !== report?.until.slice(0, 4));
  const unit = $derived(
    chart?.size === 7 ? t("week", "minggu") : chart?.size === 28 ? t("4 weeks", "4 minggu") : t("day", "hari"),
  );

  interface Row {
    name: string;
    total: number | null;
    height: number;
    values: (number | null)[];
  }

  const rows = $derived.by((): Row[] => {
    if (!report || !chart) return [];
    const all: Row = {
      name: t("All CLIs", "Semua CLI"),
      total: report.total.total_tokens,
      height: TOTAL_H,
      values: chart.list.map((b) => b.total),
    };
    if (ran.length < 2) return [all];
    return [
      all,
      ...ran.map((cli) => {
        const values = chart.list.map((b) => b.clis[cli] ?? null);
        return {
          name: CLI_NAMES[cli],
          total: cliTotal(cli),
          height: Math.max(CLI_H, ...values.map((v) => (v ?? 0) * scale)),
          values,
        };
      }),
    ];
  });

  /** A CLI's total over both login modes. */
  function cliTotal(cli: CliId): number | null {
    return (report?.clis ?? []).filter((r) => r.cli === cli).reduce<number | null>((n, r) => addTokens(n, r.total_tokens), null);
  }

  /** The first, middle and last date under the columns. */
  const axis = $derived.by(() => {
    if (!chart) return [];
    const n = chart.list.length;
    return [...new Set([0, Math.floor((n - 1) / 2), n - 1])].map((i) => ({
      at: ((i + 0.5) / n) * 100,
      text: formatDay(i === n - 1 ? chart.list[i]!.to : chart.list[i]!.from, withYear),
    }));
  });

  const range = (b: Bucket) =>
    b.from === b.to
      ? formatDay(b.from, withYear)
      : `${formatDay(b.from, withYear)} ${t("to", "sampai")} ${formatDay(b.to, withYear)}`;

  function rowLabel(row: Row): string {
    let best = -1;
    row.values.forEach((v, i) => {
      if (v !== null && v > (row.values[best] ?? 0)) best = i;
    });
    const largest =
      best < 0
        ? ""
        : `, ${t(`largest ${unit}`, `${unit} terbesar`)} ${range(chart!.list[best]!)}: ${formatTokens(row.values[best]!)}`;
    return `${row.name}: total ${formatTokens(row.total)} ${t("tokens", "token")}${largest}`;
  }

  function placeTip() {
    if (!tip || !chartEl || !viewport) return;
    const slot = tip.slot.getBoundingClientRect();
    const box = chartEl.getBoundingClientRect();
    const pane = viewport.getBoundingClientRect();
    const above = slot.top - tipH - 6;
    const top = above >= pane.top ? above : slot.bottom + 6;
    tipX = Math.max(0, Math.min(chartW - tipW, slot.left - box.left + (slot.width - tipW) / 2));
    tipY = Math.max(pane.top, Math.min(pane.bottom - tipH, top)) - box.top;
  }
  $effect(placeTip);

  const columnHeight = (v: number | null) => (v !== null && v > 0 ? Math.max(2, v * scale) : 0);
  const hasCost = $derived(report?.models.some((m) => m.cost_usd !== null) ?? false);
  const used = $derived(chart?.list.filter((b) => b.runs > 0).reverse() ?? []);

  /** Each task with the folder of its conversation, when this window lists it. */
  const tasks = $derived(
    (report?.tasks ?? []).map((task) => ({
      t: task,
      folder: Object.entries(store.allEntries).find(([, list]) => list.some((e) => e.task_id === task.task_id))?.[0],
    })),
  );

  /** The columns of the scorecard that hold something; a dash in every row says nothing. */
  const scores = $derived.by(() => {
    const list = report?.scorecard ?? [];
    type Score = (typeof list)[number];
    const column = (name: string, value: (row: Score) => string | null) => ({ name, values: list.map(value) });
    const rate = (part: number, whole: number) => (whole ? formatRate(part, whole) : null);
    return [
      column(t("Task success", "Tugas berhasil"), (r) => rate(r.succeeded, r.tasks)),
      column(t("Manually accepted", "Diterima manual"), (r) => (r.accepted ? rate(r.accepted, r.patches) : null)),
      column(t("Auto-applied", "Diterapkan otomatis"), (r) => (r.auto_applied ? rate(r.auto_applied, r.patches) : null)),
      column(t("Undone", "Diurungkan"), (r) => (r.undone ? rate(r.undone, r.patches) : null)),
      column(t("Discarded", "Dibuang"), (r) => (r.discarded ? formatTokens(r.discarded) : null)),
      column(t("Pending", "Menunggu"), (r) => (r.pending ? formatTokens(r.pending) : null)),
      column(t("Cost per manual acceptance", "Biaya per perubahan yang diterima manual"), (r) => (r.cost_per_accepted_usd === null ? null : formatCost(r.cost_per_accepted_usd))),
    ].filter((c) => c.values.some((v) => v !== null));
  });

  /** Also the columns of input, cache and output. */
  let everyKind = $state(false);
</script>

<Scroll fill bind:viewport onscroll={placeTip}>
  <div class="page">
    <div class="inner">
      <CodexLimits />
      <Segments kind="choice" label={t("Time range", "Rentang waktu")} items={PERIODS} value={period} onchange={choose} />

      {#if error}
        <section>
          <p class="bad" role="alert">{error}</p>
          <Button onclick={() => load(period)}>{t("Try again", "Coba lagi")}</Button>
        </section>
      {:else if !report}
        <section><Loading text={t("Loading usage…", "Memuat pemakaian…")} /></section>
      {:else}
        <div class={{ stale: loading }}>
          {#if !report.total.runs}
            <section>
              <p>{t("No tasks in this range yet.", "Belum ada tugas di rentang ini.")}</p>
              {#if shown?.period === "all"}
                <p class="muted">{t("Send a task from the conversation; its usage shows up here when it finishes.", "Kirim tugas dari percakapan; pemakaiannya muncul di sini setelah tugas selesai.")}</p>
              {:else}
                <Button onclick={() => choose("all")}>{t("See all time", "Lihat semua waktu")}</Button>
              {/if}
            </section>
          {:else}
            <section>
              <p class="total"><strong>{formatTokens(report.total.total_tokens)}</strong> <span class="muted">{t("tokens", "token")}</span></p>
              <p class="muted">
                {counted(report.total.runs, "run", t("runs", "pengerjaan"))} ·
                {#if report.total.cost_usd === null}
                  {t("cost not reported", "biaya tidak dilaporkan")}
                {:else}
                  {formatCostTotal(report.total.cost_usd)}
                  {t("estimated", "perkiraan")} ({formatTokens(report.total.runs - report.total.runs_without_cost)} {t("of", "dari")}
                  {counted(report.total.runs, "run", t("runs", "pengerjaan"))})
                {/if}
              </p>
            </section>

            {#if chart}
              <section>
                <h2>{t("Tokens per", "Token per")} {unit}</h2>
                <div class="chart" bind:this={chartEl} bind:clientWidth={chartW}>
                  {#each rows as row (row.name)}
                    <div class="line">
                      <span class="name">{row.name}</span>
                      <div class="plot" style:height="{row.height}px" role="img" aria-label={rowLabel(row)}>
                        {#each chart.list as b, i (b.to)}
                          <div class="slot" role="presentation" onpointerenter={(e) => (tip = { bucket: b, slot: e.currentTarget })} onpointerleave={() => (tip = null)}>
                            <div class="column" style:height="{columnHeight(row.values[i] ?? null)}px"></div>
                          </div>
                        {/each}
                      </div>
                      <span class="sum">{formatTokens(row.total)}</span>
                    </div>
                  {/each}
                  <div class="line" aria-hidden="true">
                    <span></span>
                    <div class="axis muted">
                      {#each axis as a (a.at)}
                        <span style:left="clamp(0px, calc({a.at}% - 3.5em), calc(100% - 7em))">{a.text}</span>
                      {/each}
                    </div>
                    <span></span>
                  </div>
                  {#if tip}
                    <div
                      class="tip ui-tip"
                      bind:offsetWidth={tipW}
                      bind:offsetHeight={tipH}
                      style:left="{tipX}px"
                      style:top="{tipY}px"
                    >
                      <div class="muted">{range(tip.bucket)}</div>
                      <div><strong>{formatTokens(tip.bucket.total)}</strong> {t("tokens", "token")}</div>
                      {#each ALL_CLIS.filter((c) => tip?.bucket.clis[c]) as c (c)}
                        <div><strong>{formatTokens(tip.bucket.clis[c] ?? null)}</strong> <span class="muted">{CLI_NAMES[c]}</span></div>
                      {/each}
                    </div>
                  {/if}
                </div>
                <Fold title={t("See the numbers", "Lihat angkanya")}>
                  <Scroll axis="both">
                    <table class="grid">
                      <thead>
                        <tr>
                          <th>{t("Date", "Tanggal")}</th>
                          <th class="num">{t("Runs", "Pengerjaan")}</th>
                          <th class="num">Total</th>
                          {#each ran as c (c)}<th class="num">{CLI_NAMES[c]}</th>{/each}
                        </tr>
                      </thead>
                      <tbody>
                        {#each used as b (b.to)}
                          <tr>
                            <td>{range(b)}</td>
                            <td class="num">{formatTokens(b.runs)}</td>
                            <td class="num">{formatTokens(b.total)}</td>
                            {#each ran as c (c)}<td class="num">{formatTokens(b.clis[c] ?? null)}</td>{/each}
                          </tr>
                        {/each}
                      </tbody>
                    </table>
                  </Scroll>
                </Fold>
              </section>
            {/if}

            <section>
              <div class="top">
                <h2>Per model</h2>
                <Toggle class="toggle" pressed={everyKind} onchange={(v) => (everyKind = v)}>{t("Every kind of token", "Semua jenis token")}</Toggle>
              </div>
              <Scroll axis="both">
                <table class="grid">
                  <thead>
                    <tr>
                      <th>Model</th>
                      <th class="num">{t("Runs", "Pengerjaan")}</th>
                      {#if everyKind}
                        <th class="num">{t("New input", "Input baru")}</th>
                        <th class="num">{t("Cache read", "Cache dibaca")}</th>
                        <th class="num">{t("Cache written", "Cache ditulis")}</th>
                        <th class="num">Output</th>
                      {/if}
                      <th class="num">Total</th>
                      {#if hasCost}<th class="num">{t("Cost", "Biaya")}</th>{/if}
                    </tr>
                  </thead>
                  <tbody>
                    {#each report.models as m (JSON.stringify([m.cli, m.model, m.auth_mode]))}
                      <tr>
                        <td class="model">
                          <div class="who">
                            <AgentMark cli={m.cli} />
                            <span>
                              <strong>{m.model ?? t("model not reported", "model tidak dilaporkan")}</strong>
                              <span class="muted">{CLI_NAMES[m.cli]} · {authLabel(m.auth_mode)}</span>
                            </span>
                          </div>
                        </td>
                        <td class="num">{formatTokens(m.runs)}</td>
                        {#if everyKind}
                          <td class="num">{formatTokens(m.input_tokens)}</td>
                          <td class="num">{formatTokens(m.cache_read_tokens)}</td>
                          <td class="num">{formatTokens(m.cache_write_tokens)}</td>
                          <td class="num">{formatTokens(m.output_tokens)}</td>
                        {/if}
                        <td class="num">{formatTokens(m.total_tokens)}</td>
                        {#if hasCost}<td class="num">{formatCost(m.cost_usd)}</td>{/if}
                      </tr>
                    {/each}
                  </tbody>
                </table>
              </Scroll>
            </section>

            <section class="folds">
              <Fold title={report.tasks.length === TASKS
                ? t(`${TASKS} largest tasks`, `${TASKS} tugas terbesar`)
                : t("Largest tasks", "Tugas terbesar")}>
                <ul class="tasks">
                  {#each tasks as { t: task, folder } (task.task_id)}
                    <li>
                      <div class="what">
                        {#if folder !== undefined}
                          <Button variant="bare" class="goal" {@attach attachTip(task.goal)} onclick={() => store.selectTask(folder, task.task_id)}>
                            {store.titleOf(task).title || t("(untitled)", "(tanpa judul)")}
                          </Button>
                        {:else}
                          <div class="goal" {@attach attachTip(task.goal)}>{store.titleOf(task).title || t("(untitled)", "(tanpa judul)")}</div>
                        {/if}
                        <div class="muted meta">
                          {[folderName(task.cwd), CLI_NAMES[task.cli], task.models.join(", "), formatDay(task.day, true)].filter(Boolean).join(" · ")}
                        </div>
                      </div>
                      <span class="sum">{formatTokens(task.total_tokens)}</span>
                    </li>
                  {/each}
                </ul>
              </Fold>
              {#if report.scorecard.length}
                <Fold title={t("Agent scorecard", "Kinerja agen")}>
                  <Scroll class="scores" axis="both" label={t("Agent scorecard", "Kinerja agen")}>
                    <table class="grid scorecard" aria-label={t("Agent scorecard", "Kinerja agen")}>
                      <thead>
                        <tr>
                          <th scope="col">Model</th>
                          {#each scores as c (c.name)}<th scope="col" class="num">{c.name}</th>{/each}
                        </tr>
                      </thead>
                      <tbody>
                        {#each report.scorecard as row, i (JSON.stringify([row.cli, row.models, row.auth_mode]))}
                          <tr>
                            <th scope="row" class="model">
                              <strong>{row.models.join(" + ") || t("model not reported", "model tidak dilaporkan")}</strong>
                              <div class="muted">{CLI_NAMES[row.cli]} · {authLabel(row.auth_mode)}</div>
                              {#if row.missing_records}
                                <div class="muted meta">{t("Missing write records:", "Catatan tulis tidak tersedia:")} {formatTokens(row.missing_records)}</div>
                              {/if}
                            </th>
                            {#each scores as c (c.name)}<td class="num">{c.values[i] ?? "-"}</td>{/each}
                          </tr>
                        {/each}
                      </tbody>
                    </table>
                  </Scroll>
                  <ul class="notes muted">
                    <li>{t(
                      "Each completed task counts once, under the last agent and the models it reported together. The numbers show the latest recorded state, not a history of actions.",
                      "Setiap tugas yang selesai dihitung sekali untuk agen terakhir dan gabungan model yang dilaporkannya. Angkanya menunjukkan status terakhir yang tercatat, bukan riwayat tindakan.",
                    )}</li>
                    <li>{t(
                      "Percentages use all recorded changes, including discarded and pending ones. Pending includes conflicts. Older auto-mode records may include changes applied again by hand.",
                      "Persentasenya mencakup semua perubahan yang tercatat, termasuk yang dibuang dan yang menunggu. Yang bentrok ikut dihitung sebagai menunggu. Catatan lama dalam mode otomatis bisa mencakup perubahan yang diterapkan ulang secara manual.",
                    )}</li>
                    <li>{t(
                      "Cost per acceptance is total writing cost this period, including failures and retries, divided by recorded manual acceptances. A dash means no sample or incomplete cost data.",
                      "Biaya dihitung dari pengeluaran untuk tugas tulis pada periode ini, termasuk kegagalan dan percobaan ulang, dibagi jumlah perubahan yang tercatat diterima manual. Tanda hubung berarti tidak ada sampel atau data biaya tidak lengkap.",
                    )}</li>
                  </ul>
                </Fold>
              {/if}
              <Fold title={t("About these numbers", "Tentang angka ini")}>
                <ul class="notes muted">
                  <li>{t("The numbers come from each CLI's report at the end of a task. Days follow this computer's clock.", "Angka berasal dari laporan tiap CLI di akhir tugas. Hari mengikuti jam komputer ini.")}</li>
                  {#if report.total.runs_without_tokens > 0}
                    <li>
                      {t(
                        `${formatTokens(report.total.runs_without_tokens)} of ${counted(report.total.runs, "run", "runs")} did not report tokens, so they are not counted.`,
                        `${formatTokens(report.total.runs_without_tokens)} dari ${formatTokens(report.total.runs)} pengerjaan tidak melaporkan token, jadi tidak ikut dihitung.`,
                      )}
                    </li>
                  {/if}
                  {#if report.total.cost_usd !== null}
                    <li>{t("Cost is the CLI's estimate, or tokens times the price in config.toml. It is not a bill. In Subscription mode, it is not money you pay.", "Biaya adalah perkiraan CLI, atau token dikali harga di config.toml. Ini bukan tagihan. Di mode Langganan, itu bukan uang yang kamu bayar.")}</li>
                  {/if}
                  <li>{t("Conversations in the Terminal tab are not recorded here.", "Percakapan di tab Terminal tidak tercatat di sini.")}</li>
                </ul>
              </Fold>
            </section>
          {/if}
        </div>
      {/if}
    </div>
  </div>
</Scroll>

<style>
  .page { --page-w: 1100px; }
  section { margin-top: 28px; }
  .inner > :global(.group:first-child) { margin-bottom: 20px; }
  p { margin: 0 0 8px; }
  .stale { opacity: 0.6; }
  .total strong { font-size: 28px; font-weight: 600; line-height: 1.2; }

  .chart { position: relative; container-type: inline-size; }
  .line {
    display: grid;
    grid-template-columns: minmax(90px, 150px) minmax(0, 1fr) minmax(70px, 110px);
    gap: 8px;
    align-items: end;
    margin-bottom: 12px;
  }
  @container (max-width: 560px) {
    .line { grid-template-columns: minmax(0, 1fr) auto; }
    .name { grid-column: 1; grid-row: 1; }
    .sum { grid-column: 2; grid-row: 1; }
    .plot { grid-column: 1 / -1; grid-row: 2; }
    .line[aria-hidden="true"] { grid-template-columns: minmax(0, 1fr); }
    .line[aria-hidden="true"] > span:empty { display: none; }
    .axis { grid-column: 1 / -1; }
  }
  .name { font-size: var(--text-sm); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .sum { text-align: right; font-variant-numeric: tabular-nums; white-space: nowrap; font-size: var(--text-sm); }
  .plot { display: flex; box-sizing: content-box; border-bottom: 1px solid var(--line); }
  /* The 1px padding on both sides is the 2px gap, without a dead zone for the pointer. */
  .slot { flex: 1 1 0; min-width: 0; display: flex; align-items: flex-end; justify-content: center; padding: 0 1px; }
  .slot:hover { background: var(--panel-2); }
  .column { width: 100%; max-width: 24px; background: var(--data); border-radius: 3px 3px 0 0; }
  .axis { position: relative; height: 18px; font-size: var(--text-xs); }
  .axis span { position: absolute; top: 0; width: 7em; text-align: center; white-space: nowrap; }
  /* The look is .ui-tip's; the chart places it itself, so it does not come in like that one. */
  .tip {
    position: absolute;
    max-width: 100%;
    z-index: 2;
    animation: none;
    font-variant-numeric: tabular-nums;
  }
  .folds { display: grid; gap: 8px; }
  .inner :global(.ui-fold-title) { color: var(--muted); font-size: var(--text-sm); }

  table.grid { font-size: var(--text-sm); }
  table.grid th.num, table.grid td.num { text-align: right; font-variant-numeric: tabular-nums; }
  td.num { white-space: nowrap; }
  .who { display: flex; gap: 8px; }
  .who > span { min-width: 0; }
  .who .muted { display: block; }
  .model { min-width: 150px; overflow-wrap: anywhere; }
  table.scorecard th[scope="row"] { color: inherit; font-size: inherit; }
  .top { display: flex; align-items: center; justify-content: space-between; gap: 12px; margin-bottom: 8px; }
  .top h2 { margin: 0; }
  @media (min-width: 670px) {
    .scorecard th:first-child { position: sticky; left: 0; background: var(--panel); max-width: 240px; }
  }

  .tasks { list-style: none; margin: 0; padding: 6px 14px; background: var(--panel); border-radius: var(--radius); }
  .tasks li { display: flex; gap: 16px; align-items: flex-start; padding: 7px 0; }
  .what { flex: 1; min-width: 0; }
  .goal, .what :global(:where(.goal)) { display: block; max-width: 100%; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; text-align: left; }
  .what :global(button:where(.goal)) { background: transparent; border: none; padding: 0; min-height: 24px; }
  .what :global(button:where(.goal):hover) { text-decoration: underline; }
  .meta { font-size: var(--text-xs); overflow-wrap: anywhere; }
  .notes { margin: 0; padding: 4px 14px 0 30px; font-size: var(--text-xs); }
</style>
