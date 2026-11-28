import { useEffect, useRef, useState, type PointerEvent } from "react";
import ReactDOM from "react-dom/client";
import type { Guide } from "../shared/bindings";
import type { ThemeId } from "../shared/bindings";
import { t, setLocale, type Locale } from "../shared/i18n";
import { ipc, on } from "../shared/ipc";
import { reportFailure } from "../shared/logging";
import { installErrorReporting } from "../shared/runtime";
import { CrashBoundary } from "../shared/CrashBoundary";
import { useTauriEvent } from "../shared/hooks/useTauriEvent";
import { fireIpc } from "../shared/logging";
import "../shared/theme.css";
import "./overlay.css";

installErrorReporting("overlay");

const params = new URLSearchParams(window.location.search);
const mode = params.get("mode") ?? "grid";
const monitorName = params.get("monitor") ?? "";

function GridOverlay({ monitor }: { monitor: string }) {
  const [theme, setTheme] = useState<ThemeId>("aurora");
  const [lines, setLines] = useState<Guide[]>([]);
  const lastTapRef = useRef<{ time: number; x: number; y: number } | null>(null);

  useTauriEvent(on.config, (cfg) => {
    setTheme(cfg.appearance.themeId);
  }, "overlay listen (config)");
  useTauriEvent(on.editGuides, (payload) => {
    if (payload.monitor === monitor) {
      setLines(payload.lines);
    } else {
      setLines([]);
    }
  }, "overlay listen (edit guides)");

  useEffect(() => {
    let active = true;
    ipc
      .configGet()
      .then((cfg) => {
        if (active) setTheme(cfg.appearance.themeId);
      })
      .catch((reason: unknown) => reportFailure("config_get", reason));
    return () => {
      active = false;
    };
  }, []);

  const handlePointerDown = (event: PointerEvent<HTMLDivElement>) => {
    if (event.button !== 0) return;
    const now = performance.now();
    const prev = lastTapRef.current;
    if (
      prev &&
      now - prev.time <= 450 &&
      Math.hypot(event.clientX - prev.x, event.clientY - prev.y) <= 12
    ) {
      lastTapRef.current = null;
      fireIpc(ipc.editSet(false), "edit_set");
      return;
    }
    lastTapRef.current = { time: now, x: event.clientX, y: event.clientY };
  };

  return (
    <div
      className={`overlay-root is-grid theme-${theme}`}
      onPointerDown={handlePointerDown}
      onDoubleClick={() => {
        lastTapRef.current = null;
        fireIpc(ipc.editSet(false), "edit_set");
      }}
    >
      <div className="grid-dots" />
      {lines.map((line, index) => {
        const span = Math.max(1, line.to - line.from);
        const cls = `guide ${line.axis === "x" ? "v" : "h"}${line.dashed ? " dash" : ""}`;
        const style =
          line.axis === "x"
            ? {
                left: `${line.pos}px`,
                top: `${line.from}px`,
                height: `${span}px`,
              }
            : {
                top: `${line.pos}px`,
                left: `${line.from}px`,
                width: `${span}px`,
              };
        return <div key={`${line.axis}-${index}-${line.pos}`} className={cls} style={style} />;
      })}
    </div>
  );
}

function OverlayBar() {
  const [, setLocaleState] = useState<Locale>("da");

  useTauriEvent(on.config, (cfg) => {
    setLocale(cfg.general.language);
    setLocaleState(cfg.general.language);
  }, "overlay listen (config)");

  useEffect(() => {
    let active = true;
    ipc
      .configGet()
      .then((cfg) => {
        if (!active) return;
        setLocale(cfg.general.language);
        setLocaleState(cfg.general.language);
      })
      .catch((reason: unknown) => reportFailure("config_get", reason));
    return () => {
      active = false;
    };
  }, []);

  return (
    <div
      className="overlay-root"
      onKeyDown={(event) => {
        if (event.key === "Escape") {
          event.preventDefault();
          fireIpc(ipc.editSet(false), "edit_set");
        }
      }}
    >
      <div className="editbar" role="toolbar" aria-label={t("edit.barLead")}>
        <span>
          <b>{t("edit.barLead")}</b>
          {t("edit.barRest")}
        </span>
        <button type="button" onClick={() => fireIpc(ipc.editSet(false), "edit_set")}>
          {t("edit.done")}
        </button>
      </div>
    </div>
  );
}

const root = document.getElementById("root");
if (root) {
  ReactDOM.createRoot(root).render(
    <CrashBoundary context="overlay-root" fallback={() => null}>
      {mode === "bar" ? <OverlayBar /> : <GridOverlay monitor={monitorName} />}
    </CrashBoundary>,
  );
}
