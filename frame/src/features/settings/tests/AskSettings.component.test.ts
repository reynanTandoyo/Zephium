import "$styles/global.css";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import { page, userEvent } from "vitest/browser";
import type { PreferenceFixture } from "$shared/testing/preferences.svelte";
import { applyLanguage } from "$shared/lib/locale.svelte";
import { models } from "$shared/testing/work-models";
import AskPage from "../components/sections/AskPage.svelte";
import { searchSettings } from "../lib/settings-model";

type SandboxAnswer = { state: string; version: string | null };
const native = vi.hoisted(() => ({
  state: null as unknown as PreferenceFixture,
  sandbox: (async () => ({ state: "unsupported", version: null })) as () => Promise<SandboxAnswer>,
}));
vi.mock("$domain/preferences", async () => {
  const { PreferenceFixture } = await import("$shared/testing/preferences.svelte");
  native.state = new PreferenceFixture();
  return { preferences: native.state };
});
vi.mock("$domain/tabs", () => ({
  tabs: { profile: () => ({ id: "00000000000000000000000001", kind: "regular" }) },
}));
vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({
    assistSandboxStatus: () => native.sandbox(),
    workModels: async () => models({}),
    workAiApps: async () => ({ apps: [] }),
    workLocalServers: async () => [],
    voiceStatus: async () => ({
      version: 1,
      engines: ["on_device"],
      chosen: null,
      effective: "on_device",
      language: null,
      languages: ["en-US"],
      on_device: "en_US",
      microphone: "granted",
    }),
    workDecisionPreference: async () => ({
      version: 1,
      profile: "00000000000000000000000001",
      choice: "recommended",
      effective: "standard",
      typesafe_key_present: false,
      error: null,
    }),
  });
});

const DEFAULTS: Record<string, string> = {
  "assist.permission_mode": "always_ask",
  "assist.auto_compact": "true",
  "assist.auto_compact_tokens": "500000",
  "assist.sandbox_python": "false",
  "assist.auto_send_email": "false",
  "assist.font-size": "app",
};
const IDS = Object.keys(DEFAULTS);

const frame = () => new Promise((done) => requestAnimationFrame(() => done(null)));

/** Waits until the element stops moving: the page loads some rows after its first paint. */
async function settle(element: Element) {
  let previous = JSON.stringify(rect(element));
  let quiet = 0;
  for (let frames = 0; frames < 120 && quiet < 5; frames++) {
    await frame();
    const now = JSON.stringify(rect(element));
    quiet = now === previous ? quiet + 1 : 0;
    previous = now;
  }
}

/** Page coordinates: clicking scrolls the switch into view, which is not a layout change. */
const rect = (element: Element) => {
  const { x, y, width, height } = element.getBoundingClientRect();
  return {
    x: Math.round(x + window.scrollX),
    y: Math.round(y + window.scrollY),
    width: Math.round(width),
    height: Math.round(height),
  };
};

/** Text that fits its box, or ends in an ellipsis inside it. */
function fitsOrEllipsis(element: HTMLElement) {
  const fits = element.scrollWidth <= element.clientWidth + 1;
  const ellipsis = getComputedStyle(element).textOverflow === "ellipsis";
  expect(fits || ellipsis, element.textContent ?? "").toBe(true);
}

/** The Ask Zephium group: the card that holds the five rows. */
const askGroup = () =>
  document
    .querySelector('[data-setting="assist.permission_mode"]')!
    .closest<HTMLElement>(".ui-settings-group")!;

/** The email confirmation, wherever it is drawn on the page. */
const confirmation = () =>
  page.getByRole("region", { name: "Let Ask Zephium send email by itself?" });

beforeEach(async () => {
  await page.viewport(1100, 1400);
  await applyLanguage("en");
  native.state.reset();
  native.state.values = { ...DEFAULTS };
  native.sandbox = async () => ({ state: "unsupported", version: null });
  vi.spyOn(native.state, "set").mockClear();
});

afterEach(async () => {
  await applyLanguage("en");
  delete document.documentElement.dataset.theme;
  vi.restoreAllMocks();
});

describe("Ask Zephium rows in Settings > AI", () => {
  it("the five rows sit in the Ask group and the settings search finds them", async () => {
    const screen = await render(AskPage);
    await expect
      .element(screen.getByRole("heading", { name: "Ask Zephium", exact: true }))
      .toBeVisible();
    for (const id of IDS) {
      expect(document.querySelectorAll(`[data-setting="${id}"]`).length, id).toBe(1);
    }
    const targets = (query: string) => searchSettings(query).map((item) => item.target);
    expect(targets("Default permission")).toContain("assist.permission_mode");
    expect(targets("Compact long chats")).toContain("assist.auto_compact");
    expect(targets("Compact at")).toContain("assist.auto_compact_tokens");
    expect(targets("Python sandbox")).toContain("assist.sandbox_python");
    expect(targets("Send email without asking")).toContain("assist.auto_send_email");
    expect(targets("Chat text size")).toContain("assist.font-size");
  });

  it("each row writes its documented string value", async () => {
    const screen = await render(AskPage);
    await screen.getByRole("switch", { name: "Run Python in a sandbox" }).click();
    expect(native.state.set).toHaveBeenLastCalledWith("assist.sandbox_python", "true");

    await screen.getByLabelText("Default permission").click();
    await page.getByRole("option", { name: "Always allow" }).click();
    expect(native.state.set).toHaveBeenLastCalledWith("assist.permission_mode", "always_allow");

    await screen.getByLabelText("Compact at").click();
    await page.getByRole("option", { name: "1M" }).click();
    expect(native.state.set).toHaveBeenLastCalledWith("assist.auto_compact_tokens", "1000000");

    // Ask Zephium's own text size (T-805): the app's size, or one of its steps.
    await expect.element(screen.getByLabelText("Chat text size")).toHaveTextContent("Same as app");
    await screen.getByLabelText("Chat text size").click();
    await page.getByRole("option", { name: "16", exact: true }).click();
    expect(native.state.set).toHaveBeenLastCalledWith("assist.font-size", "16");

    // Last, because turning compaction off disables the size.
    await screen.getByRole("switch", { name: "Compact long chats automatically" }).click();
    expect(native.state.set).toHaveBeenLastCalledWith("assist.auto_compact", "false");
  });

  it("the compaction size is disabled while automatic compaction is off", async () => {
    native.state.values["assist.auto_compact"] = "false";
    const screen = await render(AskPage);
    await expect.element(screen.getByLabelText("Compact at")).toBeDisabled();
    native.state.values["assist.auto_compact"] = "true";
    await expect.element(screen.getByLabelText("Compact at")).toBeEnabled();
  });

  it("turning email sending on writes nothing until Continue, the ticked box and Turn on", async () => {
    const screen = await render(AskPage);
    const toggle = screen.getByRole("switch", { name: "Send email without asking" });
    await toggle.click();
    const dialog = confirmation();
    await expect.element(dialog).toBeVisible();
    expect(native.state.set).not.toHaveBeenCalled();
    await expect.element(toggle).toHaveAttribute("aria-checked", "false");

    await dialog.getByRole("button", { name: "Continue", exact: true }).click();
    expect(native.state.set).not.toHaveBeenCalled();
    await dialog.getByRole("checkbox").click();
    await dialog.getByRole("button", { name: "Turn on", exact: true }).click();
    expect(native.state.set).toHaveBeenCalledExactlyOnceWith("assist.auto_send_email", "true");
    await expect.element(toggle).toHaveAttribute("aria-checked", "true");
    await expect.element(dialog).not.toBeInTheDocument();
  });

  it("Cancel and Escape leave email sending off at either step", async () => {
    const screen = await render(AskPage);
    const toggle = screen.getByRole("switch", { name: "Send email without asking" });
    await toggle.click();
    const dialog = confirmation();
    await dialog.getByRole("button", { name: "Cancel", exact: true }).click();
    await expect.element(dialog).not.toBeInTheDocument();
    await expect.element(toggle).toHaveAttribute("aria-checked", "false");

    await toggle.click();
    await expect.element(dialog).toBeVisible();
    await userEvent.keyboard("{Escape}");
    await expect.element(dialog).not.toBeInTheDocument();
    await expect.element(toggle).toHaveAttribute("aria-checked", "false");

    // Step two, cancelled with Cancel.
    await toggle.click();
    await dialog.getByRole("button", { name: "Continue", exact: true }).click();
    await dialog.getByRole("button", { name: "Cancel", exact: true }).click();
    await expect.element(dialog).not.toBeInTheDocument();
    expect(native.state.set).not.toHaveBeenCalled();
  });

  it("turning email sending off writes false at once, with no dialog", async () => {
    native.state.values["assist.auto_send_email"] = "true";
    const screen = await render(AskPage);
    await screen.getByRole("switch", { name: "Send email without asking" }).click();
    expect(native.state.set).toHaveBeenCalledExactlyOnceWith("assist.auto_send_email", "false");
    await expect.element(confirmation()).not.toBeInTheDocument();
  });

  it("opening and closing the confirmation moves no row and no edge of the group", async () => {
    const screen = await render(AskPage);
    const group = askGroup();
    await settle(group);
    const snapshot = () => ({
      group: rect(group),
      rows: [...group.querySelectorAll("[data-setting]")].map((row) => ({
        id: row.getAttribute("data-setting"),
        box: rect(row),
      })),
    });
    const before = snapshot();

    await screen.getByRole("switch", { name: "Send email without asking" }).click();
    await expect.element(confirmation()).toBeVisible();
    await frame();
    expect(group.querySelector(".notice-card")).not.toBeNull();
    expect(snapshot()).toEqual(before);

    await confirmation().getByRole("button", { name: "Cancel", exact: true }).click();
    await expect.element(confirmation()).not.toBeInTheDocument();
    await frame();
    expect(snapshot()).toEqual(before);
  });

  for (const locale of ["de", "ru"] as const) {
    it(`${locale}: the group and its confirmation fit their boxes`, async () => {
      await applyLanguage(locale);
      await render(AskPage);
      const group = askGroup();
      const parent = rect(group.parentElement!);
      expect(rect(group).x + rect(group).width).toBeLessThanOrEqual(parent.x + parent.width + 1);
      for (const title of group.querySelectorAll<HTMLElement>(".ui-settings-row h3")) {
        fitsOrEllipsis(title);
      }

      // The email switch is the group's last switch.
      const emailSwitch = [...group.querySelectorAll<HTMLElement>('[role="switch"]')].at(-1)!;
      await userEvent.click(emailSwitch);
      const dialog = group.querySelector<HTMLElement>(".notice-card")!;
      await frame();
      expect(rect(dialog).x + rect(dialog).width).toBeLessThanOrEqual(
        rect(group).x + rect(group).width + 1,
      );
      for (const element of dialog.querySelectorAll<HTMLElement>("h4, button")) {
        fitsOrEllipsis(element);
      }
    });
  }

  it("the group paints in the dark theme and in the light theme", async () => {
    document.documentElement.dataset.theme = "dark";
    await render(AskPage);
    const group = askGroup();
    await frame();
    const dark = getComputedStyle(group).backgroundColor;
    document.documentElement.dataset.theme = "light";
    await frame();
    const light = getComputedStyle(group).backgroundColor;
    expect(dark).not.toBe("rgba(0, 0, 0, 0)");
    expect(light).not.toBe(dark);
  });

  it("the keyboard opens the confirmation and returns focus to the switch on Escape", async () => {
    const screen = await render(AskPage);
    const toggle = screen
      .getByRole("switch", { name: "Send email without asking" })
      .element() as HTMLElement;
    toggle.focus();
    expect(document.activeElement).toBe(toggle);

    // Arrows do nothing on the switch.
    await userEvent.keyboard("{ArrowRight}{ArrowLeft}");
    expect(native.state.set).not.toHaveBeenCalled();
    await expect.element(confirmation()).not.toBeInTheDocument();

    // Space turns it on: the dialog opens, its first focus is Cancel, nothing is written.
    await userEvent.keyboard(" ");
    const dialog = confirmation();
    await expect.element(dialog).toBeVisible();
    expect(document.activeElement?.textContent?.trim()).toBe("Cancel");
    expect(native.state.set).not.toHaveBeenCalled();

    // Escape closes it, and focus returns to the (remounted) switch in the group.
    await userEvent.keyboard("{Escape}");
    await expect.element(dialog).not.toBeInTheDocument();
    await frame();
    expect(document.activeElement?.getAttribute("role")).toBe("switch");
    expect(askGroup().contains(document.activeElement)).toBe(true);
    expect(native.state.set).not.toHaveBeenCalled();
  });
});

/** The Python sandbox row and the line under its description. */
const sandboxRow = () =>
  document.querySelector<HTMLElement>('[data-setting="assist.sandbox_python"]')!;
const sandboxText = () => sandboxRow().querySelector("p")!.textContent ?? "";

/** Every row and the group's own box, in page coordinates. */
const groupSnapshot = (group: HTMLElement) => ({
  group: rect(group),
  rows: [...group.querySelectorAll("[data-setting]")].map((row) => ({
    id: row.getAttribute("data-setting"),
    box: rect(row),
  })),
});

describe("Python state on the sandbox row", () => {
  const states: [string, SandboxAnswer, string][] = [
    ["found", { state: "available", version: "3.13" }, "Python 3.13 found"],
    [
      "missing",
      { state: "python_missing", version: null },
      "Python was not found on this computer",
    ],
    [
      "unsupported",
      { state: "unsupported", version: null },
      "The sandbox is not available on this system",
    ],
  ];

  for (const [name, answer, text] of states) {
    it(`${name}: shows its text, offers no install and still lets the switch be turned on`, async () => {
      native.sandbox = async () => answer;
      const screen = await render(AskPage);
      await vi.waitFor(() => expect(sandboxText()).toContain(text));
      expect(sandboxRow().querySelectorAll("a, [href]").length).toBe(0);
      const labels = [...sandboxRow().querySelectorAll("button")].map((button) =>
        (button.getAttribute("aria-label") ?? button.textContent ?? "").toLowerCase(),
      );
      expect(labels.some((label) => /install|download/.test(label))).toBe(false);
      const toggle = screen.getByRole("switch", { name: "Run Python in a sandbox" });
      await expect.element(toggle).toBeEnabled();
      await toggle.click();
      expect(native.state.set).toHaveBeenLastCalledWith("assist.sandbox_python", "true");
    });
  }

  it("a failed status call reads as unsupported", async () => {
    native.sandbox = async () => {
      throw new Error("native refused");
    };
    await render(AskPage);
    await vi.waitFor(() =>
      expect(sandboxText()).toContain("The sandbox is not available on this system"),
    );
  });

  it("asks again when the switch is turned on and shows the newer answer", async () => {
    let calls = 0;
    native.sandbox = async () => {
      calls += 1;
      return calls === 1
        ? { state: "python_missing", version: null }
        : { state: "available", version: "3.12" };
    };
    const screen = await render(AskPage);
    await vi.waitFor(() => expect(sandboxText()).toContain("Python was not found"));
    await screen.getByRole("switch", { name: "Run Python in a sandbox" }).click();
    await vi.waitFor(() => expect(sandboxText()).toContain("Python 3.12 found"));
    expect(calls).toBe(2);
  });

  for (const theme of ["dark", "light"] as const) {
    for (const locale of ["en", "de", "ru"] as const) {
      it(`${theme}, ${locale}: the answer arriving moves nothing and fits its box`, async () => {
        document.documentElement.dataset.theme = theme;
        await applyLanguage(locale);
        let answer!: (value: SandboxAnswer) => void;
        native.sandbox = () => new Promise<SandboxAnswer>((done) => (answer = done));
        await render(AskPage);
        const group = askGroup();
        await settle(group);
        const before = groupSnapshot(group);
        const reserved = sandboxText();
        expect(reserved.split("\n").length).toBe(2);

        answer({ state: "python_missing", version: null });
        await vi.waitFor(() => expect(sandboxText()).not.toBe(reserved));
        await frame();
        await frame();
        expect(groupSnapshot(group)).toEqual(before);

        const parent = rect(group.parentElement!);
        expect(rect(group).x + rect(group).width).toBeLessThanOrEqual(parent.x + parent.width + 1);
        const copy = sandboxRow().querySelector<HTMLElement>(".ui-settings-copy p")!;
        fitsOrEllipsis(copy);
        expect(copy.getBoundingClientRect().right).toBeLessThanOrEqual(
          sandboxRow().getBoundingClientRect().right,
        );
      });
    }
  }

  it("the keyboard turns the sandbox on and off and keeps a visible focus inside the group", async () => {
    native.sandbox = async () => ({ state: "available", version: "3.13" });
    const screen = await render(AskPage);
    const toggle = screen
      .getByRole("switch", { name: "Run Python in a sandbox" })
      .element() as HTMLElement;
    await vi.waitFor(() => expect(sandboxText()).toContain("Python 3.13 found"));
    toggle.focus();
    expect(document.activeElement).toBe(toggle);

    await userEvent.keyboard(" ");
    // After a key press, the ring is drawn.
    expect(toggle.matches(":focus-visible")).toBe(true);
    expect(native.state.set).toHaveBeenLastCalledWith("assist.sandbox_python", "true");
    expect(document.activeElement).toBe(toggle);
    await userEvent.keyboard("{Enter}");
    expect(native.state.set).toHaveBeenCalledTimes(2);

    // Arrows and Escape leave it alone.
    await userEvent.keyboard("{ArrowRight}{ArrowLeft}{Escape}");
    expect(native.state.set).toHaveBeenCalledTimes(2);
    expect(document.activeElement).toBe(toggle);

    await userEvent.tab({ shift: true });
    expect(askGroup().contains(document.activeElement)).toBe(true);
    expect(document.activeElement).not.toBe(toggle);
    await userEvent.tab();
    expect(document.activeElement).toBe(toggle);
    await userEvent.tab();
    expect(askGroup().contains(document.activeElement)).toBe(true);
    expect(document.activeElement).not.toBe(toggle);
  });
});
