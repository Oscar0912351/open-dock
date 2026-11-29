import { Fragment } from "react";
import { ArrowRight } from "@phosphor-icons/react";

const CELLS = [
  {
    num: "~7.5",
    unit: "MB",
    title: "Native release binary",
    body: "7.53 MiB measured with the full D3D11 wallpaper engine. Rust + Tauri v2, zero bundled Node runtime.",
  },
  {
    num: "0%",
    unit: "GPU",
    title: "Automatic occlusion culling",
    body: "Throttles completely when covered by fullscreen/maximized windows (DWMWA_EXTENDED_FRAME_BOUNDS) or lock screen.",
  },
  {
    num: "0",
    unit: "Loops",
    title: "Push-based IPC scheduler",
    body: "Reference-counted providers (GSMTC, PDH, DXGI, NVML, WASAPI) only run for visible widgets. Pure CSS motion, no idle rAF.",
  },
  {
    num: "Win+D",
    unit: "",
    title: "Native Win32 subclassing",
    body: "SetWindowSubclass enforces HWND_BOTTOM and MA_NOACTIVATE, lifts cleanly on Show Desktop, and recovers from Explorer restarts.",
  },
];

const PIPELINE = [
  {
    title: "Rust Core",
    sub: "Win32 · D3D11 · Providers",
    files: ["zorder.rs", "showdesktop.rs", "scheduler.rs", "plate.rs", "wallpaper/engine.rs"],
  },
  {
    title: "tauri-specta",
    sub: "Type-Safe IPC",
    files: ["bindings.ts"],
  },
  {
    title: "React 19",
    sub: "Pure Widget Views",
    files: ["ClockWidget.tsx", "MediaWidget.tsx", "SystemWidget.tsx"],
  },
];

export default function ArchitectureLedger() {
  return (
    <section id="architecture" aria-label="Systems architecture">
      <div className="wrap">
        <div className="section-head" data-reveal>
          <span className="eyebrow">03 — Systems Architecture</span>
          <h2 className="section-title">Engineered down to the HWND.</h2>
        </div>

        <div className="ledger" data-reveal>
          {CELLS.map((c) => (
            <div className="ledger-cell" key={c.title}>
              <div className="ledger-num">
                {c.num}
                {c.unit && <em> {c.unit}</em>}
              </div>
              <h3>{c.title}</h3>
              <p>{c.body}</p>
            </div>
          ))}
        </div>

        <div className="pipeline" data-reveal data-reveal-delay="120">
          {PIPELINE.map((node, i) => (
            <Fragment key={node.title}>
              {i > 0 && (
                <span className="pipe-arrow" aria-hidden>
                  <ArrowRight size={18} weight="bold" />
                </span>
              )}
              <div className="pipe-node">
                <h4>{node.title}</h4>
                <p>{node.sub}</p>
                <div className="pipe-files">
                  {node.files.map((f) => (
                    <span className="file-pill" key={f}>
                      {f}
                    </span>
                  ))}
                </div>
              </div>
            </Fragment>
          ))}
        </div>
      </div>
    </section>
  );
}
