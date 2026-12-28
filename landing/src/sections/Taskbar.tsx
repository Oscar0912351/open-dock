import { useEffect, useState } from "react";
import { formatTime } from "../../../src/shared/format";
import { useClock } from "../../../src/widget/kinds/clock/useClock";
import { Mark } from "../components";
import { DOWNLOAD, REPO } from "../lib/hooks";
import { WINDOW_IDS, type WindowId, type Windows, type WindowState } from "../lib/windows";
import { da } from "../shared/i18n/da";
import { WINDOW_ICONS, windowTitle } from "./Windows";

const copy = da.taskbar;
const SECTIONS = [
  { id: "widgets", label: copy.widgets },
  { id: "dock", label: copy.dock },
  { id: "spoergsmaal", label: copy.faq },
];

function useCurrentSection() {
  const [current, setCurrent] = useState<string | null>(null);
  useEffect(() => {
    const seen = new Set<string>();
    const observer = new IntersectionObserver(
      (entries) => {
        for (const entry of entries) {
          if (entry.isIntersecting) seen.add(entry.target.id);
          else seen.delete(entry.target.id);
        }
        setCurrent(SECTIONS.find((s) => seen.has(s.id))?.id ?? null);
      },
      { rootMargin: "-45% 0px -45% 0px" },
    );
    for (const { id } of SECTIONS) {
      const element = document.getElementById(id);
      if (element) observer.observe(element);
    }
    return () => observer.disconnect();
  }, []);
  return current;
}

interface Props {
  windows: Windows;
  onSet: (id: WindowId, state: WindowState) => void;
  onClear: () => void;
}

export function Taskbar({ windows, onSet, onClear }: Props) {
  const current = useCurrentSection();
  const now = useClock(false);
  const toTop = () => window.scrollTo({ top: 0 });

  return (
    <nav className="tb" aria-label={copy.label}>
      <a className="tb-brand" href="#top">
        <Mark />
        <span>{da.brand}</span>
      </a>
      <ul className="tb-links">
        {SECTIONS.map((section) => (
          <li key={section.id} className={section.id === "dock" ? "tb-wide" : undefined}>
            <a href={`#${section.id}`} aria-current={current === section.id ? "location" : undefined}>{section.label}</a>
          </li>
        ))}
        <li className="tb-wide"><a href={REPO}>{copy.github}</a></li>
      </ul>
      <div className="tb-apps">
        {WINDOW_IDS.map((id) => {
          const Icon = WINDOW_ICONS[id];
          return (
            <button key={id} type="button" data-slot={id} className={windows[id] === "min" ? undefined : "is-empty"}
              disabled={windows[id] !== "min"} aria-label={`${copy.reopen} ${windowTitle(id)}`} title={windowTitle(id)}
              onClick={() => {
                toTop();
                onSet(id, "open");
              }}>
              <Icon aria-hidden="true" />
            </button>
          );
        })}
      </div>
      <a className="tb-get" href={DOWNLOAD}>{da.downloadShort}</a>
      <span className="tb-clock" aria-label={`${da.hero.clock} ${formatTime(now)}`}>{formatTime(now)}</span>
      <button type="button" className="tb-desktop" aria-label={da.hero.show} title={da.hero.show}
        onClick={() => {
          toTop();
          onClear();
        }} />
    </nav>
  );
}
