import { useEffect, useMemo, useRef, useState } from "react";
import type { ClusterConfig, ClusterModule, MediaSnapshot } from "../../../src/shared/bindings";
import { addTimer, clearTimers, onTimersChanged, setPlaying, timerCount } from "../demo/backend";
import { DemoDock } from "../demo/Demo";
import { listen } from "../demo/tauri/event";
import { useSize } from "../lib/hooks";
import type { Wall } from "../scene/walls";
import { da } from "../shared/i18n/da";

const copy = da.dock;
type Extra = "music" | "timer" | "note";

const chip = (id: string, kind: ClusterModule["kind"]): ClusterModule => ({
  id,
  kind,
  defaultMode: "compact",
  autoRule: "none",
  settings: {},
});

const CHIPS = [chip("dock-clock", "clock"), chip("dock-weather", "weather"), chip("dock-system", "system")];

const EXTRAS: Record<Extra, ClusterModule> = {
  music: { id: "dock-media", kind: "nowPlaying", defaultMode: "hidden", autoRule: "expandWhenPlaying", settings: {} },
  timer: { id: "dock-timer", kind: "timer", defaultMode: "hidden", autoRule: "showOnHover", settings: {} },
  note: { id: "dock-note", kind: "note", defaultMode: "expanded", autoRule: "none", settings: { mode: "checklist", title: "Huskeliste" } },
};

export function DockSection({ wall }: { wall: Wall }) {
  // Senest tændte står forrest, så det er det, docken folder ud.
  const [active, setActive] = useState<Extra[]>([]);
  const stage = useRef<HTMLDivElement>(null);
  const { width } = useSize(stage);
  const u = width ? Math.min(1.6, (width - 32) / 264) : 1.6;

  const set = (extra: Extra, on: boolean) =>
    setActive((prev) => (on ? [extra, ...prev.filter((x) => x !== extra)] : prev.filter((x) => x !== extra)));

  // Kontakterne følger demoens tilstand, også når den ændres et andet sted på siden.
  useEffect(() => {
    let dispose = () => {};
    void listen<MediaSnapshot>("provider://media", ({ payload }) => set("music", payload.status === "playing"))
      .then((off) => (dispose = off));
    const offTimers = onTimersChanged(() => {
      if (timerCount("dock-timer") === 0) set("timer", false);
    });
    return () => {
      dispose();
      offTimers();
    };
  }, []);

  const toggle = (extra: Extra) => {
    const on = !active.includes(extra);
    set(extra, on);
    if (extra === "music") setPlaying(on);
    if (extra === "timer") {
      if (on) addTimer("dock-timer", copy.timerLabel, 6 * 60_000);
      else clearTimers("dock-timer");
    }
  };

  const config = useMemo<ClusterConfig>(
    () => ({
      presetId: "pillBar",
      width: 264,
      maxHeight: 240,
      resizeBehavior: "adaptive",
      anchor: "top",
      modules: [...CHIPS, ...active.map((extra) => EXTRAS[extra])],
    }),
    [active],
  );

  return (
    <section className="dock" id="dock" aria-labelledby="dock-title">
      <div className="dock-text">
        <h2 id="dock-title">{copy.title}</h2>
        <p>{copy.text}</p>
        <div className="switches">
          {(Object.keys(EXTRAS) as Extra[]).map((extra) => (
            <button key={extra} type="button" role="switch" className="switch" aria-checked={active.includes(extra)}
              onClick={() => toggle(extra)}>
              <span aria-hidden="true" />
              {copy[extra]}
            </button>
          ))}
        </div>
      </div>
      <div ref={stage} className="dock-stage" data-plate={wall.focus} style={{ backgroundImage: `url("${wall.src}")`, backgroundPosition: `50% ${wall.focus * 100}%` }}>
        <DemoDock id="pill-dock" cluster={config} wall={wall} u={u} />
      </div>
    </section>
  );
}
