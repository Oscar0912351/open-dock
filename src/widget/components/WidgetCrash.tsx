import { WarningCircle } from "@phosphor-icons/react";
import { useState } from "react";
import type { CrashInfo } from "../../shared/CrashBoundary";
import { useUpdateCheck } from "../../shared/hooks/useUpdateCheck";
import { t } from "../../shared/i18n";
import { errorMessage } from "../../shared/logging";
import "./states.css";
import "./widgetCrash.css";

const MAX_DETAIL_CHARS = 600;

function useStatusText(phase: string, message: string | null): string | null {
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

function Details({ info }: { info: CrashInfo }) {
  const raw = `${errorMessage(info.error)}${info.componentStack ? `\n${info.componentStack}` : ""}`;
  const text = raw.length > MAX_DETAIL_CHARS ? `${raw.slice(0, MAX_DETAIL_CHARS)}…` : raw;
  return (
    <details className="widget-crash-details">
      <summary className="micro">{t("crash.details")}</summary>
      <pre className="widget-crash-detail-text micro">{text}</pre>
    </details>
  );
}

/** Crash-flade for en enkelt widget eller et klynge-modul. Kompakt variant
    (previews og små moduler) viser kun titel + detaljer — opdateringsknappen
    hører hjemme i kontrolcentret eller i fuld visning. */
export function WidgetCrash({ info, compact = false }: { info: CrashInfo; compact?: boolean }) {
  const { phase, message, check } = useUpdateCheck();
  const [started, setStarted] = useState(false);
  const statusText = useStatusText(phase, message);

  return (
    <div className="state-error col widget-crash" role="alert">
      <div className="state-error-body col grow">
        <span className="state-error-icon ink3" aria-hidden="true">
          <WarningCircle size="calc(18 * var(--u))" />
        </span>
        <span className="state-error-title meta">{t("crash.widgetTitle")}</span>
        {!compact && <span className="micro ink3">{t("crash.widgetHint")}</span>}
        {!compact && (
          <div className="widget-crash-actions col">
            <button
              type="button"
              className="od-btn widget-crash-btn"
              disabled={started && (phase === "checking" || phase === "downloading")}
              onClick={() => {
                setStarted(true);
                check();
              }}
            >
              {t("crash.checkUpdate")}
            </button>
            {started && statusText && (
              <span className="micro ink3 widget-crash-status" aria-live="polite">
                {statusText}
              </span>
            )}
          </div>
        )}
        <Details info={info} />
      </div>
    </div>
  );
}
