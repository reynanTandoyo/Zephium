// Loads the frame's `playwright` package (frame/package.json devDependency).
// Linked git worktrees have no node_modules of their own, so the main
// checkout's frame folder is tried too. connectOverCDP needs no browser
// download, only the package.
import { execFileSync } from "node:child_process";
import { existsSync } from "node:fs";
import { createRequire } from "node:module";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const repoRoot = resolve(here, "..", "..", "..", "..");

function mainCheckoutRoot() {
  try {
    const common = execFileSync("git", ["rev-parse", "--path-format=absolute", "--git-common-dir"], {
      cwd: repoRoot,
      encoding: "utf8",
      stdio: ["ignore", "pipe", "ignore"],
    }).trim();
    return dirname(common);
  } catch {
    return null;
  }
}

export function frameDirectories() {
  const dirs = [];
  if (process.env.ZEPHIUM_FRAME_DIR) dirs.push(resolve(process.env.ZEPHIUM_FRAME_DIR));
  dirs.push(join(repoRoot, "frame"));
  const main = mainCheckoutRoot();
  if (main && resolve(main) !== repoRoot) dirs.push(join(main, "frame"));
  return dirs;
}

export function loadPlaywright() {
  const tried = [];
  for (const dir of frameDirectories()) {
    if (!existsSync(join(dir, "package.json"))) continue;
    tried.push(dir);
    try {
      return createRequire(join(dir, "package.json"))("playwright");
    } catch {
      // try the next candidate
    }
  }
  throw new Error(
    `playwright is not installed in any frame folder (tried ${tried.length}); ` +
      "run pnpm install in the main checkout or set ZEPHIUM_FRAME_DIR to a frame folder that has it",
  );
}
