import { ArrowClockwise, X } from "@phosphor-icons/react";
import { useCallback, useEffect, useId, useState, type ReactNode } from "react";
import { createPortal } from "react-dom";
import type { ChangeKind, ReleaseEntry, WhatsNew } from "../../shared/bindings";
import { t } from "../../shared/i18n";
import { DockLogo } from "../../shared/icons/DockLogo";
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

export type WhatsNewTone = "ok" | "busy" | "danger";

/** Ændringsnoter fra opdateringsmanifestet, én række pr. ændring og nyeste
    udgave øverst. Teksten er usigneret og vises derfor altid som ren tekst. */
export function WhatsNewDialog({
  eyebrow,
  tone,
  subtitle,
  version,
  releases,
  progress = null,
  error = null,
  actions,
  onClose,
}: {
  eyebrow: string;
  tone: WhatsNewTone;
  subtitle: string;
  version: string;
  releases: ReleaseEntry[];
  /** Download-fremdrift 0-100, eller null når intet hentes. */
  progress?: number | null;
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
          <DockLogo size={30} />
          <div className="cc-whatsnew-head-copy">
            <span className={`cc-whatsnew-eyebrow is-${tone}`}>{eyebrow}</span>
            <h3 id={titleId}>{t("whatsNew.title")}</h3>
            <p className="cc-whatsnew-sub">
              <span>{subtitle}</span>
              {version && <span className="cc-titlebar-version">v{version}</span>}
            </p>
          </div>
          <button
            type="button"
            className="cc-iconbtn"
            aria-label={t("window.close")}
            onClick={onClose}
          >
            <X size={16} aria-hidden="true" />
          </button>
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
              <ul className="cc-whatsnew-list">
                {KIND_ORDER.flatMap((kind) =>
                  release.changes
                    .filter((change) => change.kind === kind)
                    .map((change, index) => (
                      <li key={`${kind}-${index}`}>
                        <span className={`cc-whatsnew-kind is-${kind}`}>{t(KIND_LABEL[kind])}</span>
                        <span className="cc-whatsnew-text">{change.text}</span>
                      </li>
                    )),
                )}
              </ul>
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
        <footer className="cc-whatsnew-foot">{actions}</footer>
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
        eyebrow={update.statusLabel}
        tone={failed ? "danger" : ready ? "ok" : "busy"}
        subtitle={t("whatsNew.pendingBuild", { date: formatBuildDate(latest.buildId) })}
        version={latest.version}
        releases={pending}
        progress={update.downloading ? update.downloadPct : null}
        error={update.error}
        onClose={closePending}
        actions={
          <>
            <Button variant="ghost" onClick={closePending}>
              {t("whatsNew.later")}
            </Button>
            {ready ? (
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
            ) : update.downloading ? (
              <Button variant="secondary" disabled>
                {update.downloadPct !== null
                  ? t("settings.updateDownloading", { pct: update.downloadPct })
                  : t("settings.updateStatusDownloading")}
              </Button>
            ) : (
              <Button
                variant="secondary"
                disabled={update.busy !== null}
                onClick={() => void update.check()}
              >
                {update.busy === "check" ? t("settings.updateChecking") : t("settings.updateRetry")}
              </Button>
            )}
          </>
        }
      />
    );
  }

  if (installed) {
    return (
      <WhatsNewDialog
        eyebrow={t("whatsNew.installed")}
        tone="ok"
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
