import { existsSync, mkdirSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { join, posix } from "node:path";
import type { Plugin } from "vite";
import { alias } from "./aliases.ts";

/**
 * Fork (T-1295), tests only. phase runs every test file in a process of its own
 * and runs it again only when a file it read has changed. The normal setup reads
 * all of `src` before the first test (icons, Tailwind classes, messages), so each
 * test would depend on every file. When `ZEPHIUM_TEST_FILE` names the one file
 * that runs (scripts/fork/phase-js.mjs sets it), the setup prepares only what the
 * files that test imports can use.
 */
const root = fileURLToPath(new URL(".", import.meta.url));
const SUFFIXES = ["", ".ts", ".svelte", ".js", ".svelte.ts", "/index.ts"];
const layers = Object.keys(alias);

const TYPE_ONLY = /^[ \t]*(?:import|export)\s+type\b[^'";]*?\bfrom\s*["'][^"']+["']/gmu;
const SPECIFIERS = [
  /(?:\bfrom|\bimport)\s*\(?\s*["'`]([^"'`\n]+)["'`]/gu,
  /\bvi\.(?:mock|doMock|importActual|importMock)\b[^("']*(?:\([^"')]*)?\(\s*["'`]([^"'`\n]+)["'`]/gu,
  /\bnew URL\(\s*["'](\.[^"'\n]+)["']\s*,\s*import\.meta\.url/gu,
];
const GLOBS = /import\.meta\.glob\b[^(]*\(\s*(\[[^\]]*\]|["'][^"']*["'])/gu;

export interface OneTest {
  /** The test file, relative to `frame/`. */
  file: string;
  /** Every source file the test reaches through imports, itself included. */
  files: string[];
  /** The interface messages those files use (`m.<name>`). */
  messages: string[];
  /** Whether one of those files asks for all messages (`Object.keys(m)`). */
  everyMessage: boolean;
  /** Whether one of those files names `word`. */
  names(word: string): boolean;
}

/** The path under `frame/` a specifier points at, before suffixes; null for packages. */
function target(from: string, specifier: string): string | null {
  const clean = specifier.replace(/[?#].*$/u, "");
  const layer = layers.find((name) => clean === name || clean.startsWith(`${name}/`));
  if (layer) return `src/${layer.slice(1)}${clean.slice(layer.length)}`;
  return clean.startsWith(".") ? posix.join(posix.dirname(from), clean) : null;
}

const isFile = (path: string) => /\.\w+$/u.test(path) && existsSync(join(root, path));

function resolve(path: string): string | undefined {
  const hit = SUFFIXES.map((suffix) => path + suffix).find(isFile);
  if (hit || !path.endsWith(".js")) return hit;
  return [`${path.slice(0, -3)}.ts`].find(isFile);
}

function globbed(path: string): string[] {
  const fixed = path.slice(0, path.search(/[*{]/u)).replace(/\/[^/]*$/u, "");
  if (!existsSync(join(root, fixed))) return [];
  return readdirSync(join(root, fixed), { recursive: true, encoding: "utf8" })
    .map((name) => `${fixed}/${name.replaceAll("\\", "/")}`)
    .filter((file) => posix.matchesGlob(file, path));
}

export function reach(test: string): OneTest {
  const seen = new Map<string, string>();
  const queue = [test];
  for (let file = queue.pop(); file !== undefined; file = queue.pop()) {
    if (seen.has(file) || file.startsWith("src/shared/i18n/")) continue;
    if (!/\.(?:ts|svelte|js)$/u.test(file)) continue;
    const text = readFileSync(join(root, file), "utf8");
    seen.set(file, text);
    const code = text.replace(TYPE_ONLY, "");
    for (const pattern of SPECIFIERS)
      for (const [, specifier] of code.matchAll(pattern)) {
        const path = target(file, specifier!);
        const hit = path === null ? undefined : resolve(path);
        if (hit) queue.push(hit);
      }
    for (const [, argument] of code.matchAll(GLOBS))
      for (const [, specifier] of argument!.matchAll(/["']([^"']+)["']/gu)) {
        const path = target(file, specifier!);
        if (path !== null) queue.push(...globbed(path));
      }
  }
  const text = [...seen.values()].join("\n");
  const messages = new Set([...text.matchAll(/\bm\s*\.\s*(\w+)/gu)].map(([, name]) => name!));
  return {
    file: test,
    files: [...seen.keys()].sort(),
    messages: [...messages].sort(),
    everyMessage: /\bObject\.\w+\(\s*m\s*\)/u.test(text),
    names: (word) => new RegExp(`\\b${word}\\b`, "u").test(text),
  };
}

/** The one test file of this run, or null for a normal run. */
export const one: OneTest | null = process.env["ZEPHIUM_TEST_FILE"]
  ? reach(process.env["ZEPHIUM_TEST_FILE"])
  : null;

/** Whether the messages are loaded by name, only those the test's files use. */
export const byName = one !== null && !one.everyMessage;

/** The package cache of tests that run alone; it holds packages only, no source. */
export const CACHE = "node_modules/.vite-one";

/**
 * Headless Chrome otherwise touches files that all browsers of this PC share (the
 * NVIDIA driver's settings and its own debug.log), and phase would run every browser
 * test on its own. No frame code uses WebGL, which this turns off.
 */
export const QUIET_BROWSER = ["--use-gl=disabled", "--in-process-gpu", "--enable-logging=stderr"];

/**
 * scripts/fork/phase-test.mjs starts one small test with ZEPHIUM_TEST_PREPARE before
 * the others. That run reads all of `src`, keeps the list and fills the package cache;
 * the tests after it only read both, side by side.
 */
const preparing = one !== null && Boolean(process.env["ZEPHIUM_TEST_PREPARE"]);

export function preparedOnce(name: string, list: () => string[]): string[] {
  if (!one) return list();
  const path = join(root, CACHE, `${name}.json`);
  if (!preparing)
    return existsSync(path) ? (JSON.parse(readFileSync(path, "utf8")) as string[]) : [];
  const values = list();
  mkdirSync(join(root, CACHE), { recursive: true });
  writeFileSync(path, JSON.stringify(values));
  return values;
}

/**
 * The Svelte plugin rewrites a file in the package cache at every start, which looks
 * to phase as if any two tests disturb each other. Only the preparing run needs it.
 */
export function sharedCache(plugins: Plugin[]): Plugin[] {
  if (!one || preparing) return plugins;
  return plugins.map((plugin) =>
    plugin.name === "vite-plugin-svelte:setup-optimizer"
      ? { ...plugin, buildStart: undefined }
      : plugin,
  );
}

/** The values a test can `inject`; only the ones it names when it runs alone. */
export function provided<T extends Record<string, () => unknown>>(values: T) {
  return Object.fromEntries(
    Object.entries(values).flatMap(([name, read]) =>
      one && !one.names(name) ? [] : [[name, read()]],
    ),
  ) as { [K in keyof T]: ReturnType<T[K]> };
}

/** Tailwind looks for classes in the files the test reaches, not in all of `src`. */
export function reachedClasses(): Plugin[] {
  if (!one) return [];
  const { files } = one;
  return [
    {
      name: "zephium-test-classes",
      enforce: "pre",
      transform(code, id) {
        // `?raw` is the file as text inside a script, so nothing may be added to it.
        if (/[?&]raw\b/u.test(id)) return null;
        if (!/[\\/]src[\\/]styles[\\/]global\.css$/u.test(id.replace(/\?.*$/u, ""))) return null;
        const not = [...code.matchAll(/^@source not "\.\.\/([^"]+)";/gmu)].map(
          ([, path]) => `src/${path}`,
        );
        const sources = files.filter(
          (file) =>
            !not.some(
              (path) => posix.matchesGlob(file, path) || posix.matchesGlob(file, `${path}/**`),
            ),
        );
        return {
          code: `${code.replace('source("../")', "source(none)")}\n${sources
            .map((file) => `@source "../${file.slice("src/".length)}";`)
            .join("\n")}\n`,
          map: null,
        };
      },
    },
  ];
}
