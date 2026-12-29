// The one web address that is being looked at before it opens. A click on an address only comes here:
// ui/OpenAddress.svelte shows all of it, and its second button is the only way to the browser.
let shown = $state<string | null>(null);

export const address = () => shown;
export function showAddress(href: string | null): void {
  shown = href;
}
