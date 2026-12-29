<script lang="ts">
  // The whole address, before anything opens. Mounted once, in App.
  import { onDestroy } from "svelte";
  import { address, showAddress } from "../address.svelte";
  import { api, errorText } from "../api";
  import { t } from "../i18n";
  import Button from "./Button.svelte";
  import Dialog from "./Dialog.svelte";
  import IconButton from "./IconButton.svelte";

  const href = $derived(address());
  /** What the last press came to. */
  let copied = $state(false);
  let error = $state<string | null>(null);
  /** The second click of a double click on the address does not count here. */
  let ready = $state(false);
  let timer: ReturnType<typeof setTimeout> | undefined;
  $effect(() => {
    void href;
    copied = ready = false;
    error = null;
    clearTimeout(timer);
    timer = setTimeout(() => (ready = true), 500);
  });
  onDestroy(() => clearTimeout(timer));

  const host = $derived(href ? new URL(href).host : "");
  const close = () => showAddress(null);

  async function copy() {
    error = null;
    try {
      await navigator.clipboard.writeText(href!);
      copied = true;
    } catch (e) {
      error = errorText(e);
    }
  }
  async function open() {
    if (!ready || !href) return;
    error = null;
    try {
      await api.openAddress(href);
      close();
    } catch (e) {
      error = errorText(e);
    }
  }
</script>

{#if href}
  {const at = $derived(href.indexOf(host))}
  <Dialog title={t("Web address", "Alamat web")} width="min(480px, calc(100vw - 48px))" onclose={close}>
    {#snippet action()}<IconButton icon="close" label={t("Close (Esc)", "Tutup (Esc)")} onclick={close} />{/snippet}
    <!-- The name of the site is what one reads first. -->
    <p class="ui-address">{href.slice(0, at)}<strong>{host}</strong>{href.slice(at + host.length)}</p>
    {#if error}<p class="bad" role="alert">{error}</p>{/if}
    <div class="ui-actions">
      <Button data-autofocus onclick={copy}>{copied ? t("Copied", "Tersalin") : t("Copy", "Salin")}</Button>
      <Button variant="primary" onclick={open}>{t("Open in the browser", "Buka di browser")}</Button>
    </div>
  </Dialog>
{/if}
