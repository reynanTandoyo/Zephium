import "$styles/global.css";
import { expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import { page, userEvent } from "vitest/browser";
import { tick } from "svelte";
import type { WorkModelReasoning, WorkModelsReadyV1 } from "$shared/ipc/bindings";
import { preferences } from "$domain/preferences";
import ModelPicker from "../components/bar/ModelPicker.svelte";
import ModelBarStage from "./ModelBarStage.svelte";
import { PROFILE, entry, models } from "$shared/testing/work-models";

const native = vi.hoisted(() => ({
  read: vi.fn(),
  choose: vi.fn(),
  effort: vi.fn(),
  more: vi.fn(),
  command: vi.fn(async () => ({ operation_id: "op", accepted: true })),
  settings: {} as Record<string, string>,
  ready: vi.fn(async (profile: string): Promise<WorkModelsReadyV1> => ({
    version: 1,
    profile,
    ready: true,
    missing_roles: [],
    fault: null,
  })),
}));
vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({
    workModels: native.read,
    workChooseModel: native.choose,
    workSetModelEffort: native.effort,
    workMoreModels: native.more,
    workModelsReady: native.ready,
    runCommand: native.command,
    settingGet: async (key: string) => native.settings[key] ?? null,
    settingSet: async (key: string, value: string) => {
      native.settings[key] = value;
      return { accepted: true, operation_id: null };
    },
  });
});

const view = (lead: string, chosen: string | null = null, effort?: WorkModelReasoning) =>
  models({
    apps: { claude_code: "ready", antigravity: "ready" },
    lead,
    chosen,
    effort,
  });

/**
 * The effort pill on the open menu's card, in the provider's pane. The bar
 * keeps a second effort dropdown with the same name beside the chip.
 */
const cardEffort = (provider: string, name: string) =>
  page.getByRole("tabpanel", { name: provider }).getByRole("button", { name });

const ready = (value: boolean) => async (profile: string) => ({
  version: 1,
  profile,
  ready: value,
  missing_roles: value ? [] : (["lead"] as const).slice(),
  fault: null,
});

test("the trigger is the model's mark and words, and the menu changes the model", async () => {
  await page.viewport(1200, 800);
  native.ready.mockImplementation(ready(true));
  native.read.mockResolvedValue(view("claude-code/opus"));
  native.choose.mockResolvedValue(view("antigravity/gemini-3-pro", "antigravity/gemini-3-pro"));
  const screen = await render(ModelPicker, { profile: PROFILE, onsettings: vi.fn() });

  const trigger = screen.getByRole("button", { name: "Model: Claude Code · Opus, Medium effort" });
  await expect.element(trigger).toHaveTextContent(/Opus\s*·\s*Medium/u);
  await expect.element(trigger).not.toHaveTextContent(/Claude Code/u);
  expect(trigger.element().querySelector("svg")).not.toBeNull();
  await trigger.click();

  await expect.element(page.getByRole("listbox")).toHaveFocus();
  const card = page.getByRole("region", { name: "Claude Code · Opus" });
  await expect.element(card).toHaveTextContent(/Uses your Claude Code account/u);
  await expect
    .element(page.getByRole("option", { name: /^Opus\b/u }))
    .toHaveAttribute("aria-selected", "true");
  await expect
    .element(page.getByRole("tab", { name: "Claude Code" }))
    .toHaveAttribute("aria-selected", "true");
  // Only the running model's provider is listed until another is chosen.
  expect(page.getByRole("option", { name: /Gemini 3 Pro/u }).query()).toBeNull();

  await page.getByRole("tab", { name: "Antigravity" }).click();
  await page.getByRole("option", { name: /Gemini 3 Pro/u }).click();
  expect(native.choose).toHaveBeenCalledWith(PROFILE, "lead", "antigravity/gemini-3-pro");
  await expect
    .element(screen.getByRole("button", { name: /Model: Antigravity · Gemini 3 Pro/u }))
    .toBeVisible();
});

test("the rail holds the AI apps and the custom server, each with its own state", async () => {
  await page.viewport(1200, 800);
  native.ready.mockImplementation(ready(true));
  native.read.mockResolvedValue(view("claude-code/opus"));
  const screen = await render(ModelPicker, { profile: PROFILE, onsettings: vi.fn() });
  await screen.getByRole("button", { name: /Model: Claude Code · Opus/u }).click();

  const names = page
    .getByRole("tab")
    .all()
    .map((tab) => tab.element().getAttribute("aria-label"));
  // The built-in key providers are not offered.
  expect(names).toEqual([
    "Claude Code",
    "Antigravity",
    "OpenCode, set up in Settings",
    "Custom server, connect a server",
  ]);
});

test("an app that is not ready leads to Settings", async () => {
  await page.viewport(1200, 800);
  native.ready.mockImplementation(ready(true));
  native.read.mockResolvedValue(view("claude-code/opus"));
  const onsettings = vi.fn();
  const screen = await render(ModelPicker, { profile: PROFILE, onsettings });
  await screen.getByRole("button", { name: /Model: Claude Code · Opus/u }).click();

  await page.getByRole("tab", { name: "OpenCode, set up in Settings" }).click();
  await expect.element(page.getByText("OpenCode isn’t ready yet", { exact: false })).toBeVisible();
  expect(page.getByRole("option").query()).toBeNull();
  await page.getByRole("button", { name: "Open Settings" }).click();
  expect(onsettings).toHaveBeenCalledTimes(1);

  await screen.getByRole("button", { name: /Model: Claude Code · Opus/u }).click();
  await page.getByRole("tab", { name: "Custom server, connect a server" }).click();
  await expect
    .element(page.getByText("Connect a server of your own", { exact: false }))
    .toBeVisible();
  document.querySelector<HTMLElement>(".model-menu [role=tabpanel]")!.focus();
  await userEvent.keyboard("{Enter}");
  expect(onsettings).toHaveBeenCalledTimes(2);
});

test("the header opens Settings, and no foot row asks for a key", async () => {
  await page.viewport(1200, 800);
  native.ready.mockImplementation(ready(true));
  native.read.mockResolvedValue(view("claude-code/opus"));
  const onsettings = vi.fn();
  const screen = await render(ModelPicker, { profile: PROFILE, onsettings });
  await screen.getByRole("button", { name: /Model: Claude Code · Opus/u }).click();
  expect(page.getByRole("button", { name: /Add a key/u }).query()).toBeNull();
  await page.getByRole("button", { name: "Models", exact: true }).click();
  expect(onsettings).toHaveBeenCalledTimes(1);
});

test("an app that still needs a sign-in is listed apart, not among the ready ones", async () => {
  await page.viewport(1200, 800);
  native.ready.mockImplementation(ready(true));
  native.read.mockResolvedValue(
    models({
      apps: { claude_code: "ready", antigravity: "sign_in_needed" },
      lead: "claude-code/opus",
    }),
  );
  const screen = await render(ModelPicker, { profile: PROFILE, onsettings: vi.fn() });
  await screen.getByRole("button", { name: /Model: Claude Code · Opus/u }).click();
  await page.getByRole("tab", { name: "Antigravity, set up in Settings" }).click();
  await expect
    .element(page.getByText("Antigravity isn’t ready yet", { exact: false }))
    .toBeVisible();
  expect(page.getByRole("option").query()).toBeNull();
});

test("deferred opening autofocus preserves a provider already reached from the rail", async () => {
  await page.viewport(1200, 800);
  native.ready.mockImplementation(ready(true));
  native.read.mockResolvedValue(view("claude-code/opus"));
  const screen = await render(ModelPicker, { profile: PROFILE, onsettings: vi.fn() });
  let moved = false;
  let scopesAtNavigation = 0;
  const scopes = new Set<Event>();
  const originalPreventDefault = Event.prototype.preventDefault;
  const prevent = vi.spyOn(Event.prototype, "preventDefault").mockImplementation(function (
    this: Event,
  ) {
    if (this.type === "focusScope.onOpenAutoFocus") scopes.add(this);
    originalPreventDefault.call(this);
  });
  const navigate = (event: FocusEvent) => {
    const target = event.target;
    if (moved || !(target instanceof HTMLElement) || target.getAttribute("role") !== "listbox")
      return;
    moved = true;
    const tab = target
      .closest(".model-menu")
      ?.querySelector<HTMLButtonElement>('[role="tab"][data-provider="claude_code"]');
    queueMicrotask(() => {
      scopesAtNavigation = scopes.size;
      tab?.focus();
      tab?.dispatchEvent(
        new KeyboardEvent("keydown", { key: "ArrowDown", bubbles: true, cancelable: true }),
      );
    });
  };
  document.addEventListener("focusin", navigate, true);
  try {
    await screen.getByRole("button", { name: /Model: Claude Code · Opus/u }).click();
    const selected = page.getByRole("tab", { name: "Antigravity" });
    await expect.element(selected).toHaveAttribute("aria-selected", "true");
    // Observe the actual second scope callback rather than racing its deferred focus.
    await expect.poll(() => scopes.size).toBeGreaterThanOrEqual(2);
    expect(moved).toBe(true);
    expect(scopesAtNavigation).toBe(1);
    expect(document.activeElement).toBe(selected.element());
  } finally {
    document.removeEventListener("focusin", navigate, true);
    prevent.mockRestore();
    await screen.unmount();
  }
});

test("the rail moves with the arrow keys, and arrowing the list moves the row Enter takes", async () => {
  await page.viewport(1200, 800);
  native.choose.mockClear();
  native.ready.mockImplementation(ready(true));
  native.read.mockResolvedValue(view("claude-code/sonnet"));
  native.choose.mockResolvedValue(view("claude-code/opus", "claude-code/opus"));
  const screen = await render(ModelPicker, { profile: PROFILE, onsettings: vi.fn() });
  await screen.getByRole("button", { name: /Model: Claude Code · Sonnet/u }).click();
  const list = page.getByRole("listbox");
  await expect.element(list).toHaveFocus();

  const claude = page.getByRole("tab", { name: "Claude Code" });
  (claude.element() as HTMLElement).focus();
  await userEvent.keyboard("{ArrowDown}");
  await expect.element(page.getByRole("tab", { name: "Antigravity" })).toHaveFocus();
  await expect.element(page.getByRole("option", { name: /Gemini 3 Pro/u })).toBeVisible();
  await userEvent.keyboard("{ArrowUp}");
  await expect.element(claude).toHaveFocus();
  await expect.element(page.getByRole("option", { name: /^Opus\b/u })).toBeVisible();

  (list.element() as HTMLElement).focus();
  await userEvent.keyboard("{ArrowDown}");
  const opus = page.getByRole("option", { name: /^Opus\b/u });
  await expect.element(list).toHaveAttribute("aria-activedescendant", opus.element().id);
  expect(native.choose).not.toHaveBeenCalled();
  await userEvent.keyboard("{Enter}");
  expect(native.choose).toHaveBeenCalledWith(PROFILE, "lead", "claude-code/opus");
});

test("the plate covers exactly the active row at once, by pointer and by keys", async () => {
  await page.viewport(1200, 800);
  native.ready.mockImplementation(ready(true));
  native.read.mockResolvedValue(view("claude-code/sonnet"));
  const screen = await render(ModelPicker, { profile: PROFILE, onsettings: vi.fn() });
  await screen.getByRole("button", { name: /Model: Claude Code · Sonnet/u }).click();
  await expect.element(page.getByRole("listbox")).toHaveFocus();

  // Read straight after each change, with no waiting for a transition to finish.
  const coversExactly = (row: HTMLElement) => {
    const bar = document.querySelector<HTMLElement>(".model-menu .list > .plate")!;
    const plate = bar.getBoundingClientRect();
    const box = row.getBoundingClientRect();
    expect(plate.top).toBeCloseTo(box.top, 0);
    expect(plate.height).toBeCloseTo(box.height, 0);
    expect(plate.left).toBeCloseTo(box.left, 0);
    expect(plate.width).toBeCloseTo(box.width, 0);
  };
  const rowNamed = (name: RegExp) => page.getByRole("option", { name }).element() as HTMLElement;
  const rows = () => [...document.querySelectorAll<HTMLElement>(".model-menu [role='option']")];

  coversExactly(rowNamed(/^Sonnet\b/u));

  await userEvent.hover(page.getByRole("option", { name: /^Opus\b/u }));
  await tick();
  coversExactly(rowNamed(/^Opus\b/u));

  await userEvent.hover(page.getByRole("option", { name: /^Sonnet\b/u }));
  await tick();
  coversExactly(rowNamed(/^Sonnet\b/u));

  // The keys move the same plate, as the pointer does: first row, then last.
  await userEvent.keyboard("{Home}");
  await tick();
  coversExactly(rows()[0]!);
  await userEvent.keyboard("{End}");
  await tick();
  coversExactly(rows().at(-1)!);
});

test("typing slides the search in over every provider, Enter takes the first match, Escape puts it away", async () => {
  await page.viewport(1200, 800);
  native.ready.mockImplementation(ready(true));
  native.read.mockResolvedValue(view("antigravity/gemini-3-pro"));
  native.choose.mockResolvedValue(view("claude-code/sonnet", "claude-code/sonnet"));
  const screen = await render(ModelPicker, { profile: PROFILE, onsettings: vi.fn() });
  await screen.getByRole("button", { name: /Model: Antigravity · Gemini 3 Pro/u }).click();

  await userEvent.keyboard("sonnet");
  const field = page.getByRole("combobox", { name: "Search models" });
  await expect.element(field).toHaveValue("sonnet");
  await expect.poll(() => page.getByRole("option").all().length).toBe(1);
  await expect.element(page.getByRole("group", { name: "Claude Code" })).toBeVisible();

  await userEvent.keyboard("{Escape}");
  await expect.element(field).toHaveValue("");
  await expect
    .element(page.getByRole("button", { name: "Search models" }))
    .toHaveAttribute("aria-expanded", "false");
  await expect.element(page.getByRole("option", { name: /Gemini 3 Pro/u })).toBeVisible();

  await userEvent.keyboard("sonnet{Enter}");
  expect(native.choose).toHaveBeenCalledWith(PROFILE, "lead", "claude-code/sonnet");
});

test("the clear button empties the search and returns to the provider's list", async () => {
  await page.viewport(1200, 800);
  native.ready.mockImplementation(ready(true));
  native.read.mockResolvedValue(view("antigravity/gemini-3-pro"));
  const screen = await render(ModelPicker, { profile: PROFILE, onsettings: vi.fn() });
  await screen.getByRole("button", { name: /Model: Antigravity · Gemini 3 Pro/u }).click();
  await userEvent.keyboard("zzz");
  await expect.element(page.getByText("No model matches")).toBeVisible();
  await page.getByRole("button", { name: "Clear search" }).click();
  await expect.element(page.getByRole("combobox", { name: "Search models" })).toHaveValue("");
  await expect.element(page.getByRole("option", { name: /Gemini 3 Pro/u })).toBeVisible();
});

test("the effort shows in a word, and opens a dropdown to set it", async () => {
  await page.viewport(1200, 800);
  native.ready.mockImplementation(ready(true));
  native.read.mockResolvedValue(view("claude-code/sonnet"));
  native.effort.mockImplementation(
    async (_profile: string, _role: string, effort: WorkModelReasoning) =>
      view("claude-code/sonnet", null, effort),
  );
  const screen = await render(ModelPicker, { profile: PROFILE, onsettings: vi.fn() });
  await screen.getByRole("button", { name: /Model: Claude Code · Sonnet, Medium effort/u }).click();

  const pill = cardEffort("Claude Code", "Effort: Medium");
  await expect.element(pill).toHaveAttribute("aria-expanded", "false");

  await pill.click();
  await expect
    .element(page.getByRole("menuitemradio", { name: "Medium" }))
    .toHaveAttribute("aria-checked", "true");
  await page.getByRole("menuitemradio", { name: "Max" }).click();
  expect(native.effort).toHaveBeenLastCalledWith(PROFILE, "lead", "max");
  await expect
    .element(screen.getByRole("button", { name: /Model: Claude Code · Sonnet, Max effort/u }))
    .toBeInTheDocument();
});

test("Escape closes the open effort dropdown first, and only then closes the menu", async () => {
  await page.viewport(1200, 800);
  native.ready.mockImplementation(ready(true));
  native.read.mockResolvedValue(view("claude-code/sonnet"));
  const screen = await render(ModelPicker, { profile: PROFILE, onsettings: vi.fn() });
  const trigger = screen.getByRole("button", { name: /Model: Claude Code · Sonnet/u });
  await trigger.click();
  await cardEffort("Claude Code", "Effort: Medium").click();
  await expect
    .element(page.getByRole("menuitemradio", { name: "High", exact: true }))
    .toBeVisible();
  await userEvent.keyboard("{Escape}");
  await expect
    .element(cardEffort("Claude Code", "Effort: Medium"))
    .toHaveAttribute("aria-expanded", "false");
  await expect.element(page.getByRole("region", { name: "Claude Code · Sonnet" })).toBeVisible();
  await userEvent.keyboard("{Escape}");
  await expect
    .element(page.getByRole("region", { name: "Claude Code · Sonnet" }))
    .not.toBeInTheDocument();
});

test("a star on a row keeps the model under Favourites, across providers", async () => {
  await page.viewport(1200, 800);
  native.ready.mockImplementation(ready(true));
  native.read.mockResolvedValue(view("claude-code/opus"));
  await preferences.init();
  const screen = await render(ModelPicker, { profile: PROFILE, onsettings: vi.fn() });
  await screen.getByRole("button", { name: /Model: Claude Code · Opus/u }).click();
  expect(page.getByRole("tab", { name: "Favourites" }).query()).toBeNull();
  const favourites = page.getByRole("button", { name: "Favourites", exact: true });
  await expect.element(favourites).toHaveAttribute("aria-pressed", "false");

  await page.getByRole("button", { name: "Add Claude Code · Sonnet to favourites" }).click();
  await page.getByRole("tab", { name: "Antigravity" }).click();
  await page.getByRole("button", { name: "Add Antigravity · Gemini 3 Pro to favourites" }).click();
  await favourites.click();
  await expect.element(favourites).toHaveAttribute("aria-pressed", "true");
  await expect.poll(() => page.getByRole("option").all().length).toBe(2);
  await expect.element(page.getByRole("group", { name: "Claude Code" })).toBeVisible();
  await expect.element(page.getByRole("group", { name: "Antigravity" })).toBeVisible();

  await page
    .getByRole("button", {
      name: "Remove Antigravity · Gemini 3 Pro from favourites",
    })
    .click();
  await expect.poll(() => page.getByRole("option").all().length).toBe(1);
  await expect.poll(() => native.settings["work.favourite-models"]).toBe("claude-code/sonnet");

  // The same button goes back to the provider that was open.
  await favourites.click();
  await expect.element(favourites).toHaveAttribute("aria-pressed", "false");
  await expect
    .element(page.getByRole("tab", { name: "Antigravity" }))
    .toHaveAttribute("aria-selected", "true");
  preferences.dispose();
});

test("a row shows no tier word, and its check stands at the end where the star takes its place", async () => {
  await page.viewport(1200, 800);
  native.ready.mockImplementation(ready(true));
  native.read.mockResolvedValue(view("claude-code/opus"));
  const screen = await render(ModelPicker, { profile: PROFILE, onsettings: vi.fn() });
  await screen.getByRole("button", { name: /Model: Claude Code · Opus/u }).click();
  const list = document.querySelector(".model-menu [role=listbox]")!;
  expect(list.textContent).not.toMatch(/Flagship|Balanced|Lightweight/u);
  const row = list.querySelector('[aria-selected="true"]')!;
  const slot = row.querySelector(".slot")!;
  expect(slot.querySelector(".check svg")).not.toBeNull();
  const edge = (element: Element) => element.getBoundingClientRect().right;
  expect(edge(slot)).toBeGreaterThan(edge(row.querySelector(".option-name")!));
  expect(row.firstElementChild?.classList.contains("option-name")).toBe(true);
});

test("an empty search puts itself away when the menu is clicked elsewhere", async () => {
  await page.viewport(1200, 800);
  native.ready.mockImplementation(ready(true));
  native.read.mockResolvedValue(view("claude-code/opus"));
  const screen = await render(ModelPicker, { profile: PROFILE, onsettings: vi.fn() });
  await screen.getByRole("button", { name: /Model: Claude Code · Opus/u }).click();
  const search = page.getByRole("button", { name: "Search models" });
  await search.click();
  await expect.element(search).toHaveAttribute("aria-expanded", "true");
  await page.getByRole("region", { name: "Claude Code · Opus" }).click();
  await expect.element(search).toHaveAttribute("aria-expanded", "false");

  // With words in it, the search stays until it is cleared or a place is picked.
  await search.click();
  await userEvent.keyboard("gemini");
  await page.getByRole("region", { name: "Claude Code · Opus" }).click();
  await expect.element(page.getByRole("combobox", { name: "Search models" })).toHaveValue("gemini");
  await page.getByRole("tab", { name: "Antigravity" }).click();
  await expect.element(search).toHaveAttribute("aria-expanded", "false");
  await expect.element(page.getByRole("combobox", { name: "Search models" })).toHaveValue("");
});

test("provider thinking-level variants group under one base model with a dropdown", async () => {
  await page.viewport(1200, 800);
  native.ready.mockImplementation(ready(true));
  const grouped = models({
    apps: { antigravity: "ready" },
    lead: "antigravity/gemini-4-neon-medium",
  });
  const baseEntry = grouped.entries[0]!;
  grouped.entries.push(
    {
      ...baseEntry,
      id: "antigravity/gemini-4-neon-low",
      model: { provider: "antigravity", wire: "cli", model: "gemini-4-neon-low" },
      display_name: "Gemini 4 Neon (Low)",
    },
    {
      ...baseEntry,
      id: "antigravity/gemini-4-neon-medium",
      model: { provider: "antigravity", wire: "cli", model: "gemini-4-neon-medium" },
      display_name: "Gemini 4 Neon (Medium)",
    },
    {
      ...baseEntry,
      id: "antigravity/gemini-4-neon-high",
      model: { provider: "antigravity", wire: "cli", model: "gemini-4-neon-high" },
      display_name: "Gemini 4 Neon (High)",
    },
  );
  native.read.mockResolvedValue(grouped);
  native.choose.mockResolvedValue({
    ...grouped,
    effective: { ...grouped.effective, lead: "antigravity/gemini-4-neon-high" },
  });
  const screen = await render(ModelPicker, { profile: PROFILE, onsettings: vi.fn() });
  await screen.getByRole("button", { name: /Model: Antigravity/u }).click();

  await expect.element(page.getByRole("option", { name: "Gemini 4 Neon" })).toBeVisible();
  expect(page.getByRole("option", { name: "Gemini 4 Neon" }).elements().length).toBe(1);
  await cardEffort("Antigravity", "Effort: Medium").click();
  await page.getByRole("menuitemradio", { name: "High", exact: true }).click();
  expect(native.choose).toHaveBeenCalledWith(PROFILE, "lead", "antigravity/gemini-4-neon-high");
});

test("a model that sets no effort shows no effort control", async () => {
  await page.viewport(1200, 800);
  native.ready.mockImplementation(ready(true));
  const plain = models({ apps: { open_code: "ready" }, lead: "opencode/big-pickle" });
  plain.entries.push({
    ...plain.entries[0]!,
    id: "opencode/big-pickle",
    model: { provider: "open_code", wire: "cli", model: "big-pickle" },
    display_name: "Big Pickle",
  });
  native.read.mockResolvedValue(plain);
  const screen = await render(ModelPicker, { profile: PROFILE, onsettings: vi.fn() });
  await screen.getByRole("button", { name: "Model: OpenCode · Big Pickle" }).click();
  await expect
    .element(page.getByRole("option", { name: /OpenCode · Big Pickle/u }))
    .toHaveAttribute("aria-selected", "true");
  expect(page.getByRole("button", { name: /^Effort:/u }).query()).toBeNull();
  await expect.element(page.getByText("Its own pace")).toBeVisible();
});

test("without any key the control is one calm way to add a key, straight to Settings", async () => {
  await page.viewport(1200, 800);
  native.read.mockResolvedValue(models({}));
  native.ready.mockImplementation(ready(false));
  const onsettings = vi.fn();
  const screen = await render(ModelPicker, { profile: PROFILE, onsettings });
  await screen.getByRole("button", { name: "Set up a model" }).click();
  expect(onsettings).toHaveBeenCalledTimes(1);
  expect(page.getByRole("listbox").query()).toBeNull();
});

test("no hosted provider is pinned, and a keyless bar asks only for a model key", async () => {
  await page.viewport(1200, 800);
  native.read.mockResolvedValue(view("claude-code/opus"));
  native.ready.mockImplementation(ready(false));
  const keyless = await render(ModelPicker, { profile: PROFILE });
  await expect.element(keyless.getByRole("button", { name: "Set up a model" })).toBeVisible();
  await keyless.unmount();

  native.ready.mockImplementation(ready(true));
  const screen = await render(ModelPicker, { profile: PROFILE });
  await screen.getByRole("button", { name: /Model: Claude Code · Opus/u }).click();
  // The rail leads with the person's own providers.
  const rail = page.getByRole("tab").all();
  expect(rail[0]!.element().getAttribute("aria-label")).toBe("Claude Code");
  expect(page.getByText("Zephium AI", { exact: false }).query()).toBeNull();
  expect(page.getByRole("button", { name: "Sign in" }).query()).toBeNull();
});

test("the menu says so when no chosen model can search the web", async () => {
  await page.viewport(1200, 800);
  native.read.mockResolvedValue(
    models({ apps: { claude_code: "ready" }, lead: "claude-code/sonnet" }),
  );
  native.ready.mockImplementation(async (profile: string) => ({
    version: 1,
    profile,
    ready: true,
    missing_roles: [],
    search: "unavailable",
    fault: null,
  }));
  const screen = await render(ModelPicker, { profile: PROFILE });
  await screen.getByRole("button", { name: /Model: Claude Code · Sonnet/u }).click();
  await expect.element(page.getByText("Web search is off", { exact: false })).toBeVisible();
});

test("choosing a model leaves the composer open and the cursor in the words", async () => {
  await page.viewport(1200, 800);
  native.ready.mockImplementation(ready(true));
  native.read.mockResolvedValue(view("claude-code/opus"));
  native.choose.mockResolvedValue(view("antigravity/gemini-3-pro", "antigravity/gemini-3-pro"));
  const screen = await render(ModelBarStage, { profile: PROFILE });
  const bar = () => screen.container.querySelector<HTMLElement>(".work-bar")!;
  const words = screen.getByRole("textbox");
  await words.click();
  await words.fill("Plan the trip");
  await screen.getByRole("button", { name: /Model: Claude Code · Opus/u }).click();
  await page.getByRole("tab", { name: "Antigravity" }).click();
  await page.getByRole("option", { name: /Gemini 3 Pro/u }).click();
  await expect.element(page.getByRole("listbox")).not.toBeInTheDocument();
  await expect.element(words).toHaveFocus();
  expect(bar().dataset.engaged).toBe("true");
  expect(bar().dataset.mode).toBe("focus");
  await expect.element(words).toHaveValue("Plan the trip");
});

test("closing the menu from the chip leaves an empty composer engaged and focused", async () => {
  await page.viewport(1200, 800);
  native.ready.mockImplementation(ready(true));
  native.read.mockResolvedValue(view("claude-code/opus"));
  const screen = await render(ModelBarStage, { profile: PROFILE });
  const bar = () => screen.container.querySelector<HTMLElement>(".work-bar")!;
  const words = screen.getByRole("textbox");
  await words.click();
  const chip = screen.getByRole("button", { name: /Model: Claude Code · Opus/u });
  await chip.click();
  await expect.element(page.getByRole("listbox")).toBeVisible();
  await chip.click();
  await expect.element(page.getByRole("listbox")).not.toBeInTheDocument();
  await expect.element(words).toHaveFocus();
  await new Promise((done) => setTimeout(done, 100));
  expect(bar().dataset.mode).toBe("focus");
});

test("a press on the words while the menu is open closes it and puts the cursor there", async () => {
  await page.viewport(1200, 800);
  native.ready.mockImplementation(ready(true));
  native.read.mockResolvedValue(view("claude-code/opus"));
  const screen = await render(ModelBarStage, { profile: PROFILE });
  const words = screen.getByRole("textbox");
  await words.click();
  await screen.getByRole("button", { name: /Model: Claude Code · Opus/u }).click();
  await expect.element(page.getByRole("listbox")).toBeVisible();
  await words.click();
  await expect.element(page.getByRole("listbox")).not.toBeInTheDocument();
  await expect.element(words).toHaveFocus();
});

test("a stored model of the retired hosted provider is never offered", async () => {
  await page.viewport(1200, 800);
  native.ready.mockImplementation(ready(true));
  native.choose.mockClear();
  const base = view("claude-code/opus");
  const hosted = entry("cloud", "claude-sonnet-5-5", "Claude Sonnet 5.5", true, ["lead"]);
  native.read.mockResolvedValue({ ...base, entries: [hosted, ...base.entries] });
  const screen = await render(ModelPicker, { profile: PROFILE, onsettings: vi.fn() });
  await screen.getByRole("button", { name: /Model: Claude Code · Opus/u }).click();
  expect(page.getByRole("tab", { name: "Unavailable" }).query()).toBeNull();
  expect(page.getByRole("tab").all()[0]!.element().getAttribute("aria-label")).toBe("Claude Code");
  expect(native.choose).not.toHaveBeenCalled();
});

test("model-only chip and rows fit a 300px panel across apps, locales, themes and keyboard without shifting", async () => {
  const { applyLanguage } = await import("$shared/lib/locale.svelte");
  const rect = (el: Element) => {
    const r = el.getBoundingClientRect();
    return {
      x: Math.round(r.x),
      y: Math.round(r.y),
      width: Math.round(r.width),
      height: Math.round(r.height),
    };
  };

  await page.viewport(1200, 800);
  native.ready.mockImplementation(ready(true));
  const base = view("claude-code/opus");
  const haiku = entry("claude_code", "haiku", "Claude Haiku", true, ["lead"]);
  const zen = entry("open_code", "zen", "OpenCode · Zen", true, ["lead"]);
  const allEntries = [haiku, zen, ...base.entries];
  const withApps = (lead: string) => ({
    ...base,
    entries: allEntries,
    effective: { ...base.effective, lead },
    providers: base.providers.map((p) =>
      p.provider === "open_code" ? { ...p, app: { state: "ready" as const, version: "1.0" } } : p,
    ),
  });

  const host = document.createElement("div");
  host.style.width = "300px";
  document.body.append(host);
  try {
    for (const theme of ["dark", "light"] as const) {
      document.documentElement.dataset.theme = theme;
      for (const locale of ["en", "de", "ru"] as const) {
        await applyLanguage(locale);
        native.read.mockResolvedValue(withApps("claude-code/haiku"));
        const screen = await render(ModelPicker, {
          target: host,
          props: { profile: PROFILE, onsettings: vi.fn() },
        });
        const trigger = screen.container.querySelector<HTMLElement>(".model-trigger")!;
        await expect.element(screen.getByText("Haiku", { exact: true })).toBeVisible();
        expect(trigger.textContent).not.toContain("Claude Code");
        const before = rect(trigger);
        expect(before.width).toBeLessThanOrEqual(300);

        // Keyboard open and close: focus returns to trigger and trigger rect is unchanged.
        trigger.focus();
        await userEvent.keyboard("{Enter}");
        await expect.element(page.getByRole("listbox")).toHaveFocus();
        await userEvent.keyboard("{Escape}");
        await expect.element(page.getByRole("listbox")).not.toBeInTheDocument();
        expect(rect(trigger)).toEqual(before);
        await screen.unmount();
      }
    }
  } finally {
    host.remove();
    document.documentElement.removeAttribute("data-theme");
    await applyLanguage("en");
  }
});
