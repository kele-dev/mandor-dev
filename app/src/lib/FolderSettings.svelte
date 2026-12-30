<script lang="ts">
  // What tasks of the open folder may do and cost, opened from the folder's name. The same can be set with
  // the commands /check, /setup, /picture, /limit, /budget and /rounds.
  import { errorText, folderName, WRITE_MODES, type SpendingMode, type WriteMode } from "./api";
  import { number, t } from "./i18n";
  import { parseBudget, parseMinutes, parseRounds } from "./recipient";
  import { store } from "./store.svelte";
  import { spendingModes } from "./spending";
  import Icon from "./ui/Icon.svelte";
  import Input from "./ui/Input.svelte";
  import Label from "./ui/Label.svelte";
  import Scroll from "./ui/Scroll.svelte";
  import Select from "./ui/Select.svelte";

  const p = $derived(store.project);
  const mode = $derived<WriteMode>(p?.write_mode ?? "auto");
  const capital = (s: string) => s.charAt(0).toUpperCase() + s.slice(1);
  // Without grouping: what is shown can be typed again.
  const usd = $derived(p?.budget_usd ? number(p.budget_usd, { maximumFractionDigits: 6, useGrouping: false }) : "");

  type Name = "mode" | "cost" | "check" | "setup" | "picture" | "try" | "limit" | "budget" | "rounds";
  /** The row that was kept last. */
  let done = $state<Name | null>(null);
  /** Why what stands in a field is not kept, each with its own reason. */
  let errors = $state<Partial<Record<Name, string>>>({});
  /** What is being typed, until it is kept. */
  let drafts = $state<Partial<Record<Name, string>>>({});

  async function keep(name: Name, change: () => Promise<unknown>) {
    try {
      await change();
      delete drafts[name];
      delete errors[name];
      done = name;
    } catch (e) {
      errors[name] = errorText(e);
    }
  }

  /** Keeps a field when it is left or with Enter; an empty one takes the setting away. */
  function leave(name: Name, saved: string) {
    const typed = drafts[name]?.trim();
    if (typed === undefined || typed === saved) {
      delete drafts[name];
      delete errors[name];
      return;
    }
    const wrong = (text: string) => {
      errors[name] = text;
      if (done === name) done = null;
    };
    if (name === "check") return void keep(name, () => store.setWrite(mode, typed || null));
    if (name === "setup") return void keep(name, () => store.setSetup(typed || null));
    if (name === "picture") return void keep(name, () => store.setPicture(typed || null));
    if (name === "try") return void keep(name, () => store.setTryOut(typed || null));
    if (name === "limit") {
      const n = parseMinutes(typed);
      if (typed && n === null) return wrong(t("A whole number from 1 to 600", "Bilangan bulat 1 sampai 600"));
      return void keep(name, () => store.setLimits(n, p?.budget_usd ?? null));
    }
    if (name === "budget") {
      const n = parseBudget(typed);
      if (typed && n === null) return wrong(t("A number above 0, for example 2 or 0.5", "Angka di atas 0, misalnya 2 atau 0,5"));
      return void keep(name, () => store.setLimits(p?.limit_minutes ?? null, n));
    }
    const n = parseRounds(typed);
    if (typed && n === null) return wrong(t("A whole number from 1 to 20", "Bilangan bulat 1 sampai 20"));
    // Once is what it does without the setting.
    void keep(name, () => store.setRounds(n === 1 ? null : n));
  }

  function onkeydown(e: KeyboardEvent, name: Name) {
    if (e.key === "Enter") (e.currentTarget as HTMLElement).blur();
    else if (e.key === "Escape" && drafts[name] !== undefined) {
      // Only the typing is taken back.
      e.preventDefault();
      delete drafts[name];
      delete errors[name];
    }
  }
</script>

{#snippet saved(name: Name)}
  {#if done === name && !errors[name]}<span class="ok done" role="status"><Icon name="check" size={12} />{t("Saved", "Tersimpan")}</span>{/if}
{/snippet}
{#snippet wrong(name: Name)}
  {#if errors[name]}<span class="wrong" id="folder-{name}-wrong" role="alert">{errors[name]}</span>{/if}
{/snippet}

{#snippet field(name: Name, label: string, hint: string, kept: string, placeholder: string, unit: string, disabled: boolean)}
  <div class="row">
    <div class="words">
      <Label for="folder-{name}">{label}</Label>{@render saved(name)}
      <span class="hint" id="folder-{name}-hint">{hint}</span>
      {@render wrong(name)}
    </div>
    <div class={["field", { number: unit }]}>
      <Input
        id="folder-{name}"
        class={unit ? "" : "mono"}
        aria-describedby="folder-{name}-hint{errors[name] ? ` folder-${name}-wrong` : ""}"
        aria-invalid={errors[name] ? true : undefined}
        autocomplete="off"
        spellcheck={false}
        {placeholder}
        {disabled}
        bind:value={() => drafts[name] ?? kept, (v) => (drafts[name] = v ?? "")}
        onblur={() => leave(name, kept)}
        onkeydown={(e) => onkeydown(e, name)}
      />
      {#if unit}<span class="muted unit">{unit}</span>{/if}
    </div>
  </div>
{/snippet}

<Scroll fill>
  {#if p}
    <div class="page">
      <div class="group">
        <div class="row">
          <div class="words">
            {t("Changes to files", "Perubahan file")}{@render saved("mode")}
            <span class="hint">{WRITE_MODES.find((m) => m.id === mode)?.help}</span>
            {@render wrong("mode")}
          </div>
          <Select
            label={t("Changes to files", "Perubahan file")}
            value={mode}
            options={WRITE_MODES.map((m) => ({ value: m.id, label: capital(m.label) }))}
            onchange={(m) => keep("mode", () => store.setWrite(m, p.accept))}
          />
        </div>
        <div class="row">
          <div class="words">
            {t("Costs", "Biaya")}{@render saved("cost")}
            <span class="hint">{t("For new tasks, also those from the main agent.", "Untuk tugas baru, termasuk yang dari agen utama.")}</span>
            {@render wrong("cost")}
          </div>
          <Select
            label={t("Costs", "Biaya")}
            value={p.spending ?? "automatic"}
            disabled={store.savingSpending}
            options={spendingModes()}
            onchange={(m: SpendingMode) => keep("cost", () => store.setSpending(m))}
          />
        </div>
      </div>

      <h2 class="group-title">{t("Commands", "Perintah")}</h2>
      <div class="group">
        {@render field("check", t("Check", "Cek"), t("Runs after an agent changed files, for example the tests.", "Dijalankan setelah agen mengubah file, misalnya tes."), p.accept ?? "", t("for example npm test", "misalnya npm test"), "", false)}
        {@render field("setup", t("Setup", "Persiapan"), t("Runs before an agent starts, for example to install packages.", "Dijalankan sebelum agen mulai, misalnya memasang paket."), p.setup ?? "", t("for example npm ci", "misalnya npm ci"), "", false)}
        {@render field("picture", t("Picture", "Gambar"), t("Makes a picture of your app, to show a change before and after.", "Membuat gambar aplikasimu, untuk melihat perubahan sebelum dan sesudah."), p.picture ?? "", t("for example npm run shot", "misalnya npm run shot"), "", false)}
        {@render field("try", t("Try", "Coba"), t("Starts your app, to see a change work before you apply it.", "Menjalankan aplikasimu, untuk mencoba perubahan sebelum diterapkan."), p.try_out ?? "", t("for example npm run dev", "misalnya npm run dev"), "", false)}
      </div>
      <p class="hint foot">
        {t(
          "Mandor runs them itself in a separate copy, without your API keys, for at most 10 minutes each; Try goes on until you stop it. The picture has to be a PNG at the place that MANDOR_PICTURE names.",
          "Mandor menjalankannya sendiri di salinan terpisah, tanpa API key-mu, masing-masing maksimal 10 menit. Coba berjalan sampai kamu hentikan. Gambarnya harus PNG di tempat yang disebut MANDOR_PICTURE.",
        )}
      </p>

      <h2 class="group-title">{t("Limits of each task", "Batas tiap tugas")}</h2>
      <div class="group">
        {@render field("limit", t("Time", "Waktu"), t("Covers all rounds together.", "Untuk semua putaran sekaligus."), p.limit_minutes ? String(p.limit_minutes) : "", t("none", "tidak ada"), t("minutes", "menit"), false)}
        {@render field("budget", t("Budget", "Anggaran"), t("Does not limit a subscription login.", "Tidak membatasi login langganan."), usd, t("none", "tidak ada"), "USD", false)}
        {@render field(
          "rounds",
          t("Rounds", "Putaran"),
          p.accept
            ? t("How often an agent may run until the check passes. 1 is without another try.", "Berapa kali agen boleh jalan sampai ceknya lulus. 1 berarti tanpa ulang.")
            : t("Needs a check first.", "Butuh perintah cek dulu."),
          p.rounds ? String(p.rounds) : "",
          "1",
          t("times", "kali"),
          !p.accept && !p.rounds,
        )}
      </div>
      <p class="hint foot">{t(`These settings are only for ${folderName(p.path)}. Empty a field to take its setting away.`, `Setelan ini hanya untuk ${folderName(p.path)}. Kosongkan kolomnya untuk menghapus setelannya.`)}</p>
    </div>
  {/if}
</Scroll>

<style>
  .field { display: flex; flex: 0 1 280px; gap: 8px; align-items: center; }
  .field :global(input) { flex: 1; min-width: 0; }
  .field :global(.mono) { font-family: var(--mono); font-size: var(--text-xs); }
  .number { flex: none; width: 168px; }
  .unit { flex: none; width: 44px; font-size: var(--text-xs); }
  .wrong { display: block; color: var(--bad); font-size: var(--text-xs); line-height: 1.5; }
  .done { display: inline-flex; gap: 4px; align-items: center; margin-left: 10px; font-size: var(--text-xs); }
  .foot { margin: 8px 14px 0; }
</style>
