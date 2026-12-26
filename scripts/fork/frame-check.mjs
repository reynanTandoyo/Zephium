// Fork-owned (T-1295): the "frame-check" test stage of phase.toml. The parts of
// `pnpm --dir frame run check` without its unit tests, which phase runs. The
// messages are compiled first because the other parts read them; the rest runs
// side by side, and every part runs even when another one failed.
import { spawn } from "node:child_process";
import { fileURLToPath } from "node:url";

const cwd = fileURLToPath(new URL("../../frame", import.meta.url));

function part(name, command) {
  const started = Date.now();
  return new Promise((done) => {
    const child = spawn(command, { cwd, shell: true, stdio: ["ignore", "pipe", "pipe"] });
    let output = "";
    for (const stream of [child.stdout, child.stderr])
      stream.setEncoding("utf8").on("data", (chunk) => (output += chunk));
    child.on("close", (code) => {
      if (code !== 0) console.log(`=== ${name}: ${command}\n${output}`);
      console.log(`PHASE-STEP frame-${name} ${code === 0 ? "ok" : "failed"} ${((Date.now() - started) / 1000).toFixed(1)}`);
      done(code === 0);
    });
  });
}

const messages = await part("messages", "pnpm run i18n");
const results = await Promise.all([
  part("svelte-check", "pnpm exec svelte-check --tsconfig ./tsconfig.json --fail-on-warnings"),
  part("tsc", "pnpm exec tsc6 --project tsconfig.node.json"),
  part("lint", "pnpm run lint"),
  part("stylelint", "pnpm run stylelint"),
  part("format", "pnpm run format:check"),
  part("knip", "pnpm run knip"),
]);
process.exitCode = messages && results.every(Boolean) ? 0 : 1;
