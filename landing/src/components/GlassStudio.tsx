import { useEffect, useState } from "react";
import { Pause, Play } from "@phosphor-icons/react";
import studioOcean from "../assets/studio-ocean.webp";

type Theme = "aurora" | "laerk" | "grafit";
type Cluster = "all-in-one" | "mini-trio" | "capsule";
type Backdrop = "ocean" | "obsidian";
type Engine = "plate" | "acrylic" | "tint";

const THEME_META: Record<Theme, { label: string; dot: string }> = {
  aurora: { label: "Aurora · Frosted Light", dot: "#ffffff" },
  laerk: { label: "Lærk · Warm Ceramic Stone", dot: "#f6b733" },
  grafit: { label: "Grafit · Smoked Obsidian", dot: "#7fe3c1" },
};

const ENGINE_META: Record<Engine, string> = {
  plate: "Wallpaper Plate",
  acrylic: "Win11 Acrylic",
  tint: "Simple Tint",
};

const CLUSTERS: { id: Cluster; label: string }[] = [
  { id: "all-in-one", label: "All-in-One" },
  { id: "mini-trio", label: "Mini Trio" },
  { id: "capsule", label: "Capsule" },
];

function useClock() {
  const [now, setNow] = useState(() => new Date());
  useEffect(() => {
    const id = window.setInterval(() => setNow(new Date()), 1000);
    return () => window.clearInterval(id);
  }, []);
  return now;
}

function weekNumber(d: Date): number {
  const date = new Date(Date.UTC(d.getFullYear(), d.getMonth(), d.getDate()));
  const day = date.getUTCDay() || 7;
  date.setUTCDate(date.getUTCDate() + 4 - day);
  const yearStart = new Date(Date.UTC(date.getUTCFullYear(), 0, 1));
  return Math.ceil(((date.getTime() - yearStart.getTime()) / 86400000 + 1) / 7);
}

function fmtTime(d: Date): string {
  return new Intl.DateTimeFormat("en-GB", {
    hour: "2-digit",
    minute: "2-digit",
    hour12: false,
  }).format(d);
}

function fmtDate(d: Date): string {
  return new Intl.DateTimeFormat("en-GB", {
    weekday: "long",
    day: "numeric",
    month: "long",
  }).format(d);
}

/* ── Shared widget pieces ──────────────────────────────────────── */

function ClockFace({ large = true }: { large?: boolean }) {
  const now = useClock();
  return (
    <>
      <div className="gw-row">
        <span className="gw-label">Clock</span>
        <span className="gw-chip">Week {weekNumber(now)}</span>
      </div>
      <div className="gw-clock-time" style={large ? undefined : { fontSize: 30 }}>
        {fmtTime(now)}
      </div>
      <div className="gw-clock-date">{fmtDate(now)}</div>
    </>
  );
}

function EqBars({ playing }: { playing: boolean }) {
  return (
    <div className={`gw-eq${playing ? "" : " paused"}`} aria-hidden>
      <i />
      <i />
      <i />
      <i />
    </div>
  );
}

function MediaControls() {
  const [playing, setPlaying] = useState(true);
  const [progress, setProgress] = useState(42);

  useEffect(() => {
    if (!playing) return;
    const id = window.setInterval(() => {
      setProgress((p) => (p >= 100 ? 0 : p + 0.5));
    }, 1000);
    return () => window.clearInterval(id);
  }, [playing]);

  return (
    <>
      <div className="gw-row">
        <span className="gw-label">Media</span>
        <span className="gw-chip">Spotify · GSMTC</span>
      </div>
      <div className="gw-track-title">Ambient Study — Sample UI</div>
      <div className="gw-row">
        <button
          className="gw-play"
          onClick={() => setPlaying((p) => !p)}
          aria-label={playing ? "Pause preview" : "Play preview"}
          aria-pressed={playing}
        >
          {playing ? (
            <Pause size={14} weight="fill" aria-hidden />
          ) : (
            <Play size={14} weight="fill" aria-hidden />
          )}
        </button>
        <EqBars playing={playing} />
      </div>
      <div className="gw-progress" aria-hidden>
        <div className="gw-progress-fill" style={{ width: `${progress}%` }} />
      </div>
    </>
  );
}

function SystemStrip() {
  return (
    <>
      <div className="gw-row">
        <span className="gw-label">System</span>
        <span className="gw-chip">Preview · PDH · DXGI · NVML</span>
      </div>
      <div className="gw-stats-compact">
        <span>
          CPU <b>—</b>
        </span>
        <span>
          RAM <b>—</b>
        </span>
        <span>
          GPU <b>—</b>
        </span>
      </div>
    </>
  );
}

function WeatherStrip() {
  return (
    <div className="gw-row gw-weather-row">
      <span className="gw-label">Weather</span>
      <span className="gw-chip">Preview · MET Norway —</span>
    </div>
  );
}

/* ── Cluster layouts ───────────────────────────────────────────── */

function AllInOne() {
  return (
    <div className="gw gw-aio">
      <div className="gw-aio-section">
        <ClockFace />
      </div>
      <div className="gw-aio-section">
        <MediaControls />
      </div>
      <div className="gw-aio-section">
        <SystemStrip />
      </div>
      <div className="gw-aio-section gw-aio-last">
        <WeatherStrip />
      </div>
    </div>
  );
}

function MiniTrio() {
  return (
    <div className="widget-col widget-col-trio">
      <div className="gw gw-compact">
        <ClockFace large={false} />
        <div className="gw-divider" />
        <WeatherStrip />
      </div>
      <div className="gw gw-compact">
        <MediaControls />
      </div>
      <div className="gw gw-compact">
        <SystemStrip />
      </div>
    </div>
  );
}

function Capsule() {
  const now = useClock();
  const [playing, setPlaying] = useState(true);
  return (
    <div className="gw gw-capsule">
      <span className="gw-capsule-time">{fmtTime(now)}</span>
      <span className="gw-capsule-sep" aria-hidden />
      <button
        className="gw-play gw-play-sm"
        onClick={() => setPlaying((p) => !p)}
        aria-label={playing ? "Pause preview" : "Play preview"}
        aria-pressed={playing}
      >
        {playing ? (
          <Pause size={11} weight="fill" aria-hidden />
        ) : (
          <Play size={11} weight="fill" aria-hidden />
        )}
      </button>
      <span className="gw-chip">Spotify · GSMTC</span>
      <EqBars playing={playing} />
      <span className="gw-capsule-sep" aria-hidden />
      <span className="gw-capsule-stat">
        CPU <b>—</b>
      </span>
    </div>
  );
}

/* ── Segmented control ─────────────────────────────────────────── */

function Segmented<T extends string>({
  label,
  options,
  value,
  onChange,
}: {
  label: string;
  options: { id: T; label: string; dot?: string }[];
  value: T;
  onChange: (v: T) => void;
}) {
  return (
    <div className="seg-group">
      <span className="seg-label">{label}</span>
      <div className="seg" role="group" aria-label={label}>
        {options.map((o) => (
          <button key={o.id} aria-pressed={value === o.id} onClick={() => onChange(o.id)}>
            {o.dot && <span className="dot" style={{ background: o.dot }} aria-hidden />}
            {o.label}
          </button>
        ))}
      </div>
    </div>
  );
}

/* ── Studio section ────────────────────────────────────────────── */

export default function GlassStudio() {
  const [theme, setTheme] = useState<Theme>("grafit");
  const [cluster, setCluster] = useState<Cluster>("all-in-one");
  const [backdrop, setBackdrop] = useState<Backdrop>("ocean");
  const [engine, setEngine] = useState<Engine>("plate");
  const [windowOn, setWindowOn] = useState(false);

  const themeClass =
    theme === "aurora"
      ? "theme-aurora-live"
      : theme === "laerk"
        ? "theme-laerk-live"
        : "theme-grafit-live";

  const engineClass =
    engine === "acrylic" ? "engine-acrylic" : engine === "tint" ? "engine-tint" : "engine-plate";

  return (
    <section id="glass" aria-label="Liquid glass playground">
      <div className="wrap">
        <div className="section-head" data-reveal>
          <span className="eyebrow">01 — Liquid Glass</span>
          <h2 className="section-title">
            Three glass signatures. Sampled straight from your wallpaper.
          </h2>
          <p className="section-sub">
            Switch themes, glass engines, and window layering live — rendered with Open
            Dock&apos;s actual surface recipes.
          </p>
        </div>

        <div data-reveal>
          <div className="studio-controls">
            <Segmented<Theme>
              label="Theme"
              value={theme}
              onChange={setTheme}
              options={[
                { id: "aurora", label: "Aurora", dot: "#ffffff" },
                { id: "laerk", label: "Lærk", dot: "#f6b733" },
                { id: "grafit", label: "Grafit", dot: "#7fe3c1" },
              ]}
            />
            <Segmented<Engine>
              label="Engine"
              value={engine}
              onChange={setEngine}
              options={[
                { id: "plate", label: "Wallpaper Plate" },
                { id: "acrylic", label: "Win11 Acrylic" },
                { id: "tint", label: "Simple Tint" },
              ]}
            />
            <Segmented<Cluster>
              label="Cluster"
              value={cluster}
              onChange={setCluster}
              options={CLUSTERS}
            />
            <Segmented<Backdrop>
              label="Backdrop"
              value={backdrop}
              onChange={setBackdrop}
              options={[
                { id: "ocean", label: "Ocean Waves" },
                { id: "obsidian", label: "Obsidian Night" },
              ]}
            />
            <button
              className="btn btn-ghost layer-toggle"
              aria-pressed={windowOn}
              onClick={() => setWindowOn((v) => !v)}
            >
              Test App Window (HWND_BOTTOM)
            </button>
          </div>

          <div className={`studio-stage ${themeClass} ${engineClass}`}>
            {backdrop === "ocean" ? (
              <div className="studio-backdrop">
                <img src={studioOcean} alt="" aria-hidden />
              </div>
            ) : (
              <div className="studio-backdrop obsidian" aria-hidden />
            )}

            <div className={`mock-window${windowOn ? " on" : ""}`} aria-hidden={!windowOn}>
              <div className="mock-titlebar">
                <span className="dots" aria-hidden>
                  <i />
                  <i />
                  <i />
                </span>
                main.rs — focused app window
              </div>
              <div className="mock-code">
                <span className="kw">fn</span> <span className="fn">main</span>() {"{"}
                {"\n"}    <span className="kw">let</span> layer = <span className="str">"HWND_BOTTOM"</span>;
                {"\n"}    <span className="fn">assert!</span>(widgets.stay_put(layer));
                {"\n"}    <span className="fn">println!</span>(<span className="str">"focus never stolen"</span>);
                {"\n"}{"}"}
              </div>
            </div>

            <div className={`studio-widgets studio-widgets-${cluster}`}>
              {cluster === "all-in-one" && <AllInOne />}
              {cluster === "mini-trio" && <MiniTrio />}
              {cluster === "capsule" && <Capsule />}
            </div>

            <div className={`hwnd-indicator${windowOn ? " on" : ""}`}>
              <span className="pulse-dot" aria-hidden />
              HWND_BOTTOM · MA_NOACTIVATE
            </div>
          </div>

          <div className="studio-caption">
            <span>
              {THEME_META[theme].label} · {ENGINE_META[engine]}
            </span>
            <span>Live preview · local clock only · no telemetry read from your machine</span>
          </div>
        </div>
      </div>
    </section>
  );
}
