import { useEffect, useLayoutEffect, useRef, useState, type ComponentType, type CSSProperties, type PointerEvent as RPointerEvent, type RefObject } from "react";
import { hhmm, useNow } from "../lib/hooks";
import { COPENHAGEN } from "../lib/weather";
import { ClockM, ClockPill, ClockS, DiscordM, FocusS, NoteL, PlayerM, PlayerPill, SystemM, WeatherM, WeatherPill, type PlayState } from "./widgets";
import alpine from "../assets/alpine-valley.webp";
import facade from "../assets/curved-facade.webp";
import glacier from "../assets/glacier-summit.webp";
import earth from "../assets/earth-night.webp";
import towers from "../assets/monolith-towers.webp";
import logo from "../assets/logo.png";

/* Virtual screen: a 1080p laptop at 150 % scaling = 1280×720 logical pixels. */
export const VW = 1280, VH = 720, BAR = 48, DESK_H = VH - BAR;
const SNAP = 12;
const snap = (v: number) => Math.round(v / SNAP) * SNAP;
const clamp = (v: number, lo: number, hi: number) => Math.min(Math.max(v, lo), hi);

export type Theme = "aurora" | "laerk" | "grafit";
/* Theme names as shown in the app's English UI. */
export const THEME_NAME: Record<Theme, string> = { aurora: "Neutral glass", laerk: "Warm glass", grafit: "Dark glass" };

/* Wallpapers from the app's curated catalog (src-tauri/src/wallpaper/catalog.rs), with their English titles. */
export type WallId = "alpine" | "facade" | "glacier" | "earth" | "towers";
export const WALLS: Record<WallId, { name: string; src: string; scrim: number }> = {
  alpine: { name: "Alpine Valley", src: alpine, scrim: 0.16 },
  facade: { name: "Curved Facade", src: facade, scrim: 0.14 },
  glacier: { name: "Glacier Summit", src: glacier, scrim: 0.24 },
  earth: { name: "Earth at Night", src: earth, scrim: 0 },
  towers: { name: "Monolith Towers", src: towers, scrim: 0.2 },
};
const WALL_ORDER: WallId[] = ["alpine", "facade", "glacier", "earth", "towers"];

export type Kind = "clockM" | "clockS" | "clockPill" | "playerM" | "playerPill" | "weatherM" | "weatherPill" | "systemM" | "noteL" | "focusS" | "discordM";
const SIZE: Record<Kind, [number, number]> = {
  clockM: [276, 132], clockS: [132, 132], clockPill: [204, 48], playerM: [276, 132], playerPill: [204, 48], weatherM: [276, 132],
  weatherPill: [204, 48], systemM: [276, 132], noteL: [276, 276], focusS: [132, 132], discordM: [276, 132],
};
type AnyW = ComponentType<Record<string, unknown>>;
const Weather = (p: object) => <WeatherM {...p} place={COPENHAGEN} />;
const WeatherP = (p: object) => <WeatherPill {...p} place={COPENHAGEN} />;
const COMP: Record<Kind, AnyW> = {
  clockM: ClockM, clockS: ClockS, clockPill: ClockPill, playerM: PlayerM as AnyW, playerPill: PlayerPill as AnyW, weatherM: Weather,
  weatherPill: WeatherP, systemM: SystemM, noteL: NoteL, focusS: FocusS, discordM: DiscordM,
};

export type Placed = { id: string; kind: Kind; x: number; y: number; z?: number };
/** Brings a widget to the front without moving it in the DOM (keeps pointer capture and animations). z stays in 0..n-1, below windows. */
export const raiseWidget = (ws: Placed[], id: string) => {
  const order = ws.map((w, i) => ({ id: w.id, z: w.id === id ? Infinity : w.z ?? i })).sort((a, b) => a.z - b.z).map(o => o.id);
  return ws.map(w => ({ ...w, z: order.indexOf(w.id) }));
};

export type WinState = "closed" | "open" | "min";
export type Scene = {
  round: number;
  wall: WallId;
  theme: Theme;
  widgets: Placed[];
  player: PlayState;
  note: { state: WinState; x: number; y: number; max: boolean };
  cc: WinState;
  edit: boolean;
  selected: string | null;
  menu: { x: number; y: number; id: string } | null;
  glide?: boolean;
  /** Where the control center window sits. Defaults to CC. */
  ccBox?: Box;
};

/** Camera: the virtual point placed in the middle of the frame, and how many virtual pixels fit across. */
export type Cam = { x: number; y: number; span: number };
export type Aim = (c: Cam, instant?: boolean) => void;
const WIDE: Cam = { x: VW / 2, y: VH / 2, span: VW };

export const NOTE_W = 560, NOTE_H = 360;
/* Control center geometry. Kept in sync with the .ccw-* rules in site.css. */
export type Box = { x: number; y: number; w: number; h: number };
export const CC: Box = { x: 320, y: 56, w: 880, h: 560 };

export const TASK = { notepad: { x: 706, y: VH - 24 }, dock: { x: 750, y: VH - 24 } };

export function clampPos(k: Kind, x: number, y: number) {
  const [w, h] = SIZE[k];
  return { x: clamp(x, 0, VW - w), y: clamp(y, 0, DESK_H - h) };
}

type Props = {
  scene: Scene;
  setScene: (f: (s: Scene) => Scene) => void;
  label: string;
  /** Static framing. Changes pan smoothly. */
  cam?: Cam;
  /** Gets a function that moves the camera without re-rendering (scroll-driven film). */
  aimRef?: RefObject<Aim | null>;
  /** Delay before the widgets form, so they can arrive after the wallpaper. */
  t0?: number;
  className?: string;
};

/**
 * A Windows desktop rendered at a fixed virtual size and scaled to cover its box.
 * The camera eases toward its target with a short rAF loop that stops as soon as it settles.
 */
export function Screen({ scene, setScene, label, cam, aimRef, t0 = 180, className }: Props) {
  const vp = useRef<HTMLDivElement>(null);
  const scr = useRef<HTMLDivElement>(null);
  const size = useRef({ w: 0, h: 0 });
  const target = useRef<Cam>(cam ?? WIDE);
  const cur = useRef<Cam | null>(null);
  const fit = useRef({ s: 1, tx: 0, ty: 0 });
  const raf = useRef(0);
  const [ready, setReady] = useState(false);
  const [grab, setGrab] = useState<null | { id: string; dx: number; dy: number }>(null);
  const now = useNow();

  const solve = (c: Cam) => {
    const { w, h } = size.current;
    const s = Math.max(w / VW, h / VH, w / c.span);
    return { s, tx: clamp(w / 2 - c.x * s, w - VW * s, 0), ty: clamp(h / 2 - c.y * s, h - VH * s, 0) };
  };
  const paint = () => {
    fit.current = solve(cur.current!);
    const { s, tx, ty } = fit.current;
    scr.current!.style.transform = `translate3d(${tx}px, ${ty}px, 0) scale(${s})`;
  };
  const stop = () => { cancelAnimationFrame(raf.current); raf.current = 0; scr.current?.classList.remove("is-moving"); };

  const aim: Aim = (c, instant) => {
    target.current = c;
    if (!size.current.w) return;
    if (instant || !cur.current || matchMedia("(prefers-reduced-motion: reduce)").matches) { stop(); cur.current = c; paint(); return; }
    if (raf.current) return;
    scr.current!.classList.add("is-moving");
    let last = performance.now();
    const step = (t: number) => {
      const k = 1 - Math.exp(-(t - last) / 170);
      last = t;
      const a = cur.current!, b = target.current;
      const n = { x: a.x + (b.x - a.x) * k, y: a.y + (b.y - a.y) * k, span: Math.exp(Math.log(a.span) + (Math.log(b.span) - Math.log(a.span)) * k) };
      const done = Math.abs(n.x - b.x) < 0.3 && Math.abs(n.y - b.y) < 0.3 && Math.abs(n.span - b.span) < 0.5;
      cur.current = done ? b : n;
      paint();
      if (done) stop(); else raf.current = requestAnimationFrame(step);
    };
    raf.current = requestAnimationFrame(step);
  };
  const aimLatest = useRef(aim);
  aimLatest.current = aim;

  useLayoutEffect(() => {
    const el = vp.current!;
    const ro = new ResizeObserver(([e]) => {
      size.current = { w: e.contentRect.width, h: e.contentRect.height };
      if (!size.current.w) return;

      stop();
      cur.current = target.current;
      paint();
      setReady(true);
    });
    ro.observe(el);
    if (aimRef) aimRef.current = (c, i) => aimLatest.current(c, i);
    return () => { ro.disconnect(); stop(); if (aimRef) aimRef.current = null; };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  useEffect(() => { if (cam) aimLatest.current(cam); }, [cam]);

  const toVirtual = (e: { clientX: number; clientY: number }) => {
    const r = vp.current!.getBoundingClientRect(), { s, tx, ty } = fit.current;
    return { x: (e.clientX - r.left - tx) / s, y: (e.clientY - r.top - ty) / s };
  };
  const patch = (p: Partial<Scene>) => setScene(s => ({ ...s, ...p }));

  const startGrab = (e: RPointerEvent<HTMLElement>, id: string, x: number, y: number) => {
    // Touch scrolls the page; dragging is for mouse and pen.
    if (e.pointerType === "touch" || e.button !== 0 || (e.target as HTMLElement).closest("button,input,label,a,.no-drag")) return;
    const v = toVirtual(e);
    e.currentTarget.setPointerCapture(e.pointerId);
    setGrab({ id, dx: v.x - x, dy: v.y - y });
    setScene(s => ({ ...s, menu: null, glide: false, selected: id === "note" ? s.selected : id, widgets: id === "note" ? s.widgets : raiseWidget(s.widgets, id) }));
  };
  const moveGrab = (e: RPointerEvent<HTMLElement>) => {
    if (!grab) return;
    const v = toVirtual(e);
    const x = v.x - grab.dx, y = v.y - grab.dy;
    setScene(s => {
      if (grab.id === "note") return { ...s, note: { ...s.note, max: false, x: Math.round(clamp(x, -NOTE_W + 120, VW - 120)), y: Math.round(clamp(y, 0, DESK_H - 40)) } };
      return { ...s, widgets: s.widgets.map(w => (w.id === grab.id ? { ...w, ...clampPos(w.kind, snap(x), snap(y)) } : w)) };
    });
  };
  const endGrab = () => {
    if (!grab) return;
    setGrab(null);
    setScene(s => ({ ...s, selected: s.edit ? s.selected : null }));
  };

  const editing = scene.edit || (grab !== null && grab.id !== "note");
  const n = scene.note;
  const noteBox = n.max ? { x: 0, y: 0, w: VW, h: DESK_H } : { x: n.x, y: n.y, w: NOTE_W, h: NOTE_H };
  const wall = WALLS[scene.wall];

  return (
    <div ref={vp} className={`scr-vp ${className ?? ""}`} role="img" aria-label={label} onContextMenu={e => e.preventDefault()}>
      <div
        ref={scr}
        className={`scr theme-${scene.theme} ${editing ? "is-edit" : ""} ${grab ? "is-grabbing" : ""} ${scene.glide ? "is-glide" : ""} ${ready ? "is-ready" : ""}`}
        style={{ width: VW, height: VH, "--scrim-a": wall.scrim } as CSSProperties}
      >
        <div className="scr-walls" onDoubleClick={() => scene.edit && patch({ edit: false, selected: null })} onPointerDown={() => scene.menu && patch({ menu: null })}>
          <WallStack wall={scene.wall} />
        </div>
        <div className="scr-dots" aria-hidden="true" />

        {ready && scene.widgets.map((w, i) => {
          const C = COMP[w.kind];
          return (
            <C
              key={`${w.id}-${scene.round}`}
              t0={t0 + i * 110}
              start={w.kind.startsWith("player") ? scene.player : undefined}
              className={`${editing ? "is-editing" : ""} ${scene.selected === w.id ? "is-selected" : ""}`}
              style={{ "--x": w.x, "--y": w.y, "--i": i, zIndex: 2 + (w.z ?? i) } as CSSProperties}
              onPointerDown={(e: RPointerEvent<HTMLElement>) => startGrab(e, w.id, w.x, w.y)}
              onPointerMove={moveGrab}
              onPointerUp={endGrab}
              onPointerCancel={endGrab}
              onContextMenu={(e: RPointerEvent<HTMLElement>) => { e.preventDefault(); const v = toVirtual(e); patch({ menu: { x: Math.round(v.x), y: Math.round(v.y), id: w.id } }); }}
            />
          );
        })}

        {editing && (
          <div className="scr-editbar">
            <span><b>Editing layout</b> · Drag them where you want · Double-click the desktop when you're done</span>
            <button type="button" tabIndex={-1} onClick={() => patch({ edit: false, selected: null })}>Done</button>
          </div>
        )}

        {/* Notepad: an ordinary window that covers the widgets */}
        <div
          className={`win note-win is-${n.state} ${n.max ? "is-max" : ""}`}
          style={{ left: noteBox.x, top: noteBox.y, width: noteBox.w, height: noteBox.h, "--tx": `${TASK.notepad.x - (noteBox.x + noteBox.w / 2)}px`, "--ty": `${TASK.notepad.y - (noteBox.y + noteBox.h / 2)}px` } as CSSProperties}
          aria-hidden={n.state !== "open"}
        >
          <div className="nw-tabs" onPointerDown={e => startGrab(e, "note", n.x, n.y)} onPointerMove={moveGrab} onPointerUp={endGrab} onPointerCancel={endGrab}
            onDoubleClick={() => setScene(s => ({ ...s, note: { ...s.note, max: !s.note.max } }))}>
            <span className="nw-tab"><NotepadIcon s={16} />groceries.txt<span className="nw-x">×</span></span>
            <span className="nw-plus">+</span>
            <span className="grow" />
            <WinControls
              onMin={() => setScene(s => ({ ...s, note: { ...s.note, state: "min" } }))}
              onMax={() => setScene(s => ({ ...s, note: { ...s.note, max: !s.note.max } }))}
              onClose={() => setScene(s => ({ ...s, note: { ...s.note, state: "closed", max: false } }))}
            />
          </div>
          <div className="nw-menu"><span>File</span><span>Edit</span><span>View</span></div>
          <div className="nw-text">
            <p>Friday</p>
            <p>- coffee beans</p>
            <p>- oats and milk</p>
            <p>- something for Mia's birthday</p>
            <p>&nbsp;</p>
            <p>Call the barber before 4 pm<span className="nw-caret" /></p>
          </div>
          <div className="nw-status"><span>Ln 6, Col 28</span><span>100%</span><span>Windows (CRLF)</span><span>UTF-8</span></div>
        </div>

        <ControlCenter
          state={scene.cc}
          box={scene.ccBox ?? CC}
          wall={scene.wall}
          count={scene.widgets.length}
          onPick={w => patch({ wall: w })}
          onMin={() => patch({ cc: "min" })}
          onClose={() => patch({ cc: "closed" })}
        />

        {scene.menu && (
          <div className="ctx" style={{ left: Math.min(scene.menu.x, VW - 220), top: Math.min(scene.menu.y, DESK_H - 210) }} role="menu">
            <button type="button" role="menuitem" onClick={() => patch({ menu: null, edit: true, selected: scene.menu!.id })}>Edit layout</button>
            <button type="button" role="menuitem" className="sub" disabled title="Only in the app">Size</button>
            <button type="button" role="menuitem" className="sub" disabled title="Only in the app">Layer</button>
            <i />
            <button type="button" role="menuitem" onClick={() => patch({ menu: null, cc: "open" })}>Widget settings…</button>
            <button type="button" role="menuitem" onClick={() => patch({ menu: null })}>Close menu</button>
          </div>
        )}

        <Taskbar
          now={now}
          note={n.state}
          cc={scene.cc}
          onNote={() => setScene(s => ({ ...s, note: { ...s.note, state: s.note.state === "open" ? "min" : "open" } }))}
          onDock={() => setScene(s => ({ ...s, cc: s.cc === "open" ? "min" : "open" }))}
        />
      </div>
    </div>
  );
}

/** Open Dock's control center, Wallpapers page (layout and wording from the app's English UI). */
function ControlCenter({ state, box, wall, count, onPick, onMin, onClose }: { state: WinState; box: Box; wall: WallId; count: number; onPick: (w: WallId) => void; onMin: () => void; onClose: () => void }) {
  const nav: [string, string, number?][] = [["Gallery", "grid"], ["Desktop", "desk", count], ["Wallpapers", "img"], ["Settings", "gear"]];
  return (
    <div
      className={`win ccw is-${state}`}
      style={{ left: box.x, top: box.y, width: box.w, height: box.h, "--tx": `${TASK.dock.x - (box.x + box.w / 2)}px`, "--ty": `${TASK.dock.y - (box.y + box.h / 2)}px` } as CSSProperties}
      aria-hidden={state !== "open"}
    >
      <aside className="ccw-side">
        <div className="ccw-brand"><img src={logo} alt="" width={16} height={16} />Open Dock<span>v0.1.0</span></div>
        <nav>
          {nav.map(([name, icon, badge]) => (
            <span key={name} className={name === "Wallpapers" ? "on" : ""}><NavIcon id={icon} />{name}{badge ? <b>{badge}</b> : null}</span>
          ))}
        </nav>
        <div className="ccw-foot"><i />Active · {count} widgets</div>
      </aside>
      <div className="ccw-main">
        <div className="ccw-title">
          <span>Wallpapers</span>
          <WinControls onMin={onMin} onMax={() => undefined} onClose={onClose} noMax />
        </div>
        <div className="ccw-body">
          <div className="ccw-head">
            <h3>Wallpapers</h3>
            <p>Crisp photos and live wallpapers that go easy on your GPU.</p>
            <div className="ccw-chips"><span className="on">All</span><span>Animated</span><span>Photos</span><span>Custom</span></div>
          </div>
          <div className="ccw-grid">
            {WALL_ORDER.map(id => (
              <button key={id} type="button" tabIndex={-1} className={`ccw-tile ${id === wall ? "on" : ""}`} onClick={() => onPick(id)} aria-label={`Use wallpaper: ${WALLS[id].name}`}>
                <span className="ccw-thumb"><img src={WALLS[id].src} alt="" draggable={false} />{id === wall && <i className="ccw-check" />}</span>
                <span className="ccw-name">{WALLS[id].name}</span>
              </button>
            ))}
          </div>
        </div>
      </div>
    </div>
  );
}

function NavIcon({ id }: { id: string }) {
  const p: Record<string, string> = {
    grid: "M4 4h6v6H4zM14 4h6v6h-6zM4 14h6v6H4zM14 14h6v6h-6z",
    desk: "M3 5h18v11H3zM8 20h8M12 16v4",
    img: "M3 5h18v14H3zM3 16l5-5 4 4 3-3 6 6M15.5 9.5h.01",
    gear: "M12 9a3 3 0 1 0 0 6 3 3 0 0 0 0-6zM19 12a7 7 0 0 0-.1-1.2l2-1.5-2-3.4-2.3.9a7 7 0 0 0-2-1.2L14.2 3h-4.4l-.4 2.6a7 7 0 0 0-2 1.2l-2.3-.9-2 3.4 2 1.5a7 7 0 0 0 0 2.4l-2 1.5 2 3.4 2.3-.9a7 7 0 0 0 2 1.2l.4 2.6h4.4l.4-2.6a7 7 0 0 0 2-1.2l2.3.9 2-3.4-2-1.5c.1-.4.1-.8.1-1.2z",
  };
  return <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.7" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true"><path d={p[id]} /></svg>;
}

function WinControls({ onMin, onMax, onClose, noMax }: { onMin: () => void; onMax: () => void; onClose: () => void; noMax?: boolean }) {
  return (
    <span className="wc no-drag">
      <button type="button" tabIndex={-1} aria-label="Minimize" onClick={onMin}><svg viewBox="0 0 10 10"><path d="M1 5h8" /></svg></button>
      {!noMax && <button type="button" tabIndex={-1} aria-label="Maximize" onClick={onMax}><svg viewBox="0 0 10 10"><rect x="1" y="1" width="8" height="8" rx="1" /></svg></button>}
      <button type="button" tabIndex={-1} aria-label="Close" className="wc-x" onClick={onClose}><svg viewBox="0 0 10 10"><path d="M1 1l8 8M9 1l-8 8" /></svg></button>
    </span>
  );
}

function NotepadIcon({ s }: { s: number }) {
  return (
    <svg width={s} height={s} viewBox="0 0 24 24" aria-hidden="true">
      <rect x="4" y="3" width="16" height="18" rx="2.5" fill="#5DB3F5" />
      <rect x="4" y="3" width="16" height="4.5" rx="2" fill="#2F7FD8" />
      <path d="M8 11h8M8 14.5h8M8 18h5" stroke="#fff" strokeWidth="1.5" strokeLinecap="round" />
    </svg>
  );
}

function Taskbar({ now, note, cc, onNote, onDock }: { now: Date; note: WinState; cc: WinState; onNote: () => void; onDock: () => void }) {
  const dot = (s: WinState) => (s === "open" ? "is-active" : s === "min" ? "is-open" : "");
  return (
    <div className="tbar no-drag">
      <div className="tbar-mid">
        <span className="tb-ic" aria-hidden="true">
          <svg width="22" height="22" viewBox="0 0 24 24"><defs><linearGradient id="st-g" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stopColor="#7DD3FF" /><stop offset="1" stopColor="#1F8BF0" /></linearGradient></defs><rect x="2" y="2" width="9.5" height="9.5" rx="1.4" fill="url(#st-g)" /><rect x="12.5" y="2" width="9.5" height="9.5" rx="1.4" fill="url(#st-g)" /><rect x="2" y="12.5" width="9.5" height="9.5" rx="1.4" fill="url(#st-g)" /><rect x="12.5" y="12.5" width="9.5" height="9.5" rx="1.4" fill="url(#st-g)" /></svg>
        </span>
        <span className="tb-ic" aria-hidden="true">
          <svg width="22" height="22" viewBox="0 0 24 24" fill="none" stroke="#fff" strokeWidth="1.8" strokeLinecap="round"><circle cx="10.5" cy="10.5" r="6" /><path d="M15 15l5 5" /></svg>
        </span>
        <span className="tb-ic" aria-hidden="true">
          <svg width="24" height="24" viewBox="0 0 24 24"><path d="M2.5 6.5a2 2 0 0 1 2-2h5l2 2.2h8a2 2 0 0 1 2 2V18a2 2 0 0 1-2 2h-15a2 2 0 0 1-2-2z" fill="#F2B42B" /><path d="M2.5 9.5h19V18a2 2 0 0 1-2 2h-15a2 2 0 0 1-2-2z" fill="#FFD45C" /></svg>
        </span>
        <span className="tb-ic" aria-hidden="true">
          <svg width="24" height="24" viewBox="0 0 24 24"><defs><linearGradient id="br-g" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stopColor="#5BE0C4" /><stop offset="1" stopColor="#1C7FD6" /></linearGradient></defs><circle cx="12" cy="12" r="9.5" fill="url(#br-g)" /><path d="M2.8 12h18.4M12 2.5c3 3.2 3 15.8 0 19M12 2.5c-3 3.2-3 15.8 0 19" stroke="rgba(255,255,255,.75)" strokeWidth="1.2" fill="none" /></svg>
        </span>
        <button type="button" tabIndex={-1} className={`tb-ic ${dot(note)}`} aria-label="Notepad" onClick={onNote}><NotepadIcon s={24} /></button>
        <button type="button" tabIndex={-1} className={`tb-ic ${dot(cc)}`} aria-label="Open Dock" onClick={onDock}><img src={logo} alt="" width={24} height={24} draggable={false} /></button>
      </div>
      <div className="tbar-tray" aria-hidden="true">
        <svg width="14" height="14" viewBox="0 0 16 16" fill="none" stroke="#fff" strokeWidth="1.4" strokeLinecap="round"><path d="M4 10l4-4 4 4" /></svg>
        <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="#fff" strokeWidth="1.7" strokeLinecap="round"><path d="M2.5 9a14 14 0 0 1 19 0M5.5 12.5a9.5 9.5 0 0 1 13 0M8.6 16a5 5 0 0 1 6.8 0" /><circle cx="12" cy="19.2" r="1.2" fill="#fff" stroke="none" /></svg>
        <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="#fff" strokeWidth="1.7" strokeLinecap="round" strokeLinejoin="round"><path d="M4 9.5h3.5L12 5.5v13l-4.5-4H4z" /><path d="M15.5 9a4 4 0 0 1 0 6M18 6.5a7.5 7.5 0 0 1 0 11" /></svg>
        <span className="tb-time"><span>{hhmm(now)}</span><span>{now.toLocaleDateString("en-GB")}</span></span>
        <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="#fff" strokeWidth="1.7" strokeLinecap="round" strokeLinejoin="round"><path d="M6 16.5V11a6 6 0 0 1 12 0v5.5l1.5 1.5h-15z" /><path d="M10 20.5a2 2 0 0 0 4 0" /></svg>
      </div>
    </div>
  );
}

/** Only the current and previous wallpaper are in the DOM; the new one fades in over the old. */
export function WallStack({ wall }: { wall: WallId }) {
  const [stack, setStack] = useState<WallId[]>([wall]);
  useEffect(() => setStack(s => (s[s.length - 1] === wall ? s : [...s.filter(x => x !== wall).slice(-1), wall])), [wall]);
  return <>{stack.map((id, i) => <img key={id} src={WALLS[id].src} alt="" className={i === stack.length - 1 && stack.length > 1 ? "in" : ""} decoding="async" draggable={false} />)}</>;
}
