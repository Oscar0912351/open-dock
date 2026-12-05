import { useEffect, useState } from "react";
import type { CrashInfo } from "../../shared/CrashBoundary";
import { formatCrashDetails } from "../../shared/crashDetails";
import { useUpdateCheck } from "../../shared/hooks/useUpdateCheck";
import { t } from "../../shared/i18n";
import { ipc } from "../../shared/ipc";
import { fireIpc } from "../../shared/logging";
import { Button } from "./Button";
import { LogViewer } from "./LogViewer";
import "./controlCrash.css";

function statusText(phase: string, message: string | null): string | null {
  switch (phase) {
    case "checking":
      return t("crash.checking");
    case "upToDate":
      return t("crash.upToDate");
    case "downloading":
      return t("crash.downloading");
    case "ready":
      return t("crash.ready");
    case "failed":
      return message ? `${t("crash.failedPrefix")}: ${message}` : t("crash.failedPrefix");
    default:
      return null;
  }
}

/** Sidste udvej i kontrolcentret: hele visningen brød sammen, så fladen her
    bygger kun på statiske komponenter og ipc direkte — ikke på store eller
    hooks der kan være brudt sammen med resten. */
export function ControlCrash({ info }: { info: CrashInfo }) {
  const { phase, message, status, check } = useUpdateCheck();
  const [version, setVersion] = useState("—");
  const [copied, setCopied] = useState(false);
  const [started, setStarted] = useState(false);
  const [logOpen, setLogOpen] = useState(false);

  useEffect(() => {
    let active = true;
    ipc
      .appStatus()
      .then((s) => {
        if (active) setVersion(s.version || "—");
      })
      .catch(() => {});
    return () => {
      active = false;
    };
  }, []);

  const details = formatCrashDetails({
    context: "control-root",
    error: info.error,
    componentStack: info.componentStack,
    version: status?.version ?? version,
  });
  const text = statusText(phase, message);

  return (
    <div className="control-crash col" role="alert">
      <h1 className="control-crash-title">{t("crash.controlTitle")}</h1>
      <p className="control-crash-hint">{t("crash.controlHint")}</p>
      <div className="control-crash-actions row">
        {phase === "ready" ? (
          <Button
            variant="primary"
            onClick={() => fireIpc(ipc.updateInstall(), "update_install")}
          >
            {t("crash.installRestart")}
          </Button>
        ) : (
          <Button
            variant="primary"
            disabled={started && (phase === "checking" || phase === "downloading")}
            onClick={() => {
              setStarted(true);
              check();
            }}
          >
            {t("crash.checkUpdate")}
          </Button>
        )}
        <Button onClick={() => location.reload()}>{t("crash.reload")}</Button>
        <Button onClick={() => fireIpc(ipc.appOpenFolder("logs"), "app_open_folder (logs)")}>
          {t("crash.openLogs")}
        </Button>
        <Button
          disabled={copied}
          onClick={() => {
            navigator.clipboard
              .writeText(details)
              .then(() => {
                setCopied(true);
                setTimeout(() => setCopied(false), 2000);
              })
              .catch(() => {});
          }}
        >
          {copied ? t("crash.copied") : t("crash.copyDetails")}
        </Button>
      </div>
      {started && text && (
        <p className="control-crash-status" aria-live="polite">
          {text}
        </p>
      )}
      <pre className="control-crash-details">{details}</pre>
      <details
        className="control-crash-log"
        onToggle={(event) => setLogOpen(event.currentTarget.open)}
      >
        <summary>{t("crash.showLog")}</summary>
        {logOpen && <LogViewer maxLines={200} />}
      </details>
    </div>
  );
}
