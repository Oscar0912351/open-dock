import { ipc } from "../../../shared/ipc";
import { entriesToText, filterEntries, parseLogLines, summarize } from "../../../shared/logLines";

export async function buildBugReport(appVersion: string): Promise<string> {
  const files = await ipc.appLogTail(400);
  const parsed = files.map((file) => ({
    file,
    entries: parseLogLines(file.lines),
  }));
  const allEntries = parsed.flatMap((item) => item.entries);
  const stats = summarize(allEntries);

  const header = [
    `Open Dock v${appVersion}`,
    `Tidspunkt: ${new Date().toISOString()}`,
    `Opsummering: ${stats.errors} fejl, ${stats.warnings} advarsler (${stats.total} linjer)`,
  ];

  const warningsOrErrors = parsed
    .map(({ file, entries }) => ({
      name: file.name,
      entries: filterEntries(entries, "warnings"),
    }))
    .filter((item) => item.entries.length > 0);

  if (warningsOrErrors.length > 0) {
    const body = warningsOrErrors
      .map((item) => `=== ${item.name} ===\n${entriesToText(item.entries)}`)
      .join("\n\n");
    return `${header.join("\n")}\n\n${body}`;
  }

  const recentTail = parsed
    .map(({ file, entries }) => ({
      name: file.name,
      entries: entries.slice(-40),
    }))
    .filter((item) => item.entries.length > 0);

  if (recentTail.length === 0) {
    return `${header.join("\n")}\n\nIngen loglinjer endnu.`;
  }

  const body = recentTail
    .map((item) => `=== ${item.name} (seneste) ===\n${entriesToText(item.entries)}`)
    .join("\n\n");
  return `${header.join("\n")}\n\n${body}`;
}
