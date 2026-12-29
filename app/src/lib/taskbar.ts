// How many tasks wait for the user, on Mandor's icon in the taskbar of Windows: the number of the bottom line,
// for when another window is in front. It does not blink and goes when nothing waits.
import { Image } from "@tauri-apps/api/image";
import { getCurrentWindow } from "@tauri-apps/api/window";

/** What fits in 16 px. */
export const badgeText = (n: number) => (n > 9 ? "9+" : String(n));

/** The round picture with the number. Windows shows it at 16 px times the scale of the screen. */
export function drawBadge(n: number, scale: number): ImageData | null {
  const size = Math.round(16 * scale);
  const g = new OffscreenCanvas(size, size).getContext("2d");
  if (!g) return null;
  const css = getComputedStyle(document.documentElement);
  g.fillStyle = css.getPropertyValue("--warn");
  g.beginPath();
  g.arc(size / 2, size / 2, size / 2, 0, 2 * Math.PI);
  g.fill();
  const text = badgeText(n);
  g.fillStyle = css.getPropertyValue("--bg");
  g.font = `700 ${size * (text.length > 1 ? 0.62 : 0.78)}px ${getComputedStyle(document.body).fontFamily}`;
  g.textAlign = "center";
  const at = g.measureText(text);
  g.fillText(text, size / 2, (size + at.actualBoundingBoxAscent - at.actualBoundingBoxDescent) / 2);
  return g.getImageData(0, 0, size, size);
}

let turn = 0;
/** Only Windows has such pictures; elsewhere nothing happens. */
export async function showOnTaskbar(n: number): Promise<void> {
  const mine = ++turn;
  try {
    const app = getCurrentWindow();
    const drawn = n > 0 ? drawBadge(n, await app.scaleFactor()) : null;
    const icon = drawn ? await Image.new(new Uint8Array(drawn.data.buffer), drawn.width, drawn.height) : undefined;
    // A newer number is on its way.
    if (mine === turn) await app.setOverlayIcon(icon);
    await icon?.close();
  } catch {
    // Nothing on the taskbar is no reason to disturb.
  }
}

/** Tells when the window comes to the front and when it leaves it. */
export const onFront = async (told: (front: boolean) => void): Promise<() => void> => getCurrentWindow().onFocusChanged((e) => told(e.payload));
