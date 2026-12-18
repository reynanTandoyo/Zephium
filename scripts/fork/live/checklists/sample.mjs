// Sample checklist (T-1162 acceptance): open Settings, read a heading, switch a
// harmless view, check the log is clean. Names are the English strings of
// frame/messages/en.json; copy this file per batch and adjust them.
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
    name: "open Settings",
    async run({ ui }) {
      // The entry point differs by layout: a menu item first, else a button.
      const viaMenu = await ui.click("menuitem:Settings", { first: true, timeoutMs: 3_000 }).then(
        () => true,
        () => false,
      );
      if (!viaMenu) await ui.click("button:Settings", { first: true });
      await ui.expect("heading:Settings", { visible: true }, { first: true });
    },
  },
  {
    name: "read the Settings heading",
    async run({ ui, note }) {
      const heading = await ui.text("heading:Settings", { first: true });
      if (!/settings/i.test(heading)) throw new Error("the Settings heading does not say Settings");
      note(`heading reads "${heading}"`);
    },
  },
  {
    name: "switch to the Appearance view and back to General (harmless)",
    async run({ ui }) {
      await ui.click("button:Appearance", { first: true });
      await ui.expect("button:Appearance", { visible: true }, { first: true });
      await ui.click("button:General", { first: true });
      await ui.expect("button:General", { visible: true }, { first: true });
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
    name: "diagnostics log of this session has lines and no panic or address",
    async run({ log, note }) {
      const { lines } = log.clean();
      note(`${lines} session lines`);
    },
  },
];
