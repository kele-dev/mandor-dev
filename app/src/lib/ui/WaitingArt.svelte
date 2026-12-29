<script lang="ts" module>
  /** What the picture shows: a lens over lines, a signal, checks, a plan that branches, shapes. */
  export type Art = "lens" | "signal" | "checks" | "plan" | "shapes";
</script>

<script lang="ts">
  // The small picture of an agent that waits, in the lines of ui/Thinking. Each has a rhythm of its
  // own and rests most of the time, so that panels beside each other do not move in step.
  let { art, still = false }: { art: Art; still?: boolean } = $props();
</script>

<svg class={["art", { still }]} width="64" height="40" viewBox="0 0 64 40" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
  {#if art === "lens"}
    <path class="faint" d="M10 9h34M10 17h40M10 25h28M10 33h36" />
    <g class="lens"><circle class="glass" cx="18" cy="14" r="7" /><path d="M23.2 19.2l5 5" /></g>
  {:else if art === "signal"}
    <circle cx="32" cy="20" r="2.5" fill="currentColor" stroke="none" />
    <path class="wave w1" d="M25 13a10 10 0 0 0 0 14M39 13a10 10 0 0 1 0 14" />
    <path class="wave w2" d="M19 8a17 17 0 0 0 0 24M45 8a17 17 0 0 1 0 24" />
  {:else if art === "checks"}
    <path class="faint" d="M26 9h24M26 20h18M26 31h22" />
    <path class="tick t1" pathLength="1" d="M12 9l2.8 2.8 5-5.6" />
    <path class="tick t2" pathLength="1" d="M12 20l2.8 2.8 5-5.6" />
    <path class="tick t3" pathLength="1" d="M12 31l2.8 2.8 5-5.6" />
  {:else if art === "plan"}
    <path class="way" pathLength="1" d="M15 20h8c5 0 5-11 10-11h10M23 20c5 0 5 11 10 11h10" />
    <circle cx="11" cy="20" r="3.5" />
    <circle class="end e1" cx="47" cy="9" r="3.5" />
    <circle class="end e2" cx="47" cy="31" r="3.5" />
  {:else}
    <rect class="shape s1" x="10" y="13" width="14" height="14" rx="3" />
    <circle class="shape s2" cx="32" cy="20" r="7" />
    <path class="shape s3" d="M47 13l8 14H39z" />
  {/if}
</svg>

<style>
  .art { flex: none; display: block; color: var(--muted); }
  .faint { opacity: 0.4; }
  .glass { fill: var(--ground); }
  .lens { animation: look 7s ease-in-out infinite; }
  @keyframes look { 0%, 12%, 100% { transform: none; } 30%, 42% { transform: translate(18px, 3px); } 60%, 75% { transform: translate(8px, 14px); } }
  .wave { animation: wave 4.6s ease-in-out infinite; }
  .w2 { animation-delay: 0.45s; }
  @keyframes wave { 0%, 55%, 100% { opacity: 0.25; } 18% { opacity: 1; } }
  .tick { stroke-dasharray: 1; animation: tick 6.2s ease-out infinite; }
  .t2 { animation-delay: 0.7s; }
  .t3 { animation-delay: 1.4s; }
  @keyframes tick { 0% { stroke-dashoffset: 1; opacity: 0; } 1% { opacity: 1; } 8%, 72% { stroke-dashoffset: 0; opacity: 1; } 80%, 100% { stroke-dashoffset: 0; opacity: 0; } }
  .way { stroke-dasharray: 1; animation: way 6.8s ease-in-out infinite; }
  @keyframes way { 0% { stroke-dashoffset: 1; } 28%, 85% { stroke-dashoffset: 0; opacity: 1; } 95%, 100% { stroke-dashoffset: 0; opacity: 0; } }
  .end { animation: end 6.8s ease-in-out infinite; }
  @keyframes end { 0%, 14% { opacity: 0.2; } 28%, 85% { opacity: 1; } 95%, 100% { opacity: 0.2; } }
  .shape { transform-box: fill-box; transform-origin: center; animation: lift 5.4s ease-in-out infinite; }
  .s2 { animation-delay: 0.35s; }
  .s3 { animation-delay: 0.7s; }
  @keyframes lift { 0%, 30%, 100% { transform: none; } 10% { transform: translateY(-5px); } 20% { transform: translateY(1px); } }
  /* Paused by the user: the whole picture, at rest. */
  .still * { animation: none; }
</style>
