// Fixtures use US English; the host OS locale must not change their expectations.
for (const name of ["NumberFormat", "DateTimeFormat", "RelativeTimeFormat"] as const) {
  Object.defineProperty(Intl, name, {
    value: new Proxy(Intl[name], {
      construct(target, args) {
        return Reflect.construct(target, [args[0] ?? "en-US", ...args.slice(1)]);
      },
      apply(target, receiver, args) {
        return Reflect.apply(target, receiver, [args[0] ?? "en-US", ...args.slice(1)]);
      },
    }),
  });
}

// Drafts and the other small things the chrome remembers live in this origin's
// storage, which every test file of the run shares; none may reach the next.
try {
  localStorage.clear();
} catch {
  // Storage blocked: nothing was kept.
}

// Chrome Headless Shell 159 on Windows (Playwright's chromium-headless-shell
// 1255, 159.0.8154.6) kills the renderer with EXCEPTION_BREAKPOINT when a
// document inside an iframe calls startViewTransition while any animation is
// running on the compositor thread (opacity or transform; a main-thread one
// such as background-color is safe). Every test file runs in Vitest's iframe,
// so opening a Work lift while a card or line still eases in crashed the run
// (T-776). The same page in a top-level window, Chrome 158, and the Headless
// Shell 156 do not crash, and --disable-threaded-animation avoids it: it is a
// Chromium defect, not the page. Zephium's frame runs view transitions in a
// top-level WebView2 document. Here only, the morphs take their animated
// fallbacks; macOS WebKit keeps exercising startViewTransition. Re-check when
// Playwright rolls past 159.
const agent = (
  navigator as Navigator & {
    userAgentData?: { platform: string; brands: { brand: string; version: string }[] };
  }
).userAgentData;
if (
  window.top !== window &&
  agent?.platform === "Windows" &&
  agent.brands.some(({ brand, version }) => brand === "HeadlessChrome" && version === "159")
) {
  Object.defineProperty(document, "startViewTransition", { value: undefined, configurable: true });
}
