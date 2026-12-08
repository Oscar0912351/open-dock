import type { MediaLevels } from "../../../shared/bindings";

const GLIDE_MS = 80;
const PIXEL_STEP = 0.5;

// Keep the linear glide between real samples. Wake for the next half physical
// pixel of travel, rather than asking the compositor for every monitor refresh.
export function bindLiveBars(wrap: HTMLElement) {
  const bars = Array.from(wrap.querySelectorAll("i"), (el) => ({
    el, from: 0.12, target: 0.12, start: 0, written: "",
  }));
  const reduced = window.matchMedia("(prefers-reduced-motion: reduce)");
  let cssHeight = wrap.getBoundingClientRect().height;
  const size = new ResizeObserver(([entry]) => {
    if (entry) cssHeight = entry.contentRect.height;
  });
  size.observe(wrap);
  let timer: number | undefined;
  let frame: number | undefined;
  let live = false;

  function cancel() {
    if (timer !== undefined) window.clearTimeout(timer);
    if (frame !== undefined) window.cancelAnimationFrame(frame);
    timer = frame = undefined;
  }

  function value(bar: typeof bars[number], now: number) {
    const fraction = (now - bar.start) / GLIDE_MS;
    return fraction >= 1 ? bar.target : bar.from + (bar.target - bar.from) * fraction;
  }

  function draw() {
    cancel();
    const now = performance.now();
    const height = cssHeight * window.devicePixelRatio;
    let wait = Infinity;
    for (const bar of bars) {
      const scale = value(bar, now).toFixed(4);
      if (bar.written !== scale) {
        bar.el.style.setProperty("--lv", scale);
        bar.written = scale;
      }
      const remaining = bar.start + GLIDE_MS - now;
      const travel = Math.abs(bar.target - bar.from) * height;
      if (remaining > 0 && travel > 0) {
        wait = Math.min(wait, remaining, (GLIDE_MS * PIXEL_STEP) / travel);
      }
    }
    if (!Number.isFinite(wait)) return;
    if (wait < 4) frame = window.requestAnimationFrame(draw);
    else timer = window.setTimeout(draw, Math.ceil(wait));
  }

  function reset() {
    cancel();
    live = false;
    wrap.classList.remove("is-live");
    for (const bar of bars) {
      bar.written = "";
      bar.el.style.removeProperty("--lv");
    }
  }

  function update({ active, bands }: MediaLevels) {
    if (!active) {
      if (live) reset();
      return;
    }
    const glide = live && !document.hidden && !reduced.matches && cssHeight > 0
      && !wrap.closest(".motion-off, .motion-calm, .is-preview");
    const now = performance.now();
    for (const [i, bar] of bars.entries()) {
      // Match the original CSS endpoint (three fractional digits).
      const next = Math.round(120 + 8.8 * (bands[i] ?? 0)) / 1000;
      if (glide && next === bar.target) continue;
      bar.from = glide ? value(bar, now) : next;
      bar.target = next;
      bar.start = now;
    }
    if (!live) wrap.classList.add("is-live");
    live = true;
    draw();
  }

  return { update, dispose() { size.disconnect(); reset(); } };
}
