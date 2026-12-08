import { useContext, useLayoutEffect, useRef, type ReactNode } from "react";
import { depthClip, SceneContext } from "./scene";

export function DepthInk({ children }: { children: ReactNode }) {
  const scene = useContext(SceneContext);
  const ref = useRef<HTMLSpanElement>(null);
  useLayoutEffect(() => {
    const el = ref.current;
    if (!scene?.monitor?.skyContour.length || scene.monitor.movingWallpaper || !el) return;
    const update = () => { el.style.clipPath = depthClip(scene, el.getBoundingClientRect()); };
    update();
    const observer = new ResizeObserver(update);
    observer.observe(el);
    window.addEventListener("scroll", update, true);
    return () => {
      observer.disconnect();
      window.removeEventListener("scroll", update, true);
      el.style.removeProperty("clip-path");
    };
  }, [scene]);
  return scene ? <span ref={ref} className="scene-depth-ink">{children}</span> : children;
}
