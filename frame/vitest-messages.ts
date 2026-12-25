import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import type { Plugin } from "vite";
import { i18nLocales } from "./i18n-locales.ts";

const IMPORT = /^import .*?;?$/gmu;

/**
 * Fork (T-1188), tests only. Paraglide writes one module per message and
 * `messages/_index.js` re-exports them all, so every component test file made
 * the browser fetch about 5400 modules before its first test. This serves the
 * index as one module with the same exports. Each message still goes through
 * `i18nLocales`, whose rewrite the app build uses.
 */
export function bundledMessages(): Plugin {
  const locales = i18nLocales();
  const rewrite = locales.transform as (code: string, id: string) => { code: string } | null;
  return {
    name: "zephium-test-messages",
    enforce: "pre",
    load(id) {
      const file = id.replace(/\?.*$/u, "");
      if (!/[\\/]src[\\/]shared[\\/]i18n[\\/]messages[\\/]_index\.js$/u.test(file)) return null;
      const imports = new Set<string>();
      const bodies = [...readFileSync(file, "utf8").matchAll(/^export \* from '(.+)'/gmu)].map(
        ([, name]) => {
          const path = join(dirname(file), name!);
          const code = readFileSync(path, "utf8");
          return (rewrite(code, path)?.code ?? code).replace(IMPORT, (line) => {
            imports.add(line);
            return "";
          });
        },
      );
      return { code: [...imports, ...bodies].join("\n"), map: null };
    },
  };
}
