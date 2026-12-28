<script lang="ts">
  import { Progress } from "bits-ui";

  /** 0 to 100, null while the size is unknown. */
  let { value, label }: { value: number | null; label: string } = $props();
</script>

<Progress.Root {value} max={100} aria-label={label}>
  {#snippet child({ props })}
    <div {...props} class={["progress", { unknown: value === null }]}>
      <div class="fill" style:transform={value === null ? undefined : `translateX(${value - 100}%)`}></div>
    </div>
  {/snippet}
</Progress.Root>

<style>
  .progress { height: 6px; overflow: hidden; background: var(--panel-2); border-radius: 3px; }
  .fill { height: 100%; background: var(--accent); border-radius: inherit; transition: transform 150ms ease-out; }
  .unknown .fill { width: 30%; animation: travel 1.4s linear infinite; }
  @keyframes travel {
    from { transform: translateX(-100%); }
    to { transform: translateX(334%); }
  }
  @media (prefers-reduced-motion: reduce) {
    .unknown .fill { width: 100%; opacity: 0.3; animation: none; }
  }
</style>
