// Fork-owned (T-1183). Which component test files reach a changed frame file?
// Vitest's own `related`/`--changed` run out of memory on this project, so this
// reads the import graph of frame/src itself (no dependencies).
//
//   node scripts/fork/affected-tests.mjs [--base <commit>] <changed file>...
//   (or one file per line on stdin)
//
// Input paths are relative to the repository (frame/src/...). Output: one test
// file per line, relative to frame/. Lines that start with "# " are notes. Exit
// code 3 means the graph cannot narrow the change: run the whole folders.
// A message catalog is narrowed by key (T-1186): the source files that name a key
// which differs from --base count as changed.
import { execFileSync } from "node:child_process";
import { existsSync, readFileSync, readdirSync } from "node:fs";
import { dirname, join, posix, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const LAYERS = ["app", "features", "session", "domain", "shared", "styles"];
// Nearly everything imports these, so a walk through their importers selects all.
const REGISTRIES = ["src/shared/ipc/bindings.ts", "src/shared/ipc/native-events.ts"];
const SUFFIXES = ["", ".ts", ".svelte", ".js", ".svelte.ts", "/index.ts"];
const isComponentTest = (file) => file.endsWith(".component.test.ts");
const isSource = (file) => /\.(ts|svelte|js)$/.test(file);
const isCatalog = (path) => /^frame\/messages\/[^/]+\.json$/.test(path);

/** Why a change cannot be narrowed, or null. */
export function wholeReason(path) {
  if (path === "pnpm-lock.yaml") return "the lockfile changed";
  if (!path.startsWith("frame/") || path.endsWith(".md")) return null;
  if (path.endsWith(".css")) return `${path} is a style`;
  if (isCatalog(path)) return null;
  if (!path.startsWith("frame/src/")) return `${path} is configuration or a build input`;
  if (path.startsWith("frame/src/shared/testing/")) return `${path} is shared test support`;
  return null;
}

function walk(frame, dir, found) {
  for (const entry of readdirSync(join(frame, dir), { withFileTypes: true })) {
    const path = `${dir}/${entry.name}`;
    if (entry.name === "node_modules" || path === "src/shared/i18n") continue;
    if (entry.isDirectory()) walk(frame, path, found);
    else found.push(path);
  }
  return found;
}

function globPattern(pattern) {
  let source = "";
  for (let i = 0; i < pattern.length; i++) {
    const char = pattern[i];
    if (pattern.startsWith("**/", i)) {
      source += "(?:.*/)?";
      i += 2;
    } else if (char === "*") source += "[^/]*";
    else if (char === "{") {
      const end = pattern.indexOf("}", i);
      source += `(?:${pattern.slice(i + 1, end).split(",").join("|")})`;
      i = end;
    } else source += char.replace(/[.+?^$()|[\]\\]/g, "\\$&");
  }
  return new RegExp(`^${source}$`);
}

/** The path under frame/ a specifier points at, before suffixes; null for packages. */
function base(from, specifier) {
  const clean = specifier.replace(/[?#].*$/, "");
  const alias = clean.match(/^\$(\w+)(\/.*)?$/);
  if (alias) return LAYERS.includes(alias[1]) ? `src/${alias[1]}${alias[2] ?? ""}` : null;
  return clean.startsWith(".") ? posix.join(posix.dirname(from), clean) : null;
}

function dependencies(from, text, known, files) {
  const found = new Set();
  const add = (specifier) => {
    const path = base(from, specifier);
    if (path === null) return;
    const hit =
      SUFFIXES.map((suffix) => path + suffix).find((candidate) => known.has(candidate)) ??
      (path.endsWith(".js") && known.has(`${path.slice(0, -3)}.ts`)
        ? `${path.slice(0, -3)}.ts`
        : undefined);
    if (hit) found.add(hit);
  };
  const code = text.replace(
    /^[ \t]*(?:import|export)\s+type\b[^'";]*?\bfrom\s*["'][^"']+["']/gm,
    "",
  );
  const patterns = [
    /(?:\bfrom|\bimport)\s*\(?\s*["'`]([^"'`$\n]*(?:\$\w+\/[^"'`\n]*)?)["'`]/g,
    /\bvi\.(?:mock|doMock|importActual|importMock)\b[^("']*(?:\([^"')]*)?\(\s*["'`]([^"'`\n]+)["'`]/g,
    /\bnew URL\(\s*["'](\.[^"'\n]+)["']\s*,\s*import\.meta\.url/g,
  ];
  for (const pattern of patterns) for (const match of code.matchAll(pattern)) add(match[1]);
  for (const match of code.matchAll(/import\.meta\.glob\b[^(]*\(\s*(\[[^\]]*\]|["'][^"']*["'])/g)) {
    for (const [, specifier] of match[1].matchAll(/["']([^"']+)["']/g)) {
      const path = base(from, specifier);
      if (path === null) continue;
      const wanted = globPattern(path);
      for (const file of files) if (wanted.test(file)) found.add(file);
    }
  }
  return found;
}

/**
 * The message keys added, removed or changed between the base and now.
 * Throws when either side cannot be read or parsed.
 */
function changedKeys(frame, path, readBase) {
  const parse = (text) => new Map(Object.entries(JSON.parse(text)).map(([k, v]) => [k, JSON.stringify(v)]));
  const before = parse(readBase(path));
  const now = parse(readFileSync(join(frame, path.slice("frame/".length)), "utf8"));
  return [...new Set([...before.keys(), ...now.keys()])].filter(
    (key) => key !== "$schema" && before.get(key) !== now.get(key),
  );
}

/**
 * `changed` are repository paths; returns test paths relative to the frame folder.
 * `readBase` returns a repository file's text at the base commit.
 */
export function affectedTests(frame, changed, { readBase } = {}) {
  const paths = changed.map((path) => path.trim().replaceAll("\\", "/")).filter(Boolean);
  for (const path of paths) {
    const why = wholeReason(path);
    if (why) return { whole: why, tests: [], notes: [] };
  }
  const keys = new Set();
  for (const path of paths.filter(isCatalog)) {
    try {
      for (const key of changedKeys(frame, path, readBase)) keys.add(key);
    } catch {
      return { whole: `${path} is a message catalog that cannot be compared`, tests: [], notes: [] };
    }
  }
  const starts = paths
    .filter((path) => path.startsWith("frame/src/"))
    .map((path) => path.slice("frame/".length));
  const files = walk(frame, "src", []);
  // A deleted file stays a target, so whatever still imports it is selected.
  const known = new Set([...files, ...starts]);
  const importers = new Map();
  const escaped = [...keys].map((key) => key.replace(/[.*+?^${}()|[\]\\]/g, "\\$&"));
  const usesKey = keys.size > 0 ? new RegExp(`(?<![\\w$])(?:${escaped.join("|")})(?![\\w$])`) : null;
  const users = [];
  for (const file of files) {
    if (!isSource(file)) continue;
    const text = readFileSync(join(frame, file), "utf8");
    if (usesKey?.test(text)) users.push(file);
    for (const target of dependencies(file, text, known, files)) {
      if (!importers.has(target)) importers.set(target, []);
      importers.get(target).push(file);
    }
  }
  const tests = new Set();
  const notes = [];
  const seen = new Set();
  const queue = [];
  if (keys.size > 0) notes.push(`${keys.size} message key(s) changed, used by ${users.length} file(s)`);
  for (const start of [...starts, ...users]) {
    if (REGISTRIES.includes(start)) {
      notes.push(`${start} is a registry: only its own tests are selected`);
      const own = `${posix.dirname(start)}/`;
      for (const file of files) if (file.startsWith(own) && isComponentTest(file)) tests.add(file);
    } else queue.push(start);
  }
  while (queue.length > 0) {
    const file = queue.pop();
    if (seen.has(file)) continue;
    seen.add(file);
    if (isComponentTest(file) && existsSync(join(frame, file))) tests.add(file);
    queue.push(...(importers.get(file) ?? []));
  }
  return { whole: null, tests: [...tests].sort(), notes };
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const args = process.argv.slice(2);
  const commit = args[0] === "--base" ? args.splice(0, 2)[1] : null;
  const changed = args.length > 0 ? args : readFileSync(0, "utf8").split(/\r?\n/);
  const frame = join(dirname(fileURLToPath(import.meta.url)), "..", "..", "frame");
  const readBase = (path) => {
    if (!commit) throw new Error("no base commit");
    return execFileSync("git", ["show", `${commit}:${path}`], {
      cwd: dirname(resolve(frame)),
      encoding: "utf8",
      stdio: ["ignore", "pipe", "ignore"],
      maxBuffer: 64 * 1024 * 1024,
    });
  };
  const { whole, tests, notes } = affectedTests(frame, changed, { readBase });
  for (const note of notes) console.log(`# ${note}`);
  if (whole) {
    console.log(`# whole folders: ${whole}`);
    process.exitCode = 3;
  } else for (const test of tests) console.log(test);
}
