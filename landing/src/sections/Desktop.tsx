import { useEffect, useLayoutEffect, useMemo, useRef, useState, type CSSProperties } from "react";
import type { ClusterConfig, ClusterModule } from "../../../src/shared/bindings";
import { formatDateLong, formatTime } from "../../../src/shared/format";
import { useClock } from "../../../src/widget/kinds/clock/useClock";
import { Download } from "../components";
import { DemoDock, DemoScene } from "../demo/Demo";
import { useMedia, useSize } from "../lib/hooks";
import { anyOpen, type WindowId, type Windows, type WindowState } from "../lib/windows";
import { horizonClip, layoutWorld, WALLS, type WallId } from "../scene/walls";
import { da } from "../shared/i18n/da";
import { DesktopWindows } from "./Windows";

const module = (id: string, kind: ClusterModule["kind"]): ClusterModule => ({
  id,
  kind,
  defaultMode: "compact",
  autoRule: "none",
  settings: {},
});

const cluster = (presetId: ClusterConfig["presetId"], modules: ClusterModule[]): ClusterConfig => ({
  presetId,
  width: 264,
  maxHeight: 420,
  resizeBehavior: "adaptive",
  anchor: "top",
  modules,
});

const DOCK = cluster("allInOne", [
  module("hero-clock", "clock"),
  module("hero-media", "nowPlaying"),
  module("hero-weather", "weather"),
  module("hero-system", "system"),
]);
const SCENE_MODULES = [module("scene-media", "nowPlaying"), module("scene-weather", "weather"), module("scene-system", "system")];
const SCENE = cluster("allInOne", SCENE_MODULES);
const SCENE_NARROW = cluster("allInOne", SCENE_MODULES.slice(0, 1));

interface Props {
  wall: WallId;
  onWall: (wall: WallId) => void;
  windows: Windows;
  onSet: (id: WindowId, state: WindowState) => void;
  onToggle: () => void;
}

export function Desktop({ wall: wallId, onWall, windows, onSet, onToggle }: Props) {
  const wall = WALLS[wallId];
  const desk = useRef<HTMLDivElement>(null);
  const [view, setView] = useState({ width: window.innerWidth, height: window.innerHeight });
  const narrow = useMedia("(max-width: 800px)");
  const now = useClock(false);
  const cleared = !anyOpen(windows);

  useLayoutEffect(() => {
    const element = desk.current!;
    const measure = () => setView({ width: element.clientWidth, height: element.clientHeight });
    const observer = new ResizeObserver(measure);
    observer.observe(element);
    measure();
    return () => observer.disconnect();
  }, []);

  // Vinduerne må aldrig dække overskriften; deres højde følger tekstblokkens.
  const text = useRef<HTMLDivElement>(null);
  const textHeight = useSize(text).height;

  const world = useMemo(() => layoutWorld(wall, view.width, view.height), [wall, view]);
  const clip = useMemo(() => horizonClip(wall.id), [wall.id]);

  // Docken og de løse moduler skifter plads; den skjulte bliver først monteret, når den skal ses.
  const [sceneSeen, setSceneSeen] = useState(cleared);
  useEffect(() => {
    if (cleared) setSceneSeen(true);
  }, [cleared]);

  const box = { left: world.left, top: world.top, width: world.width, height: world.height };
  const unit = Math.min(1.25, Math.max(0.85, view.width / 1440));

  return (
    <div ref={desk} data-plate="0.5" className={`desk${cleared ? " is-cleared" : ""}`}
      style={{ "--clock-size": `${world.fontSize}px`, "--copy-h": `${textHeight}px`, "--clock-bottom": `${world.digitsBottom}px` } as CSSProperties}>
      <div key={wall.id} className="desk-wall">
        {world.top > 0 && (
          <img className="desk-mirror" src={wall.src} alt=""
            style={{ ...box, top: world.top - world.height + 1 }} />
        )}
        <img src={wall.src} alt="" style={box} fetchPriority="high" />
        <p className="desk-clock" style={{ top: world.digitsTop, height: world.digitsBottom - world.digitsTop }}>
          <span className="desk-date">{formatDateLong(now)}</span>
          <span className="desk-time">{formatTime(now)}</span>
        </p>
        <img className="desk-front" src={wall.src} alt="" style={{ ...box, clipPath: clip }} />
      </div>

      <div className="desk-column">
        {!narrow && (
          <div className="desk-dock" inert={cleared}>
            <DemoDock id="hero-dock" cluster={DOCK} wall={wall} u={unit} />
          </div>
        )}
        {sceneSeen && (
          <div className="desk-scene" inert={!cleared}>
            <DemoScene cluster={narrow ? SCENE_NARROW : SCENE} wall={wall} u={narrow ? 1.15 : unit} />
          </div>
        )}
      </div>

      <div ref={text} className="desk-copy">
        <h1>{da.hero.title}</h1>
        <p>{da.hero.intro}</p>
        <div className="desk-actions">
          <Download />
          <button type="button" className="btn btn-quiet" data-desktop-toggle onClick={onToggle} aria-keyshortcuts="d">
            {cleared ? da.hero.hide : da.hero.show}
            <kbd aria-hidden="true">D</kbd>
          </button>
        </div>
      </div>

      <div className="desk-side">
        <p className="desk-note">{da.demoNote}</p>
        <div className="picker" role="radiogroup" aria-label={da.walls.label}>
          {Object.values(WALLS).map((item) => (
            <label key={item.id} title={item.name}>
              <input type="radio" name="wall" checked={item.id === wallId} onChange={() => onWall(item.id)} />
              <img src={item.thumb} alt={item.name} width="96" height="60" />
            </label>
          ))}
        </div>
      </div>

      <DesktopWindows windows={windows} onSet={onSet} />
    </div>
  );
}
