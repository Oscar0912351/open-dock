// prepare-commit-msg-hook for Open Dock (installeres med "npm run hooks:install").
// Er commit-beskeden tom eller push.bat's standard "chore(...): opdatering",
// erstattes den af de ændringsnoter i changes/ der er staget i denne commit.
// En besked skrevet i hånden bliver altid stående. Hooken må aldrig stoppe en
// commit: enhver fejl logges som advarsel, og beskeden efterlades urørt.

import { execFileSync } from "node:child_process";
import { readFileSync, writeFileSync } from "node:fs";
import { parseFragmentText, renderPlainText, sortChanges } from "./changes.mjs";

const AUTO_MESSAGE = /^chore\([a-z0-9_,-]+\): opdatering$/i;
const SUBJECT_MAX = 72;

function git(args) {
  return execFileSync("git", args, { encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] });
}

function stagedChanges() {
  const files = git(["diff", "--cached", "--name-only", "--diff-filter=AM", "-z", "--", "changes/"])
    .split("\0")
    .filter((path) => /^changes\/[^/]+\.md$/i.test(path) && !/\/readme\.md$/i.test(path));
  return sortChanges(files.map((path) => parseFragmentText(path, git(["show", `:${path}`]))));
}

function buildMessage(changes) {
  const type = changes.some((c) => c.kind !== "fixed") ? "feat" : "fix";
  const more = changes.length > 1 ? ` (+${changes.length - 1})` : "";
  const prefix = `${type}(open-dock): `;
  let summary = changes[0].text.replace(/\.$/, "");
  const room = SUBJECT_MAX - prefix.length - more.length;
  if (summary.length > room) summary = `${summary.slice(0, room - 1).trimEnd()}…`;
  return `${prefix}${summary}${more}\n\n${renderPlainText(changes)}\n`;
}

function main() {
  const [msgFile, source = ""] = process.argv.slice(2);
  if (!msgFile) return;
  // Merge, squash og --amend/-c har allerede en meningsfuld besked.
  if (source !== "" && source !== "message") return;

  const current = readFileSync(msgFile, "utf8");
  const written = current
    .split(/\r?\n/)
    .filter((line) => !line.startsWith("#"))
    .join("\n")
    .trim();
  if (written !== "" && !AUTO_MESSAGE.test(written)) return;

  const changes = stagedChanges();
  if (changes.length === 0) return;

  // Editor-flowet: behold gits kommentarblok under den foreslåede besked.
  const comments = current.split(/\r?\n/).filter((line) => line.startsWith("#")).join("\n");
  writeFileSync(msgFile, buildMessage(changes) + (comments ? `\n${comments}\n` : ""));
}

try {
  main();
} catch (err) {
  console.error(`[open-dock] Kunne ikke lave commit-besked fra changes/: ${err.message}`);
}
