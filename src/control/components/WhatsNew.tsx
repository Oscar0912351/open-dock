import { ArrowClockwise, ArrowUp, Check, Plus } from "@phosphor-icons/react";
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
import { Segmented } from "./Segmented";

const KIND_ORDER: ChangeKind[] = ["new", "improved", "fixed"];

const KIND_LABEL: Record<ChangeKind, string> = {
  new: "whatsNew.kindNew",
  improved: "whatsNew.kindImproved",
  fixed: "whatsNew.kindFixed",
};

const KIND_ICON = { new: Plus, improved: ArrowUp, fixed: Check };
const sentences = new Intl.Segmenter("en", { granularity: "sentence" });

function NoteText({ text }: { text: string }) {
  const lead = sentences.segment(text).containing(0)?.segment ?? "";
  return <li><strong>{lead}</strong>{text.slice(lead.length)}</li>;
}

/** Logoets tre felter som ur, afspiller og landskab. */
function DockIllustration() {
  const glass = useId();
  return (
    <svg className="cc-whatsnew-art" viewBox="0 0 164 132" aria-hidden="true">
      <defs>
        <linearGradient id={glass} x1="0" y1="0" x2="0.4" y2="1">
          <stop stopColor="currentColor" stopOpacity=".18" />
          <stop offset="1" stopColor="currentColor" stopOpacity=".035" />
        </linearGradient>
      </defs>
      <g fill={`url(#${glass})`} stroke="currentColor" strokeOpacity=".24">
        <rect x="4" y="4" width="56" height="68" rx="12" />
        <rect x="68" y="4" width="92" height="68" rx="12" />
        <rect x="4" y="80" width="156" height="48" rx="12" />
      </g>
      <g fill="none" stroke="currentColor" strokeLinecap="round">
        <circle cx="32" cy="38" r="20" strokeDasharray="1 3.19" strokeOpacity=".62" />
        <path d="M22 32l10 6 9-12" strokeWidth="2.5" />
        <path d="M32 38l4 15" stroke="var(--c-warn)" strokeWidth="1.5" />
        <circle cx="32" cy="38" r="2" fill="currentColor" />
        {[6, 14, 9, 20, 33, 17, 26, 12, 21, 38, 29, 15, 23, 12, 7].map((h, i) => (
          <path key={i} d={`M${79 + i * 5} ${38 - h / 2}v${h}`} strokeWidth="2.5" />
        ))}
        <circle cx="118" cy="98" r="7" fill="var(--c-warn)" stroke="none" />
        <path d="M5 112Q33 78 71 102T159 98" fill="currentColor" fillOpacity=".08" strokeOpacity=".38" />
        <path d="M6 121C42 118 64 85 98 100S140 116 159 107" strokeWidth="1.6" />
        <path d="M16 127C49 121 72 102 96 111S130 124 159 118" strokeOpacity=".44" />
      </g>
    </svg>
  );
}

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
  const [selected, setSelected] = useState<ChangeKind | "all">("all");
  const counts = { new: 0, improved: 0, fixed: 0, all: 0 };
  for (const release of releases) {
    for (const change of release.changes) {
      counts[change.kind]++;
      counts.all++;
    }
  }
  const kinds = KIND_ORDER.filter((kind) => counts[kind] > 0);
  const filter = counts[selected] ? selected : "all";
  const options = [
    { value: "all" as const, label: `${t("whatsNew.all")} · ${counts.all}` },
    ...kinds.map((kind) => ({ value: kind, label: `${t(KIND_LABEL[kind])} · ${counts[kind]}` })),
  ];

  return createPortal(
    <div className="cc-backdrop" onClick={onClose}>
      <div
        className="cc-whatsnew"
        role="dialog"
        aria-modal="true"
        aria-labelledby={titleId}
        onKeyDown={(event) => {
          if (event.key !== "Tab") return;
          const items = event.currentTarget.querySelectorAll<HTMLElement>('button:enabled, [tabindex="0"]');
          const first = items[0];
          const last = items[items.length - 1];
          if (event.target === (event.shiftKey ? first : last)) {
            event.preventDefault();
            (event.shiftKey ? last : first)?.focus();
          }
        }}
        onClick={(event) => event.stopPropagation()}
      >
        <header className="cc-whatsnew-head">
          <div className="cc-whatsnew-brand">
            <DockLogo size={20} />
            {t("app.name")} <span>v{version}</span>
          </div>
          <h3 id={titleId}>{t("whatsNew.title")}</h3>
          <p>{subtitle}</p>
          <DockIllustration />
        </header>

        {kinds.length > 1 && (
          <div className="cc-whatsnew-filters">
            <Segmented
              fullWidth
              ariaLabel={t("whatsNew.filter")}
              value={filter}
              options={options}
              onChange={setSelected}
            />
          </div>
        )}
        <div key={filter} className="cc-whatsnew-body" tabIndex={0} role="region" aria-labelledby={titleId}>
          {releases.map((release) => {
            const groups = kinds.filter((kind) =>
              (filter === "all" || kind === filter) && release.changes.some((change) => change.kind === kind),
            );
            return groups.map((kind, index) => {
              const Icon = KIND_ICON[kind];
              return (
                <section key={`${release.buildId}-${kind}`} className="cc-whatsnew-group">
                  <h4>
                    <Icon size={18} aria-hidden="true" />
                    {t(KIND_LABEL[kind])}
                    {index === 0 && releases.length > 1 && (
                      <span>
                        {release.version !== version && `v${release.version} · `}
                        {formatBuildDate(release.buildId)}
                      </span>
                    )}
                  </h4>
                  <ul>
                    {release.changes.map((change, i) =>
                      change.kind === kind && <NoteText key={i} text={change.text} />,
                    )}
                  </ul>
                </section>
              );
            });
          })}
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
              <Button variant="ghost" autoFocus onClick={closePending}>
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
