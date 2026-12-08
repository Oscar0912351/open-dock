import { useCallback, useEffect, useMemo, useState } from "react";
import type { LogFileTail } from "../../shared/bindings";
import { t } from "../../shared/i18n";
import { ipc } from "../../shared/ipc";
import { errorMessage, fireIpc, reportFailure } from "../../shared/logging";
import {
  buildLogTimeline,
  collapseRepeatedEntries,
  filterEntries,
  formatLogTime,
  searchGroupedEntries,
  summarize,
  type LogFilter,
  type LogLevel,
} from "../../shared/logLines";
import { Button } from "./Button";
import { Input } from "./Input";
import { Segmented } from "./Segmented";
import "./logViewer.css";

function areaForTarget(target: string | null): string {
  if (!target) return t("logs.area.app");
  const lower = target.toLowerCase();
  if (lower === "panic") return t("logs.area.panic");
  if (lower.includes("discord")) return t("logs.area.discord");
  if (lower.includes("system") || lower.includes("sensor")) return t("logs.area.system");
  if (lower.includes("media") || lower.includes("audio")) return t("logs.area.media");
  if (lower.includes("agent")) return t("logs.area.agents");
  if (lower.includes("weather")) return t("logs.area.weather");
  if (lower.includes("update")) return t("logs.area.update");
  if (lower.includes("tray")) return t("logs.area.tray");
  if (lower.includes("timer")) return t("logs.area.timer");
  if (lower.includes("storage") || lower.includes("config")) return t("logs.area.storage");
  if (lower === "cmd" || lower === "logs") return t("logs.area.app");
  const tail = target.split(/[:/]/).at(-1);
  return tail || t("logs.area.app");
}

function levelLabel(level: LogLevel): string {
  switch (level) {
    case "error":
      return t("logs.levelError");
    case "warn":
      return t("logs.levelWarn");
    case "info":
      return t("logs.levelInfo");
    default:
      return t("logs.levelDebug");
  }
}

function withCount(label: string, count: number): string {
  return count > 0 ? `${label} (${count})` : label;
}

/** Fejl-logvisning. Bygger kun på statiske komponenter og ipc direkte, så den
    også kan bruges på crash-skærmen hvor resten af appen er brudt sammen. */
export function LogViewer({
  maxLines = 400,
  inDrawer = false,
}: {
  maxLines?: number;
  inDrawer?: boolean;
}) {
  const [files, setFiles] = useState<LogFileTail[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [refreshing, setRefreshing] = useState(false);
  const [token, setToken] = useState(0);
  const [filter, setFilter] = useState<LogFilter>("warnings");
  const [query, setQuery] = useState("");
  const [expandedKey, setExpandedKey] = useState<string | null>(null);
  const [copied, setCopied] = useState(false);

  useEffect(() => {
    let active = true;
    ipc
      .appLogTail(maxLines)
      .then((next) => {
        if (!active) return;
        setFiles(next);
        setError(null);
      })
      .catch((reason: unknown) => {
        if (active) setError(errorMessage(reason));
      })
      .finally(() => {
        if (active) setRefreshing(false);
      });
    return () => {
      active = false;
    };
  }, [maxLines, token]);

  const load = useCallback(() => {
    setRefreshing(true);
    setToken((current) => current + 1);
  }, []);

  const loading = files === null && error === null;
  const anyTruncated = useMemo(() => (files ?? []).some((f) => f.truncated), [files]);

  const timeline = useMemo(() => buildLogTimeline(files ?? []), [files]);
  const stats = useMemo(() => summarize(timeline), [timeline]);
  const problemCount = stats.errors + stats.warnings;

  const grouped = useMemo(() => {
    const byLevel = filterEntries(timeline, filter);
    const collapsed = collapseRepeatedEntries(byLevel);
    return searchGroupedEntries(collapsed, query, areaForTarget);
  }, [timeline, filter, query]);

  const copyText = useMemo(
    () => grouped.flatMap((group) => group.rawLines).join("\n"),
    [grouped],
  );

  const filterOptions = [
    { value: "warnings" as const, label: withCount(t("logs.filterProblems"), problemCount) },
    { value: "errors" as const, label: withCount(t("logs.filterErrors"), stats.errors) },
    { value: "all" as const, label: withCount(t("logs.filterAll"), stats.total) },
  ];

  const hasQuery = query.trim().length > 0;

  return (
    <div className={`log-viewer${inDrawer ? " is-drawer" : ""}`}>
      <div className="log-controls">
        <Segmented
          options={filterOptions}
          value={filter}
          onChange={setFilter}
          fullWidth
          ariaLabel={t("logs.filterLabel")}
        />
        {!loading && stats.total > 0 && (
          <Input
            type="search"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder={t("logs.searchPlaceholder")}
            aria-label={t("logs.searchPlaceholder")}
          />
        )}
      </div>

      {error && (
        <div className="log-viewer-error" role="alert">
          {t("logs.loadFailed")}: {error}
        </div>
      )}

      {!error && loading && <p className="log-viewer-note">{t("logs.loading")}</p>}

      {!error && files !== null && (
        <div className="log-body">
          {grouped.length === 0 ? (
            <div className="log-empty">
              {stats.total === 0 ? (
                <p className="log-empty-body">{t("logs.emptyAll")}</p>
              ) : hasQuery ? (
                <>
                  <p className="log-empty-body">{t("logs.emptySearch")}</p>
                  <button
                    type="button"
                    className="cc-link-btn"
                    onClick={() => setQuery("")}
                  >
                    {t("logs.clearSearch")}
                  </button>
                </>
              ) : (
                <>
                  <p className="log-empty-title">
                    {filter === "errors" ? t("logs.emptyErrorsTitle") : t("logs.emptyTitle")}
                  </p>
                  <p className="log-empty-body">
                    {t("logs.emptyCalmBody", { total: stats.total })}
                  </p>
                  <button
                    type="button"
                    className="cc-link-btn"
                    onClick={() => setFilter("all")}
                  >
                    {t("logs.showAllEvents")}
                  </button>
                </>
              )}
            </div>
          ) : (
            <ul className="log-list">
              {grouped.map((group) => {
                const { entry, sourceFile, count, key } = group;
                const isOpen = expandedKey === key;
                const lines = entry.message.split("\n");
                const firstLine = lines[0] ?? "";
                const hasMoreLines = lines.length > 1;
                const area = areaForTarget(entry.target);
                const shortTime = formatLogTime(entry.timestamp);

                return (
                  <li
                    key={key}
                    className={`log-item is-${entry.level}${isOpen ? " is-open" : ""}`}
                  >
                    <button
                      type="button"
                      className="log-item-btn"
                      aria-expanded={isOpen}
                      onClick={() => setExpandedKey(isOpen ? null : key)}
                    >
                      <div className="log-item-head">
                        <span className="log-item-left">
                          <span className={`log-level is-${entry.level}`}>
                            {levelLabel(entry.level)}
                          </span>
                          <span className="log-area">{area}</span>
                        </span>
                        <span className="log-item-right">
                          {count > 1 && (
                            <span
                              className="log-repeat"
                              title={t("logs.repeated", { n: count })}
                            >
                              ×{count}
                            </span>
                          )}
                          {shortTime && <span className="log-time">{shortTime}</span>}
                        </span>
                      </div>
                      <p className="log-msg">
                        {firstLine}
                        {hasMoreLines && !isOpen ? " …" : ""}
                      </p>
                    </button>

                    {isOpen && (
                      <div className="log-detail">
                        <div className="log-detail-meta">
                          <span>{sourceFile}</span>
                          {entry.target && <span>· {entry.target}</span>}
                          {entry.timestamp && <span>· {entry.timestamp}</span>}
                        </div>
                        <pre className="log-detail-raw">{group.rawLines.join("\n")}</pre>
                      </div>
                    )}
                  </li>
                );
              })}
            </ul>
          )}
        </div>
      )}

      <div className="log-footer">
        <span className="log-footer-meta">
          {t("logs.newestFirst")}
          {anyTruncated ? ` · ${t("logs.truncated")}` : ""}
        </span>
        <div className="log-viewer-actions">
          <Button variant="ghost" size="sm" onClick={load} disabled={refreshing}>
            {refreshing ? t("logs.loading") : t("logs.refresh")}
          </Button>
          <Button
            variant="ghost"
            size="sm"
            disabled={copied || copyText.length === 0}
            title={copyText.length === 0 ? t("logs.nothingToCopy") : undefined}
            onClick={() => {
              navigator.clipboard
                .writeText(copyText)
                .then(() => {
                  setCopied(true);
                  setTimeout(() => setCopied(false), 2000);
                })
                .catch((reason: unknown) => reportFailure("copy_log", reason));
            }}
          >
            {copied ? t("logs.copied") : t("logs.copy")}
          </Button>
          <Button
            variant="secondary"
            size="sm"
            onClick={() => fireIpc(ipc.appOpenFolder("logs"), "app_open_folder (logs)")}
          >
            {t("logs.openFolder")}
          </Button>
        </div>
      </div>
    </div>
  );
}
