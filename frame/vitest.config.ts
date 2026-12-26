import { globSync, readFileSync } from "node:fs";
import { defineConfig } from "vitest/config";
import { playwright } from "@vitest/browser-playwright";
import tailwindcss from "@tailwindcss/vite";
import { svelte } from "@sveltejs/vite-plugin-svelte";
import { alias } from "./aliases.ts";
import { i18nLocales } from "./i18n-locales.ts";
import { benchPhotos, webkitFootprint } from "./vitest.bench-commands.ts";
import { bundledMessages } from "./vitest-messages.ts";
import {
  CACHE,
  QUIET_BROWSER,
  one,
  preparedOnce,
  provided,
  reachedClasses,
  sharedCache,
} from "./vitest-one.ts";

// Icons are imported one module each, and Vite meets each only when a test
// first reaches it. On a cold cache (every CI runner) that re-optimises the
// dependencies mid-run and reloads the page under the running tests, so the
// whole set is named up front.
const icons = preparedOnce("icons", () =>
  [
    ...new Set(
      globSync("src/**/*.{ts,svelte}").flatMap((file) =>
        [
          ...readFileSync(file, "utf8").matchAll(/["'](@hugeicons\/core-free-icons\/\w+)["']/gu),
        ].map((match) => match[1]!),
      ),
    ),
  ].sort(),
);

export default defineConfig({
  test: {
    ...(one ? { cache: false as const } : {}),
    projects: [
      {
        resolve: { alias },
        plugins: [sharedCache(svelte()), bundledMessages(), i18nLocales({ byName: one !== null })],
        test: {
          name: "unit",
          environment: "node",
          // Cap unit workers so parallel CI/cargo builds do not starve per-test module imports.
          maxWorkers: 4,
          setupFiles: ["./vitest.setup.ts"],
          include: one ? [one.file] : ["src/**/*.test.ts", "*.test.ts"],
          exclude: ["**/*.component.test.ts"],
          restoreMocks: true,
          unstubGlobals: true,
        },
      },
      {
        resolve: { alias },
        plugins: [
          sharedCache(svelte()),
          ...reachedClasses(),
          tailwindcss(),
          bundledMessages(),
          i18nLocales({ byName: one !== null }),
        ],
        ...(one ? { cacheDir: CACHE } : {}),
        optimizeDeps: {
          ...(one ? { noDiscovery: true } : {}),
          include: [
            "@xyflow/svelte",
            "elkjs/lib/elk-worker.min.js",
            "@tiptap/core",
            "@tiptap/extension-document",
            "@tiptap/extension-paragraph",
            "@tiptap/extension-text",
            "@tiptap/extension-heading",
            "@tiptap/extension-bold",
            "@tiptap/extension-italic",
            "@tiptap/extension-code",
            "@tiptap/extension-bullet-list",
            "@tiptap/extension-ordered-list",
            "@tiptap/extension-list-item",
            "@tiptap/extension-blockquote",
            "@tiptap/extension-code-block",
            "@tiptap/extension-hard-break",
            "@tiptap/extension-strike",
            "@tiptap/extension-horizontal-rule",
            "@tiptap/pm/history",
            "@tiptap/pm/model",
            "@tiptap/pm/state",
            "@tiptap/pm/view",
            "marked",
            "@hugeicons/core-free-icons",
            ...icons,
            // Vite finds these itself in a normal run; a test alone must not write the cache.
            ...(one
              ? [
                  "@tauri-apps/api/core",
                  "@tauri-apps/api/event",
                  "@tauri-apps/api/window",
                  "bits-ui",
                  "pdf-lib",
                  "pdfjs-dist",
                ]
              : []),
          ],
        },
        test: {
          name: "component",
          provide: provided({
            privilegedPermissionsPolicy: () =>
              /const PRIVILEGED_PERMISSIONS_POLICY: &str = "([^"]+)";/u.exec(
                readFileSync(new URL("../desktop/src/lib.rs", import.meta.url), "utf8"),
              )?.[1] ?? "",
            formSubmitRuntime: () =>
              readFileSync(
                new URL(
                  "../crates/zephium-engine/src/platform/form_submit_observer.js",
                  import.meta.url,
                ),
                "utf8",
              ),
            formActionRuntime: () =>
              readFileSync(
                new URL(
                  "../crates/zephium-engine/src/platform/macos/agentic_form_diagnostic_probe.js",
                  import.meta.url,
                ),
                "utf8",
              ),
            formOracleRuntime: () =>
              readFileSync(
                new URL("../crates/zephium-engine/src/host/work_form_oracle.js", import.meta.url),
                "utf8",
              ),
            pixelPrivacyRuntime: () =>
              readFileSync(
                new URL(
                  "../crates/zephium-agentic/assets/semantic-pixel-privacy-v1.js",
                  import.meta.url,
                ),
                "utf8",
              ),
            semanticMediaRuntime: () =>
              readFileSync(
                new URL(
                  "../crates/zephium-agentic/assets/semantic-record-media-v1.js",
                  import.meta.url,
                ),
                "utf8",
              ) +
              readFileSync(
                new URL("../crates/zephium-agentic/assets/semantic-runtime-v1.js", import.meta.url),
                "utf8",
              ),
            humanWallSurvey: () =>
              readFileSync(
                new URL("../crates/zephium-agentic/assets/work-human-wall-v1.js", import.meta.url),
                "utf8",
              ),
            // Fork (T-959): the page-translation programs the engine embeds.
            pageTranslateScripts: () =>
              Object.fromEntries(
                ["collect", "apply", "show", "close"].map((name) => [
                  name,
                  readFileSync(
                    new URL(
                      `../crates/zephium-engine/src/page_translate_js/${name}.js`,
                      import.meta.url,
                    ),
                    "utf8",
                  ),
                ]),
              ),
            contentStyleSource: () =>
              readFileSync(
                new URL("../crates/zephium-engine/src/host/content_style.js", import.meta.url),
                "utf8",
              ),
            packagedStylePolicy: () => ({
              styleSource: JSON.parse(
                readFileSync(new URL("../desktop/tauri.conf.json", import.meta.url), "utf8"),
              ).app.security.csp["style-src"] as string,
              // Match the HTML style elements to which Tauri adds nonce sources.
              inlineStyleCount: ["./browser.html", "./panel.html", "./mini.html"].reduce(
                (count, path) =>
                  count +
                  (readFileSync(new URL(path, import.meta.url), "utf8").match(/<style(?:\s|>)/giu)
                    ?.length ?? 0),
                0,
              ),
            }),
          }),
          setupFiles: ["./vitest.component.setup.ts"],
          include: one ? [one.file] : ["src/**/*.component.test.ts"],
          // Playwright retires the oldest of 10,000 live requests. Parallel
          // files flood that window while a slow manual mock is still being
          // resolved, and its route is collected before it can be fulfilled.
          fileParallelism: false,
          browser: {
            enabled: true,
            headless: true,
            screenshotFailures: false,
            commands: { benchPhotos, webkitFootprint },
            // Retina is the display this chrome is drawn for, and the one
            // where a radius or a hairline can actually be judged. Dates and
            // amounts follow the browser's locale, which is the machine's own
            // (en-GB writes "13 Oct"), so the suites read one fixed locale.
            provider: playwright({
              contextOptions: { deviceScaleFactor: 2, locale: "en-US" },
              ...(one ? { launchOptions: { args: QUIET_BROWSER } } : {}),
            }),
            instances: [
              {
                browser:
                  process.env.ZEPHIUM_COMPONENT_BROWSER === "chromium" ||
                  process.env.ZEPHIUM_COMPONENT_BROWSER === "webkit"
                    ? process.env.ZEPHIUM_COMPONENT_BROWSER
                    : process.platform === "darwin"
                      ? "webkit"
                      : "chromium",
              },
            ],
          },
        },
      },
    ],
  },
});
