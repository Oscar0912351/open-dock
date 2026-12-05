import { useState } from "react";
import type { CrashInfo } from "../../shared/CrashBoundary";
import { useUpdateCheck } from "../../shared/hooks/useUpdateCheck";
import { t } from "../../shared/i18n";
import { ipc } from "../../shared/ipc";
import { errorMessage } from "../../shared/logging";
import { entriesToText, filterEntries, parseLogLines } from "../../shared/logLines";
import "./widgetRootCrash.css";

const MAX_CHARS = 400;
const LOG_LINES = 200;

type LogState =
  | { status: "idle" }
  | { status: "loading" }
  | { status: "ready"; text: string }
  | { status: "failed"; text: string };

/** Sidste udvej i et widget-vindue når selve roden brød sammen — står udenfor
    WidgetShell og må ikke afhænge af hooks eller struktur der kan være brudt.
    Enkelt, roligt panel med opdateringsmulighed og detaljer. */
export function WidgetRootCrash({ info }: { info: CrashInfo }) {
  const { phase, message, check } = useUpdateCheck();
  const [log, setLog] = useState<LogState>({ status: "idle" });
  const busy = phase === "checking" || phase === "downloading";
  const detail = errorMessage(info.error);
  const short = detail.length > MAX_CHARS ? `${detail.slice(0, MAX_CHARS)}…` : detail;
  let statusText: string | null = null;
  if (phase === "checking") statusText = t("crash.checking");
  else if (phase === "upToDate") statusText = t("crash.upToDate");
  else if (phase === "downloading") statusText = t("crash.downloading");
  else if (phase === "ready") statusText = t("crash.ready");
  else if (phase === "failed") {
    statusText = message ? `${t("crash.failedPrefix")}: ${message}` : t("crash.failedPrefix");
  }

  // Loggen hentes først når panelet åbnes, så selve crash-fladen ikke belastes.
  const openLog = () => {
    if (log.status !== "idle") return;
    setLog({ status: "loading" });
    ipc
      .appLogTail(LOG_LINES)
      .then((files) => {
        const entries = filterEntries(
          files.flatMap((file) => parseLogLines(file.lines)),
          "warnings",
        );
        setLog({ status: "ready", text: entriesToText(entries) });
      })
      .catch((reason: unknown) => {
        setLog({ status: "failed", text: errorMessage(reason) });
      });
  };

  let logText = t("logs.noMatches");
  if (log.status === "loading") logText = t("logs.loading");
  else if (log.status === "failed") logText = `${t("logs.loadFailed")}: ${log.text}`;
  else if (log.status === "ready" && log.text) logText = log.text;

  return (
    <div className="widget-root-crash" role="alert">
      <b>{t("crash.widgetTitle")}</b>
      <span className="widget-root-crash-hint">{t("crash.widgetHint")}</span>
      <button type="button" className="od-btn" disabled={busy} onClick={check}>
        {t("crash.checkUpdate")}
      </button>
      {statusText && <span className="widget-root-crash-status">{statusText}</span>}
      <details>
        <summary>{t("crash.details")}</summary>
        <pre className="widget-root-crash-detail">{short}</pre>
      </details>
      <details onToggle={(event) => event.currentTarget.open && openLog()}>
        <summary>{t("crash.showLog")}</summary>
        <pre className="widget-root-crash-detail">{logText}</pre>
      </details>
    </div>
  );
}
