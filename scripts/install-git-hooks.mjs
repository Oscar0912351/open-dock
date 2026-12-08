// Installerer prepare-commit-msg-hooken i Open Docks eget repo (.git/hooks),
// så commit-beskeden automatisk bliver ændringsnoterne fra changes/.
// Påvirker kun dette repo. Overskriver aldrig en hook der ikke er vores.

import { execFileSync } from "node:child_process";
import { chmodSync, existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const MARKER = "open-dock:commit-msg-from-changes";
const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const hooksDir = resolve(
  root,
  execFileSync("git", ["rev-parse", "--git-path", "hooks"], { cwd: root, encoding: "utf8" }).trim(),
);
const hookPath = join(hooksDir, "prepare-commit-msg");

const hook = `#!/bin/sh
# ${MARKER} — installeret af scripts/install-git-hooks.mjs
command -v node >/dev/null 2>&1 || exit 0
node "$(git rev-parse --show-toplevel)/scripts/commit-msg-from-changes.mjs" "$@" || true
exit 0
`;

if (existsSync(hookPath) && !readFileSync(hookPath, "utf8").includes(MARKER)) {
  console.error(`Der findes allerede en anden prepare-commit-msg-hook: ${hookPath}`);
  console.error("Den er ikke overskrevet. Flet den i hånden, hvis begge skal køre.");
  process.exit(1);
}
mkdirSync(hooksDir, { recursive: true });
writeFileSync(hookPath, hook);
chmodSync(hookPath, 0o755);
console.log(`Installeret: ${hookPath}`);
