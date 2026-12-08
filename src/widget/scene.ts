import type { Layer, MonitorInfo, ThemeId, WidgetPlacement } from "../shared/bindings";

/** The wallpaper is visible through the window itself. Give ink a backing
 * only where texture or a mid-tone would make small labels hard to read. */
export function scenePresentation(
  preferred: ThemeId,
  monitor: MonitorInfo | null,
  placement: WidgetPlacement | null,
  layer: Layer,
): { theme: ThemeId; veil: number } {
  // A video poster is not a measurement of the frame currently on screen.
  if (!monitor?.platePath || monitor.movingWallpaper || placement?.monitor !== monitor.name) {
    return { theme: preferred, veil: 0.88 };
  }
  const { luma, detail } = placement;
  const darkInk = luma > 0.24;
  const theme = darkInk ? "laerk" : preferred === "laerk" ? "aurora" : preferred;
  const midTone = darkInk ? (0.55 - luma) / 0.31 : (luma - 0.04) / 0.20;
  // A topmost widget may be over an app of the opposite brightness. Its
  // feathered backing protects the content without capturing other windows.
  const veil = Math.max(layer === "top" ? 0.64 : 0.025,
    Math.min(0.88, Math.max(0, midTone) * 0.44 + detail * 2.4));
  return { theme, veil };
}

/** Clip only where the widget actually straddles a measured skyline. Both
 * placement and the composed plate are relative to this monitor, not its work area. */
export function sceneSkyPath(monitor: MonitorInfo | null, placement: WidgetPlacement | null) {
  if (!monitor || !placement || monitor.movingWallpaper || monitor.name !== placement.monitor) return null;
  const heights = monitor.skyContour;
  const { width: mw, height: mh } = monitor.logicalSize;
  const { x, y, width, height } = placement.rect;
  if (heights.length < 2 || mw <= 0 || mh <= 0 || width <= 0 || height <= 0) return null;
  const step = mw / (heights.length - 1);
  const first = Math.max(0, Math.floor(x / step));
  const last = Math.min(heights.length - 1, Math.ceil((x + width) / step));
  if (last <= first) return null;
  let min = Infinity, max = -Infinity;
  const points: string[] = [];
  for (let i = first; i <= last; i++) {
    const boundary = heights[i];
    if (!boundary) return null;
    const py = (boundary / 255 * mh - y) / height;
    min = Math.min(min, py);
    max = Math.max(max, py);
    points.push(`${((i * step - x) / width).toFixed(4)},${py.toFixed(4)}`);
  }
  if (max <= 0 || min >= 1) return null;
  return `M0,0 L${points.join(" ")} L1,0 Z`;
}
