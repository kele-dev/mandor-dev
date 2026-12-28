<script lang="ts">
  import type { Tone } from "../tasks";

  let { tone }: { tone: Tone } = $props();
</script>

<!-- A word always stands beside it: the color says nothing on its own. -->
<span class={["dot", tone]} aria-hidden="true"></span>

<style>
  .dot { display: inline-block; flex: none; width: 8px; height: 8px; border-radius: 50%; vertical-align: middle; }
  .dot.work, .dot.ok { background: var(--ok); }
  .dot.warn { background: var(--warn); }
  .dot.bad { background: var(--bad); }
  .dot.muted { background: var(--muted); }
  /* The ring marks what runs now. Only its opacity changes, so the compositor does the work. */
  .dot.work { position: relative; }
  .dot.work::after {
    content: "";
    position: absolute;
    inset: -2px;
    border: 2px solid color-mix(in srgb, var(--ok) 30%, transparent);
    border-radius: 50%;
    animation: breathe 2s ease-in-out infinite;
  }
  @keyframes breathe { 50% { opacity: 0.35; } }
</style>
