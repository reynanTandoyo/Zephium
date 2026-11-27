/**
 * Loads all calendar parts of one message (up to four) and exposes at most
 * one visible card per distinct event.
 */
import { distinctByEvent } from "./checks";
import { MailInvitation, type InvitationSource } from "./store.svelte";

const MAX_PARTS = 4;

export class MailInvitationSet {
  readonly cards: readonly MailInvitation[];

  constructor(sources: readonly InvitationSource[]) {
    this.cards = sources.slice(0, MAX_PARTS).map((source) => new MailInvitation(source));
  }

  async load(): Promise<void> {
    await Promise.all(this.cards.map((card) => card.load()));
  }

  get shown(): MailInvitation[] {
    return distinctByEvent(this.cards);
  }

  get visible(): MailInvitation[] {
    const shown = this.shown;
    if (shown.length > 0) return shown;
    const loading = this.cards.find((card) => card.state === "loading");
    if (loading) return [loading];
    return this.cards.slice(0, 1);
  }

  dispose(): void {
    for (const card of this.cards) card.dispose();
  }
}
