import { createContext } from "react";
import type { MonitorInfo, ScenePlan, WidgetPlacement } from "../shared/bindings";

export interface DesktopScene {
  monitor: MonitorInfo | null;
  placement: WidgetPlacement | null;
  /** Set when this widget is laid out across its whole monitor. */
  plan: ScenePlan | null;
  scale: number;
  /** The look Rust is waiting to hear drawn; quoted back when it is. */
  look: number;
}

/** Runs once the layout just committed is on screen. A covered window gets
 * no frames, so a timer stands in. Returns a cancel. */
export function afterPaint(run: () => void): () => void {
  let done = false;
  const fire = () => {
    if (done) return;
    done = true;
    window.clearTimeout(timer);
    run();
  };
  let frame = requestAnimationFrame(() => {
    frame = requestAnimationFrame(fire);
  });
  const timer = window.setTimeout(fire, 150);
  return () => {
    done = true;
    cancelAnimationFrame(frame);
    window.clearTimeout(timer);
  };
}

export const SceneContext = createContext<DesktopScene | null>(null);

/** The date band above the time, in em of the time's size. Matches the planner. */
export const SCENE_DATE_EM = 0.2;

/** A clip on the ink itself, in composed-wallpaper coordinates: everything
 * below the subject's edge is cut away, so the subject stands in front. The
 * planner picks the spot; a number the subject would swallow stays whole. */
export function depthClip(scene: DesktopScene, box: DOMRect): string {
  const { monitor, placement } = scene;
  if (!monitor || !placement || monitor.movingWallpaper || placement.monitor !== monitor.name ||
      !box.width || !box.height || monitor.skyContour.length < 2) return "none";
  const { width, height } = monitor.logicalSize;
  const edge = monitor.skyContour;
  const step = width / (edge.length - 1);
  if (step <= 0 || height <= 0) return "none";
  const x = placement.rect.x + box.left, y = placement.rect.y + box.top;
  const first = Math.max(0, Math.floor(x / step));
  const last = Math.min(edge.length - 1, Math.ceil((x + box.width) / step));
  if (last <= first) return "none";
  const points = ["0% 0%"];
  let deepest = 0;
  for (let i = first; i <= last; i++) {
    const row = edge[i]!;
    const py = row ? Math.max(0, Math.min(1, (row / 65535 * height - y) / box.height)) : 1;
    deepest = Math.max(deepest, 1 - py);
    points.push(`${((i * step - x) * 100 / box.width).toFixed(2)}% ${(py * 100).toFixed(2)}%`);
  }
  if (deepest < 0.02 || deepest > 0.8) return "none";
  return `polygon(${points.join(",")},100% 0%)`;
}
