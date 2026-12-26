// The only @pierre/highlights themes the diff viewer uses. vite.config.ts points the
// library's theme loader here, so the window ships these two instead of all ~75 themes.
export const themes: Record<string, () => Promise<{ default: unknown }>> = {
  "pierre-dark": () => import("@pierre/highlights/themes/pierre-dark"),
  "pierre-light": () => import("@pierre/highlights/themes/pierre-light"),
};
