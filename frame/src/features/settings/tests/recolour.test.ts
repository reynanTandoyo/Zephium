import { beforeEach, expect, it, vi } from "vitest";

const state = vi.hoisted(() => ({
  mailOn: true,
  updateAccount: vi.fn(async () => true),
  setDisplay: vi.fn(async () => ({ ok: true as const, value: null })),
  released: vi.fn(),
}));

const account = (id: string, colour: string) => ({
  id,
  display_name: `Account ${id}`,
  email: `${id}@example.com`,
  imap: { host: "imap.example.com", port: 993, security: "tls" },
  smtp: { host: "smtp.example.com", port: 465, security: "tls" },
  username: `${id}@example.com`,
  colour,
  signature: "",
  save_sent_copy: true,
});

vi.mock("$domain/mail", () => ({
  holdMailStore: () => undefined,
  releaseMailStore: state.released,
  keptMailStore: () => ({
    accountsState: "ready",
    accounts: [account("a1", "#1188AA"), account("a2", "#3b6fd4")],
    start: async () => undefined,
    loadAccounts: async () => undefined,
    updateAccount: state.updateAccount,
  }),
}));
vi.mock("$domain/calendar", () => ({
  calendar: {
    init: async () => undefined,
    calendars: () => [
      { id: "cal-1", name: "Family", color: "#1188aa" },
      { id: "cal-2", name: "Work", color: "#ff0000" },
      { id: "cal-3", name: "Plain", color: null },
    ],
    setDisplay: state.setDisplay,
  },
}));
vi.mock("$domain/preferences", () => ({
  preferences: { enabled: (feature: string) => (feature === "mail" ? state.mailOn : true) },
}));
vi.mock("$domain/tabs", () => ({ tabs: { profile: () => ({ id: "p1" }) } }));

import { recolour } from "../lib/recolour";

beforeEach(() => {
  state.mailOn = true;
  state.updateAccount.mockClear();
  state.setDisplay.mockClear();
  state.released.mockClear();
});

it("switches the accounts and calendars that used the colour", async () => {
  expect(await recolour("#1188aa", "#039be5")).toEqual({ mail: 1, calendars: 1 });
  expect(state.updateAccount).toHaveBeenCalledOnce();
  expect(state.updateAccount).toHaveBeenCalledWith(
    expect.objectContaining({
      id: "a1",
      colour: "#039be5",
      password: null,
      signature_format: "plain",
    }),
  );
  expect(state.setDisplay).toHaveBeenCalledOnce();
  expect(state.setDisplay).toHaveBeenCalledWith("cal-1", "Family", "#039be5");
  expect(state.released).toHaveBeenCalledWith("p1");
});

it("leaves mail alone while Mail is switched off", async () => {
  state.mailOn = false;
  expect(await recolour("#1188aa", "#039be5")).toEqual({ mail: 0, calendars: 1 });
  expect(state.updateAccount).not.toHaveBeenCalled();
});
