// Fork (T-1484): runs the consent library once in one document. The whole
// file is one expression: a promise of one word, refused, essential, hidden,
// none or failed. Nothing is written to the page's globals or its console.
((rules, ownRules, load) => {
  const LIMIT_MS = 15000;
  const REFUSES = /reject|refus|declin|den(y|ied)|disagree|disallow|ablehn/i;
  // Buttons that keep the essential cookies, or close a notice without a choice.
  const KEEPS = /accept|agree|allow|\bok\b|essential|necess|need|requir|mandatory|functional|strict|select|choice|custom|partial|save/i;

  const schedule = window.setTimeout.bind(window);
  const observers = new Set();
  let consent;
  let popupSeen = false;
  let bannerHidden = false;
  let stopped = false;
  let settle;
  const outcome = new Promise((resolve) => {
    settle = resolve;
  });

  // The library cannot be stopped, so it gets timers and observers that can.
  const stop = (word) => {
    if (stopped) return;
    stopped = true;
    for (const observer of [...observers]) observer.disconnect();
    try {
      consent?.domActions?.undoPrehide();
    } catch {
      // The page removed its own head; nothing is hidden any more.
    }
    settle(word);
  };
  const unlessStopped = (callback) => (...args) => (stopped ? undefined : callback(...args));
  const timeout = (callback, ms) => schedule(unlessStopped(callback), ms);
  const idle = (callback, options) => window.requestIdleCallback(unlessStopped(callback), options);
  const Observer = class extends window.MutationObserver {
    constructor(callback) {
      super(unlessStopped(callback));
      observers.add(this);
    }
    disconnect() {
      observers.delete(this);
      super.disconnect();
    }
  };
  const quiet = { log() {}, warn() {}, error() {} };

  const clicked = (steps) =>
    (steps ?? []).flatMap((step) => [
      ...[step.click, step.waitForThenClick].filter(Boolean).map(String),
      ...clicked(step.then),
      ...clicked(step.else),
      ...clicked(step.any),
    ]);
  const wordFor = (cmp) => {
    if (cmp.isCosmetic || bannerHidden) return "hidden";
    // The banner lives in a frame or on a next page, which reports for itself.
    if (cmp.isIntermediate) return "none";
    const buttons = clicked(cmp.rule?.optOut);
    if (buttons.some((button) => REFUSES.test(button))) return "refused";
    return KEEPS.test(buttons.at(-1) ?? "") ? "essential" : "refused";
  };

  // A hidden banner can leave the page locked. A page that never scrolls
  // because everything fits is left as it is.
  const scrollLocked = () => {
    const root = document.documentElement;
    const { body } = document;
    if (!body || Math.max(root.scrollHeight, body.scrollHeight) <= window.innerHeight) return false;
    const page = getComputedStyle(body);
    return (
      page.position === "fixed" ||
      page.overflowY === "hidden" ||
      getComputedStyle(root).overflowY === "hidden"
    );
  };

  // A button in a window that asks for a password or a card is never pressed.
  const asksForSecret = (element) => {
    const box = element?.closest?.(
      'dialog, [role="dialog"], [role="alertdialog"], [aria-modal="true"]',
    );
    return [
      ...(box?.querySelectorAll('input[type="password"], input[autocomplete*="cc-"]') ?? []),
    ].some((field) => field.getClientRects().length > 0);
  };

  const receive = async (message) => {
    if (stopped) return;
    if (message.type === "popupFound") {
      popupSeen = true;
    } else if (message.type === "optOutResult") {
      stop(message.result && consent.foundCmp ? wordFor(consent.foundCmp) : "failed");
    } else if (message.type === "report" && message.state.lifecycle === "nothingDetected") {
      stop("none");
    }
  };

  schedule(() => stop(popupSeen ? "failed" : "none"), LIMIT_MS);
  try {
    const module = { exports: {} };
    load(module, timeout, Observer, idle, quiet);
    const AutoConsent = module.exports.default;
    consent = new AutoConsent(receive);
    const actions = consent.domActions;
    const targets = { click: (selector) => actions.elementSelector(selector), clickElement: (element) => [element] };
    for (const [name, found] of Object.entries(targets)) {
      const act = actions[name].bind(actions);
      actions[name] = async (...args) => {
        if (stopped) return false;
        // Looked at before every click: the window may have come up meanwhile.
        if ([...found(args[0])].some(asksForSecret)) {
          stop("none");
          return false;
        }
        return act(...args);
      };
    }
    // The last step of a rule that hides the banner instead of agreeing.
    const addStyle = consent.domActions.stylesheet.bind(consent.domActions);
    consent.domActions.stylesheet = (css, id) => {
      if (id !== "zephium-hidden") return addStyle(css, id);
      bannerHidden = true;
      return !scrollLocked() || addStyle(css, id);
    };
    consent.initialize(
      {
        autoAction: "optOut",
        isMainWorld: true,
        enableCosmeticRules: true,
        enableHeuristicDetection: false,
        heuristicMode: "reject",
        enablePopupMutationObserver: false,
        logs: {
          lifecycle: false,
          rulesteps: false,
          detectionsteps: false,
          evals: false,
          errors: false,
          messages: false,
          waits: false,
        },
      },
      { autoconsent: ownRules, compact: rules },
    );
  } catch {
    stop("failed");
  }
  return outcome;
})(
  /*RULES*/,
  /*OWN*/,
  function (module, setTimeout, MutationObserver, requestIdleCallback, console) {
/*LIBRARY*/
  },
)
