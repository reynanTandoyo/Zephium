import { commands } from "$shared/ipc/bindings";
import type { MailContactV1 } from "$shared/ipc/bindings";
import { isEmailAddress } from "$shared/lib/email";
import { callMail, READ_TIMEOUT, WRITE_TIMEOUT, type MailFailure } from "./call";
import { mergeList, originsOf } from "./merge-list";
import { onMailList } from "./rules.svelte";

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

type ContactValue = Omit<ContactDraft, "key">;

function contactValue(contact: MailContactV1): ContactValue {
  return { name: contact.name ?? "", email: contact.email };
}

const contactId = (contact: ContactValue) => contact.email.trim().toLowerCase();

const sameContact = (a: ContactValue, b: ContactValue) =>
  a.name.trim() === b.name.trim() && a.email.trim() === b.email.trim();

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
  private origins = originsOf<ContactValue>([]);
  private unlisten: (() => void) | null = null;
  private refreshSequence = 0;
  /** A change arrived while the list was being read or saved. */
  private stale = false;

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

  /** Reads the stored contacts again into the draft, keeping the person's edits. */
  private async refresh() {
    if (this.state === "loading" || this.state === "saving") {
      this.stale = true;
      return;
    }
    if (this.state !== "ready") return;
    const sequence = this.sequence;
    const refresh = ++this.refreshSequence;
    const outcome = await callMail(
      () => commands.mailSavedContacts(),
      READ_TIMEOUT,
      this.lifetime.signal,
    );
    if (sequence !== this.sequence || refresh !== this.refreshSequence) return;
    if (outcome.ok !== true) return;
    // A save began meanwhile: read again once it has settled.
    if ((this.state as AddressBookState) !== "ready") {
      this.stale = true;
      return;
    }
    this.contacts = mergeList(
      this.contacts,
      this.origins,
      outcome.value.map(contactValue),
      contactId,
      sameContact,
      () => this.next++,
    );
  }

  private settle() {
    if (!this.stale) return;
    this.stale = false;
    void this.refresh();
  }

  async load() {
    this.unlisten ??= onMailList("contacts", () => void this.refresh());
    this.stale = false;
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
    this.origins.clear();
    this.contacts = outcome.value.map((contact) => {
      const key = this.next++;
      const value = contactValue(contact);
      this.origins.set(key, value);
      return { key, ...value };
    });
    this.state = "ready";
    this.settle();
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
    const sent = this.contacts;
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
      this.settle();
      return false;
    }
    this.origins = originsOf<ContactValue>(sent);
    this.saved = true;
    this.settle();
    return true;
  }

  dispose() {
    this.unlisten?.();
    this.unlisten = null;
    this.sequence++;
    this.lifetime.abort();
    this.lifetime = new AbortController();
  }
}
