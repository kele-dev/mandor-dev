<script lang="ts" module>
  // Mandor's own small line icons (24x24 grid, drawn with the current text color).
  const PATHS = {
    plus: "M12 5v14M5 12h14",
    search: "M11 4a7 7 0 1 0 0 14a7 7 0 1 0 0-14M20 20l-4-4",
    folder: "M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z",
    chevronRight: "M9 6l6 6l-6 6",
    chevronDown: "M6 9l6 6l6-6",
    sidebar: "M4 5h16v14H4zM9 5v14",
    panel: "M4 5h16v14H4zM15 5v14",
    close: "M6 6l12 12M18 6L6 18",
    check: "M5 12.5l4.5 4.5L19 7.5",
    team: "M9 11a3 3 0 1 0 0-6a3 3 0 1 0 0 6M3 19c0-3 3-5 6-5s6 2 6 5M16 5a3 3 0 0 1 0 6M18 14c2 1 3 3 3 5",
    workers: "M5 6h14v9H5zM8 19h8M12 15v4",
    settings: "M12 9a3 3 0 1 0 0 6a3 3 0 1 0 0-6M12 3v3M12 18v3M3 12h3M18 12h3M5.6 5.6l2.1 2.1M16.3 16.3l2.1 2.1M5.6 18.4l2.1-2.1M16.3 7.7l2.1-2.1",
    usage: "M4 20h16M7 20v-7M12 20V5M17 20V10",
    info: "M12 3a9 9 0 1 0 0 18a9 9 0 1 0 0-18M12 11v5M12 7.5v.01",
    diff: "M7 4v10M4 9h6M14 20h6M17 4v6a4 4 0 0 1-4 4h-1",
    file: "M6 3h8l4 4v14H6zM14 3v4h4",
    copy: "M9 8h9a1 1 0 0 1 1 1v11a1 1 0 0 1-1 1H9a1 1 0 0 1-1-1V9a1 1 0 0 1 1-1M5 16V4a1 1 0 0 1 1-1h9",
    edit: "M4 20l1-4L16 5l3 3L8 19zM14 7l3 3",
    run: "M5 7l5 5l-5 5M12 18h7",
    web: "M12 3a9 9 0 1 0 0 18a9 9 0 1 0 0-18M3 12h18M12 3c3 2.5 4 5.5 4 9s-1 6.5-4 9c-3-2.5-4-5.5-4-9s1-6.5 4-9",
    tool: "M5 5h6v6H5zM13 13h6v6h-6zM8 11v5h5M16 13V8h-5",
    message: "M4 5h16v11H11l-4 4v-4H4z",
    thought: "M9 18h6M10 21h4M8.5 15c-2-1.5-3-3.5-3-5.5a6.5 6.5 0 0 1 13 0c0 2-1 4-3 5.5z",
    permission: "M7 11h10v9H7zM9 11V8a3 3 0 0 1 6 0v3",
    retry: "M19 12a7 7 0 1 1-2-5M17 3v4h-4",
    down: "M12 5v14M6 13l6 6l6-6",
    up: "M12 19V5M6 11l6-6l6 6",
    send: "M12 19V5M6 11l6-6l6 6",
    cost: "M12 4a8 8 0 1 0 0 16a8 8 0 1 0 0-16M14.5 9.5c-.4-.9-1.4-1.4-2.5-1.4c-1.5 0-2.5.7-2.5 1.9c0 2.7 5 1.3 5 4c0 1.2-1 1.9-2.5 1.9c-1.1 0-2.1-.5-2.5-1.4M12 6.8v1.3M12 15.9v1.3",
    verify: "M12 3l7 3v5c0 5-3 8-7 10c-4-2-7-5-7-10V6zM9 12l2 2l4-4",
    more: "M6 12h.01M12 12h.01M18 12h.01",
    pause: "M9 6v12M15 6v12",
    start: "M8 5l11 7l-11 7z",
    branch: "M7 9.5v5M7 4.5a2.5 2.5 0 1 0 0 5a2.5 2.5 0 1 0 0-5M7 14.5a2.5 2.5 0 1 0 0 5a2.5 2.5 0 1 0 0-5M17 4.5a2.5 2.5 0 1 0 0 5a2.5 2.5 0 1 0 0-5M17 9.5c0 3-3 4-7.8 6.3",
    error: "M12 3a9 9 0 1 0 0 18a9 9 0 1 0 0-18M12 7.5v5.5M12 16.5v.01",
  } as const;
  export type IconName = keyof typeof PATHS;
</script>

<script lang="ts">
  let { name, size = 16, label }: { name: IconName; size?: number; label?: string } = $props();
</script>

<svg
  class="icon"
  width={size}
  height={size}
  viewBox="0 0 24 24"
  fill="none"
  stroke="currentColor"
  stroke-width="1.8"
  stroke-linecap="round"
  stroke-linejoin="round"
  aria-hidden={label ? undefined : "true"}
  role={label ? "img" : undefined}
  aria-label={label}
>
  <path d={PATHS[name]} />
</svg>

<style>
  .icon { flex: none; display: block; }
</style>
