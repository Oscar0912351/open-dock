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

const LOG_RE = /^\[(\d{4}-\d{2}-\d{2})\]\[(\d{2}:\d{2}:\d{2})\]\[([^\]]*)\]\[(ERROR|WARN|INFO|DEBUG|TRACE)\]\s?(.*)$/;
const PANIC_RE = /^\[(\d+)\]\s+thread=(.*?)\s+at=(.*?)\s+msg=([\s\S]*)$/;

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

export function filterEntries(entries: ReadonlyArray<LogEntry>, filter: LogFilter): LogEntry[] {
  if (filter === "all") return [...entries];
  if (filter === "errors") return entries.filter((e) => e.level === "error");
  return entries.filter((e) => e.level === "error" || e.level === "warn");
}

export function summarize(entries: ReadonlyArray<LogEntry>): { errors: number; warnings: number; total: number } {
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
