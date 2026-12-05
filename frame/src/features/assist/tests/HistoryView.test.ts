import { expect, test } from "vitest";
import { render } from "svelte/server";
import HistoryView from "../components/HistoryView.svelte";
import type { AssistSession } from "../lib/assist-session.svelte";

const session = (past: unknown[]) =>
  ({ past, conversation: { id: "current" }, space: "space-1" }) as unknown as AssistSession;

test.each([{ past: [] }, { past: [{ id: "past", title: "Past conversation", updated_ms: 0 }] }])(
  "history discloses retention before the kept conversations",
  ({ past }) => {
    const { body } = render(HistoryView, { props: { session: session(past), onback: () => {} } });
    expect(body).toContain("Zephium keeps your 200 most recent conversations.");
    if (past.length)
      expect(body.indexOf("Zephium keeps")).toBeLessThan(body.indexOf("Past conversation"));
  },
);

test("each row names its model, and pinned conversations come first", () => {
  const { body } = render(HistoryView, {
    props: {
      session: session([
        { id: "a", title: "Older plain", updated_ms: 1, app: "claude_code", model: "sonnet" },
        {
          id: "b",
          title: "Pinned one",
          updated_ms: 0,
          app: "open_ai",
          model: "gpt-x",
          pinned: true,
        },
        { id: "c", title: "No app known", updated_ms: 0, app: "made_up", model: "" },
      ]),
      onback: () => {},
    },
  });
  expect(body.indexOf("Pinned one")).toBeLessThan(body.indexOf("Older plain"));
  expect(body).toContain("sonnet");
  expect(body).toContain("gpt-x");
  expect(body).toContain("Unpin chat");
  expect(body).toContain("Pin chat");
  expect(body).toContain("Search chats");
  expect(body).toContain("New conversation");
});

test("a saved conversation from before app and model were kept still lists", () => {
  const { body } = render(HistoryView, {
    props: { session: session([{ id: "x", title: "", updated_ms: 0 }]), onback: () => {} },
  });
  expect(body).toContain("Untitled conversation");
  expect(body).toContain("Rename chat");
});
