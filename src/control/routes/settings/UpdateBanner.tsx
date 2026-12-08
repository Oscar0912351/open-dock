import { ArrowClockwise, DownloadSimple, Warning } from "@phosphor-icons/react";
import { t } from "../../../shared/i18n";
import { Button } from "../../components/Button";
import type { useUpdateStatus } from "./hooks";

export function UpdateBanner({
  update,
}: {
  update: ReturnType<typeof useUpdateStatus>;
}) {
  if (!update.showBanner) return null;

  const isFailed = update.state === "failed" || Boolean(update.error);
  const isReady = update.state === "ready";

  return (
    <div
      className={`cc-update-banner${isFailed ? " is-error" : isReady ? " is-ready" : ""}`}
      role={isFailed ? "alert" : "status"}
    >
      <div className="cc-update-banner-icon" aria-hidden="true">
        {isFailed ? (
          <Warning size={16} />
        ) : isReady ? (
          <ArrowClockwise size={16} />
        ) : (
          <DownloadSimple size={16} />
        )}
      </div>
      <div className="cc-update-banner-copy">
        <span className="cc-update-banner-title">{update.statusLabel}</span>
        <span className="cc-update-banner-body">{update.bannerMessage}</span>
      </div>
      <div className="cc-update-banner-action">
        {isReady ? (
          <Button
            variant="primary"
            size="sm"
            disabled={update.busy !== null}
            onClick={() => void update.install()}
          >
            {update.busy === "install"
              ? t("settings.updateInstalling")
              : t("settings.updateRestart")}
          </Button>
        ) : update.downloading ? (
          <Button variant="secondary" size="sm" disabled>
            {update.downloadPct !== null
              ? t("settings.updateDownloading", { pct: update.downloadPct })
              : t("settings.updateStatusDownloading")}
          </Button>
        ) : (
          <Button
            variant="secondary"
            size="sm"
            disabled={update.busy !== null}
            onClick={() => void update.check()}
          >
            {update.busy === "check" ? t("settings.updateChecking") : t("settings.updateRetry")}
          </Button>
        )}
      </div>
    </div>
  );
}
