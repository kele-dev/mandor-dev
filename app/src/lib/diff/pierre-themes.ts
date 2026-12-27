// The only @pierre/theming themes the diff viewer uses. vite.config.ts points the
// library's theme catalog here so the window ships two themes instead of all of them.

// These colors of the theme are too dark on a changed line of a diff (2:1 to 4.2:1).
const LIGHTER: Record<string, string> = { "#636363": "#a3a3a3", "#737373": "#a3a3a3", "#9d6afb": "#b08cfc", "#d568ea": "#dc7fee" };

const LOADERS: Record<string, () => Promise<unknown>> = {
  "pierre-dark": async () => {
    const theme = (await import("@pierre/theme/pierre-dark")).default;
    // Only "#..." strings: a word such as "constructor" would find what every object inherits.
    return JSON.parse(JSON.stringify(theme), (_, v) => (typeof v === "string" && v.startsWith("#") ? (LIGHTER[v] ?? v) : v));
  },
  "pierre-light": () => import("@pierre/theme/pierre-light"),
};

export const themes = {
  getTheme(name: string) {
    const load = LOADERS[name];
    return load ? { name, load } : undefined;
  },
};
