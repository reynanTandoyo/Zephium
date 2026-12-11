import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { cleanup, render } from "vitest-browser-svelte";
import { page } from "vitest/browser";
import "$styles/global.css";
import { disposeAllMailStores } from "$domain/mail";
import { preferences } from "$domain/preferences";
import type { MailCryptoKeyV1, MailDraftV1 } from "$shared/ipc/bindings";
import MailPage from "../components/MailPage.svelte";
import EncryptionSettings from "../components/EncryptionSettings.svelte";
import { account, body, folders, message, ok, pageOf } from "./fixtures";

const native = vi.hoisted(() => ({
  accounts: vi.fn(),
  folders: vi.fn(),
  messages: vi.fn(),
  message: vi.fn(),
  send: vi.fn(),
  contacts: vi.fn(),
  tools: vi.fn(),
  keys: vi.fn(),
  keyStatus: vi.fn(),
  importText: vi.fn(),
  remove: vi.fn(),
  accept: vi.fn(),
  setSearch: vi.fn(),
  settingGet: vi.fn(),
  keymap: vi.fn(),
}));
vi.mock("$shared/ipc/bindings", async () => {
  const { mockBindings } = await import("$shared/testing/bindings");
  return mockBindings({
    mailAccounts: native.accounts,
    mailFolders: native.folders,
    mailMessages: native.messages,
    mailMessage: native.message,
    mailSend: native.send,
    mailContacts: native.contacts,
    mailCryptoTools: native.tools,
    mailCryptoKeys: native.keys,
    mailCryptoKeyStatus: native.keyStatus,
    mailCryptoImportText: native.importText,
    mailCryptoDelete: native.remove,
    mailCryptoAccept: native.accept,
    mailCryptoSetSearch: native.setSearch,
    settingGet: native.settingGet,
    keymapEntries: native.keymap,
  });
});

beforeEach(async () => {
  // Send goes out at once, without the undo window.
  native.settingGet.mockImplementation(async (key: string) =>
    key === "mail.undo_send" ? "0" : null,
  );
  native.keymap.mockResolvedValue([]);
  // One answer for the whole file: the compose pane asks once per page.
  native.tools.mockResolvedValue(ok({ openpgp: true, smime: false, search: false }));
  await preferences.init();
});

afterEach(() => {
  cleanup();
  for (const mock of Object.values(native)) mock.mockReset();
  disposeAllMailStores();
  preferences.dispose();
});

function key(over: Partial<MailCryptoKeyV1> = {}): MailCryptoKeyV1 {
  return {
    protocol: "openpgp",
    fingerprint: "0123456789ABCDEF0123456789ABCDEF01234567",
    user_ids: ["Ann <ann@example.org>"],
    emails: ["ann@example.org"],
    secret: false,
    can_encrypt: true,
    can_sign: true,
    state: "valid",
    validity: "unknown",
    accepted: false,
    usable: false,
    created: 1_700_000_000,
    expires: null,
    ...over,
  };
}

async function startMail() {
  native.accounts.mockResolvedValue(ok([account]));
  native.folders.mockResolvedValue(ok(folders));
  native.contacts.mockResolvedValue(ok([]));
  native.send.mockResolvedValue(ok({ sent: true, saved_copy: true }));
  await render(MailPage);
}

test("the lock signs and encrypts the message, says which key is missing, and sends with it", async () => {
  native.messages.mockResolvedValue(pageOf([message(1)]));
  native.keyStatus.mockResolvedValue(
    ok({ available: true, own: true, missing: ["ann@example.org"] }),
  );
  await startMail();
  await page.getByRole("button", { name: /New message/u }).click();
  await page.getByLabelText("To", { exact: true }).fill("ann@example.org");
  await page.getByLabelText("Subject", { exact: true }).fill("Secret plan");

  await page.getByRole("button", { name: "Sign or encrypt" }).click();
  await page.getByRole("menuitemradio", { name: "Sign and encrypt" }).click();
  await expect
    .element(page.getByTestId("mail-key-status"))
    .toHaveTextContent("No usable key for: ann@example.org.");
  const [, to, , , protection] = native.keyStatus.mock.calls.at(-1)!;
  expect(to).toEqual([{ name: null, email: "ann@example.org" }]);
  expect(protection).toEqual({ protocol: "openpgp", sign: true, encrypt: true });
  await expect
    .element(page.getByRole("button", { name: "Protection: OpenPGP: Sign and encrypt" }))
    .toBeVisible();

  await page.getByRole("button", { name: "Send", exact: true }).click();
  await vi.waitFor(() => expect(native.send).toHaveBeenCalledOnce());
  const [, draft] = native.send.mock.calls[0]! as [string, MailDraftV1];
  expect(draft.protection).toEqual({ protocol: "openpgp", sign: true, encrypt: true });
});

test("a message without protection is sent without it", async () => {
  native.messages.mockResolvedValue(pageOf([message(1)]));
  await startMail();
  await page.getByRole("button", { name: /New message/u }).click();
  await page.getByLabelText("To", { exact: true }).fill("ann@example.org");
  await page.getByRole("button", { name: "Send", exact: true }).click();
  await vi.waitFor(() => expect(native.send).toHaveBeenCalledOnce());
  const [, draft] = native.send.mock.calls[0]! as [string, MailDraftV1];
  expect(draft.protection ?? null).toBeNull();
  expect(native.keyStatus).not.toHaveBeenCalled();
});

test("the reading pane says a message was encrypted and who signed it", async () => {
  const header = message(1, { subject: "Locked" });
  native.messages.mockResolvedValue(pageOf([header]));
  native.message.mockResolvedValue(
    ok(
      body(header, {
        security: {
          protocol: "openpgp",
          encrypted: true,
          problem: null,
          signature: {
            state: "good",
            fingerprint: "0123456789ABCDEF0123456789ABCDEF01234567",
            signer: "Ann <ann@example.org>",
            signer_emails: ["ann@example.org"],
            trusted: true,
            matches_sender: true,
            created: 1_700_000_000,
          },
        },
      }),
    ),
  );
  await startMail();
  await page.getByRole("button", { name: /Locked/u }).click();
  const banner = page.getByTestId("mail-security");
  await expect.element(banner).toHaveTextContent("Encrypted with OpenPGP.");
  await expect.element(banner).toHaveTextContent("Signed by Ann <ann@example.org>.");
});

test("a changed message is named as such", async () => {
  const changed = message(1, { subject: "Changed" });
  native.messages.mockResolvedValue(pageOf([changed]));
  native.message.mockResolvedValue(
    ok(
      body(changed, {
        security: {
          protocol: "smime",
          encrypted: false,
          problem: null,
          signature: {
            state: "bad",
            fingerprint: null,
            signer: null,
            signer_emails: [],
            trusted: false,
            matches_sender: false,
            created: null,
          },
        },
      }),
    ),
  );
  await startMail();
  await page.getByRole("button", { name: /Changed/u }).click();
  await expect
    .element(page.getByTestId("mail-security"))
    .toHaveTextContent("The signature does not match the message. It may have been changed.");
});

test("a message that could not be decrypted says why", async () => {
  const closed = message(1, { subject: "Closed" });
  native.messages.mockResolvedValue(pageOf([closed]));
  native.message.mockResolvedValue(
    ok(
      body(closed, {
        text: null,
        security: {
          protocol: "openpgp",
          encrypted: true,
          problem: "no_secret_key",
          signature: null,
        },
      }),
    ),
  );
  await startMail();
  await page.getByRole("button", { name: /Closed/u }).click();
  await expect
    .element(page.getByTestId("mail-security"))
    .toHaveTextContent(
      "Encrypted with OpenPGP, but it could not be opened: your secret key for it is not on this computer.",
    );
});

test("settings list keys; a pasted key is imported, another key accepted, and removing asks twice", async () => {
  const own = key({
    fingerprint: "AAAA456789ABCDEF0123456789ABCDEF01234567",
    user_ids: ["Me <me@example.org>"],
    secret: true,
    usable: true,
  });
  const ann = key();
  native.keys.mockResolvedValue(ok([own, ann]));
  native.importText.mockResolvedValue(ok({ considered: 1, imported: 1, unchanged: 0, secret: 0 }));
  native.accept.mockResolvedValue(ok(null));
  native.remove.mockResolvedValue(ok(null));
  await render(EncryptionSettings);

  await expect.element(page.getByText("Me <me@example.org>")).toBeVisible();
  await expect.element(page.getByText("Your key")).toBeVisible();
  await expect.element(page.getByText("Not verified")).toBeVisible();
  // An own key is never offered for removal.
  expect(page.getByRole("button", { name: "Remove", exact: true }).elements()).toHaveLength(1);

  await page.getByRole("button", { name: "Paste text" }).click();
  await page
    .getByLabelText("Public key or certificate (ASCII armor or PEM)")
    .fill("-----BEGIN PGP PUBLIC KEY BLOCK-----\nabc\n-----END PGP PUBLIC KEY BLOCK-----");
  await page.getByRole("button", { name: "Import", exact: true }).click();
  await vi.waitFor(() => expect(native.importText).toHaveBeenCalledOnce());
  expect(native.importText.mock.calls[0]![0]).toBe("openpgp");
  await expect.element(page.getByText("Imported: 1, unchanged: 0.")).toBeVisible();

  await page.getByRole("button", { name: "Accept", exact: true }).click();
  await vi.waitFor(() => expect(native.accept).toHaveBeenCalledWith(ann.fingerprint, true));

  await page.getByRole("button", { name: "Remove", exact: true }).click();
  expect(native.remove).not.toHaveBeenCalled();
  await page.getByRole("button", { name: "Remove for good" }).click();
  await vi.waitFor(() => expect(native.remove).toHaveBeenCalledWith("openpgp", ann.fingerprint));
});

test("settings say GnuPG is missing, and the search switch is not offered", async () => {
  native.tools.mockResolvedValue(ok({ openpgp: false, smime: false, search: false }));
  await render(EncryptionSettings);
  await expect
    .element(page.getByText("GnuPG was not found. Install Gpg4win, then open this page again."))
    .toBeVisible();
  await expect.element(page.getByRole("switch")).not.toBeInTheDocument();
  expect(native.keys).not.toHaveBeenCalled();
});
