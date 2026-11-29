import { useEffect, useRef } from "react";
import { ArrowUpRight, DownloadSimple } from "@phosphor-icons/react";
import type { ReleaseInfo } from "../hooks/useLatestRelease";
import { REPO_URL } from "../hooks/useLatestRelease";
import showcase from "../assets/dock-showcase.webp";

export default function HeroSection({ release }: { release: ReleaseInfo }) {
  const stageRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (window.matchMedia("(prefers-reduced-motion: reduce)").matches) return;
    const stage = stageRef.current;
    if (!stage) return;

    let raf = 0;
    let ticking = false;

    const update = () => {
      ticking = false;
      const rect = stage.getBoundingClientRect();
      const vh = window.innerHeight;
      // 0 when the stage enters at the bottom, 1 once it is fully in view
      const progress = Math.min(1, Math.max(0, 1 - rect.top / (vh * 0.9)));
      const scale = 0.97 + progress * 0.03;
      stage.style.setProperty("--stage-scale", scale.toFixed(4));
    };

    const onScroll = () => {
      if (ticking) return;
      ticking = true;
      raf = requestAnimationFrame(update);
    };

    update();
    window.addEventListener("scroll", onScroll, { passive: true });
    return () => {
      window.removeEventListener("scroll", onScroll);
      cancelAnimationFrame(raf);
    };
  }, []);

  return (
    <header className="hero" id="top">
      <div className="wrap">
        <span className="hero-eyebrow" data-reveal>
          <span className="pulse-dot" aria-hidden />
          OPEN SOURCE · WINDOWS 10 &amp; 11 X64 · v{release.version}
        </span>
        <h1 data-reveal data-reveal-delay="80">
          Living glass
          <br />
          <span className="muted-line">for Windows.</span>
        </h1>
        <p className="hero-lead" data-reveal data-reveal-delay="160">
          Liquid-glass desktop widgets and a native Direct3D 11 wallpaper engine. Engineered
          in Rust and Win32 — ~7.5 MB binary, zero polling loops, zero telemetry.
        </p>
        <div className="hero-ctas" data-reveal data-reveal-delay="240">
          <a className="btn btn-primary btn-lg" href={release.downloadUrl}>
            <DownloadSimple size={17} weight="bold" aria-hidden />
            Download for Windows
            {release.assetSizeLabel && <span className="btn-size">{release.assetSizeLabel}</span>}
          </a>
          <a className="btn btn-ghost btn-lg" href={REPO_URL} target="_blank" rel="noreferrer">
            View on GitHub
            <ArrowUpRight size={15} weight="bold" aria-hidden />
          </a>
        </div>
        <div className="hero-meta" data-reveal data-reveal-delay="320">
          <span>MIT License</span>
          <span>Ed25519 Signed Updates</span>
          <span>No Accounts</span>
          <span>Zero Electron</span>
        </div>

        <div className="hero-stage" ref={stageRef} data-reveal data-reveal-delay="280">
          <div className="monitor">
            <div className="monitor-screen">
              <img
                src={showcase}
                alt="Open Dock liquid-glass widgets on a Windows desktop with a live ocean wallpaper"
                width={1600}
                height={1200}
                loading="eager"
              />
            </div>
            <div className="monitor-rail" aria-hidden>
              <span>HWND_BOTTOM · Non-activating</span>
              <span>Wallpaper Plate LumaGrid</span>
              <span>D3D11 · 0% GPU occluded</span>
            </div>
          </div>
        </div>
      </div>
    </header>
  );
}
