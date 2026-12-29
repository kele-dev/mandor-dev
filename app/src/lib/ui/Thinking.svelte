<!-- An agent that thinks: Mandor's own small brain, whose folds light up in turn. A word always stands
     beside it. While the agent reads, edits or runs something, the icon of that step takes its place. -->
<svg class="thinking" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
  {#each [false, true] as right (right)}
    <g transform={right ? "matrix(-1 0 0 1 24 0)" : undefined}>
      <path d="M12 6.2C12 4.4 10.7 3 9 3S6.1 4.2 6 5.7C4.4 6 3.3 7.3 3.3 8.9c0 .7.2 1.3.5 1.8C2.7 11.4 2 12.6 2 14c0 1.8 1.2 3.3 2.9 3.8C5.2 19.6 6.7 21 8.6 21 10.5 21 12 19.5 12 17.6z" />
      <path class={right ? "fold b" : "fold a"} d="M7 9.2c1.7-.4 3 .3 3.2 1.9" />
      <path class={right ? "fold d" : "fold c"} d="M6 14.8c1.3-1 2.8-.8 3.8.3" />
    </g>
  {/each}
</svg>

<style>
  .thinking { flex: none; display: block; color: var(--text); animation: appear 150ms ease-out 150ms backwards; }
  .fold { animation: light 2.4s ease-in-out infinite; }
  .b { animation-delay: -0.6s; }
  .c { animation-delay: -1.8s; }
  .d { animation-delay: -1.2s; }
  @keyframes light { 0%, 55%, 100% { opacity: 0.15; } 25% { opacity: 1; } }
  @keyframes appear { from { opacity: 0; } }
</style>
