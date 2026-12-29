<script lang="ts">
  // A web address in a text. It is no real link: neither a click nor a middle click or a drag may open it.
  // A press shows the whole address first (ui/OpenAddress).
  import type { Snippet } from "svelte";
  import { showAddress } from "../address.svelte";
  import { t } from "../i18n";
  import { tip } from "./tip";

  let { href, children }: { href: string; children: Snippet } = $props();

  function press(e: MouseEvent) {
    // Text that is being selected is not a click.
    if (getSelection()?.toString()) return;
    e.stopPropagation();
    showAddress(href);
  }
  function key(e: KeyboardEvent) {
    if (e.key !== "Enter" && e.key !== " ") return;
    e.preventDefault();
    showAddress(href);
  }
</script>

<!-- Not a button element: that is one box, and an address breaks over lines like the words round it. -->
<span class="ui-web" role="button" tabindex="0" aria-haspopup="dialog" onclick={press} onkeydown={key} {@attach tip(t(`Web address: ${href}`, `Alamat web: ${href}`))}>{@render children()}</span>
