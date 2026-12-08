import type { ChangeKind, ReleaseEntry } from "../../shared/bindings";
import { getDateTimeFormatter } from "../../shared/format";
import { t } from "../../shared/i18n";
import { Button } from "./Button";
import { Drawer } from "./Drawer";

const KIND_ORDER: ChangeKind[] = ["new", "improved", "fixed"];

const KIND_LABEL: Record<ChangeKind, string> = {
  new: "whatsNew.kindNew",
  improved: "whatsNew.kindImproved",
  fixed: "whatsNew.kindFixed",
};

/** Ændringsnoter fra opdateringsmanifestet, grupperet pr. build og type.
    Teksten er usigneret og vises derfor altid som ren tekst. */
export function WhatsNewDrawer({
  open,
  subtitle,
  releases,
  onClose,
}: {
  open: boolean;
  subtitle: string;
  releases: ReleaseEntry[];
  onClose: () => void;
}) {
  const dateFmt = getDateTimeFormatter("da-DK", "whats-new-date", {
    day: "numeric",
    month: "short",
    year: "numeric",
  });

  return (
    <Drawer
      open={open}
      title={t("whatsNew.title")}
      subtitle={subtitle}
      onClose={onClose}
      footer={
        <div className="cc-whatsnew-foot">
          <Button variant="primary" size="sm" onClick={onClose}>
            {t("whatsNew.done")}
          </Button>
        </div>
      }
    >
      {releases.map((release) => (
        <section key={release.buildId} className="cc-whatsnew-release">
          {releases.length > 1 && (
            <h4 className="cc-whatsnew-heading">
              {t("whatsNew.releaseHeading", {
                version: release.version,
                date: dateFmt.format(new Date(release.buildId * 1000)),
              })}
            </h4>
          )}
          {KIND_ORDER.map((kind) => {
            const items = release.changes.filter((change) => change.kind === kind);
            if (items.length === 0) return null;
            return (
              <div key={kind} className="cc-whatsnew-group">
                <span className="cc-section-label">{t(KIND_LABEL[kind])}</span>
                <ul className="cc-whatsnew-list">
                  {items.map((change, index) => (
                    <li key={index}>{change.text}</li>
                  ))}
                </ul>
              </div>
            );
          })}
        </section>
      ))}
    </Drawer>
  );
}
