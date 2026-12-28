import { useCallback, useEffect, useRef, useState } from "react";
import { WeatherSprite } from "../../src/shared/icons/WeatherSprite";
import { allWindows, anyOpen, type WindowId, type Windows, type WindowState } from "./lib/windows";
import { WALLS, wallForHour, type WallId } from "./scene/walls";
import { Desktop } from "./sections/Desktop";
import { DockSection } from "./sections/Dock";
import { Ending, Faq } from "./sections/Faq";
import { WidgetIndex } from "./sections/Index";
import { Quiet } from "./sections/Quiet";
import { Taskbar } from "./sections/Taskbar";
import { da } from "./shared/i18n/da";

/** Vinduerne falder af sig selv kort efter, at billedet er hentet. */
const DROP_AFTER_MS = 1400;

const reducedMotion = () => window.matchMedia("(prefers-reduced-motion: reduce)").matches;

export default function App() {
  const [wallId, setWallId] = useState<WallId>(() => wallForHour(new Date().getHours()));
  const [windows, setWindows] = useState<Windows>(() => allWindows(reducedMotion() ? "min" : "open"));
  const touched = useRef(false);
  const wall = WALLS[wallId];

  const onSet = useCallback((id: WindowId, state: WindowState) => {
    touched.current = true;
    setWindows((prev) => ({ ...prev, [id]: state }));
  }, []);
  const clear = useCallback(() => {
    touched.current = true;
    setWindows((prev) =>
      Object.fromEntries(Object.entries(prev).map(([id, state]) => [id, state === "open" ? "min" : state])) as Windows);
  }, []);
  const toggle = useCallback(() => {
    touched.current = true;
    setWindows((prev) => (anyOpen(prev)
      ? (Object.fromEntries(Object.entries(prev).map(([id, state]) => [id, state === "open" ? "min" : state])) as Windows)
      : allWindows("open")));
  }, []);

  useEffect(() => {
    let timer = 0;
    let gone = false;
    const image = new Image();
    image.src = wall.src;
    void image.decode().catch(() => {}).then(() => {
      if (gone) return;
      timer = window.setTimeout(() => {
        if (!touched.current) setWindows(allWindows("min"));
      }, DROP_AFTER_MS);
    });
    return () => {
      gone = true;
      window.clearTimeout(timer);
    };
    // Kun ved indlæsning; et senere baggrundsskift må ikke rydde skrivebordet.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (event.key.toLowerCase() !== "d" || event.repeat || event.ctrlKey || event.metaKey || event.altKey || event.shiftKey) return;
      const target = event.target;
      if (target instanceof Element && target.closest("input:not([type=radio]), textarea, select, [contenteditable='true']")) return;
      toggle();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [toggle]);

  useEffect(() => {
    document.querySelector('meta[name="theme-color"]')?.setAttribute("content", getComputedStyle(document.querySelector(".site")!).getPropertyValue("--paper").trim());
  }, [wallId]);

  return (
    <div className="site" id="top" data-wall={wallId}>
      <WeatherSprite />
      <a className="skip" href="#indhold">{da.skip}</a>
      <main>
        <Desktop wall={wallId} onWall={setWallId} windows={windows} onSet={onSet} onToggle={toggle} />
        <div id="indhold" tabIndex={-1}>
          <WidgetIndex wall={wall} />
          <DockSection wall={wall} />
          <Quiet wall={wall} />
          <Faq />
        </div>
      </main>
      <Ending />
      <Taskbar windows={windows} onSet={onSet} onClear={clear} />
    </div>
  );
}
