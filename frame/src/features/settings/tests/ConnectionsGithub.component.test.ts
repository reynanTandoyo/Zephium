import "$styles/global.css";
import { expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import { page } from "vitest/browser";
import type { WorkServerCheckV1, WorkServerRowV1 } from "$shared/ipc/bindings";
import ServerEditor from "../components/connections/ServerEditor.svelte";
import CliRow from "../components/connections/CliRow.svelte";
import { PRESETS, githubServer } from "../lib/connections";

const githubRow = (enabled = true): WorkServerRowV1 => ({
  server: {
    id: "github",
    name: "GitHub",
    transport: { kind: "http", url: "https://api.githubcopilot.com/mcp/", auth: "bearer" },
    enabled,
  },
  signed_in: false,
  secrets: ["bearer"],
});
const ghCli = { id: "gh", status: "unknown", version: null, account: null } as const;
const result = (outcome: WorkServerCheckV1["outcome"]): WorkServerCheckV1 => ({
  version: 1,
  profile: "00000000000000000000000001",
  id: "github",
  outcome,
  server_name: "GitHub",
  tools: [],
  error: null,
});

test("GitHub's preset is the official address with a token", () => {
  expect(PRESETS.find((item) => item.name === "GitHub")).toEqual({
    name: "GitHub",
    url: "https://api.githubcopilot.com/mcp/",
    auth: "bearer",
  });
  expect(githubServer([githubRow()])?.server.id).toBe("github");
  expect(githubServer([])).toBeNull();
});

test("the GitHub row offers Connect and calls back, with no claim of a connection", async () => {
  const onconnect = vi.fn();
  const screen = await render(CliRow, { id: "gh", cli: ghCli, canConnect: true, onconnect });
  await screen.getByRole("button", { name: "Connect" }).click();
  expect(onconnect).toHaveBeenCalledOnce();
  expect(screen.container.textContent).not.toMatch(/Connected|Signed/);
});

test("a saved GitHub server replaces Connect with its real state", async () => {
  const cases: [WorkServerCheckV1 | undefined, string][] = [
    [undefined, "Not checked yet"],
    [result("ready"), "Connected"],
    [result("sign_in"), "Sign in to use it"],
    [result("timeout"), "Couldn’t reach it"],
  ];
  for (const [check, text] of cases) {
    const screen = await render(CliRow, { id: "gh", cli: ghCli, server: githubRow(), check });
    await expect.element(screen.getByText(text, { exact: true })).toBeVisible();
    expect(screen.container.querySelector("button")).toBeNull();
    await screen.unmount();
  }
  const off = await render(CliRow, { id: "gh", cli: ghCli, server: githubRow(false) });
  await expect.element(off.getByText("Off", { exact: true })).toBeVisible();
});

test("Git needs no connection; Claude Code points to Settings > AI", async () => {
  const unknown = (id: "git" | "claude") => ({
    id,
    cli: { id, status: "unknown", version: null, account: null } as const,
  });
  const git = await render(CliRow, unknown("git"));
  await expect.element(git.getByText("Work needs no connection for Git")).toBeVisible();
  expect(git.container.querySelector("button")).toBeNull();
  await git.unmount();
  const onopenai = vi.fn();
  const claude = await render(CliRow, { ...unknown("claude"), onopenai });
  await claude.getByRole("button", { name: "Open AI settings" }).click();
  expect(onopenai).toHaveBeenCalledOnce();
});

test("the add-a-server editor starts on the GitHub preset with a token field and hint", async () => {
  await page.viewport(1100, 1100);
  const screen = await render(ServerEditor, {
    editing: null,
    preset: "GitHub",
    taken: [],
    saving: false,
    onpreview: async () => null,
    onsave: () => {},
    oncancel: () => {},
  });
  await expect.element(screen.getByLabelText("Name")).toHaveValue("GitHub");
  await expect
    .element(screen.getByLabelText("Address"))
    .toHaveValue("https://api.githubcopilot.com/mcp/");
  await expect.element(screen.getByLabelText("Token")).toBeVisible();
  await expect.element(screen.getByText(/personal-access-tokens/)).toBeVisible();
});
