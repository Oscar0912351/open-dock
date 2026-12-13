import { t } from "../../../shared/i18n";
import { Button } from "../../components/Button";
import { useControlStore } from "../../store";
import type { useUpdateStatus } from "./hooks";

interface UpdateProps {
  update: ReturnType<typeof useUpdateStatus>;
}

export function UpdateAction({ update }: UpdateProps) {
  if (update.state === "dev") return null;
  if (update.state === "ready") {
    return (
      <Button variant="primary" disabled={update.busy !== null} onClick={() => void update.install()}>
        {update.busy === "install" ? t("settings.updateInstalling") : t("settings.updateRestart")}
      </Button>
    );
  }
  if (update.downloading) {
    return (
      <Button disabled>
        {update.downloadPct !== null
          ? t("settings.updateDownloading", { pct: update.downloadPct })
          : t("settings.updateStatusDownloading")}
      </Button>
    );
  }
  return (
    <Button disabled={update.busy !== null} onClick={() => void update.check()}>
      {update.busy === "check"
        ? t("settings.updateChecking")
        : update.state === "failed" || update.error
          ? t("settings.updateRetry")
          : t("settings.updateCheck")}
    </Button>
  );
}

export function UpdateBanner({ update }: UpdateProps) {
  const openNotes = useControlStore((s) => s.setPendingNotesOpen);
  if (!update.showBanner) return null;

  const pending = update.info?.pending ?? [];

  const isFailed = update.state === "failed" || Boolean(update.error);
  const isReady = update.state === "ready";

  return (
    <div
      className={`cc-update-banner${isFailed ? " is-error" : isReady ? " is-ready" : ""}`}
      role={isFailed ? "alert" : "status"}
    >
      <div className="cc-update-banner-copy">
        <span className="cc-update-banner-title">{update.statusLabel}</span>
        <span className="cc-update-banner-body">{update.bannerMessage}</span>
      </div>
      <div className="cc-update-banner-action">
        {pending.length > 0 && (
          <Button variant="ghost" size="sm" onClick={() => openNotes(true)}>
            {t("whatsNew.show")}
          </Button>
        )}
        <UpdateAction update={update} />
      </div>
    </div>
  );
}
