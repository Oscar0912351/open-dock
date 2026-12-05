import { useCallback, useEffect, useMemo, useState } from "react";
import type { LogFileTail } from "../../shared/bindings";
import { formatBytes } from "../../shared/format";
import { t } from "../../shared/i18n";
import { ipc } from "../../shared/ipc";
import { errorMessage, fireIpc } from "../../shared/logging";
import {
  entriesToText,
  filterEntries,
  parseLogLines,
  summarize,
  type LogFilter,
} from "../../shared/logLines";
import { Button } from "./Button";
import { Segmented } from "./Segmented";
import "./logViewer.css";

/** Fejl-logvisning. Bygger kun på statiske komponenter og ipc direkte, så den
    også kan bruges på crash-skærmen hvor resten af appen er brudt sammen. */
export function LogViewer({ maxLines = 400 }: { maxLines?: number }) {
  const [files, setFiles] = useState<LogFileTail[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [refreshing, setRefreshing] = useState(false);
  const [token, setToken] = useState(0);
  const [filter, setFilter] = useState<LogFilter>("warnings");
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

  const parsed = useMemo(
    () => (files ?? []).map((file) => ({ file, entries: parseLogLines(file.lines) })),
    [files],
  );
  const stats = useMemo(() => summarize(parsed.flatMap((item) => item.entries)), [parsed]);
  const visible = useMemo(
    () => parsed.map((item) => ({ file: item.file, entries: filterEntries(item.entries, filter) })),
    [parsed, filter],
  );
  const copyText = useMemo(
    () =>
      visible
        .filter((item) => item.entries.length > 0)
        .map((item) => `=== ${item.file.name} ===\n${entriesToText(item.entries)}`)
        .join("\n\n"),
    [visible],
  );

  const filterOptions = [
    { value: "warnings" as const, label: t("logs.filterWarnings") },
    { value: "errors" as const, label: t("logs.filterErrors") },
    { value: "all" as const, label: t("logs.filterAll") },
  ];

  return (
    <div className="log-viewer">
      <div className="log-viewer-toolbar">
        <Segmented
          options={filterOptions}
          value={filter}
          onChange={setFilter}
          ariaLabel={t("logs.filterLabel")}
        />
        <div className="log-viewer-actions">
          <Button size="sm" onClick={load} disabled={refreshing}>
            {refreshing ? t("logs.loading") : t("logs.refresh")}
          </Button>
          <Button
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
                .catch(() => {});
            }}
          >
            {copied ? t("logs.copied") : t("logs.copy")}
          </Button>
          <Button
            size="sm"
            onClick={() => fireIpc(ipc.appOpenFolder("logs"), "app_open_folder (logs)")}
          >
            {t("logs.openFolder")}
          </Button>
        </div>
      </div>

      {error && (
        <div className="log-viewer-error" role="alert">
          {t("logs.loadFailed")}: {error}
        </div>
      )}

      {!error && loading && <p className="log-viewer-note">{t("logs.loading")}</p>}

      {!error && files !== null && (
        <>
          <p className="log-viewer-summary">
            {t("logs.summary", {
              errors: stats.errors,
              warnings: stats.warnings,
              total: stats.total,
            })}
          </p>
          {visible.map(({ file, entries }) => (
            <div className="log-file" key={file.name}>
              <div className="log-file-head">
                <span className="log-file-name">{file.name}</span>
                <span className="log-file-meta">
                  {file.exists ? formatBytes(file.sizeBytes) : "—"}
                </span>
              </div>
              <div className="log-file-path">{file.path}</div>
              {file.truncated && <p className="log-viewer-note is-inset">{t("logs.truncated")}</p>}
              {!file.exists ? (
                <p className="log-viewer-note is-inset">{t("logs.missing")}</p>
              ) : entries.length === 0 ? (
                <p className="log-viewer-note is-inset">{t("logs.noMatches")}</p>
              ) : (
                <div className="log-lines">
                  {entries.map((entry, index) => (
                    <div className={`log-line is-${entry.level}`} key={`${file.name}-${index}`}>
                      {entry.timestamp && <span className="log-time">{entry.timestamp}</span>}
                      {entry.target && <span className="log-target">{entry.target}</span>}
                      <span className="log-msg">{entry.message}</span>
                    </div>
                  ))}
                </div>
              )}
            </div>
          ))}
        </>
      )}
    </div>
  );
}
