// Fork-owned (T-1295): test_cmd of phase.toml. `phase test-changed` picks and runs
// the tests; this script never picks any. It only adds what has to run around
// them, and fails when either part fails:
//   before  prepare the browser tests' package cache
//   after   bindings-drift: the desktop's tests rewrite the generated contracts
//   after   the vendored forks' own unit tests, which the root workspace leaves
//           out, so phase does not find them
// phase runs each task's own check after this, unless its tests really ran here.
import { spawn } from "node:child_process";
import { appendFileSync, existsSync, readFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const ROOT = resolve(fileURLToPath(new URL("../..", import.meta.url)));
const WARM_TEST = "src/shared/ui/RenderBoundary/tests/RenderBoundary.component.test.ts";
const CONTRACTS = ["bindings.ts", "work-constants.ts", "theme-presets.json"].map(
  (name) => `frame/src/shared/ipc/${name}`,
);
// The switches each fork's tests need on Windows (its FORK.toml gate). The adblock
// defaults turn on upstream's single-thread mode, which no production graph uses.
const FORKS = {
  adblock: "--no-default-features --features full-regex-handling,css-validation,embedded-domain-resolver",
  tauri: "",
  "tauri-runtime-wry": "",
  wry: "",
};

/** `PHASE-STEP <unit> <ok|failed|skipped> <seconds>` lines as unit -> result. */
export function readSteps(output) {
  const steps = new Map();
  for (const [, unit, result] of output.matchAll(/^PHASE-STEP (\S+) (ok|failed|skipped) [\d.]+\s*$/gm))
    steps.set(unit, result);
  return steps;
}

/** Whether every test a task's check names ran and passed in this run. */
export function covered(verify, steps) {
  const crate = /^cargo test -p (?<crate>[a-z-]+)(?<lib> --lib)? --locked(?: [A-Za-z0-9_:]+)?$/.exec(verify)?.groups;
  if (crate) {
    const prefix = `rust:${crate.crate}:${crate.lib ? "lib:" : ""}`;
    const units = [...steps].filter(([unit]) => unit.startsWith(prefix));
    return units.length > 0 && units.every(([, result]) => result === "ok");
  }
  const files = /^pnpm --dir frame exec vitest run --project (?:unit|component)((?: \S+\.test\.ts)+)$/.exec(verify)?.[1];
  if (!files) return false;
  return files.trim().split(" ").every((file) => steps.get(`js:frame/${file}`) === "ok");
}

/** Whether a line may show a build secret; a test whose name has the word is fine. */
export function hidden(line) {
  return /SECRET/i.test(line) && !/^(?:test [\w:]+(?: - should panic)? \.\.\.|PHASE-STEP )/.test(line);
}

/** Runs a command, passing its output on without lines that may show a secret. */
function run(command, env = {}) {
  return new Promise((done) => {
    const child = spawn(command, { cwd: ROOT, shell: true, env: { ...process.env, ...env }, stdio: ["ignore", "pipe", "pipe"] });
    let output = "";
    for (const stream of [child.stdout, child.stderr]) {
      let rest = "";
      const pass = (line) => {
        if (hidden(line)) return;
        output += `${line}\n`;
        console.log(line);
      };
      stream.setEncoding("utf8").on("data", (chunk) => {
        const lines = (rest + chunk).split(/\r?\n/);
        rest = lines.pop();
        lines.forEach(pass);
      });
      stream.on("end", () => rest && pass(rest));
    }
    child.on("error", (error) => console.log(String(error)));
    child.on("close", (code) => done({ ok: code === 0, output }));
  });
}

async function step(name, command) {
  console.log(`=== ${name}: ${command}`);
  const started = Date.now();
  const { ok } = await run(command);
  console.log(`PHASE-STEP ${name} ${ok ? "ok" : "failed"} ${((Date.now() - started) / 1000).toFixed(1)}`);
  return ok;
}

/**
 * Many browser tests start at once, and each would build the package cache on its
 * own. This small one fills it first (frame/vitest-one.ts); it takes seconds when
 * nothing changed. When it fails, phase's own run shows why.
 */
function prepareBrowserTests() {
  console.log("=== preparing the browser tests' package cache");
  return run(`pnpm --dir frame exec vitest run --project component ${WARM_TEST}`, {
    ZEPHIUM_TEST_FILE: WARM_TEST,
    ZEPHIUM_TEST_PREPARE: "1",
  });
}

async function main() {
  await prepareBrowserTests();
  const tests = await run("phase test-changed");
  const results = [tests.ok, await step("bindings-drift", `git diff --exit-code --stat -- ${CONTRACTS.join(" ")}`)];
  for (const [fork, options] of Object.entries(FORKS))
    results.push(
      await step(
        `vendor-test:${fork}`,
        `cargo test --config scripts/fork/fork-tests.toml --locked --manifest-path vendor/${fork}/Cargo.toml --target-dir target/forks --lib ${options}`.trim(),
      ),
    );
  const checks = process.env.PHASE_TASK_CHECKS_PATH;
  const report = process.env.PHASE_COVERED_CHECKS_PATH;
  if (checks && report && existsSync(checks)) {
    const steps = readSteps(tests.output);
    const done = readFileSync(checks, "utf8").split(/\r?\n/).filter(Boolean).map((line) => JSON.parse(line))
      .filter(({ verify }) => covered(verify.trim(), steps));
    if (done.length > 0) appendFileSync(report, `${done.map(({ task }) => task).join("\n")}\n`);
    console.log(`task checks covered by this run: ${done.length}`);
  }
  process.exitCode = results.every(Boolean) ? 0 : 1;
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) await main();
