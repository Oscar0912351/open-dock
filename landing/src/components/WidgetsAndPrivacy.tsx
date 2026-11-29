import {
  Clock,
  CloudSun,
  Cpu,
  DiscordLogo,
  MusicNote,
  NotePencil,
  SquaresFour,
  Rows,
  Pill,
} from "@phosphor-icons/react";

const FREEFORM_WIDGETS = [
  {
    icon: Clock,
    name: "Clock",
    desc: "Tabular-numeric world clock with week numbers, rendered in pure CSS motion.",
  },
  {
    icon: MusicNote,
    name: "Media Player",
    desc: "GSMTC-driven playback control with quantized visualizer — no polling, event push only.",
  },
  {
    icon: Cpu,
    name: "System Monitor",
    desc: "CPU, GPU and memory from reference-counted PDH, DXGI and NVML providers.",
  },
  {
    icon: CloudSun,
    name: "Weather",
    desc: "MET Norway and Open-Meteo forecasts fetched through Rust reqwest, cached in core.",
  },
  {
    icon: NotePencil,
    name: "Note & Checklist",
    desc: "Persistent scratch notes and checklists, owned entirely by the Rust state layer.",
  },
  {
    icon: DiscordLogo,
    name: "Discord Voice",
    desc: "Voice channel presence via Discord RPC — mute and deafen state at a glance.",
  },
];

const CLUSTERS = [
  {
    icon: SquaresFour,
    name: "All-in-One Box",
    desc: "Adaptive cluster that expands when audio starts via two-phase Win32 sizing.",
  },
  {
    icon: Rows,
    name: "Mini Trio",
    desc: "Three compact plates snapped to the dot grid with ~120 Hz Rust drag feedback.",
  },
  {
    icon: Pill,
    name: "Capsule Bar",
    desc: "A single ambient capsule — time, media and status compressed into one strip.",
  },
];

const SHORTCUTS: [string, string][] = [
  ["Ctrl+Alt+E", "Edit layout"],
  ["Ctrl+Alt+H", "Show/hide widgets"],
  ["Alt+Drag", "Free placement"],
  ["Arrows / Shift+Arrows", "1px / 8px nudge"],
  ["Ctrl+1..5", "Control Center views"],
];

const ENDPOINTS: [string, string][] = [
  ["Weather forecasts", "MET Norway / Open-Meteo"],
  ["Wallpaper artwork", "Unsplash"],
  ["Signed update checks", "GitHub Releases"],
  ["Voice presence", "Discord RPC"],
  ["Browser media duration", "YouTube"],
];

export default function WidgetsAndPrivacy() {
  return (
    <section id="widgets" aria-label="Widgets and privacy">
      <div className="wrap">
        <div className="section-head" data-reveal>
          <span className="eyebrow">04 — Widgets &amp; Privacy</span>
          <h2 className="section-title">Six freeform widgets. Zero telemetry.</h2>
          <p className="section-sub">
            Every widget is a pure view over Rust-owned state — place them anywhere on the
            desktop, snapped or free.
          </p>
        </div>

        <div className="widget-dir" data-reveal>
          {FREEFORM_WIDGETS.map((w) => (
            <div className="widget-row" key={w.name}>
              <w.icon size={19} weight="regular" aria-hidden />
              <div>
                <h4>{w.name}</h4>
                <p>{w.desc}</p>
              </div>
            </div>
          ))}
        </div>

        <p className="cluster-eyebrow" data-reveal data-reveal-delay="60">
          Adaptive Clusters · 1–3 compact plates
        </p>
        <div className="cluster-dir" data-reveal data-reveal-delay="80">
          {CLUSTERS.map((w) => (
            <div className="widget-row" key={w.name}>
              <w.icon size={19} weight="regular" aria-hidden />
              <div>
                <h4>{w.name}</h4>
                <p>{w.desc}</p>
              </div>
            </div>
          ))}
        </div>

        <div className="shortcut-strip" data-reveal data-reveal-delay="100">
          {SHORTCUTS.map(([keys, action]) => (
            <span key={keys}>
              <kbd>{keys}</kbd>
              {action}
            </span>
          ))}
        </div>

        <div className="privacy-split" data-reveal>
          <div className="privacy-panel">
            <h3>What Open Dock collects</h3>
            <p className="privacy-nothing">
              <em>Nothing.</em>
            </p>
            <p>
              No accounts, no analytics, no crash uploader, no backend server. Audio
              visualizers analyze audio strictly in local memory.
            </p>
          </div>
          <div className="privacy-panel">
            <h3>Documented Rust-only endpoints</h3>
            <ul className="endpoint-list">
              {ENDPOINTS.map(([what, who]) => (
                <li key={who}>
                  <span>{what}</span>
                  <span>{who}</span>
                </li>
              ))}
            </ul>
            <p style={{ marginTop: 16 }}>
              All traffic is routed through Rust reqwest — never from frontend fetch.
            </p>
          </div>
        </div>
      </div>
    </section>
  );
}
