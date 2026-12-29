// The pictures that go along with a message.
import type { Dropped } from "./api";
import { t } from "./i18n.ts";

/** The CLIs whose own documentation has a way to give them a picture; `takes_images` in Rust decides. */
const TAKES = ["claude", "codex", "opencode"];
export const takesImages = (cli: string) => TAKES.includes(cli);

export const MAX_IMAGES = 8;

/** The content policy lets the window show pictures only from itself and from `data:`. */
export function dataUrl(bytes: BlobPart, type = "image/png"): Promise<string> {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => resolve(reader.result as string);
    reader.onerror = () => reject(reader.error);
    reader.readAsDataURL(new Blob([bytes], { type }));
  });
}

/** Why a dropped file does not go along, in one sentence. */
export function whyNot({ name, why }: Dropped): string {
  switch (why) {
    case "ignored":
      return t(
        `${name} stays out: git ignores it or does not know it. That keeps files like .env private.`,
        `${name} tidak ikut: git mengabaikannya atau tidak mengenalnya. Dengan begitu file seperti .env tetap rahasia.`,
      );
    case "outside":
      return t(
        `${name} is outside this project. From there only PNG, JPEG, GIF and WebP pictures of at most 5 MB can go along.`,
        `${name} ada di luar proyek ini. Dari sana hanya gambar PNG, JPEG, GIF, dan WebP paling besar 5 MB yang bisa ikut.`,
      );
    case "secret":
      return t(`${name} stays out: files with this name usually hold keys or passwords.`, `${name} tidak ikut: file dengan nama ini biasanya berisi kunci atau kata sandi.`);
    case "name":
      return t(`Mandor cannot limit a task to ${name}: its name has a special character.`, `Mandor tidak bisa membatasi tugas ke ${name}: namanya punya karakter khusus.`);
    default:
      return t(`${name} cannot be opened.`, `${name} tidak bisa dibuka.`);
  }
}
