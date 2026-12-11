/**
 * Prints the current Calendar view (T-728). A copy of the view under its
 * title is put at the end of the page; while the system print dialog is open
 * the print styles in CalendarPage hide everything else and let the copy's
 * scroll areas grow, so a whole day or month reaches paper. The dialog's
 * "Save as PDF" printer gives a PDF. The copy is inert and hidden from
 * assistive technology, and removed when printing ends.
 */
export function printView(
  title: string,
  source: HTMLElement,
  print: () => void = () => window.print(),
) {
  const doc = source.ownerDocument;
  doc.querySelector("[data-calendar-print]")?.remove();
  const copy = source.cloneNode(true) as HTMLElement;
  copy.removeAttribute("aria-label");
  for (const node of copy.querySelectorAll("[id]")) node.removeAttribute("id");

  const holder = doc.createElement("div");
  holder.dataset.calendarPrint = "";
  holder.setAttribute("aria-hidden", "true");
  holder.inert = true;
  const heading = doc.createElement("h1");
  heading.textContent = title;
  holder.append(heading, copy);
  doc.body.append(holder);
  doc.documentElement.dataset.calendarPrinting = "";

  const view = doc.defaultView;
  const done = () => {
    view?.removeEventListener("afterprint", done);
    holder.remove();
    delete doc.documentElement.dataset.calendarPrinting;
  };
  view?.addEventListener("afterprint", done);
  try {
    print();
  } catch {
    done();
  }
}
