import { commands, type FreeCopyV1 } from "$shared/ipc/bindings";

/** How a search for a free copy ended, as far as the line has to say it. */
export type FreeCopyOutcome = FreeCopyV1["kind"];

/**
 * Asks for a free copy of the article in `tab` and opens a found one in a new
 * tab. Call it only for the person's click: the article number leaves the
 * machine. Resolves null, and opens nothing, when `stillThere` says the person
 * has moved on since.
 */
export async function findFreeCopy(
  tab: string,
  stillThere: () => boolean,
): Promise<FreeCopyOutcome | null> {
  try {
    const answer = await commands.freeCopyFind(tab);
    if (!stillThere()) return null;
    if (answer.kind !== "found") return answer.kind;
    const opened = await commands.browserOpenUrl(answer.url, true);
    return opened.accepted ? "found" : "failed";
  } catch {
    return stillThere() ? "failed" : null;
  }
}
