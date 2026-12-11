/**
 * Prints one message (T-709). A copy of the reading pane, without its
 * buttons and other controls, is put at the end of the page; while the
 * system print dialog is open the print styles in MailPage hide everything
 * else, so the copy prints on as many pages as it needs, unclipped by the
 * app's scroll areas. The dialog's "Save as PDF" printer gives a PDF.
 *
 * A message drawn as HTML lives in a shadow root, which a copy does not
 * carry: its already sanitised markup is copied into a new shadow root.
 */

import { commands } from "$shared/ipc/bindings";

/** Marks parts of the reading pane that stay off paper. */
const PRINT_SKIP = "data-print-skip";
const SKIPPED = `button, [${PRINT_SKIP}]`;

/**
 * The app's own `window.print()` is locked in every privileged WebView (the
 * page print guard), so the dialog is asked of the native host (T-740). It
 * answers false when it could not open one.
 */
const nativePrint = (): Promise<boolean> => commands.framePrint();

export function printMessage(
  source: HTMLElement,
  print: () => boolean | void | Promise<boolean | void> = nativePrint,
) {
  const doc = source.ownerDocument;
  doc.querySelector("[data-mail-print]")?.remove();
  const copy = source.cloneNode(true) as HTMLElement;
  const from = [source, ...source.querySelectorAll<HTMLElement>("*")];
  const to = [copy, ...copy.querySelectorAll<HTMLElement>("*")];
  from.forEach((node, index) => {
    const twin = to[index];
    if (node.shadowRoot && twin && !twin.shadowRoot) {
      twin.attachShadow({ mode: "open" }).innerHTML = node.shadowRoot.innerHTML;
    }
  });
  for (const node of copy.querySelectorAll(SKIPPED)) node.remove();
  copy.removeAttribute("aria-label");

  const holder = doc.createElement("div");
  holder.dataset.mailPrint = "";
  holder.setAttribute("aria-hidden", "true");
  holder.append(copy);
  doc.body.append(holder);
  doc.documentElement.dataset.mailPrinting = "";

  const view = doc.defaultView;
  const done = () => {
    view?.removeEventListener("afterprint", done);
    holder.remove();
    delete doc.documentElement.dataset.mailPrinting;
  };
  view?.addEventListener("afterprint", done);
  let opened: ReturnType<typeof print>;
  try {
    opened = print();
  } catch {
    done();
    return;
  }
  if (opened === false) done();
  else if (opened instanceof Promise) {
    opened.then(
      (shown) => {
        if (shown === false) done();
      },
      () => done(),
    );
  }
}
