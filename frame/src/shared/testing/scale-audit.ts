/** Layout measurements for the interface-size tests, taken from real rectangles. */

const describe = (el: Element): string => {
  const own = [...el.childNodes]
    .filter((node) => node.nodeType === Node.TEXT_NODE)
    .map((node) => node.textContent?.trim() ?? "")
    .join(" ")
    .trim();
  const classes = [...el.classList].filter((name) => !name.startsWith("svelte-")).slice(0, 3);
  const setting = el.closest("[data-setting]")?.getAttribute("data-setting");
  return `${el.tagName.toLowerCase()}${classes.length ? "." + classes.join(".") : ""}${
    setting ? `[${setting}]` : ""
  }${own ? `"${own.slice(0, 24)}"` : ""}`;
};

const visible = (el: HTMLElement): boolean => {
  const style = getComputedStyle(el);
  if (style.display === "none" || style.visibility === "hidden") return false;
  const rect = el.getBoundingClientRect();
  return rect.width > 0 && rect.height > 0;
};

const overlap = (a: DOMRect, b: DOMRect): boolean =>
  Math.min(a.right, b.right) - Math.max(a.left, b.left) > 1.5 &&
  Math.min(a.bottom, b.bottom) - Math.max(a.top, b.top) > 1.5;

/** What is wrong, by element, and by how many pixels. */
export type Audit = Map<string, number>;

/**
 * What would break at a larger size: clipped text (a hidden-overflow box whose
 * content is taller or, without an ellipsis or fade, wider than the box), text
 * spilling out of its own control, siblings that overlap, and a page that
 * scrolls sideways. One-line labels that end in an ellipsis or a fade are
 * truncated on purpose and do not count.
 */
export function audit(root: HTMLElement): Audit {
  const issues: Audit = new Map();
  const flag = (what: string, by = 0) => issues.set(what, Math.max(by, issues.get(what) ?? 0));
  const viewport = document.documentElement;
  if (viewport.scrollWidth > viewport.clientWidth + 1)
    flag("document scrolls sideways", viewport.scrollWidth - viewport.clientWidth);
  for (const el of root.querySelectorAll<HTMLElement>("*")) {
    // Decorative pictures (aria-hidden, such as the theme thumbnails) clip on purpose.
    if (!visible(el) || el.closest(".sr-only, [aria-hidden=true]")) continue;
    if (el.matches(".stage, .settings-shell")) continue;
    // Visually hidden text (a clipped 1px box) is for assistive technology.
    const box = el.getBoundingClientRect();
    if (box.width < 2 || box.height < 2) continue;
    const style = getComputedStyle(el);
    const clips = style.overflowX !== "visible" || style.overflowY !== "visible";
    const scrolls = /auto|scroll/u.test(style.overflowX + style.overflowY);
    if (clips && !scrolls) {
      if (el.scrollHeight > el.clientHeight + 1)
        flag(`clips vertically: ${describe(el)}`, el.scrollHeight - el.clientHeight);
      const faded = style.textOverflow === "ellipsis" || (style.maskImage || "none") !== "none";
      if (el.scrollWidth > el.clientWidth + 1 && !faded)
        flag(`clips horizontally: ${describe(el)}`, el.scrollWidth - el.clientWidth);
    }
    if (el.matches("button, [role=tab], [role=menuitem], [role=radio], input, select, label")) {
      for (const child of el.querySelectorAll<HTMLElement>("*")) {
        if (!visible(child)) continue;
        const rect = child.getBoundingClientRect();
        const by = Math.max(box.top - rect.top, rect.bottom - box.bottom);
        if (by > 1.5) flag(`spills out of its control: ${describe(child)} in ${describe(el)}`, by);
      }
    }
    const kids = [...el.children].filter(
      (kid): kid is HTMLElement =>
        kid instanceof HTMLElement &&
        visible(kid) &&
        getComputedStyle(kid).position !== "absolute" &&
        getComputedStyle(kid).position !== "fixed",
    );
    if (kids.length > 1 && kids.length < 40 && !/grid/u.test(style.display)) {
      for (let first = 0; first < kids.length; first++)
        for (let second = first + 1; second < kids.length; second++)
          if (overlap(kids[first]!.getBoundingClientRect(), kids[second]!.getBoundingClientRect()))
            flag(`overlap: ${describe(kids[first]!)} / ${describe(kids[second]!)}`);
    }
  }
  return issues;
}

/** What a size breaks that the default size does not: an issue the default
 *  lacks, or one that is more than 1.5px worse. */
export function worse(base: Audit, size: Audit): string[] {
  return [...size]
    .filter(([what, by]) => !base.has(what) || by > base.get(what)! + 1.5)
    .map(([what, by]) => `${what}${by ? ` (+${Math.round(by * 10) / 10}px)` : ""}`)
    .sort();
}

export function heights(root: ParentNode, selector: string): number[] {
  return [...root.querySelectorAll<HTMLElement>(selector)].map(
    (el) => Math.round(el.getBoundingClientRect().height * 10) / 10,
  );
}
