import "$styles/global.css";
import { afterEach, describe, expect, test, vi } from "vitest";
import { cleanup, render } from "vitest-browser-svelte";
import { page, userEvent } from "vitest/browser";
import { tick } from "svelte";
import { applyLanguage } from "$shared/lib/locale.svelte";
import BrowserApp from "../BrowserApp.svelte";

// T-939: the Windows chrome matches app shortcuts itself while it holds focus. These are the
// entries native sends on Windows for the three tool panels.
const native = vi.hoisted(() => ({
  run: vi.fn(async (_id: string) => ({ accepted: true, operation_id: null })),
}));
vi.mock("$shared/platform", () => ({ IS_MAC: false, IS_WINDOWS: true }));
vi.mock("../WorkWorkspace.svelte", async () => await import("./StageStub.svelte"));
vi.mock("$shared/ipc/bindings", async (original) => {
  const real = await original<typeof import("$shared/ipc/bindings")>();
  const { models } = await import("$shared/testing/work-models");
  const entry = (id: string, accelerator: string) => ({
    id,
    title: id,
    group: "window",
    accelerator,
    default_accelerator: accelerator,
    customizable: true,
    customized: false,
  });
  const answers: Record<string, unknown> = {
    uiReady: true,
    tabsBootstrap: undefined,
    mcpServerApprovals: [],
    mcpServerAgentTabs: [],
    sidebarSetHidden: undefined,
    settingGet: null,
    settingSet: { accepted: true, operation_id: null },
    workModels: models({ apps: { claude_code: "ready" }, lead: "claude-code/sonnet" }),
    profilesGet: {
      status: "ok",
      data: { current: null, private: false, profiles: [], revision: 1 },
    },
    keymapEntries: [
      entry("tool.history", "Ctrl+H"),
      entry("tool.downloads", "Ctrl+J"),
      entry("tool.resources", "Shift+Escape"),
    ],
  };
  const commands = new Proxy({} as typeof real.commands, {
    get(_target, key) {
      if (typeof key === "symbol" || key === "then") return undefined;
      if (key === "runCommand") return async (id: string) => await native.run(id);
      return async () =>
        key in answers ? answers[key] : { status: "ok" as const, data: [] as unknown[] };
    },
  });
  return { ...real, commands };
});

afterEach(async () => {
  await cleanup();
  native.run.mockClear();
  await applyLanguage("en");
});

describe("shortcuts while the chrome has focus", () => {
  for (const [keys, id] of [
    ["{Control>}h{/Control}", "tool.history"],
    ["{Control>}j{/Control}", "tool.downloads"],
    ["{Shift>}{Escape}{/Shift}", "tool.resources"],
  ] as const) {
    for (const where of ["blank chrome", "address field"] as const) {
      test(`${keys} runs ${id} from the ${where}`, async () => {
        await page.viewport(1400, 900);
        render(BrowserApp);
        await tick();
        await new Promise((resolve) => setTimeout(resolve, 500));
        (document.activeElement as HTMLElement | null)?.blur();
        if (where === "address field") {
          const field = document.querySelector<HTMLInputElement>(
            'input[aria-label="Address and search"]',
          )!;
          field.focus();
          field.select();
        }
        await userEvent.keyboard(keys);
        await expect.poll(() => native.run.mock.calls.map(([run]) => run)).toContain(id);
      });
    }
  }
});
