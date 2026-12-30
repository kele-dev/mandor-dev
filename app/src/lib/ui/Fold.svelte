<script lang="ts">
  // Shows and hides what stands under its heading. The heading is a line of words (`title`), or a
  // button the page has already, which takes the trigger's props (`row`).
  import { Collapsible } from "bits-ui";
  import type { Snippet } from "svelte";
  import type { HTMLAttributes, HTMLButtonAttributes } from "svelte/elements";

  let { open = $bindable(false), title, row, above = false, disabled = false, controls, class: extra, ref = $bindable(null), children, ...rest }:
    Omit<HTMLAttributes<HTMLDivElement>, "title"> & {
      open?: boolean;
      title?: string | Snippet;
      row?: Snippet<[HTMLButtonAttributes]>;
      /** With a `row`: the content opens above it, as in "12 more lines". */
      above?: boolean;
      disabled?: boolean;
      /** Explicit target element IDs when `row` controls siblings instead of nested content. */
      controls?: string;
      /** The box round both; there is none with a `row`. */
      ref?: HTMLElement | null;
      children?: Snippet;
    } = $props();
</script>

{#snippet content()}
  <Collapsible.Content class="ui-fold-content">
    {#snippet child({ props })}
      <!-- Closed, it is not in the page. -->
      {#if !props.hidden}<div {...props}>{@render children?.()}</div>{/if}
    {/snippet}
  </Collapsible.Content>
{/snippet}

{#if row}
  <Collapsible.Root bind:open {disabled}>
    {#snippet child()}
      {#if above && !controls}{@render content()}{/if}
      <Collapsible.Trigger>
        {#snippet child({ props })}{@render row(controls ? { ...props, "aria-controls": controls } : props)}{/snippet}
      </Collapsible.Trigger>
      {#if !above && !controls}{@render content()}{/if}
    {/snippet}
  </Collapsible.Root>
{:else}
  <Collapsible.Root {...(rest as object)} class={["ui-fold", extra]} bind:ref bind:open {disabled}>
    <Collapsible.Trigger class="ui-fold-title">
      {#if typeof title === "string"}{title}{:else}{@render title?.()}{/if}
    </Collapsible.Trigger>
    <!-- Closed, it stays in the page: a search in the page (Ctrl+F) finds it and opens it. -->
    <Collapsible.Content class="ui-fold-content" hiddenUntilFound>{@render children?.()}</Collapsible.Content>
  </Collapsible.Root>
{/if}
