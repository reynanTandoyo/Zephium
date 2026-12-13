/**
 * A delete that waits for a second press (T-792), shared by the start view's
 * list and the History sheet. The first press arms one row; the second press
 * on the same row acts. Escape, or a press or focus that lands outside the
 * armed row, backs out. Only one row is armed at a time.
 */
export class TwoStep {
  /** The id of the armed row, or null. */
  armed = $state<string | null>(null);

  /** `row` matches the armed row's element, so a press inside it keeps it armed. */
  constructor(private readonly row: string) {}

  /** True when this press is the second one on `id`: the caller acts now. */
  press(id: string): boolean {
    if (this.armed !== id) {
      this.armed = id;
      return false;
    }
    this.armed = null;
    return true;
  }

  disarm() {
    this.armed = null;
  }

  /**
   * Listens for the ways out while a row is armed; call it from an `$effect`
   * and return what it returns. Escape is taken here and goes no further, so
   * it does not also close the sheet or the panel.
   */
  watch(): (() => void) | undefined {
    if (!this.armed) return;
    const outside = (event: Event) => {
      if (!(event.target instanceof Element) || !event.target.closest(this.row)) this.armed = null;
    };
    const escape = (event: KeyboardEvent) => {
      if (event.key !== "Escape" || event.isComposing) return;
      event.stopPropagation();
      event.preventDefault();
      this.armed = null;
    };
    document.addEventListener("focusin", outside);
    document.addEventListener("pointerdown", outside);
    document.addEventListener("keydown", escape, true);
    return () => {
      document.removeEventListener("focusin", outside);
      document.removeEventListener("pointerdown", outside);
      document.removeEventListener("keydown", escape, true);
    };
  }
}
