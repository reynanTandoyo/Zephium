// Fork-owned (T-1295): [test_select] js_runner of phase.toml. phase starts this
// once per test file, from frame/ or from the repository root, in place of
// "vitest":  phase-js.mjs vitest run <file> --reporter=json --outputFile=<report>
//
// A file under frame/ runs in Vitest with ZEPHIUM_TEST_FILE set, so the setup
// reads only what that file uses (frame/vitest-one.ts). Every other test file is
// written for Node's own test runner, which has no JSON report of this kind, so
// the report is written here.
// A test browser now and then freezes and writes nothing more (2026-12-26): a
// Vitest run that stays silent for six minutes is ended and started once more.
import { spawn, spawnSync } from "node:child_process";
import { existsSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const ROOT = resolve(fileURLToPath(new URL("../..", import.meta.url)));
const FRAME = join(ROOT, "frame");
const SILENT_MS = 6 * 60_000;

/** The one test file of phase's command line, its report, and who runs it. */
export function parse(args, root = ROOT) {
  const report = args.find((arg) => arg.startsWith("--outputFile="))?.slice("--outputFile=".length);
  const files = args.filter((arg) => /\.(?:test|spec)\.\w+$/.test(arg) && !arg.startsWith("-"));
  if (!report || files.length !== 1) throw new Error("phase-js: expected one test file and --outputFile");
  const file = files[0].replaceAll("\\", "/");
  return { file, report, vitest: existsSync(join(root, "frame", file)) };
}

/** Vitest's JSON report for one file, as phase reads it. */
export function report(path, passed, startTime, endTime) {
  const status = passed ? "passed" : "failed";
  return { success: passed, testResults: [{ name: path, status, startTime, endTime, assertionResults: [] }] };
}

function runVitest(file, out) {
  return new Promise((done) => {
    const vitest = join(FRAME, "node_modules", "vitest", "vitest.mjs");
    const project = file.endsWith(".component.test.ts") ? "component" : "unit";
    const args = ["run", file, `--project=${project}`, "--reporter=default", "--reporter=json", `--outputFile.json=${out}`];
    const child = spawn(process.execPath, [vitest, ...args], {
      cwd: FRAME,
      env: { ...process.env, ZEPHIUM_TEST_FILE: file },
      stdio: ["ignore", "pipe", "pipe"],
    });
    let frozen = false;
    const stop = () => {
      frozen = true;
      spawnSync("taskkill", ["/T", "/F", "/PID", String(child.pid)], { stdio: "ignore" });
    };
    let timer = setTimeout(stop, SILENT_MS);
    for (const [from, to] of [[child.stdout, process.stdout], [child.stderr, process.stderr]])
      from.on("data", (chunk) => {
        to.write(chunk);
        clearTimeout(timer);
        timer = setTimeout(stop, SILENT_MS);
      });
    child.on("close", (code) => {
      clearTimeout(timer);
      done({ code: code ?? 1, frozen });
    });
  });
}

async function main() {
  const { file, report: out, vitest } = parse(process.argv.slice(2));
  // phase.toml leaves node_modules out of what a test depends on. The lock file
  // says exactly what is in there, so reading it makes it an input of the test.
  readFileSync(join(ROOT, "pnpm-lock.yaml"));
  if (vitest) {
    let result = await runVitest(file, out);
    if (result.frozen) {
      console.log(`phase-js: ${file} was silent for ${SILENT_MS / 60_000} minutes; started once more`);
      rmSync(out, { force: true });
      result = await runVitest(file, out);
    }
    process.exitCode = result.code;
    return;
  }
  const started = Date.now();
  const { status } = spawnSync(process.execPath, ["--test", file], { cwd: ROOT, stdio: "inherit" });
  writeFileSync(out, JSON.stringify(report(join(ROOT, file), status === 0, started, Date.now())));
  process.exitCode = status ?? 1;
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) await main();
