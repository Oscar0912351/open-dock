/** Parser til appens to logformater, så fejl-loggen kan filtreres på niveau.
 *
 *  open-dock.log (tauri-plugin-log): `[2026-11-30][20:53:33][target][INFO] tekst`
 *  panic.log (panic-hook):          `[1796063660] thread=… at=… msg=…`
 */

export type LogLevel = "error" | "warn" | "info" | "debug" | "other";

export type LogFilter = "all" | "warnings" | "errors";

export interface LogEntry {
  level: LogLevel;
  timestamp: string | null;
  target: string | null;
  message: string;
  /** Den oprindelige tekst, inkl. eventuelle fortsættelseslinjer. */
  raw: string;
}

export interface LogSourceEntry extends LogEntry {
  sourceFile: string;
  order: number;
}

export interface GroupedLogEntry {
  key: string;
  entry: LogEntry;
  sourceFile: string;
  count: number;
  rawLines: string[];
}

const LOG_RE =
  /^\[(\d{4}-\d{2}-\d{2})\]\[(\d{2}:\d{2}:\d{2})\]\[([^\]]*)\]\[(ERROR|WARN|INFO|DEBUG|TRACE)\]\s?(.*)$/;
const PANIC_RE = /^\[(\d+)\]\s+thread=(.*?)\s+at=(.*?)\s+msg=([\s\S]*)$/;
const TIMESTAMP_RE = /^(\d{4})-(\d{2})-(\d{2}) (\d{2}:\d{2}):(\d{2})$/;

const SHORT_DATE_FMT = new Intl.DateTimeFormat("da-DK", {
  day: "numeric",
  month: "short",
});

function pad(n: number): string {
  return n < 10 ? `0${n}` : String(n);
}

function fromUnixSeconds(seconds: string): string | null {
  const date = new Date(Number(seconds) * 1000);
  if (Number.isNaN(date.getTime())) return null;
  return (
    `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())} ` +
    `${pad(date.getHours())}:${pad(date.getMinutes())}:${pad(date.getSeconds())}`
  );
}

function levelFrom(raw: string): LogLevel {
  switch (raw) {
    case "ERROR":
      return "error";
    case "WARN":
      return "warn";
    case "INFO":
      return "info";
    case "DEBUG":
    case "TRACE":
      return "debug";
    default:
      return "other";
  }
}

function parseLine(raw: string): LogEntry | null {
  const log = LOG_RE.exec(raw);
  if (log) {
    return {
      level: levelFrom(log[4] ?? ""),
      timestamp: `${log[1]} ${log[2]}`,
      target: log[3] ? log[3] : null,
      message: log[5] ?? "",
      raw,
    };
  }
  const panic = PANIC_RE.exec(raw);
  if (panic) {
    return {
      level: "error",
      timestamp: fromUnixSeconds(panic[1] ?? ""),
      target: "panic",
      message: `${panic[4] ?? ""}\n${panic[2] ?? ""} · ${panic[3] ?? ""}`,
      raw,
    };
  }
  return null;
}

/** Linjer der ikke starter et nyt log-entry hører til det forrige — fx en
 *  panic-payload med linjeskift. Uden et forrige entry er de deres eget. */
export function parseLogLines(lines: ReadonlyArray<string>): LogEntry[] {
  const entries: LogEntry[] = [];
  for (const raw of lines) {
    const entry = parseLine(raw);
    if (entry) {
      entries.push(entry);
      continue;
    }
    const previous = entries.at(-1);
    if (previous) {
      previous.message += `\n${raw}`;
      previous.raw += `\n${raw}`;
    } else {
      entries.push({ level: "other", timestamp: null, target: null, message: raw, raw });
    }
  }
  return entries;
}

export function filterEntries<T extends LogEntry>(entries: ReadonlyArray<T>, filter: LogFilter): T[] {
  if (filter === "all") return [...entries];
  if (filter === "errors") return entries.filter((e) => e.level === "error");
  return entries.filter((e) => e.level === "error" || e.level === "warn");
}

export function summarize(entries: ReadonlyArray<LogEntry>): {
  errors: number;
  warnings: number;
  total: number;
} {
  let errors = 0;
  let warnings = 0;
  for (const entry of entries) {
    if (entry.level === "error") errors += 1;
    else if (entry.level === "warn") warnings += 1;
  }
  return { errors, warnings, total: entries.length };
}

export function entriesToText(entries: ReadonlyArray<LogEntry>): string {
  return entries.map((entry) => entry.raw).join("\n");
}

/** Samler logfiler til én tidslinje med nyeste hændelse øverst. */
export function buildLogTimeline(
  files: ReadonlyArray<{ name: string; lines: ReadonlyArray<string> }>,
): LogSourceEntry[] {
  const all: LogSourceEntry[] = [];
  let order = 0;
  for (const file of files) {
    for (const entry of parseLogLines(file.lines)) {
      all.push({ ...entry, sourceFile: file.name, order });
      order += 1;
    }
  }

  return all.sort((a, b) => {
    if (a.timestamp && b.timestamp && a.timestamp !== b.timestamp) {
      return b.timestamp.localeCompare(a.timestamp);
    }
    if (a.timestamp && !b.timestamp) return -1;
    if (!a.timestamp && b.timestamp) return 1;
    return b.order - a.order;
  });
}

/** Samler på hinanden følgende identiske hændelser til én række med gentagelsestal. */
export function collapseRepeatedEntries(entries: ReadonlyArray<LogSourceEntry>): GroupedLogEntry[] {
  const groups: GroupedLogEntry[] = [];
  for (const item of entries) {
    const prev = groups.at(-1);
    if (
      prev &&
      prev.sourceFile === item.sourceFile &&
      prev.entry.level === item.level &&
      prev.entry.target === item.target &&
      prev.entry.message === item.message
    ) {
      prev.count += 1;
      prev.rawLines.push(item.raw);
      continue;
    }
    groups.push({
      key: `${item.sourceFile}-${item.order}`,
      entry: {
        level: item.level,
        timestamp: item.timestamp,
        target: item.target,
        message: item.message,
        raw: item.raw,
      },
      sourceFile: item.sourceFile,
      count: 1,
      rawLines: [item.raw],
    });
  }
  return groups;
}

export function searchGroupedEntries(
  groups: ReadonlyArray<GroupedLogEntry>,
  query: string,
  areaLabel?: (target: string | null) => string,
): GroupedLogEntry[] {
  const needle = query.trim().toLowerCase();
  if (!needle) return [...groups];
  return groups.filter((group) => {
    const area = areaLabel ? areaLabel(group.entry.target) : "";
    return (
      group.entry.message.toLowerCase().includes(needle) ||
      (group.entry.target?.toLowerCase().includes(needle) ?? false) ||
      area.toLowerCase().includes(needle) ||
      group.sourceFile.toLowerCase().includes(needle)
    );
  });
}

/** Viser kun klokkeslæt for i dag, ellers kort dato + klokkeslæt. */
export function formatLogTime(timestamp: string | null, now = new Date()): string {
  if (!timestamp) return "";
  const match = TIMESTAMP_RE.exec(timestamp);
  if (!match) return timestamp;
  const year = Number(match[1]);
  const month = Number(match[2]);
  const day = Number(match[3]);
  const hm = match[4] ?? "";
  const sec = match[5] ?? "";

  if (
    year === now.getFullYear() &&
    month === now.getMonth() + 1 &&
    day === now.getDate()
  ) {
    return `${hm}:${sec}`;
  }
  const date = new Date(year, month - 1, day);
  return `${SHORT_DATE_FMT.format(date)} ${hm}`;
}
