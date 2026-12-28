import { useEffect, useLayoutEffect, useState, type RefObject } from "react";

export const REPO = "https://github.com/Oscar0912351/open-dock";
export const DOWNLOAD = `${REPO}/releases/latest/download/Open-Dock-Setup.exe`;

export type Release = { version: string; sizeMb: string; published: string } | null;

/** Seneste release fra GitHub. Fejler den, returneres null og siden viser kun systemkravet. */
export function useRelease(): Release {
  const [release, setRelease] = useState<Release>(null);
  useEffect(() => {
    const ctl = new AbortController();
    fetch("https://api.github.com/repos/Oscar0912351/open-dock/releases/latest", { signal: ctl.signal })
      .then((r) => (r.ok ? r.json() : Promise.reject(new Error(`GitHub ${r.status}`))))
      .then((j: { tag_name: string; published_at: string; assets: { name: string; size: number }[] }) => {
        const exe = j.assets.find((a) => a.name.toLowerCase().endsWith(".exe"));
        if (!exe) return;
        setRelease({
          version: j.tag_name.replace(/^v/, "").replace(/-b\d+$/, ""),
          sizeMb: (exe.size / 1e6).toLocaleString("da-DK", { maximumFractionDigits: 1 }),
          published: new Date(j.published_at).toLocaleDateString("da-DK", { day: "numeric", month: "long", year: "numeric" }),
        });
      })
      .catch((e) => {
        if (!ctl.signal.aborted) console.warn("[open-dock] kunne ikke hente seneste udgivelse", e);
      });
    return () => ctl.abort();
  }, []);
  return release;
}

export function useMedia(query: string): boolean {
  const [matches, setMatches] = useState(() => window.matchMedia(query).matches);
  useEffect(() => {
    const media = window.matchMedia(query);
    const update = () => setMatches(media.matches);
    update();
    media.addEventListener("change", update);
    return () => media.removeEventListener("change", update);
  }, [query]);
  return matches;
}

export function useSize(ref: RefObject<HTMLElement | null>): { width: number; height: number } {
  const [size, setSize] = useState({ width: 0, height: 0 });
  useLayoutEffect(() => {
    const element = ref.current;
    if (!element) return;
    setSize({ width: element.offsetWidth, height: element.offsetHeight });
    const observer = new ResizeObserver(([entry]) => {
      const { width, height } = entry!.contentRect;
      setSize({ width, height });
    });
    observer.observe(element);
    return () => observer.disconnect();
  }, [ref]);
  return size;
}

export function useVisible(ref: RefObject<HTMLElement | null>): boolean {
  const [visible, setVisible] = useState(false);
  useEffect(() => {
    const element = ref.current;
    if (!element) return;
    const observer = new IntersectionObserver(([entry]) => setVisible(entry!.isIntersecting));
    observer.observe(element);
    return () => observer.disconnect();
  }, [ref]);
  return visible;
}
