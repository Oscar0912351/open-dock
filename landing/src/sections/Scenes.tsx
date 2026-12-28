import { useLayoutEffect, useMemo, useRef, useState, type CSSProperties } from "react";
import type { WidgetSize } from "../../../src/shared/bindings";
import { formatDateLong, formatTime } from "../../../src/shared/format";
import type { FreeWidgetKind } from "../../../src/widget/registry";
import { useClock } from "../../../src/widget/kinds/clock/useClock";
import earth from "../assets/earth-night.webp";
import glacier from "../assets/glacier-summit.webp";
import blurred from "../assets/thumb-alpenglow.webp";
import { Download, Mark } from "../components";
import { DemoWidget } from "../demo/Demo";
import { DOWNLOAD, useMedia } from "../lib/hooks";
import { horizonClip, layoutWorld, WALLS } from "../scene/walls";
import { da } from "../shared/i18n/da";

const { alpenglow } = WALLS;

type Item = { kind: FreeWidgetKind; size: WidgetSize; col: number; row: number };
/** Opstillingen måles i widgetenheder. */
const WIDE: Item[] = [
  { kind: "clock", size: "m", col: 0, row: 0 },
  { kind: "note", size: "l", col: 0, row: 1 },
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

/** Åbningen: uret står bag bjerget. Billedet ligger to gange, og det forreste er klippet langs horisonten. */
export function Hero() {
  const stage = useRef<HTMLElement>(null);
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

  return (
    <section ref={stage} className="f-hero" style={{ "--clock": `${world.fontSize}px` } as CSSProperties}>
      <div className="f-camera" style={{ transformOrigin: peak }}>
        <div className="f-layer">
          {world.top > 0 && <img className="f-mirror" src={alpenglow.src} alt="" style={{ ...box, top: world.top - world.height + 2 * TRIM, clipPath: `inset(${TRIM - 1}px 0 0)` }} />}
          <img src={alpenglow.src} alt="" style={{ ...box, clipPath: world.top > 0 ? `inset(${TRIM}px 0 0)` : undefined }} fetchPriority="high" />
        </div>
        <p className="f-clock" style={{ top: world.digitsTop, height: world.digitsBottom - world.digitsTop }}>
          <span className="f-clock-date">{formatDateLong(now)}</span>
          <span className="f-clock-time">{formatTime(now)}</span>
        </p>
        <div className="f-layer">
          <img src={alpenglow.src} alt="" style={{ ...box, clipPath: clip }} />
        </div>
      </div>
      <div className="f-grade" />

      <header className="f-top">
        <a href="#top"><Mark size={18} />{da.brand}</a>
        <a href={DOWNLOAD}>{da.downloadShort}</a>
      </header>
      <div className="f-title">
        <h1>{da.hero.title}</h1>
        <p>{da.hero.intro}</p>
        <Download />
      </div>
    </section>
  );
}

/** To widgets tæt på og derefter hele skrivebordet. Almindelig scroll, ingen bevægelse. */
export function Scenes() {
  const root = useRef<HTMLDivElement>(null);
  const [width, setWidth] = useState(() => document.documentElement.clientWidth);
  const narrow = useMedia("(max-width: 800px)");

  useLayoutEffect(() => {
    const element = root.current!;
    const observer = new ResizeObserver(() => setWidth(element.clientWidth));
    observer.observe(element);
    return () => observer.disconnect();
  }, []);

  const items = narrow ? NARROW : WIDE;
  const cols = narrow ? 1 : 3;
  const gridW = cols * CELL_W + (cols - 1) * GAP;
  const gridH = 3 * CELL_H + 2 * GAP;
  const unit = Math.min((width * (narrow ? 0.86 : 0.8)) / gridW, 1.55);
  const solo = Math.min((width * (narrow ? 0.8 : 0.36)) / CELL_W, 2.1);

  return (
    <div ref={root}>
      <div className="f-pair">
        <section className="f-panel">
          <img className="f-soft" src={blurred} alt="" />
          <DemoWidget kind="nowPlaying" size="m" u={solo} />
          <h2>{da.scenes.music}</h2>
        </section>
        <section className="f-panel">
          <img src={glacier} alt="" loading="lazy" />
          <DemoWidget kind="weather" size="m" u={solo} />
          <h2>{da.scenes.weather}</h2>
        </section>
      </div>
      <section className="f-all">
        <img src={earth} alt="" loading="lazy" />
        <h2>{da.scenes.all}</h2>
        <div className="f-grid" style={{ width: gridW * unit, height: gridH * unit }}>
          {items.map(({ kind, size, col, row }) => (
            <div key={kind} className="f-cell" style={{ left: col * (CELL_W + GAP) * unit, top: row * (CELL_H + GAP) * unit }}>
              <DemoWidget kind={kind} size={size} u={unit} />
            </div>
          ))}
        </div>
        <p>{da.demoNote}</p>
      </section>
    </div>
  );
}
