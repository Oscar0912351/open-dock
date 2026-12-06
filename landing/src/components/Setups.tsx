import { useState } from "react";
import { useMedia } from "../lib/hooks";
import { Screen, THEME_NAME, WALLS, type Cam, type Placed, type Scene, type Theme, type WallId } from "./Screen";

type Setup = { id: string; name: string; text: string; wall: WallId; theme: Theme; widgets: Placed[]; list: string; cam: Cam; mcam: Cam };
const SETUPS: Setup[] = [
  {
    id: "work", name: "Workday", wall: "glacier", theme: "laerk",
    text: "The time, the weather and your to-do list, plus a focus timer for when you need to get stuff done.",
    list: "Clock, weather, system, checklist, focus",
    cam: { x: 640, y: 360, span: 1280 }, mcam: { x: 750, y: 360, span: 380 },
    widgets: [
      { id: "clock", kind: "clockM", x: 612, y: 96 },
      { id: "weather", kind: "weatherM", x: 612, y: 240 },
      { id: "system", kind: "systemM", x: 612, y: 384 },
      { id: "note", kind: "noteL", x: 900, y: 96 },
      { id: "focus", kind: "focusS", x: 900, y: 384 },
    ],
  },
  {
    id: "night", name: "Night owl", wall: "earth", theme: "grafit",
    text: "Dark glass for late nights, with your music and your Discord call low on the screen.",
    list: "Clock, weather, now playing, Discord",
    cam: { x: 640, y: 360, span: 1280 }, mcam: { x: 750, y: 360, span: 380 },
    widgets: [
      { id: "clock", kind: "clockM", x: 612, y: 240 },
      { id: "weather", kind: "weatherPill", x: 972, y: 312 },
      { id: "player", kind: "playerM", x: 612, y: 384 },
      { id: "discord", kind: "discordM", x: 900, y: 384 },
    ],
  },
  {
    id: "bold", name: "Bold colours", wall: "facade", theme: "aurora",
    text: "Clear glass picks up the colours behind it, so the widgets always match your wallpaper.",
    list: "Clock, weather, focus",
    cam: { x: 640, y: 360, span: 1280 }, mcam: { x: 822, y: 360, span: 380 },
    widgets: [
      { id: "clock", kind: "clockM", x: 684, y: 144 },
      { id: "weather", kind: "weatherM", x: 684, y: 288 },
      { id: "focus", kind: "focusS", x: 972, y: 144 },
    ],
  },
  {
    id: "basics", name: "Just the basics", wall: "towers", theme: "grafit",
    text: "Three small pills in the corner. The rest of your desktop stays clean.",
    list: "Clock, weather and music as pills",
    cam: { x: 640, y: 360, span: 1280 }, mcam: { x: 1062, y: 360, span: 380 },
    widgets: [
      { id: "clock", kind: "clockPill", x: 960, y: 84 },
      { id: "weather", kind: "weatherPill", x: 960, y: 144 },
      { id: "player", kind: "playerPill", x: 960, y: 204 },
    ],
  },
];

const sceneFor = (s: Setup, round: number): Scene => ({
  round, wall: s.wall, theme: s.theme, widgets: s.widgets, player: "play",
  note: { state: "closed", x: 300, y: 130, max: false }, cc: "closed", edit: false, selected: null, menu: null,
});

export function Setups() {
  const narrow = useMedia("(max-width: 720px)");
  const [i, setI] = useState(0);
  const [scene, setScene] = useState<Scene>(() => sceneFor(SETUPS[0], 0));
  const cur = SETUPS[i];
  const pick = (k: number) => { setI(k); setScene(s => sceneFor(SETUPS[k], s.round + 1)); };

  return (
    <section id="examples" className="setups" aria-labelledby="examples-h">
      <div id="setup-panel" role="tabpanel" className="setups-stage">
        <Screen scene={scene} setScene={setScene} cam={narrow ? cur.mcam : cur.cam} label={`The ${cur.name} setup: ${cur.list} on the ${WALLS[cur.wall].name} wallpaper`} />
        <div className="setups-shade" aria-hidden="true" />
      </div>
      <div className="setups-copy">
        <h2 id="examples-h">Make it yours.</h2>
        <p className="setups-lead">Mix widgets, glass and wallpapers. A few ideas to start with:</p>
        <div className="setups-tabs" role="tablist" aria-label="Example setups">
          {SETUPS.map((s, k) => (
            <button key={s.id} type="button" role="tab" aria-selected={k === i} aria-controls="setup-panel" className="setups-tab" onClick={() => pick(k)}>
              <img src={WALLS[s.wall].src} alt="" loading="lazy" />
              <span><b>{s.name}</b><small>{WALLS[s.wall].name} · {THEME_NAME[s.theme]}</small></span>
            </button>
          ))}
        </div>
        <p className="setups-text" aria-live="polite">{cur.text}</p>
      </div>
    </section>
  );
}
