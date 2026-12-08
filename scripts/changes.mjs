// Ændringsnoter til "Hvad er nyt" i appen. Hver brugermærkbar ændring lægges
// som sin egen fil i changes/ (så parallelle agenter aldrig konflikter i én
// fælles fil). build-release.mjs samler dem i latest.json; publish-release.mjs
// arkiverer dem i changes/released.json + CHANGELOG.md og sletter fragmenterne
// først når releasen faktisk er udgivet.

import { existsSync, readFileSync, readdirSync, unlinkSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

export const root = join(dirname(fileURLToPath(import.meta.url)), "..");
export const changesDir = join(root, "changes");
const historyPath = join(changesDir, "released.json");
const changelogPath = join(root, "CHANGELOG.md");
export const pendingPath = join(root, "release", "pending-changes.json");

const KINDS = { ny: "new", forbedret: "improved", rettet: "fixed" };
const KIND_ORDER = ["new", "improved", "fixed"];
const KIND_HEADING = { new: "Nyt", improved: "Forbedret", fixed: "Rettet" };
const MAX_TEXT = 400;
/** Antal tidligere builds der sendes med i manifestet, så en bruger der har
    sprunget builds over stadig ser alt siden sin egen version. */
export const MANIFEST_HISTORY = 9;

function parseFragment(file) {
  return parseFragmentText(file, readFileSync(join(changesDir, file), "utf8"));
}

/** Parser ét fragment ud fra dets tekst (bruges også på stagede filer i commit-hooken). */
export function parseFragmentText(file, content) {
  const raw = content.replace(/^\uFEFF/, "").replace(/\r\n/g, "\n");
  const match = /^---\n([\s\S]*?)\n---\n([\s\S]*)$/.exec(raw);
  if (!match) throw new Error(`${file}: mangler frontmatter (---\ntype: ny|forbedret|rettet\n---)`);
  const type = /^type:\s*(\S+)\s*$/m.exec(match[1])?.[1]?.toLowerCase();
  const kind = KINDS[type];
  if (!kind) throw new Error(`${file}: type skal være ny, forbedret eller rettet (fik "${type ?? ""}")`);
  const text = match[2].split(/\s+/).filter(Boolean).join(" ");
  if (!text) throw new Error(`${file}: teksten er tom`);
  if (text.length > MAX_TEXT) throw new Error(`${file}: teksten er over ${MAX_TEXT} tegn — skriv kortere`);
  return { kind, text };
}

/** Alle ventende fragmenter. Et ugyldigt fragment stopper releasen (ingen tavse fejl). */
export function readFragments() {
  if (!existsSync(changesDir)) return { files: [], changes: [] };
  const files = readdirSync(changesDir)
    .filter((name) => name.endsWith(".md") && name.toLowerCase() !== "readme.md")
    .sort();
  return { files, changes: sortChanges(files.map(parseFragment)) };
}

export function sortChanges(changes) {
  return [...changes].sort((a, b) => KIND_ORDER.indexOf(a.kind) - KIND_ORDER.indexOf(b.kind));
}

export function readHistory() {
  if (!existsSync(historyPath)) return [];
  const history = JSON.parse(readFileSync(historyPath, "utf8"));
  if (!Array.isArray(history)) throw new Error("changes/released.json skal være et array");
  return history;
}

/** Markdown til GitHub-releasen. */
export function renderMarkdown(changes) {
  return KIND_ORDER.flatMap((kind) => {
    const items = changes.filter((c) => c.kind === kind);
    return items.length ? [`### ${KIND_HEADING[kind]}`, ...items.map((c) => `- ${c.text}`), ""] : [];
  }).join("\n").trim();
}

/** Ren tekst til manifestets notes-felt (ældre builds viser kun det felt). */
export function renderPlainText(changes) {
  return KIND_ORDER.flatMap((kind) => {
    const items = changes.filter((c) => c.kind === kind);
    return items.length ? [`${KIND_HEADING[kind]}:`, ...items.map((c) => `- ${c.text}`)] : [];
  }).join("\n");
}

function renderChangelog(history) {
  const sections = history.map((entry) => {
    const date = new Date(entry.buildId * 1000).toLocaleDateString("da-DK", {
      day: "numeric", month: "long", year: "numeric",
    });
    return `## ${entry.version} · ${date}\n\n${renderMarkdown(entry.changes)}\n`;
  });
  return [
    "# Changelog",
    "",
    "Genereret af `npm run publish` ud fra `changes/`. Redigér ikke i hånden.",
    "",
    ...sections,
  ].join("\n");
}

/** Kaldes efter en vellykket udgivelse: arkivér og ryd de fragmenter der kom med. */
export function archiveRelease({ version, buildId, files, changes }) {
  if (changes.length > 0) {
    const history = readHistory().filter((entry) => entry.buildId !== buildId);
    history.unshift({ version, buildId, changes });
    writeFileSync(historyPath, JSON.stringify(history, null, 2) + "\n");
    writeFileSync(changelogPath, renderChangelog(history));
  }
  for (const file of files) {
    const path = join(changesDir, file);
    if (existsSync(path)) unlinkSync(path);
  }
  if (existsSync(pendingPath)) unlinkSync(pendingPath);
}
