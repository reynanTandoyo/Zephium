import { beforeEach, expect, test, vi } from "vitest";
import { page } from "vitest/browser";
import { render } from "vitest-browser-svelte";
import "$styles/global.css";
import type {
  PageAssistChatsV1,
  PageAssistStatusV1,
  WorkModelReasoning,
  WorkModelRole,
  WorkModelsV1,
} from "$shared/ipc/bindings";
import { PROFILE, models } from "$shared/testing/work-models";
import PanelStage from "./PanelStage.svelte";
import { setTabs, tab } from "./tabs-stub.svelte";
import { SPACE, TAB, chats, resetSeq, status } from "./fixtures";

const native = vi.hoisted(() => ({
  status: null as PageAssistStatusV1 | null,
  chats: null as PageAssistChatsV1 | null,
  view: null as WorkModelsV1 | null,
  choose: vi.fn(),
  effort: vi.fn(),
}));

vi.mock("$domain/tabs", async () => ({ tabs: (await import("./tabs-stub.svelte")).tabs }));
vi.mock("$domain/surface", () => ({
  surface: { open: vi.fn(async () => true), currentPage: () => null, isModePage: () => false },
}));
vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({
    pageAssistStatus: async () => native.status!,
    pageAssistChats: async () => native.chats!,
    pageAssistClose: async () => true,
    pageAssistStop: async () => true,
    pageAssistFocus: async () => true,
    pageAssistPickCancel: async () => true,
    pageAssistHistory: async () => ({ version: 2, conversations: [] }),
    browserOpenUrl: async () => ({ accepted: true, operation_id: null }),
    workModels: async () => native.view!,
    workModelsReady: async (profile: string) => ({
      version: 1,
      profile,
      ready: true,
      missing_roles: [],
      fault: null,
    }),
    workChooseModel: native.choose,
    workSetModelEffort: native.effort,
    settingGet: async () => null,
    runCommand: async () => ({ accepted: true, operation_id: null }),
  });
});

beforeEach(() => {
  vi.clearAllMocks();
  resetSeq();
  setTabs({
    tabs: [tab(TAB, "https://news.ycombinator.com/", "Hacker News")],
    active: TAB,
    space: SPACE,
  });
  native.status = status();
  native.chats = chats({ permission: "always_ask" });
});

async function open(view: WorkModelsV1) {
  native.view = view;
  await page.viewport(400, 800);
  const screen = await render(PanelStage, { profile: PROFILE, onclose: vi.fn() });
  await expect.element(screen.getByRole("textbox")).toBeVisible();
  return screen;
}

test("the Ask panel's model chip has a thinking-level dropdown that sets the page model's level, apart from Work's", async () => {
  // The lead is a model that takes no level: the Ask panel's own level must not depend on it.
  const view = models({
    apps: { claude_code: "ready" },
    lead: "opencode/none",
    page: "claude-code/sonnet",
  });
  const screen = await open(view);
  await expect
    .element(screen.getByRole("button", { name: /Model: Claude Code · Sonnet, Medium effort/u }))
    .toBeVisible();

  native.effort.mockImplementation(
    async (_profile: string, _role: WorkModelRole, level: WorkModelReasoning) => ({
      ...view,
      page_effort: level,
    }),
  );
  await screen.getByRole("button", { name: "Effort: Medium" }).click();
  for (const name of ["Low", "Medium", "High", "Extra high", "Max"]) {
    await expect.element(page.getByRole("menuitemradio", { name, exact: true })).toBeVisible();
  }
  await expect
    .element(page.getByRole("menuitemradio", { name: "Medium", exact: true }))
    .toHaveAttribute("aria-checked", "true");
  await page.getByRole("menuitemradio", { name: "Extra high", exact: true }).click();

  expect(native.effort).toHaveBeenLastCalledWith(PROFILE, "page", "xhigh");
  await expect
    .element(
      screen.getByRole("button", { name: /Model: Claude Code · Sonnet, Extra high effort/u }),
    )
    .toBeVisible();
});

test("an Antigravity model's thinking levels are a dropdown on the Ask panel's chip too", async () => {
  const view = models({
    apps: { antigravity: "ready" },
    lead: "opencode/none",
    page: "antigravity/gemini-4-neon-medium",
  });
  const base = view.entries[0]!;
  for (const level of ["low", "medium", "high"] as const) {
    view.entries.push({
      ...base,
      id: `antigravity/gemini-4-neon-${level}`,
      model: { provider: "antigravity", wire: "cli", model: `gemini-4-neon-${level}` },
      display_name: `Gemini 4 Neon (${level[0]!.toUpperCase()}${level.slice(1)})`,
      roles: ["lead", "page", "light"],
    });
  }
  native.choose.mockResolvedValue({
    ...view,
    effective: { ...view.effective, page: "antigravity/gemini-4-neon-high" },
  });
  const screen = await open(view);

  await screen.getByRole("button", { name: "Effort: Medium" }).click();
  await page.getByRole("menuitemradio", { name: "High", exact: true }).click();
  expect(native.choose).toHaveBeenCalledWith(PROFILE, "page", "antigravity/gemini-4-neon-high");
});
