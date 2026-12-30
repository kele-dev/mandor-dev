import { getCurrentWindow } from "@tauri-apps/api/window";
import { mount } from "svelte";
// First: the texts read the language from here.
import "./lib/i18n.svelte";
import "./app.css";

const target = document.getElementById("app");
if (!target) throw new Error("missing #app");

// The box for a quick task (quick.rs) is a window of its own, and has nothing of the app but its styles.
const { default: Page } = getCurrentWindow().label === "quick" ? await import("./lib/Quick.svelte") : await import("./App.svelte");

export default mount(Page, { target });
