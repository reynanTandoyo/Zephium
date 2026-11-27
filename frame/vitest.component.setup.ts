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
