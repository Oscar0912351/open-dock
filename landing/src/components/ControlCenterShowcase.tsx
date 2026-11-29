import { useState } from "react";
import gallery from "../assets/control-center-gallery.webp";
import desktop from "../assets/control-center-desktop.webp";
import wallpapers from "../assets/control-center-wallpapers.webp";

const TABS = [
  {
    id: "gallery",
    title: "Gallery & Clusters",
    body: "Adaptive clusters — All-in-One Box, Mini Trio, Capsule Bar — that expand automatically when audio starts or on click, via synchronized two-phase Win32 sizing.",
    img: gallery,
    alt: "Open Dock Control Center gallery view with widget clusters",
  },
  {
    id: "desktop",
    title: "Desktop Studio",
    body: "Real-time theme studio with three glass engines — Wallpaper Plate with spatial LumaGrid, Windows 11 Acrylic, Simple Tint — custom accent colors, and ~120 Hz Rust dot-grid drag snapping.",
    img: desktop,
    alt: "Open Dock Control Center desktop studio with live theme editing",
  },
  {
    id: "wallpapers",
    title: "D3D11 Wallpapers",
    body: "8 compiled HLSL 5.0 pixel shaders with ACES filmic tonemapping and triangular-PDF dithering. Zero-copy hardware video via IMFMediaEngine, Windows 11 24H2/25H2 Raised Desktop + WorkerW host, and lossless PNG statics.",
    img: wallpapers,
    alt: "Open Dock Control Center wallpaper engine view",
  },
] as const;

export default function ControlCenterShowcase() {
  const [active, setActive] = useState<(typeof TABS)[number]["id"]>("gallery");

  return (
    <section id="control-center" aria-label="Control Center and wallpaper engine">
      <div className="wrap">
        <div className="cc-grid">
          <div data-reveal>
            <span className="eyebrow">02 — Control Center &amp; Wallpaper Engine</span>
            <h2 className="section-title">Direct3D 11. Not another Chromium window.</h2>
            <p className="section-sub">
              The wallpaper engine renders straight into the desktop composition — no browser
              shell, no idle GPU burn.
            </p>
            <div className="cc-tabs" role="tablist" aria-label="Control Center views">
              {TABS.map((tab) => (
                <button
                  key={tab.id}
                  role="tab"
                  id={`cc-tab-${tab.id}`}
                  aria-selected={active === tab.id}
                  aria-controls={`cc-panel`}
                  tabIndex={active === tab.id ? 0 : -1}
                  className="cc-tab"
                  onClick={() => setActive(tab.id)}
                  onKeyDown={(e) => {
                    const idx = TABS.findIndex((t) => t.id === active);
                    let nextId: (typeof TABS)[number]["id"] | null = null;
                    if (e.key === "ArrowDown" || e.key === "ArrowRight") {
                      e.preventDefault();
                      nextId = TABS[(idx + 1) % TABS.length].id;
                    } else if (e.key === "ArrowUp" || e.key === "ArrowLeft") {
                      e.preventDefault();
                      nextId = TABS[(idx - 1 + TABS.length) % TABS.length].id;
                    }
                    if (nextId) {
                      setActive(nextId);
                      document.getElementById(`cc-tab-${nextId}`)?.focus();
                    }
                  }}
                >
                  <h3>{tab.title}</h3>
                  <p>{tab.body}</p>
                </button>
              ))}
            </div>
          </div>

          <div className="cc-frame" data-reveal data-reveal-delay="120">
            <div
              className="cc-screen"
              role="tabpanel"
              id="cc-panel"
              aria-labelledby={`cc-tab-${active}`}
              aria-live="polite"
            >
              {TABS.map((tab) => (
                <img
                  key={tab.id}
                  src={tab.img}
                  alt={tab.alt}
                  className={active === tab.id ? "active" : ""}
                  width={1600}
                  height={1200}
                  loading="lazy"
                />
              ))}
            </div>
          </div>
        </div>
      </div>
    </section>
  );
}
