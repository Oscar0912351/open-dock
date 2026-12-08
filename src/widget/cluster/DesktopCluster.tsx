import { useContext, useLayoutEffect, useRef, type CSSProperties } from "react";
import type { ClusterModule, ModuleMode, SceneSlot } from "../../shared/bindings";
import { formatDateLong, formatTime } from "../../shared/format";
import { ipc } from "../../shared/ipc";
import { fireIpc } from "../../shared/logging";
import { DepthInk } from "../DepthInk";
import { validTimeZone } from "../kinds/clock/Clock";
import { resolveClockSettings } from "../kinds/clock/settings";
import { useClock } from "../kinds/clock/useClock";
import { afterPaint, SCENE_DATE_EM, SceneContext } from "../scene";
import { ClusterModuleView, type ClusterModuleSharedData } from "./CompactModules";

function slotInk(slot: SceneSlot) {
  return slot.darkInk ? " scene-dark-ink" : "";
}

function SceneClock({ mod, open, toggle, slot }: {
  mod: ClusterModule;
  open: boolean;
  toggle: () => void;
  slot: SceneSlot | null;
}) {
  const { timezone, showDate, showSeconds } = resolveClockSettings(mod.settings);
  const zone = validTimeZone(timezone) ?? undefined;
  const now = useClock(showSeconds);
  // The slot is the time's line box; the date sits in the band above it.
  const style: (CSSProperties & Record<string, string | number>) | undefined = slot
    ? {
        left: slot.x,
        top: slot.y - SCENE_DATE_EM * slot.height,
        width: slot.width,
        height: (1 + SCENE_DATE_EM) * slot.height,
        "--clock-size": `${slot.height}px`,
      }
    : undefined;
  return (
    <button type="button" className={`scene-clock${slot ? slotInk(slot) : ""}`} style={style}
      data-island aria-expanded={open} onClick={toggle}>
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
  const scene = useContext(SceneContext);
  const plan = scene?.plan ?? null;
  const look = scene?.look ?? 0;
  // Same rule as the planner in Rust: the first clock that is not switched off.
  const clock = modules.find(m => m.kind === "clock" && (pillBar || m.defaultMode !== "hidden"));
  const rest = modules.filter(m => m !== clock);
  const visible = modules.filter(m => {
    if (m === clock) return expandedId === m.id;
    return modes.get(m.id) !== "hidden" || (pillBar && (m.kind === "weather" || m.kind === "system"));
  });
  const layoutKey = visible.map(m => `${m.id}:${modes.get(m.id)}`).join(":");
  useLayoutEffect(() => {
    const el = root.current;
    if (!el) return;
    const islands = [...el.querySelectorAll<HTMLElement>("[data-island]")];
    // Room for the soft halo around the ink; the rest of the window is cut away.
    const margin = 12;
    let previous = "";
    const update = () => {
      const rects: [number, number, number, number][] = [];
      const d = window.devicePixelRatio;
      for (const node of islands) {
        const r = node.getBoundingClientRect();
        const l = Math.floor(Math.max(0, r.left - margin) * d);
        const t = Math.floor(Math.max(0, r.top - margin) * d);
        const right = Math.ceil(Math.min(innerWidth, r.right + margin) * d);
        const bottom = Math.ceil(Math.min(innerHeight, r.bottom + margin) * d);
        if (right > l && bottom > t) rects.push([l, t, right, bottom]);
      }
      const key = JSON.stringify(rects);
      if (key === previous) return;
      previous = key;
      fireIpc(ipc.widgetSceneRegions(look, rects), "widget_scene_regions");
    };
    // The window stays hidden until this layout is on screen; cut out
    // earlier, the islands would show the dock's last frame.
    let observer: ResizeObserver | null = null;
    const cancel = afterPaint(() => {
      observer = new ResizeObserver(update);
      for (const node of [el, ...islands]) observer.observe(node);
      update();
    });
    return () => {
      cancel();
      observer?.disconnect();
    };
  }, [layoutKey, clock?.id, plan, look]);

  const view = (m: ClusterModule) => (
    <div key={m.id} className="scene-module" data-island>
      <ClusterModuleView mod={m} shared={shared}
        mode={m === clock || modes.get(m.id) === "expanded" ? "expanded" : "compact"}
        onToggleExpand={onToggle} />
    </div>
  );
  const toggleClock = clock ? () => onToggle(clock.id) : undefined;

  if (!plan || plan.stacks.length === 0) {
    return (
      <div className="desktop-composition" ref={root}>
        {clock && toggleClock && <SceneClock mod={clock} slot={null} open={expandedId === clock.id} toggle={toggleClock} />}
        <div className="scene-modules">{visible.map(view)}</div>
      </div>
    );
  }

  // Every module has a fixed home, so nothing jumps when another one appears.
  const half = Math.max(1, Math.ceil(rest.length / plan.stacks.length));
  const home = (m: ClusterModule) => (m === clock ? 0 : Math.min(plan.stacks.length - 1, Math.floor(rest.indexOf(m) / half)));
  return (
    <div className="desktop-scene" ref={root}>
      {clock && toggleClock && <SceneClock mod={clock} slot={plan.clock} open={expandedId === clock.id} toggle={toggleClock} />}
      {plan.stacks.map((slot, i) => (
        <div key={i} className={`scene-stack${slotInk(slot)}`}
          style={{ left: slot.x, top: slot.y, width: slot.width, maxHeight: slot.height }}>
          {visible.filter(m => home(m) === i).map(view)}
        </div>
      ))}
    </div>
  );
}
