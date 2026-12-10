import { commands } from "$shared/ipc/bindings";
import type { MailContactV1 } from "$shared/ipc/bindings";
import { isEmailAddress } from "$shared/lib/email";
import { callMail, READ_TIMEOUT, WRITE_TIMEOUT, type MailFailure } from "./call";

/** Mirrors the bounds `zephium-mail` enforces; Rust refuses anything beyond them. */
export const MAX_CONTACTS = 500;
export const MAX_CONTACT_NAME = 100;

export type ContactDraft = {
  /** Local identity for keyed rendering only; never sent. */
  key: number;
  name: string;
  email: string;
};

export type ContactProblem = "bad_email" | "name_too_long" | "duplicate";

/** Why a contact cannot be saved, or null when it can. */
export function contactProblem(
  contact: Pick<ContactDraft, "name" | "email">,
  others: readonly Pick<ContactDraft, "email">[] = [],
): ContactProblem | null {
  const email = contact.email.trim();
  if (!isEmailAddress(email)) return "bad_email";
  const tooLong = [...contact.name.trim()].length > MAX_CONTACT_NAME;
  // eslint-disable-next-line no-control-regex
  if (tooLong || /[\u0000-\u001f\u007f]/u.test(contact.name)) return "name_too_long";
  const lower = email.toLowerCase();
  if (others.some((other) => other.email.trim().toLowerCase() === lower)) return "duplicate";
  return null;
}

export type AddressBookState = "idle" | "loading" | "ready" | "failed" | "saving";

/**
 * The contacts saved by hand (T-703). Rust stores them and suggests them
 * first while a recipient is typed; this holds the edited list until a save
 * is accepted.
 */
export class MailAddressBook {
  contacts = $state<readonly ContactDraft[]>([]);
  state = $state<AddressBookState>("idle");
  failure = $state<MailFailure | null>(null);
  saved = $state(false);
  private next = 0;
  private sequence = 0;
  private lifetime = new AbortController();

  get full() {
    return this.contacts.length >= MAX_CONTACTS;
  }

  /** The problem of one contact against the ones above it, or null. */
  problemOf(key: number): ContactProblem | null {
    const at = this.contacts.findIndex((contact) => contact.key === key);
    if (at < 0) return null;
    return contactProblem(this.contacts[at]!, this.contacts.slice(0, at));
  }

  get valid() {
    return this.contacts.every((contact) => this.problemOf(contact.key) === null);
  }

  async load() {
    const sequence = ++this.sequence;
    this.state = "loading";
    this.failure = null;
    this.saved = false;
    const outcome = await callMail(
      () => commands.mailSavedContacts(),
      READ_TIMEOUT,
      this.lifetime.signal,
    );
    if (sequence !== this.sequence || outcome.ok === "aborted") return;
    if (!outcome.ok) {
      this.state = "failed";
      this.failure = outcome.error;
      return;
    }
    this.contacts = outcome.value.map((contact) => ({
      key: this.next++,
      name: contact.name ?? "",
      email: contact.email,
    }));
    this.state = "ready";
  }

  /** Adds a contact at the top, optionally filled in (Add to contacts). */
  add(email = "", name = "") {
    if (this.full) return;
    this.contacts = [{ key: this.next++, name, email }, ...this.contacts];
    this.saved = false;
  }

  update(key: number, patch: Partial<Omit<ContactDraft, "key">>) {
    this.contacts = this.contacts.map((contact) =>
      contact.key === key ? { ...contact, ...patch } : contact,
    );
    this.saved = false;
  }

  remove(key: number) {
    this.contacts = this.contacts.filter((contact) => contact.key !== key);
    this.saved = false;
  }

  async save(): Promise<boolean> {
    if (this.state !== "ready" || !this.valid) return false;
    const sequence = this.sequence;
    this.state = "saving";
    this.failure = null;
    const wire: MailContactV1[] = this.contacts.map((contact) => ({
      name: contact.name.trim() || null,
      email: contact.email.trim(),
    }));
    const outcome = await callMail(
      () => commands.mailSetSavedContacts(wire),
      WRITE_TIMEOUT,
      this.lifetime.signal,
    );
    if (sequence !== this.sequence || outcome.ok === "aborted") return false;
    this.state = "ready";
    if (!outcome.ok) {
      this.failure = outcome.error;
      return false;
    }
    this.saved = true;
    return true;
  }

  dispose() {
    this.sequence++;
    this.lifetime.abort();
    this.lifetime = new AbortController();
  }
}
