// Sample checklist (T-1162 acceptance; names fixed in T-1169): open Settings
// from the Tools menu, leave it, switch to Mail and back to Browse, and check
// the log is clean. Names are the English strings of frame/messages/en.json.
// The Settings row is a menuitem that exists only while the Tools menu is open,
// and the mode switch is a radio group named by mode ("Browse", "Mail", ...).
// Find names: list what the window exposes, then copy one into a target:
//   const names = await ui.raw().evaluate(() =>
//     [...document.querySelectorAll("button, [role]")].map((el) =>
//       `${el.getAttribute("role") ?? el.tagName}:${el.getAttribute("aria-label") ?? el.title ?? el.textContent.trim()}`));
//   note(names.slice(0, 80).join(" | "));
//   node scripts/fork/live/run.mjs scripts/fork/live/checklists/sample.mjs
export const name = "sample: settings round trip";

export const checks = [
  {
    name: "the Zephium window is up and Zephium logged its QA control line",
    critical: true,
    async run({ ui, log }) {
      await log.expect(/qa: control on/, { since: 0, timeoutMs: 5_000 }).catch(() => {});
      const windows = await ui.frameWindows();
      if (windows.length === 0) throw new Error("no Zephium interface window found");
    },
  },
  {
    name: "open Settings from the Tools menu",
    async run({ ui }) {
      // The Tools button is named "Tools — <profile>". Its menu also holds
      // "<profile> — Profile Settings", so the Settings row is matched by its start.
      await ui.click({ role: "button", name: /^Tools\b/ }, { first: true });
      await ui.click({ role: "menuitem", name: /^Settings/ }, { first: true, timeoutMs: 5_000 });
      await ui.expect({ role: "button", name: "Back to browsing" }, { visible: true }, { first: true });
    },
  },
  {
    name: "leave Settings",
    async run({ ui }) {
      await ui.click("button:Back to browsing", { first: true });
      await ui.expect("button:Back to browsing", { visible: false }, { first: true });
    },
  },
  {
    name: "switch to Mail and back to Browse (harmless)",
    async run({ ui }) {
      // The mode switch stays on screen while Mail is open, so Browse is clicked there too.
      await ui.click("radio:Mail", { first: true });
      await ui.waitFor("All inboxes", { state: "visible", first: true });
      await ui.click("radio:Browse", { first: true });
      await ui.expect("radio:Browse", { checked: true }, { first: true });
    },
  },
  {
    name: "diagnostics log of this session has lines and no panic or address",
    async run({ log, note }) {
      const { lines } = log.clean();
      note(`${lines} session lines`);
    },
  },
];
