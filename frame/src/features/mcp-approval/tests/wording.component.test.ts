import { expect, test } from "vitest";
import { applyLanguage } from "$shared/lib/locale.svelte";
import { actionInTitle, actionText, rowName, rowValue } from "../lib/wording";

const catalogs = import.meta.glob<Record<string, unknown>>("../../../../messages/*.json", {
  eager: true,
  import: "default",
});

test("each known word has a message in every language", () => {
  const all = Object.values(catalogs);
  expect(all).toHaveLength(13);
  const keys = (catalog: Record<string, unknown>) =>
    Object.keys(catalog).filter((key) => key.startsWith("mcp_approval_word_"));
  const known = keys(catalogs["../../../../messages/en.json"]!);
  expect(known).toHaveLength(26);
  for (const catalog of all) expect(keys(catalog)).toEqual(known);
});

test("known words are said in the person's language", async () => {
  // The way the window itself changes its language: the catalog loads first.
  await applyLanguage("de");
  try {
    expect(actionText("Send this email")).toBe("Diese E-Mail senden");
    expect(actionInTitle("Send this email")).toBe("diese E-Mail senden");
    expect(rowName("Subject")).toBe("Betreff");
    expect(rowValue("Response", "Decline")).toBe("Absagen");
  } finally {
    await applyLanguage("en");
  }
});

test("an unknown text is shown unchanged", () => {
  expect(actionText("Place order")).toBe("Place order");
  expect(rowName("Tab")).toBe("Tab");
  expect(rowValue("Action", "Accept")).toBe("Accept");
  expect(rowValue("Reason", "Something else")).toBe("Something else");
});
