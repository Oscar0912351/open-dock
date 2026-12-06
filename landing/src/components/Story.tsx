import { useState, type ReactNode } from "react";
import { useMedia } from "../lib/hooks";
import { Screen, WALLS, type Cam, type Placed, type Scene } from "./Screen";

const RIGHT: Placed[] = [
  { id: "clock", kind: "clockM", x: 672, y: 40 },
  { id: "player", kind: "playerM", x: 672, y: 184 },
  { id: "weather", kind: "weatherM", x: 672, y: 328 },
  { id: "note", kind: "noteL", x: 960, y: 40 },
  { id: "system", kind: "systemM", x: 960, y: 328 },
  { id: "focus", kind: "focusS", x: 960, y: 472 },
];
const LEFT: Placed[] = [
  { id: "clock", kind: "clockM", x: 96, y: 48 },
  { id: "player", kind: "playerM", x: 96, y: 192 },
  { id: "weather", kind: "weatherM", x: 96, y: 336 },
  { id: "note", kind: "noteL", x: 384, y: 48 },
  { id: "system", kind: "systemM", x: 384, y: 336 },
  { id: "focus", kind: "focusS", x: 96, y: 480 },
];

const base: Scene = {
  round: 0, wall: "alpine", theme: "aurora", widgets: RIGHT, player: "play",
  note: { state: "closed", x: 640, y: 104, max: false }, cc: "closed", edit: false, selected: null, menu: null,
};

type Frame = { id: string; side: "l" | "r"; cam: Cam; mcam: Cam; scene: Scene; body: ReactNode };
const FRAMES: Frame[] = [
  {
    id: "music", side: "l", cam: { x: 674, y: 250, span: 700 }, mcam: { x: 810, y: 250, span: 300 },
    scene: { ...base, wall: "facade" },
    body: <>
      <h2>Your music, right on the wallpaper.</h2>
      <p>Spotify, your browser, VLC. Whatever's playing shows up here, and you can pause or skip without switching apps.</p>
    </>,
  },
  {
    id: "windows", side: "l", cam: { x: 760, y: 330, span: 1180 }, mcam: { x: 806, y: 300, span: 380 },
    scene: { ...base, wall: "glacier", note: { ...base.note, state: "open" } },
    body: <>
      <h2>Your windows still come first.</h2>
      <p>Apps open on top like they always do. Minimize them and the widgets are right where you left them.</p>
    </>,
  },
  {
    id: "walls", side: "l", cam: { x: 760, y: 340, span: 1280 }, mcam: { x: 880, y: 330, span: 340 },
    scene: { ...base, wall: "earth", theme: "grafit", cc: "open", ccBox: { x: 500, y: 72, w: 760, h: 528 } },
    body: <>
      <h2>Change the wallpaper whenever you like.</h2>
      <p>Pick one of the built-in 4K photos or use your own picture or video. Try it: click one.</p>
    </>,
  },
  {
    id: "layout", side: "r", cam: { x: 640, y: 350, span: 1280 }, mcam: { x: 234, y: 330, span: 380 },
    scene: { ...base, wall: "towers", theme: "grafit", widgets: LEFT, edit: true, selected: "clock" },
    body: <>
      <h2>Put everything where you want it.</h2>
      <p>Right-click a widget, choose Edit layout and drag. Everything snaps into place.<span className="fine-only"> Go ahead and drag one.</span></p>
    </>,
  },
];

function Shot({ id, side, cam, mcam, scene: init, body, hero, className }: Frame & { hero?: boolean; className?: string }) {
  const narrow = useMedia("(max-width: 720px)");
  const [scene, setScene] = useState(init);
  return (
    <section id={id} className={`shot ${className ?? ""}`} aria-label={hero ? undefined : `Open Dock on the ${WALLS[init.wall].name} wallpaper`}>
      <Screen scene={scene} setScene={setScene} cam={narrow ? mcam : cam} t0={hero ? 900 : 180} label={`A Windows desktop with Open Dock widgets on the ${WALLS[scene.wall].name} wallpaper.`} />
      <div className={`shot-shade side-${side}`} aria-hidden="true" />
      <div className={`shot-cap is-${side}`}>{body}</div>
    </section>
  );
}

export function Story({ hero }: { hero: ReactNode }) {
  return (
    <>
      <Shot id="top" side="l" hero className="is-hero" cam={{ x: 700, y: 360, span: 1280 }} mcam={{ x: 810, y: 360, span: 380 }} scene={base} body={hero} />
      {FRAMES.map(f => <Shot key={f.id} {...f} />)}
    </>
  );
}
