/** An outside calendar file or webcal link (T-1540). Calendar asks the person
 *  before it imports or subscribes; nothing is saved here. */
export type Incoming =
  | { kind: "file"; name: string; total: number; events: { title: string; date: string }[] }
  | { kind: "subscribe"; url: string };

let waiting = $state.raw<Incoming | null>(null);

/** The outside item waiting for Calendar to ask the person about it. */
export const pending = (): Incoming | null => waiting;

/** Calendar has taken the item, or the person went elsewhere. */
export const clear = () => {
  waiting = null;
};

/** Holds an outside item until Calendar shows it. Opening Calendar is the
 *  caller's job. */
export function request(value: Incoming): void {
  waiting = value;
}
