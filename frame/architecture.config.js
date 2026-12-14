import boundaries from "eslint-plugin-boundaries";
import { fileURLToPath } from "node:url";

const element = (type) => ({ element: { type } });
const layers = ["app", "features", "session", "domain", "shared"];
const downward = layers.map((layer, at) => ({
  from: element(layer),
  allow: { to: element(layers.slice(layer === "features" ? at + 1 : at).concat("styles")) },
}));

export const architecture = {
  files: ["src/**/*.{ts,svelte}"],
  plugins: { boundaries },
  settings: {
    "boundaries/root-path": fileURLToPath(new URL(".", import.meta.url)),
    "boundaries/elements": [
      ...["features", "domain"].map((type) => ({
        type,
        pattern: `src/${type}/*`,
        capture: ["module"],
      })),
      ...["app", "session", "shared", "styles"].map((type) => ({ type, pattern: `src/${type}` })),
    ],
    "boundaries/files": [
      { category: "test", pattern: "**/*.test.ts" },
      { category: "entry", pattern: "src/entries/*.ts" },
      { category: "tool-frame-host", pattern: "src/features/assist/tests/PanelStage.svelte" },
      // Ask in full (T-793) is tested against the same app tool slot as the panel.
      { category: "tool-frame-host", pattern: "src/features/assist/tests/FullPageStage.svelte" },
    ],
    "import/resolver": {
      typescript: {
        project: fileURLToPath(new URL("./tsconfig.json", import.meta.url)),
        extensions: [".ts", ".svelte", ".js"],
      },
    },
  },
  rules: {
    "boundaries/dependencies": [
      "error",
      {
        default: "disallow",
        policies: [
          ...downward,
          // The existing utility host composes real entity views through public APIs.
          {
            from: { element: { type: "features", captured: { module: "tools" } } },
            allow: {
              to: {
                element: {
                  type: "features",
                  captured: {
                    module: [
                      "notes",
                      "tasks",
                      "history",
                      "downloads",
                      "bookmarks",
                      "reading-list",
                      "time",
                      "resources",
                      "assist",
                    ],
                  },
                },
              },
            },
          },
          // The assistant's tests mount the app's own tool frame (T-427) through the
          // tools module's public entry, so a frame menu bug cannot hide behind a stub.
          {
            from: { file: { categories: "tool-frame-host" } },
            allow: { to: { element: { type: "features", captured: { module: "tools" } } } },
          },
          // Settings edits the sites focus shuts with the same control as Time.
          {
            from: { element: { type: "features", captured: { module: "settings" } } },
            allow: { to: { element: { type: "features", captured: { module: "time" } } } },
          },
          // Mail's and Calendar's accounts and rules are set in their own Settings pages.
          {
            from: { element: { type: "features", captured: { module: "settings" } } },
            allow: {
              to: {
                element: {
                  type: "features",
                  captured: { module: ["mail", "calendar", "accounts"] },
                },
              },
            },
          },
          // One shared account form and list (T-234): Mail and Calendar add accounts
          // with it, and Mail's failure words live beside it.
          {
            from: {
              element: { type: "features", captured: { module: ["mail", "calendar"] } },
            },
            allow: { to: { element: { type: "features", captured: { module: "accounts" } } } },
          },
          // Mail previews a PDF attachment with the PDF reader's read-only view (T-708).
          {
            from: { element: { type: "features", captured: { module: "mail" } } },
            allow: { to: { element: { type: "features", captured: { module: "pdf" } } } },
          },
          // Page styles, and user scripts (T-950), are listed and removed where the
          // other per-site choices are.
          {
            from: { element: { type: "features", captured: { module: "settings" } } },
            allow: {
              to: {
                element: {
                  type: "features",
                  captured: { module: ["assist", "userscripts"] },
                },
              },
            },
          },
          // The sidebar assistant's composer borrows Work's model chip and dictation.
          {
            from: { element: { type: "features", captured: { module: "assist" } } },
            allow: { to: { element: { type: "features", captured: { module: "work" } } } },
          },
          {
            from: { element: { type: "features", captured: { module: "library" } } },
            allow: { to: { element: { type: "features", captured: { module: "downloads" } } } },
          },
          {
            from: { file: { categories: "entry" } },
            allow: { to: element(["app", "shared", "styles"]) },
          },
          {
            from: { element: { type: "features", captured: { module: "work" } } },
            allow: {
              to: {
                element: {
                  type: "features",
                  captured: {
                    module: ["tasks", "notes", "library"],
                  },
                },
              },
            },
          },
          { from: { file: { categories: "test" } }, allow: { to: element("shared") } },
          {
            to: { element: { type: ["features", "domain"], fileInternalPath: "!index.ts" } },
            disallow: { to: element(["features", "domain"]) },
            message:
              "Import the module public API (index.ts), not another module's implementation.",
          },
        ],
      },
    ],
    "boundaries/no-unknown-dependencies": "error",
    "boundaries/no-unknown-files": "error",
    "no-restricted-imports": [
      "error",
      {
        paths: [
          {
            name: "@tauri-apps/api/event",
            message: "Use scoped DOM events; generic Tauri event targets cross surface authority.",
          },
          { name: "@tauri-apps/api/core", message: "Native invocation belongs in shared/ipc." },
        ],
      },
    ],
  },
};

export const primitiveArchitecture = {
  files: ["src/shared/ui/**/*.{ts,svelte}"],
  ignores: ["**/*.test.ts"],
  rules: {
    "no-restricted-imports": [
      "error",
      {
        paths: architecture.rules["no-restricted-imports"][1].paths,
        patterns: [
          {
            regex: "(?:^\\$shared/ipc(?:/|$)|(?:^|/)ipc/)",
            message:
              "UI primitives receive props and callbacks; native transport belongs to their owner.",
          },
        ],
      },
    ],
  },
};

export const ipcArchitecture = {
  files: ["src/shared/ipc/**/*.ts"],
  rules: {
    "no-restricted-imports": [
      "error",
      {
        paths: architecture.rules["no-restricted-imports"][1].paths.filter(
          (path) => path.name !== "@tauri-apps/api/core",
        ),
      },
    ],
  },
};
