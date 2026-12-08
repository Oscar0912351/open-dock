import { useEffect, useRef, type CSSProperties } from "react";
import { subscribeMediaLevels } from "../../audioLevels";
import { bindLiveBars } from "./liveBars";

interface EqualizerProps {
  playing: boolean;
  height?: number;
  className?: string;
}

const BARS = [
  { n: "od-eq-1", d: "0.9s", dl: "-0.2s", h: 0.3 },
  { n: "od-eq-2", d: "1.1s", dl: "-0.5s", h: 0.55 },
  { n: "od-eq-3", d: "0.8s", dl: "-0.1s", h: 0.4 },
  { n: "od-eq-4", d: "1.2333s", dl: "-0.7s", h: 0.25 },
] as const;

export function Equalizer({ playing, height = 13, className = "" }: EqualizerProps) {
  const wrapRef = useRef<HTMLDivElement>(null);

  // Live-spektrum: ingen React-state pr. frame — søjlerne opdateres direkte
  // som custom properties. Bas→diskant venstre→højre. Uden aktiv måling (eller
  // når der ikke spilles) står søjlerne på den CSS-animerede fallback.
  useEffect(() => {
    const wrap = wrapRef.current;
    if (!playing || !wrap) return;
    const bars = bindLiveBars(wrap);
    const unsubscribe = subscribeMediaLevels(bars.update);
    return () => {
      unsubscribe();
      bars.dispose();
    };
  }, [playing]);

  const wrapStyle: CSSProperties & Record<string, string | number> = { "--eqh": height };
  return (
    <div
      ref={wrapRef}
      className={`eq${playing ? "" : " paused"}${className ? ` ${className}` : ""}`}
      style={wrapStyle}
      aria-hidden="true"
    >
      {BARS.map((bar, index) => (
        <i
          key={index}
          style={
            {
              "--eqn": bar.n,
              "--d": bar.d,
              "--dl": bar.dl,
              "--h": bar.h,
            } as CSSProperties
          }
        />
      ))}
    </div>
  );
}
