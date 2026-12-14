import { useEffect, useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { useMedia } from "../lib/hooks";
import { copy } from "../shared/i18n/da";
import { DeskClock, FocusS, Ic, PlayerM } from "./widgets";
import sunset from "../assets/alpenglow.webp";
import alpine from "../assets/alpine-valley.webp";
import earth from "../assets/earth-night.webp";
import glacier from "../assets/glacier-summit.webp";
import gallery from "../assets/gallery.jpg";
import size from "../assets/size.jpg";
import wallpapers from "../assets/wallpapers.jpg";
import catalog from "../assets/catalog.jpg";

const backgrounds = [sunset, alpine, earth, glacier];
const shots = [gallery, size, wallpapers, catalog];
const paths = {
  external: "M5 19 19 5M6 5h13v13",
  download: "M12 3v12m-5-5 5 5 5-5M4 15v4a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2v-4",
  play: "M7 5a1 1 0 0 1 1.5-.86l11 7a1 1 0 0 1 0 1.72l-11 7A1 1 0 0 1 7 19z",
  down: "m5 9 7 7 7-7",
  plus: "M4 12h16M12 4v16",
  close: "m6 6 12 12M6 18 18 6",
  expand: "M4 9V4h5m6 0h5v5M4 15v5h5m6 0h5v-5",
  shrink: "M9 4v5H4m11-5v5h5M9 20v-5H4m11 5v-5h5",
  prev: "m15 5-7 7 7 7",
  next: "m9 5 7 7-7 7",
};

export function Icon({ name, size = 20 }: { name: keyof typeof paths; size?: number }) {
  return (
    <svg width={size} height={size} viewBox="0 0 24 24" fill={name === "play" ? "currentColor" : "none"} stroke="currentColor" strokeWidth="1.7" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <path d={paths[name]} />
    </svg>
  );
}

export function Story({ children }: { children: ReactNode }) {
  const [wall, setWall] = useState(0);
  const [clean, setClean] = useState(false);
  const [paused, setPaused] = useState(false);
  const [visible, setVisible] = useState(true);
  const hero = useRef<HTMLElement>(null);

  useEffect(() => {
    const observer = new IntersectionObserver(([entry]) => setVisible(entry.isIntersecting));
    observer.observe(hero.current!);
    return () => observer.disconnect();
  }, []);
  useLayoutEffect(() => {
    if (!clean) return;
    hero.current?.scrollIntoView({ behavior: "instant" });
    const escape = (e: KeyboardEvent) => { if (e.key === "Escape") setClean(false); };
    window.addEventListener("keydown", escape);
    return () => window.removeEventListener("keydown", escape);
  }, [clean]);

  const motionLabel = paused ? copy.startMotion : copy.stopMotion;
  const modeLabel = clean ? copy.restore : copy.expand;
  return (
    <section id="top" className={`hero wall-${wall} ${clean ? "clean" : ""}`} ref={hero} aria-label="Open Dock">
      <div className="scenery" aria-hidden="true" style={{ animationPlayState: paused || !visible ? "paused" : "running" }}>
        {backgrounds.map((src, i) => <img src={src} key={src} alt="" className={wall === i ? "active" : ""} fetchPriority={i === 0 ? "high" : "low"} />)}
      </div>
      <div className="hero-mid">
        <div className="hero-text" inert={clean}>{children}</div>
        <div className="dock theme-aurora" role="group" aria-label={copy.preview}>
          <DeskClock />
          <PlayerM compact t0={280} />
          <FocusS compact t0={420} />
        </div>
      </div>
      <div className="hero-bottom">
        <div className="wall-picker" role="group" aria-label={copy.wall}>
          {backgrounds.map((src, i) => (
            <button type="button" key={src} aria-label={copy.walls[i]} title={copy.walls[i]} aria-pressed={wall === i} onClick={() => setWall(i)}>
              <img src={src} alt="" />
            </button>
          ))}
        </div>
        <a className="scroll-link" href="#widgets" aria-label={copy.explore}><Icon name="down" size={24} /></a>
        <div className="view-options">
          <button type="button" className="circle motion" aria-label={motionLabel} title={motionLabel} onClick={() => setPaused(!paused)}>
            <Ic id={paused ? "i-play" : "i-pause"} s={18} />
          </button>
          <button type="button" className="circle" aria-label={modeLabel} title={modeLabel} onClick={() => setClean(!clean)}>
            <Icon name={clean ? "shrink" : "expand"} size={18} />
          </button>
        </div>
      </div>
    </section>
  );
}

export function Tour({ onClose }: { onClose: () => void }) {
  const ref = useRef<HTMLDialogElement>(null);
  const [step, setStep] = useState(0);
  const reduce = useMedia("(prefers-reduced-motion: reduce)");
  const [playing, setPlaying] = useState(!reduce);
  const [ended, setEnded] = useState(false);
  const move = (offset: number) => {
    setEnded(false);
    setStep(s => (s + offset + shots.length) % shots.length);
  };
  useEffect(() => { ref.current!.showModal(); }, []);
  useEffect(() => { if (reduce) setPlaying(false); }, [reduce]);

  return (
    <dialog ref={ref} className="tour" aria-label="Open Dock" onClose={onClose}
      onClick={e => { if (e.target === e.currentTarget) ref.current?.close(); }}
      onKeyDown={e => {
        if (e.key === "ArrowRight") move(1);
        if (e.key === "ArrowLeft") move(-1);
      }}>
      <div className="tour-inner" data-step={step} data-playing={playing}>
        <div className="tour-screen">
          {shots.map((src, i) => <img key={src} className={i === step ? "active" : ""} alt="" src={src} />)}
        </div>
        <button type="button" className="circle tour-close" aria-label={copy.close} onClick={() => ref.current?.close()}><Icon name="close" /></button>
        <div className="tour-bar">
          <span key={step} onAnimationEnd={() => {
            if (step === shots.length - 1) { setPlaying(false); setEnded(true); }
            else move(1);
          }} />
        </div>
        <div className="tour-controls">
          <p aria-live="polite">{copy.gallery[step]}</p>
          <button type="button" className="circle" onClick={() => move(-1)} aria-label={copy.previous}><Icon name="prev" /></button>
          <button type="button" className="circle" onClick={() => {
            if (ended) move(1);
            setPlaying(!playing);
          }} aria-label={playing ? copy.pause : copy.resume}><Ic id={playing ? "i-pause" : "i-play"} s={20} /></button>
          <button type="button" className="circle" onClick={() => move(1)} aria-label={copy.next}><Icon name="next" /></button>
        </div>
      </div>
    </dialog>
  );
}
