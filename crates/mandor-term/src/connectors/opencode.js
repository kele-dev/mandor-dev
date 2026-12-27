// Mandor's connector for OpenCode: reports the end of each turn of the task.
import { spawnSync } from "node:child_process";

const textOf = (message) =>
  message.parts
    .filter((part) => part.type === "text")
    .map((part) => part.text)
    .join("");

export const Mandor = async ({ client }) => ({
  event: async ({ event }) => {
    try {
      if (event.type !== "session.idle") return;
      const id = event.properties.sessionID;
      // A subagent's session has a parent; its end is not the end of the task's turn.
      const session = await client.session.get({ path: { id } });
      if (session.data.parentID) return;
      const { data } = await client.session.messages({ path: { id } });
      const last = data.at(-1);
      // A summary is what /compact wrote, not an answer.
      if (last?.info.role !== "assistant" || last.info.error || last.info.summary) return;
      const users = data.filter((message) => message.info.role === "user");
      const turn = {
        thread: id,
        turn: last.info.id,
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
  },
});
