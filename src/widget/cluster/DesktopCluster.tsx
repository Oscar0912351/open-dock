import { useLayoutEffect, useRef } from "react";
import type { ClusterModule, ModuleMode } from "../../shared/bindings";
import { formatDateLong, formatTime } from "../../shared/format";
import { ipc } from "../../shared/ipc";
import { fireIpc } from "../../shared/logging";
import { DepthInk } from "../DepthInk";
import { validTimeZone } from "../kinds/clock/Clock";
import { resolveClockSettings } from "../kinds/clock/settings";
import { useClock } from "../kinds/clock/useClock";
import { ClusterModuleView, type ClusterModuleSharedData } from "./CompactModules";

function SceneClock({ mod, open, toggle }: { mod: ClusterModule; open: boolean; toggle: () => void }) {
  const { timezone, showDate, showSeconds } = resolveClockSettings(mod.settings);
  const zone = validTimeZone(timezone) ?? undefined;
  const now = useClock(showSeconds);
  return (
    <button type="button" className="scene-clock" data-island aria-expanded={open} onClick={toggle}>
      <span className="scene-date">{showDate && formatDateLong(now, zone)}</span>
      <span className="scene-time"><DepthInk>{formatTime(now, zone, showSeconds)}</DepthInk></span>
    </button>
  );
}

interface Props {
  modules: ClusterModule[];
  modes: ReadonlyMap<string, ModuleMode>;
  shared: ClusterModuleSharedData;
  expandedId: string | null;
  onToggle: (id: string) => void;
  pillBar: boolean;
}

export function DesktopCluster({ modules, modes, shared, expandedId, onToggle, pillBar }: Props) {
  const root = useRef<HTMLDivElement>(null);
  const clock = modules.find(m => m.kind === "clock" && (pillBar || modes.get(m.id) !== "hidden"));
  const visible = modules.filter(m => {
    if (m === clock) return expandedId === m.id;
    return modes.get(m.id) !== "hidden" || (pillBar && (m.kind === "weather" || m.kind === "system"));
  });
  const layoutKey = visible.map(m => `${m.id}:${modes.get(m.id)}`).join(":");
  useLayoutEffect(() => {
    const el = root.current;
    if (!el) return;
    const grid = el.querySelector<HTMLElement>(".scene-modules");
    const islands = [...el.querySelectorAll<HTMLElement>("[data-island]")];
    let previous = "";
    const update = () => {
      const rects: [number, number, number, number][] = [];
      const scrolls = grid && grid.scrollHeight > grid.clientHeight;
      const nodes = scrolls ? [...islands.filter(n => !grid.contains(n)), grid] : islands;
      for (const node of nodes) {
        const r = node.getBoundingClientRect();
        const d = window.devicePixelRatio;
        const l = Math.floor(Math.max(0, r.left - 2) * d), t = Math.floor(Math.max(0, r.top - 2) * d);
        const right = Math.ceil(Math.min(innerWidth, r.right + 2) * d);
        const bottom = Math.ceil(Math.min(innerHeight, r.bottom + 2) * d);
        if (right > l && bottom > t) rects.push([l, t, right, bottom]);
      }
      const key = JSON.stringify(rects);
      if (key === previous) return;
      previous = key;
      fireIpc(ipc.widgetSceneRegions(rects), "widget_scene_regions");
    };
    const observer = new ResizeObserver(update);
    for (const node of [el, ...islands]) observer.observe(node);
    update();
    return () => observer.disconnect();
  }, [layoutKey, clock?.id]);

  return (
    <div className="desktop-composition" ref={root}>
      {clock && <SceneClock mod={clock} open={expandedId === clock.id} toggle={() => onToggle(clock.id)} />}
      <div className="scene-modules">
        {visible.map(m => (
          <div key={m.id} className="scene-module" data-island>
            <ClusterModuleView mod={m} shared={shared}
              mode={m === clock || modes.get(m.id) === "expanded" ? "expanded" : "compact"}
              onToggleExpand={onToggle} />
          </div>
        ))}
      </div>
    </div>
  );
}
