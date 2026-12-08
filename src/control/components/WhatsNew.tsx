import { ArrowClockwise } from "@phosphor-icons/react";
import { useCallback, useEffect, useId, useState, type ReactNode } from "react";
import { createPortal } from "react-dom";
import type { ChangeKind, ReleaseEntry, WhatsNew } from "../../shared/bindings";
import { t } from "../../shared/i18n";
import { ipc } from "../../shared/ipc";
import { reportFailure } from "../../shared/logging";
import { useUpdateStatus } from "../routes/settings/hooks";
import { runIpc } from "../runIpc";
import { useControlStore } from "../store";
import { formatBuildDate } from "../updateBuild";
import { Button } from "./Button";
import { getOverlayPortalRoot, useOverlayEscape } from "./Drawer";

const KIND_ORDER: ChangeKind[] = ["new", "improved", "fixed"];

const KIND_LABEL: Record<ChangeKind, string> = {
  new: "whatsNew.kindNew",
  improved: "whatsNew.kindImproved",
  fixed: "whatsNew.kindFixed",
};

/** Ændringsnoter fra opdateringsmanifestet, samlet pr. type og med nyeste
    udgave øverst. Teksten er usigneret og vises derfor altid som ren tekst. */
export function WhatsNewDialog({
  subtitle,
  version,
  releases,
  progress = null,
  status = null,
  error = null,
  actions,
  onClose,
}: {
  subtitle: string;
  version: string;
  releases: ReleaseEntry[];
  /** Download-fremdrift 0-100, eller null når intet hentes. */
  progress?: number | null;
  /** Kort tilstandstekst til venstre i bunden, fx "Henter 42 %". */
  status?: string | null;
  error?: string | null;
  actions: ReactNode;
  onClose: () => void;
}) {
  const titleId = useId();
  useOverlayEscape(true, onClose);

  return createPortal(
    <div className="cc-backdrop" onClick={onClose}>
      <div
        className="cc-whatsnew"
        role="dialog"
        aria-modal="true"
        aria-labelledby={titleId}
        onClick={(event) => event.stopPropagation()}
      >
        <header className="cc-whatsnew-head">
          <h3 id={titleId}>{t("whatsNew.title")}</h3>
          <p>{subtitle}</p>
        </header>

        <div className="cc-whatsnew-body">
          {releases.map((release) => (
            <section key={release.buildId} className="cc-whatsnew-release">
              {releases.length > 1 && (
                <h4 className="cc-whatsnew-date">
                  <span>{formatBuildDate(release.buildId)}</span>
                  {release.version !== version && (
                    <span className="cc-titlebar-version">v{release.version}</span>
                  )}
                </h4>
              )}
              <dl className="cc-whatsnew-groups">
                {KIND_ORDER.map((kind) => {
                  const changes = release.changes.filter((change) => change.kind === kind);
                  if (changes.length === 0) return null;
                  return (
                    <div key={kind} className="cc-whatsnew-group">
                      <dt>{t(KIND_LABEL[kind])}</dt>
                      {changes.map((change, index) => (
                        <dd key={index}>{change.text}</dd>
                      ))}
                    </div>
                  );
                })}
              </dl>
            </section>
          ))}
        </div>

        {error && (
          <div className="cc-inline-error is-flush" role="alert">
            {error}
          </div>
        )}
        {progress !== null && (
          <div className="cc-whatsnew-progress" aria-hidden="true">
            <span style={{ transform: `scaleX(${progress / 100})` }} />
          </div>
        )}
        <footer className="cc-whatsnew-foot">
          {status && (
            <span className="cc-whatsnew-status" role="status">
              {status}
            </span>
          )}
          {actions}
        </footer>
      </div>
    </div>,
    getOverlayPortalRoot(),
  );
}

/** Viser noterne to steder: når brugeren beder om dem for en hentet opdatering
    (titellinjen eller banneret), og én gang af sig selv efter genstarten.
    Rust sletter de sidste, når de er lukket. */
export function WhatsNewHost({ enabled }: { enabled: boolean }) {
  const update = useUpdateStatus();
  const pendingOpen = useControlStore((s) => s.pendingNotesOpen);
  const setPendingOpen = useControlStore((s) => s.setPendingNotesOpen);
  const [installed, setInstalled] = useState<WhatsNew | null>(null);

  useEffect(() => {
    if (!enabled) return;
    let cancelled = false;
    void ipc
      .updateWhatsNew()
      .then((next) => {
        if (!cancelled) setInstalled(next);
      })
      .catch((reason: unknown) => reportFailure("update_whats_new", reason));
    return () => {
      cancelled = true;
    };
  }, [enabled]);

  const dismissInstalled = useCallback(() => {
    setInstalled(null);
    runIpc(ipc.updateWhatsNewDismiss(), "update_whats_new_dismiss");
  }, []);
  const closePending = useCallback(() => setPendingOpen(false), [setPendingOpen]);

  const latest = update.info?.latest ?? null;
  const pending = update.info?.pending ?? [];
  const hasPending = latest !== null && pending.length > 0;

  // Uden noter at vise må dialogen ikke dukke op af sig selv ved en senere opdatering.
  useEffect(() => {
    if (pendingOpen && update.info && !hasPending) setPendingOpen(false);
  }, [pendingOpen, update.info, hasPending, setPendingOpen]);

  if (!enabled) return null;

  if (pendingOpen && hasPending) {
    const ready = update.state === "ready";
    const failed = update.state === "failed" || Boolean(update.error);
    return (
      <WhatsNewDialog
        subtitle={
          failed
            ? t("whatsNew.pendingBuild", { date: formatBuildDate(latest.buildId) })
            : update.bannerMessage
        }
        version={latest.version}
        releases={pending}
        progress={update.downloading ? update.downloadPct : null}
        status={
          !update.downloading
            ? null
            : update.downloadPct !== null
              ? t("settings.updateDownloading", { pct: update.downloadPct })
              : t("settings.updateStatusDownloading")
        }
        error={update.error}
        onClose={closePending}
        actions={
          ready ? (
            <>
              <Button variant="ghost" onClick={closePending}>
                {t("whatsNew.later")}
              </Button>
              <Button
                variant="primary"
                autoFocus
                disabled={update.busy !== null}
                onClick={() => void update.install()}
              >
                <ArrowClockwise size={14} aria-hidden="true" />
                {update.busy === "install"
                  ? t("settings.updateInstalling")
                  : t("settings.updateRestart")}
              </Button>
            </>
          ) : update.downloading ? (
            <Button variant="secondary" autoFocus onClick={closePending}>
              {t("window.close")}
            </Button>
          ) : (
            <>
              <Button variant="ghost" onClick={closePending}>
                {t("window.close")}
              </Button>
              <Button
                variant="secondary"
                disabled={update.busy !== null}
                onClick={() => void update.check()}
              >
                {update.busy === "check" ? t("settings.updateChecking") : t("settings.updateRetry")}
              </Button>
            </>
          )
        }
      />
    );
  }

  if (installed) {
    return (
      <WhatsNewDialog
        subtitle={t("whatsNew.installedBuild", { date: formatBuildDate(installed.toBuildId) })}
        version={installed.version}
        releases={installed.releases}
        onClose={dismissInstalled}
        actions={
          <Button variant="primary" autoFocus onClick={dismissInstalled}>
            {t("whatsNew.done")}
          </Button>
        }
      />
    );
  }

  return null;
}
