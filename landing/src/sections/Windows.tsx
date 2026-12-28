import { ArrowClockwise, ArrowLeft, ArrowRight, Copy, EnvelopeSimple, File, FolderSimple, Globe, Minus, Notepad, Square, X } from "@phosphor-icons/react";
import { useLayoutEffect, useRef, useState, type CSSProperties, type ReactNode } from "react";
import { da } from "../shared/i18n/da";
import { WINDOW_IDS, type WindowId, type Windows, type WindowState } from "../lib/windows";

export const WINDOW_ICONS = { mail: EnvelopeSimple, files: FolderSimple, note: Notepad, browser: Globe };

const copy = da.windows;

export const windowTitle = (id: WindowId) => copy[id].title;

function Body({ id }: { id: WindowId }): ReactNode {
  if (id === "mail") {
    return (
      <ul className="win-mail">
        {copy.mail.items.map(([from, subject, time]) => (
          <li key={subject}>
            <b>{from}</b>
            <time>{time}</time>
            <span>{subject}</span>
          </li>
        ))}
      </ul>
    );
  }
  if (id === "files") {
    return (
      <ul className="win-files">
        {copy.files.items.map((name) => (
          <li key={name}>
            {name.includes(".") ? <File aria-hidden="true" /> : <FolderSimple weight="fill" aria-hidden="true" />}
            {name}
          </li>
        ))}
      </ul>
    );
  }
  if (id === "note") {
    return <p className="win-note">{copy.note.lines.join("\n")}</p>;
  }
  return (
    <div className="win-browser" aria-hidden="true">
      <div className="win-tabs">
        {copy.browser.tabs.map((tab, i) => (
          <span key={tab} className={i === 1 ? "is-active" : undefined}>{tab}</span>
        ))}
      </div>
      <div className="win-address">
        <ArrowLeft />
        <ArrowRight />
        <ArrowClockwise />
        <span>{copy.browser.address}</span>
      </div>
      <div className="win-page">
        <strong>{copy.browser.heading}</strong>
        {copy.browser.results.map((result) => (
          <u key={result}>{result}</u>
        ))}
      </div>
    </div>
  );
}

interface Props {
  windows: Windows;
  onSet: (id: WindowId, state: WindowState) => void;
}

export function DesktopWindows({ windows, onSet }: Props) {
  const layer = useRef<HTMLDivElement>(null);
  const [order, setOrder] = useState<WindowId[]>(["mail", "browser", "files", "note"]);
  const [maximized, setMaximized] = useState<WindowId | null>(null);

  // Vinduerne falder ned mod deres egen plads på proceslinjen.
  useLayoutEffect(() => {
    const root = layer.current;
    if (!root) return;
    const origin = root.getBoundingClientRect();
    for (const element of root.querySelectorAll<HTMLElement>("[data-window]")) {
      const slot = document.querySelector(`[data-slot="${element.dataset.window}"]`)?.getBoundingClientRect();
      if (!slot) continue;
      const x = origin.left + element.offsetLeft + element.offsetWidth / 2;
      const y = origin.top + element.offsetTop + element.offsetHeight / 2;
      element.style.setProperty("--dx", `${slot.left + slot.width / 2 - x}px`);
      element.style.setProperty("--dy", `${slot.top + slot.height / 2 - y}px`);
    }
  }, [windows]);

  const front = (id: WindowId) => setOrder((prev) => (prev.at(-1) === id ? prev : [...prev.filter((x) => x !== id), id]));

  return (
    <div ref={layer} className="wins">
      {WINDOW_IDS.map((id, index) => {
        const Icon = WINDOW_ICONS[id];
        const state = windows[id];
        const isMax = maximized === id;
        const leave = (next: WindowState) => {
          onSet(id, next);
          setMaximized(null);
          // Fokus må ikke forsvinde sammen med vinduet.
          requestAnimationFrame(() => {
            const target = next === "min" ? `[data-slot="${id}"]` : "[data-desktop-toggle]";
            document.querySelector<HTMLElement>(target)?.focus({ preventScroll: true });
          });
        };
        return (
          <section key={id} data-window={id} aria-label={windowTitle(id)} inert={state !== "open"}
            className={`win win-${id}-window is-${state}${isMax ? " is-max" : ""}`}
            style={{ zIndex: order.indexOf(id) + 1, "--delay": `${index * 70}ms` } as CSSProperties}
            onPointerDown={() => front(id)} onFocus={() => front(id)}>
            <header className="win-bar">
              <Icon aria-hidden="true" />
              <span>{windowTitle(id)}</span>
              <button type="button" aria-label={`${copy.minimize}: ${windowTitle(id)}`} onClick={() => leave("min")}>
                <Minus aria-hidden="true" />
              </button>
              <button type="button" aria-label={`${isMax ? copy.restore : copy.maximize}: ${windowTitle(id)}`}
                onClick={() => setMaximized(isMax ? null : id)}>
                {isMax ? <Copy aria-hidden="true" /> : <Square aria-hidden="true" />}
              </button>
              <button type="button" className="win-close" aria-label={`${copy.close}: ${windowTitle(id)}`} onClick={() => leave("closed")}>
                <X aria-hidden="true" />
              </button>
            </header>
            <div className="win-body">
              <Body id={id} />
            </div>
          </section>
        );
      })}
    </div>
  );
}
