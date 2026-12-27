// Mandor's connector for omp: reports the end of each turn of the task.
import { spawnSync } from "node:child_process";

const textOf = (message) =>
  typeof message.content === "string"
    ? message.content
    : message.content
        .filter((part) => part.type === "text")
        .map((part) => part.text)
        .join("");

export default function (pi) {
  pi.on("session_stop", async (event) => {
    try {
      const last = event.messages.findLast(
        (message) => message.role === "user" || message.role === "assistant",
      );
      if (last?.role !== "assistant" || last.stopReason === "error" || last.stopReason === "aborted") {
        return;
      }
      const users = event.messages.filter((message) => message.role === "user");
      const turn = {
        thread: event.session_id,
        turn: String(event.turn_id ?? ""),
        message: textOf(last),
        // Cut, so that a large paste does not make the event too long; never inside a character.
        inputs: [users[0], users.at(-1)]
          .filter(Boolean)
          .map((message) => textOf(message).slice(0, 40000).replace(/[\uD800-\uDBFF]$/, "")),
      };
      spawnSync(
        process.env.MANDOR_TERMINAL,
        ["turn-ended", "--json", "--file", process.env.MANDOR_TURN_FILE],
        { input: JSON.stringify(turn), windowsHide: true, timeout: 10000 },
      );
    } catch {
      // The user's session never fails because of Mandor.
    }
  });
}
