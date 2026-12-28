import { useEffect, useLayoutEffect, useMemo, useRef, useState, type CSSProperties } from "react";
import type { WidgetSize } from "../../../src/shared/bindings";
import { formatDateLong, formatTime } from "../../../src/shared/format";
import type { FreeWidgetKind } from "../../../src/widget/registry";
import { useClock } from "../../../src/widget/kinds/clock/useClock";
import blurred from "../assets/thumb-alpenglow.webp";
import { Download, Mark } from "../components";
import { DemoWidget } from "../demo/Demo";
import { DOWNLOAD, useMedia } from "../lib/hooks";
import { horizonClip, layoutWorld, WALLS } from "../scene/walls";
import { da } from "../shared/i18n/da";

const { alpenglow, "glacier-summit": glacier, "earth-night": earth } = WALLS;

/** Filmens længde i skærmhøjder, ud over den første. */
const LENGTH = 6.9;

type Item = { kind: FreeWidgetKind; size: WidgetSize; col: number; row: number; span?: number };
/** Opstillingen måles i widgetenheder. System står præcis i midten, så kameraet kan trække sig ud fra den. */
const WIDE: Item[] = [
  { kind: "clock", size: "m", col: 0, row: 0 },
  { kind: "note", size: "l", col: 0, row: 1, span: 2 },
  { kind: "agents", size: "m", col: 1, row: 0 },
  { kind: "system", size: "m", col: 1, row: 1 },
  { kind: "timer", size: "m", col: 1, row: 2 },
  { kind: "weather", size: "m", col: 2, row: 0 },
  { kind: "nowPlaying", size: "m", col: 2, row: 1 },
  { kind: "discord", size: "m", col: 2, row: 2 },
];
const NARROW: Item[] = [
  { kind: "clock", size: "m", col: 0, row: 0 },
  { kind: "system", size: "m", col: 0, row: 1 },
  { kind: "weather", size: "m", col: 0, row: 2 },
];
const CELL_W = 276;
const CELL_H = 132;
const GAP = 14;

/** Billedets yderste pixelrækker er mørkere; de skæres af, så spejlingen af himlen ikke får en streg. */
const TRIM = 6;

const clamp = (v: number) => Math.min(1, Math.max(0, v));
/** Blød overgang fra 0 til 1, mens t går fra a til b. */
const ease = (t: number, a: number, b: number) => {
  const x = clamp((t - a) / (b - a));
  return x * x * x * (x * (x * 6 - 15) + 10);
};
const mix = (a: number, b: number, x: number) => a + (b - a) * x;

export function Film() {
  const root = useRef<HTMLElement>(null);
  const stage = useRef<HTMLDivElement>(null);
  const narrow = useMedia("(max-width: 800px)");
  const still = useMedia("(prefers-reduced-motion: reduce)");
  const [view, setView] = useState({ width: window.innerWidth, height: window.innerHeight });
  const now = useClock(false);

  useLayoutEffect(() => {
    const element = stage.current!;
    const observer = new ResizeObserver(() => setView({ width: element.clientWidth, height: element.clientHeight }));
    observer.observe(element);
    return () => observer.disconnect();
  }, []);

  const world = useMemo(() => layoutWorld(alpenglow, view.width, view.height), [view]);
  const clip = useMemo(() => horizonClip("alpenglow"), []);
  const box = { left: world.left, top: world.top, width: world.width, height: world.height };
  const peak = `${world.left + alpenglow.peakX * world.width}px ${world.digitsBottom}px`;

  const items = narrow ? NARROW : WIDE;
  const cols = narrow ? 1 : 3;
  const gridW = cols * CELL_W + (cols - 1) * GAP;
  const gridH = 3 * CELL_H + 2 * GAP;
  const unit = Math.min((view.width * (narrow ? 0.86 : 0.8)) / gridW, (view.height * 0.6) / gridH, 1.7);
  const solo = Math.min((view.width * 0.88) / CELL_W, (view.height * 0.36) / CELL_H, 2.3);

  useEffect(() => {
    const film = root.current!;
    const get = (name: string) => film.querySelector<HTMLElement>(`[data-f="${name}"]`)!;
    const el = {
      sky: get("sky"), clock: get("clock"), front: get("front"), title: get("title"), soft: get("soft"),
      glacier: get("glacier"), earth: get("earth"), grid: get("grid"), dim: get("dim"),
      music: get("music"), weather: get("weather"), system: get("system"), all: get("all"),
    };
    const others = [...el.grid.querySelectorAll<HTMLElement>("[data-other]")];
    const move = still ? 0 : 1;

    const show = (node: HTMLElement, opacity: number, transform = "") => {
      node.style.setProperty("--o", opacity.toFixed(3));
      node.style.transform = transform;
      node.style.visibility = opacity < 0.01 ? "hidden" : "visible";
      node.inert = opacity < 0.6;
    };
    const chapter = (node: HTMLElement, t: number, start: number, end: number) => {
      const into = ease(t, start, start + 0.55);
      const out = ease(t, end, end + 0.4);
      show(node, into * (1 - out), `translateY(${(move * (mix(6, 0, into) - 5 * out)).toFixed(2)}vh) scale(${mix(1 - 0.06 * move, 1, into).toFixed(4)})`);
    };

    const draw = (t: number) => {
      const push = ease(t, 0, 1.7) * move;
      el.sky.style.transform = `scale(${mix(1, 1.1, push)})`;
      el.front.style.transform = `scale(${mix(1, 1.32, push)})`;
      el.clock.style.transform = `translateY(${mix(0, world.fontSize * 0.75, ease(t, 0.05, 1.15) * move)}px)`;
      el.clock.style.opacity = String(1 - ease(t, 0.5, 1.1));
      show(el.title, 1 - ease(t, 0.02, 0.5), `translateY(${-4 * ease(t, 0, 0.6) * move}vh)`);
      el.soft.style.opacity = String(ease(t, 0.75, 1.4));

      chapter(el.music, t, 0.95, 2);

      const day = ease(t, 2.05, 2.75);
      el.glacier.style.opacity = String(day);
      el.glacier.style.transform = `scale(${mix(1.18, 1, clamp((t - 2) / 2.4) * move)})`;
      chapter(el.weather, t, 2.6, 3.6);

      const night = ease(t, 3.65, 4.35);
      el.earth.style.opacity = String(night);
      el.earth.style.transform = `scale(${mix(1.3, 1, ease(t, 3.6, 6.2) * move)})`;

      const into = ease(t, 4.2, 4.75);
      const back = ease(t, 5, 6.1);
      const from = solo / unit;
      show(el.grid, into, `translateY(${mix(6, 0, into) * move}vh) scale(${mix(from, 1, back).toFixed(4)})`);
      others.forEach((node, i) => {
        const o = ease(t, 5.15 + i * 0.05, 5.75 + i * 0.05);
        node.style.setProperty("--o", (o * into).toFixed(3));
        node.style.visibility = o < 0.01 ? "hidden" : "visible";
      });
      show(el.system, into * (1 - ease(t, 4.95, 5.3)));
      show(el.all, ease(t, 5.7, 6.2));
      el.dim.style.opacity = String(Math.max(ease(t, 0.75, 1.4) * 0.3, day * 0.5) * (1 - night) + night * 0.15);
    };

    // Kameraet følger scroll med lidt træghed og står helt stille, når det er fremme.
    let frame = 0;
    let at = -1;
    let last = 0;
    const target = () => clamp(-film.getBoundingClientRect().top / (film.offsetHeight - view.height)) * LENGTH;
    const step = (time = 0) => {
      const goal = target();
      const passed = last ? Math.min(100, time - last) : 16;
      last = time;
      at = at < 0 || still || Math.abs(goal - at) < 0.0008 ? goal : at + (goal - at) * (1 - Math.exp(-passed / 130));
      draw(at);
      frame = at === goal ? 0 : requestAnimationFrame(step);
      if (!frame) last = 0;
    };
    const wake = () => {
      if (!frame) frame = requestAnimationFrame(step);
    };
    step();
    window.addEventListener("scroll", wake, { passive: true });
    return () => {
      cancelAnimationFrame(frame);
      window.removeEventListener("scroll", wake);
    };
  }, [still, view, world, narrow, unit, solo]);

  return (
    <section ref={root} className="film" style={{ height: `${(LENGTH + 1) * 100}svh` }} aria-label="Open Dock">
      <div ref={stage} className="f-stage" style={{ "--clock": `${world.fontSize}px` } as CSSProperties}>
        <div className="f-camera" style={{ transformOrigin: peak }}>
          <div data-f="sky" className="f-layer" style={{ transformOrigin: peak }}>
            {world.top > 0 && <img className="f-mirror" src={alpenglow.src} alt="" style={{ ...box, top: world.top - world.height + 2 * TRIM, clipPath: `inset(${TRIM - 1}px 0 0)` }} />}
            <img src={alpenglow.src} alt="" style={{ ...box, clipPath: world.top > 0 ? `inset(${TRIM}px 0 0)` : undefined }} fetchPriority="high" />
          </div>
          <div data-f="clock" className="f-layer">
            <p className="f-clock" style={{ top: world.digitsTop, height: world.digitsBottom - world.digitsTop }}>
              <span className="f-clock-date">{formatDateLong(now)}</span>
              <span className="f-clock-time">{formatTime(now)}</span>
            </p>
          </div>
          <div data-f="front" className="f-layer" style={{ transformOrigin: peak }}>
            <img src={alpenglow.src} alt="" style={{ ...box, clipPath: clip }} />
          </div>
        </div>
        <img data-f="soft" className="f-fill f-soft" src={blurred} alt="" />
        <img data-f="glacier" className="f-fill" src={glacier.src} alt="" fetchPriority="low" />
        <img data-f="earth" className="f-fill" src={earth.src} alt="" fetchPriority="low" />
        <div data-f="dim" className="f-fill f-dim" />
        <div className="f-fill f-grade" />

        <header className="f-top">
          <a href="#top"><Mark size={18} />{da.brand}</a>
          <a href={DOWNLOAD}>{da.downloadShort}</a>
        </header>

        <div data-f="title" className="f-title">
          <h1>{da.hero.title}</h1>
          <p>{da.hero.intro}</p>
          <Download />
        </div>

        {(["music", "weather"] as const).map((name) => (
          <div key={name} data-f={name} className="f-chapter">
            <DemoWidget kind={name === "music" ? "nowPlaying" : "weather"} size="m" u={solo} />
            <h2>{da.film[name]}</h2>
          </div>
        ))}

        <div data-f="grid" className="f-grid" style={{ width: gridW * unit, height: gridH * unit }}>
          {items.map(({ kind, size, col, row }) => (
            <div key={kind} {...(kind === "system" ? {} : { "data-other": "" })} className="f-cell"
              style={{ left: col * (CELL_W + GAP) * unit, top: row * (CELL_H + GAP) * unit }}>
              <DemoWidget kind={kind} size={size} u={unit} />
            </div>
          ))}
        </div>
        <h2 data-f="system" className="f-caption" style={{ top: `calc(50% + ${(CELL_H * solo) / 2}px + 5vh)` }}>{da.film.system}</h2>
        <div data-f="all" className="f-caption f-all">
          <h2>{da.film.all}</h2>
          <p>{da.demoNote}</p>
        </div>
      </div>
    </section>
  );
}
