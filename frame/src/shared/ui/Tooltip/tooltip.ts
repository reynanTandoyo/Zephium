export interface TooltipOptions {
  label: string;
  keys?: string | string[];
}

const SHOW_DELAY_MS = 400;
const GAP = 6;
const MARGIN = 8;
const MAX_WIDTH = 280;
const POPUP_ID = "zephium-shared-tooltip";

let popup: HTMLDivElement | null = null;
let labelEl: HTMLSpanElement | null = null;
let keysEl: HTMLSpanElement | null = null;
let activeNode: HTMLElement | null = null;
let showing = false;
let timer: ReturnType<typeof setTimeout> | null = null;
let globalListenersAttached = false;

function ensurePopup(): HTMLDivElement {
  if (popup && popup.isConnected) return popup;
  const el = document.createElement("div");
  el.id = POPUP_ID;
  el.setAttribute("role", "tooltip");
  // A manual popover is shown in the browser top layer, so the tooltip paints
  // above z-index overlays and modal dialogs (T-1107). Manual: no light dismiss
  // and no focus change, so hover and keyboard behaviour stay as before.
  el.setAttribute("popover", "manual");
  el.hidden = true;
  Object.assign(el.style, {
    // Reset the UA [popover] rules (inset 0, margin auto, overflow auto).
    // inset comes first so the top/left below are not cleared by it.
    position: "fixed",
    inset: "auto",
    top: "0px",
    left: "0px",
    margin: "0",
    overflow: "visible",
    zIndex: "100",
    pointerEvents: "none",
    boxSizing: "border-box",
    maxWidth: `${MAX_WIDTH}px`,
    padding: "5px 8px",
    borderRadius: "var(--radius-control, 6px)",
    border: "1px solid var(--color-border)",
    background: "var(--color-float, var(--color-menu))",
    color: "var(--color-text)",
    boxShadow: "var(--shadow-menu)",
    fontSize: "var(--text-label, 12px)",
    lineHeight: "16px",
    display: "none",
    alignItems: "center",
    gap: "6px",
    flexWrap: "wrap",
    overflowWrap: "anywhere",
  });

  const text = document.createElement("span");
  const keys = document.createElement("span");
  Object.assign(keys.style, {
    display: "none",
    alignItems: "center",
    gap: "3px",
  });

  el.append(text, keys);
  document.body.append(el);

  popup = el;
  labelEl = text;
  keysEl = keys;
  return el;
}

function attachGlobalListeners() {
  if (globalListenersAttached) return;
  globalListenersAttached = true;
  window.addEventListener("keydown", onGlobalKeydown, true);
  window.addEventListener("scroll", hideTooltip, true);
  window.addEventListener("wheel", hideTooltip, { capture: true, passive: true });
  window.addEventListener("pointerdown", hideTooltip, true);
}

function onGlobalKeydown(event: KeyboardEvent) {
  if (event.key === "Escape" && showing) {
    event.stopPropagation();
    event.stopImmediatePropagation();
    hideTooltip();
  }
}

function clearTimer() {
  if (timer !== null) {
    clearTimeout(timer);
    timer = null;
  }
}

function renderContent(opts: TooltipOptions) {
  ensurePopup();
  if (!labelEl || !keysEl) return;
  labelEl.textContent = opts.label;
  keysEl.textContent = "";
  const list =
    typeof opts.keys === "string"
      ? opts.keys.trim()
        ? [opts.keys.trim()]
        : []
      : (opts.keys ?? []).filter((k) => k.trim().length > 0);
  if (list.length > 0) {
    keysEl.style.display = "inline-flex";
    for (const key of list) {
      const kbd = document.createElement("kbd");
      kbd.textContent = key;
      Object.assign(kbd.style, {
        display: "inline-flex",
        alignItems: "center",
        justifyContent: "center",
        boxSizing: "border-box",
        minWidth: "18px",
        height: "18px",
        padding: "0 5px",
        borderRadius: "var(--radius-inset, 4px)",
        background: "var(--color-control)",
        color: "var(--color-muted)",
        fontFamily: "var(--font-mono)",
        fontSize: "11px",
        fontWeight: "500",
        fontVariantNumeric: "tabular-nums",
      });
      keysEl.append(kbd);
    }
  } else {
    keysEl.style.display = "none";
  }
}

function positionPopup(anchor: HTMLElement) {
  const el = ensurePopup();
  const rect = anchor.getBoundingClientRect();
  const tipRect = el.getBoundingClientRect();
  const vw = window.innerWidth;
  const vh = window.innerHeight;

  let left = rect.left + rect.width / 2 - tipRect.width / 2;
  left = Math.max(MARGIN, Math.min(left, vw - tipRect.width - MARGIN));

  let top = rect.bottom + GAP;
  if (top + tipRect.height > vh - MARGIN && rect.top - GAP - tipRect.height >= MARGIN) {
    top = rect.top - GAP - tipRect.height;
  } else {
    top = Math.max(MARGIN, Math.min(top, vh - tipRect.height - MARGIN));
  }

  el.style.left = `${Math.round(left)}px`;
  el.style.top = `${Math.round(top)}px`;
}

function openTopLayer(el: HTMLElement) {
  if (typeof el.showPopover !== "function") return;
  if (el.matches(":popover-open")) return;
  el.showPopover();
}

function closeTopLayer(el: HTMLElement) {
  if (typeof el.hidePopover !== "function") return;
  if (!el.matches(":popover-open")) return;
  el.hidePopover();
}

function showNow(node: HTMLElement, opts: TooltipOptions) {
  if (!node.isConnected || !opts.label.trim()) {
    hideTooltip();
    return;
  }
  const el = ensurePopup();
  attachGlobalListeners();
  renderContent(opts);
  el.hidden = false;
  el.style.display = "inline-flex";
  // Show before positioning: the position maths measures the tooltip's box.
  openTopLayer(el);
  showing = true;
  activeNode = node;
  positionPopup(node);
}

export function hideTooltip() {
  clearTimer();
  showing = false;
  activeNode = null;
  if (popup) {
    closeTopLayer(popup);
    popup.hidden = true;
    popup.style.display = "none";
  }
}

export function tooltip(node: HTMLElement, initial: TooltipOptions) {
  let opts = initial;

  function schedule() {
    clearTimer();
    if (!opts.label.trim() || !node.isConnected) return;
    activeNode = node;
    timer = setTimeout(() => {
      timer = null;
      if (activeNode === node && node.isConnected) {
        showNow(node, opts);
      }
    }, SHOW_DELAY_MS);
  }

  function onPointerEnter(event: PointerEvent) {
    if (event.pointerType === "touch") return;
    schedule();
  }

  function onPointerLeave() {
    if (activeNode === node) hideTooltip();
  }

  function onFocus() {
    if (node.matches(":focus-visible")) {
      schedule();
    }
  }

  function onBlur() {
    if (activeNode === node) hideTooltip();
  }

  node.addEventListener("pointerenter", onPointerEnter);
  node.addEventListener("pointerleave", onPointerLeave);
  node.addEventListener("focus", onFocus);
  node.addEventListener("blur", onBlur);

  return {
    update(next: TooltipOptions) {
      opts = next;
      if (showing && activeNode === node) {
        if (!opts.label.trim()) {
          hideTooltip();
        } else {
          renderContent(opts);
          positionPopup(node);
        }
      }
    },
    destroy() {
      node.removeEventListener("pointerenter", onPointerEnter);
      node.removeEventListener("pointerleave", onPointerLeave);
      node.removeEventListener("focus", onFocus);
      node.removeEventListener("blur", onBlur);
      if (activeNode === node) hideTooltip();
    },
  };
}
