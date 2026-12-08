import { createContext } from "react";
import type { MonitorInfo, WidgetPlacement } from "../shared/bindings";

export interface DesktopScene {
  monitor: MonitorInfo | null;
  placement: WidgetPlacement | null;
  scale: number;
}

export const SceneContext = createContext<DesktopScene | null>(null);

/** A clip on the ink itself, in composed-wallpaper coordinates. If a subject
 * would swallow the number rather than overlap it, put the ink in front. */
export function depthClip(scene: DesktopScene, box: DOMRect): string {
  const { monitor, placement } = scene;
  if (!monitor || !placement || monitor.movingWallpaper || placement.monitor !== monitor.name ||
      !box.width || !box.height || monitor.skyContour.length < 2) return "none";
  const { width, height } = monitor.logicalSize;
  const heights = monitor.skyContour;
  const step = width / (heights.length - 1);
  if (step <= 0 || height <= 0) return "none";
  const x = placement.rect.x + box.left, y = placement.rect.y + box.top;
  const first = Math.max(0, Math.floor(x / step));
  const last = Math.min(heights.length - 1, Math.ceil((x + box.width) / step));
  if (last <= first) return "none";
  const points = ["0% 0%"];
  let cut = 0, deepest = 0;
  for (let i = first; i <= last; i++) {
    const boundary = heights[i]!;
    const py = boundary ? Math.max(0, Math.min(1, (boundary * height / 255 - y) / box.height)) : 1;
    cut += 1 - py;
    deepest = Math.max(deepest, 1 - py);
    points.push(`${((i * step - x) * 100 / box.width).toFixed(2)}% ${(py * 100).toFixed(2)}%`);
  }
  if (deepest < 0.02 || deepest > 0.64 || cut / (last - first + 1) > 0.32) return "none";
  return `polygon(${points.join(",")},100% 0%)`;
}
