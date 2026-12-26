// The only @pierre/theming themes the diff viewer uses. vite.config.ts points the
// library's theme catalog here so the window ships two themes instead of all of them.
const LOADERS: Record<string, () => Promise<unknown>> = {
  "pierre-dark": () => import("@pierre/theme/pierre-dark"),
  "pierre-light": () => import("@pierre/theme/pierre-light"),
};

export const themes = {
  getTheme(name: string) {
    const load = LOADERS[name];
    return load ? { name, load } : undefined;
  },
};
