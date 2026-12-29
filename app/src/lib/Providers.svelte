<script lang="ts">
  import { tick } from "svelte";
  import { api, errorText, PROVIDER_APIS, type ProviderApi, type ProviderView } from "./api";
  import { t } from "./i18n";
  import { originChanged } from "./origin";
  import { store } from "./store.svelte";
  import Button from "./ui/Button.svelte";
  import { ask } from "./ui/ask.svelte";
  import Select from "./ui/Select.svelte";
  import Dot from "./ui/Dot.svelte";
  import Spinner from "./ui/Spinner.svelte";
  import Input from "./ui/Input.svelte";
  import Label from "./ui/Label.svelte";

  let open = $state(false);
  /** The provider being edited; null while adding one. */
  let editing = $state<ProviderView | null>(null);
  let name = $state("");
  let format: ProviderApi = $state("anthropic");
  let baseUrl = $state("");
  /** The only place the window holds a key. */
  let key = $state("");
  /** The change that runs, so that only its own button shows it. */
  let running: string | null = $state(null);
  const busy = $derived(running !== null);
  let error: string | null = $state(null);
  /** What was done; the sentence follows the language. */
  let done: { name: string; what: "saved" | "deleted" | "key" } | null = $state(null);

  const keyStore = $derived(store.info?.key_store ?? false);
  const chosen = $derived(PROVIDER_APIS.find((a) => a.id === format)!);
  const moved = $derived(!!editing && (editing.stored || editing.in_env) && originChanged(editing.base_url, baseUrl));
  const apiLabel = (id: ProviderApi) => PROVIDER_APIS.find((a) => a.id === id)?.label ?? id;

  async function focus(id: string) {
    await tick();
    document.getElementById(id)?.focus();
  }

  function show(p: ProviderView | null) {
    editing = p;
    name = p?.name ?? "";
    format = p?.api ?? "anthropic";
    baseUrl = p?.base_url ?? "";
    key = "";
    error = null;
    done = null;
    open = true;
    void focus("provider-name");
  }

  function close() {
    const back = editing ? `provider-edit-${editing.id}` : "provider-add";
    key = "";
    editing = null;
    open = false;
    void focus(back);
  }

  /** Runs one change and reads the list again. False when the change itself failed. */
  async function change(what: string, action: () => Promise<unknown>, after: () => void): Promise<boolean> {
    running = what;
    error = null;
    done = null;
    let changed = false;
    try {
      await action();
      changed = true;
      await store.loadTeams();
    } catch (e) {
      error = errorText(e);
    }
    running = null;
    if (changed) after();
    return changed;
  }

  async function save(event: SubmitEvent) {
    event.preventDefault();
    if (busy) return;
    const saved = name.trim();
    await change(
      "save",
      () => api.saveProvider(editing?.id ?? null, saved, format, baseUrl.trim(), key.trim() || null),
      () => {
        done = { name: saved, what: "saved" };
        close();
      },
    );
  }

  async function remove(p: ProviderView) {
    const sure = await ask({
      title: t(`Delete the provider "${p.name}"?`, `Hapus provider "${p.name}"?`),
      text: t("Its stored key is removed too.", "Key yang tersimpan ikut dihapus."),
      action: t("Delete provider", "Hapus provider"),
      danger: true,
    });
    if (!sure || busy) return;
    await change(
      `delete-${p.id}`,
      () => api.deleteProvider(p.id),
      () => {
        done = { name: p.name, what: "deleted" };
        if (editing?.id === p.id) {
          key = "";
          editing = null;
          open = false;
        }
        void focus(open ? "provider-name" : "provider-add");
      },
    );
  }

  async function removeKey(p: ProviderView) {
    const sure = await ask({
      title: t(`Remove the stored key of "${p.name}"?`, `Hapus key "${p.name}" yang tersimpan?`),
      text: t(
        "It is removed from Credential Manager. You will need the key again from the provider.",
        "Key dihapus dari Credential Manager. Kamu perlu mengambil key-nya lagi dari provider.",
      ),
      action: t("Remove key", "Hapus key"),
      danger: true,
    });
    if (!sure || busy) return;
    await change(
      `key-${p.id}`,
      () => api.deleteProviderKey(p.id),
      () => {
        done = { name: p.name, what: "key" };
        if (editing?.id === p.id) editing = store.providers.find((x) => x.id === p.id) ?? editing;
        void focus(`provider-edit-${p.id}`);
      },
    );
  }
</script>

<h2 class="group-title">{t("Custom providers", "Provider kustom")}</h2>

{#if error}<p class="bad" role="alert">{error}</p>{/if}
{#if done}
  <p class="ok" role="status">
    {done.what === "saved"
      ? t(`Provider ${done.name} saved`, `Provider ${done.name} tersimpan`)
      : done.what === "deleted"
        ? t(`Provider ${done.name} deleted`, `Provider ${done.name} dihapus`)
        : t(`Stored key of ${done.name} deleted`, `Key ${done.name} yang tersimpan dihapus`)}
  </p>
{/if}

{#if store.providers.length}
  <ul class="entries">
    {#each store.providers as p (p.id)}
      <li>
        <div class="info">
          <div>
            {p.name}
            <span class="muted">{" "}{apiLabel(p.api)}</span>
          </div>
          <div class="hint">{p.base_url}</div>
          <div>
            {#if p.in_env}<span class="tag"><Dot tone="ok" /> environment</span> <code>{p.key_var}</code>{/if}
            {#if p.stored}<span class="tag"><Dot tone="ok" /> {t("key saved", "key tersimpan")}</span>{/if}
            {#if !p.in_env && !p.stored}
              {#if p.local}
                <span class="muted"><Dot tone="muted" /> {t("no key (not needed on this computer)", "tanpa key (tidak perlu di komputer ini)")}</span>
              {:else}
                <span class="warn"><Dot tone="warn" /> {t("no key yet", "belum ada key")}</span>
                {#if !keyStore}<code>{p.key_var}</code>{/if}
              {/if}
            {/if}
          </div>
          {#if p.teams.length}<div class="muted">{t("Used by teams", "Dipakai Tim")}: {p.teams.join(", ")}</div>{/if}
        </div>
        <div class="buttons">
          <Button id="provider-edit-{p.id}" small disabled={busy} aria-label={t(`Edit ${p.name}`, `Ubah ${p.name}`)} onclick={() => show(p)}>{t("Edit", "Ubah")}</Button>
          {#if p.stored}
            <Button variant="danger" small disabled={busy} aria-label={t(`Delete key of ${p.name}`, `Hapus key ${p.name}`)} onclick={() => removeKey(p)}>{#if running === `key-${p.id}`}<Spinner />{/if}{t("Delete key", "Hapus key")}</Button>
          {/if}
          <Button variant="danger" small disabled={busy} aria-label={t(`Delete ${p.name}`, `Hapus ${p.name}`)} onclick={() => remove(p)}>{#if running === `delete-${p.id}`}<Spinner />{/if}{t("Delete", "Hapus")}</Button>
        </div>
      </li>
    {/each}
  </ul>
{/if}

{#if !open}
  <Button id="provider-add" onclick={() => show(null)}>+ {t("Add a provider", "Tambah provider")}</Button>
{:else}
  <form onsubmit={save} aria-label={editing ? t(`Edit ${editing.name}`, `Ubah ${editing.name}`) : t("New provider", "Provider baru")}>
    <Label for="provider-name">{t("Name", "Nama")}</Label>
    <Input id="provider-name" maxlength="40" required autocomplete="off" bind:value={name} />

    <Label for="provider-api">{t("API format", "Format API")}</Label>
    <Select
      id="provider-api"
      describedby="provider-api-hint"
      label={t("API format", "Format API")}
      value={format}
      options={PROVIDER_APIS.map((a) => ({ value: a.id, label: a.label }))}
      onchange={(v) => (format = v)}
    />
    <span class="muted hint" id="provider-api-hint">{chosen.hint}</span>

    <Label for="provider-url">{t("Address (base URL)", "Alamat (base URL)")}</Label>
    <Input id="provider-url" class="mono" required autocomplete="off" spellcheck="false" aria-describedby="provider-url-hint" placeholder={chosen.example} bind:value={baseUrl} />
    <span class="muted hint" id="provider-url-hint">
      {t("https only, except for a server on this computer. For example", "Hanya https, kecuali server di komputer ini. Misalnya")} <code>{chosen.example}</code>
    </span>

    {#if keyStore}
      <Label for="provider-key">API key</Label>
      <Input
        id="provider-key"
        type="password"
        autocomplete="off"
        aria-describedby={moved ? "provider-key-hint provider-moved-hint" : "provider-key-hint"}
        placeholder={editing?.stored && !moved ? t("Leave empty to keep the stored key", "Kosongkan untuk tetap memakai key tersimpan") : ""}
        bind:value={key}
      />
      <span class="muted hint" id="provider-key-hint">
        {t("At least 8 characters. Not needed for a server on this computer.", "Minimal 8 karakter. Tidak perlu untuk server di komputer ini.")}
        {#if editing?.stored && !moved}{" "}{t("Leave empty to keep the stored key.","Kosongkan untuk tetap memakai key tersimpan.")}{/if}
      </span>
    {:else}
      <p class="muted hint">
        {#if editing}
          {t("On this system, set the key in the environment variable", "Di sistem ini, isi key lewat variabel environment")} <code>{editing.key_var}</code>
        {:else}
          {t(
            "On this system Mandor does not store keys. For an address that is not on this computer, saving tells you which environment variable to set.",
            "Di sistem ini Mandor tidak menyimpan key. Untuk alamat di luar komputer ini, saat disimpan akan disebut variabel environment yang harus diisi.",
          )}
        {/if}
      </p>
    {/if}
    {#if moved && editing}
      <span class="warn hint" id="provider-moved-hint">
        {editing.in_env
          ? t(
              `The key comes from the environment variable ${editing.key_var}, so the address cannot move to another server while it is set.`,
              `Key berasal dari variabel environment ${editing.key_var}, jadi alamat tidak bisa dipindah ke server lain selama variabel itu diisi.`,
            )
          : t(
              "This is another server than the saved one: enter the key again.",
              "Ini server yang berbeda dari yang tersimpan: isi key lagi.",
            )}
      </span>
    {/if}

    <div class="actions">
      <Button type="submit" variant="primary" disabled={busy || !name.trim() || !baseUrl.trim()}>
        {#if running === "save"}<Spinner />{/if}{running === "save" ? t("Saving…", "Menyimpan…") : t("Save provider", "Simpan provider")}
      </Button>
      <Button disabled={busy} onclick={close}>{t("Go back", "Kembali")}</Button>
    </div>
  </form>
{/if}

<p class="hint about">
  {t(
    "Your own address, for example a company gateway or a local server. The key goes to this address only. Add only providers you trust: they see what your helpers read.",
    "Alamat milikmu sendiri, misalnya gateway kantor atau server lokal. Key hanya dikirim ke alamat ini. Tambahkan hanya provider yang kamu percaya: provider melihat apa yang dibaca agen pembantumu.",
  )}
</p>

<style>
  form { --field: var(--bg); padding: 10px 14px 14px; background: var(--panel); border-radius: var(--radius); display: flex; flex-direction: column; align-items: flex-start; gap: 4px; }
  form :global(input) { align-self: stretch; min-width: 0; }
  form :global(label) { margin-top: 8px; }
  .hint { font-size: 12px; margin: 0; overflow-wrap: anywhere; }
  .about { margin: 8px 14px 0; }
  .actions { display: flex; flex-wrap: wrap; gap: 8px; margin-top: 10px; }
</style>
