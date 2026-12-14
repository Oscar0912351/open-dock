import { useEffect, useState } from "react";

export const REPO = "https://github.com/Oscar0912351/open-dock";
export const DOWNLOAD = `${REPO}/releases/latest/download/Open-Dock-Setup.exe`;

const time = new Intl.DateTimeFormat("da-DK", { hour: "2-digit", minute: "2-digit" });
export const hhmm = (d: Date) => time.format(d).replace(".", ":");

export function isoWeek(d: Date) {
  const t = new Date(Date.UTC(d.getFullYear(), d.getMonth(), d.getDate()));
  const day = t.getUTCDay() || 7;
  t.setUTCDate(t.getUTCDate() + 4 - day);
  const y0 = new Date(Date.UTC(t.getUTCFullYear(), 0, 1));
  return Math.ceil(((t.getTime() - y0.getTime()) / 86400000 + 1) / 7);
}

/** Tikker på hvert minutskifte (eller hvert sekund med `seconds`). */
export function useNow(seconds = false) {
  const [now, setNow] = useState(() => new Date());
  useEffect(() => {
    let id: number;
    const tick = () => {
      const d = new Date();
      setNow(d);
      const ms = seconds ? 1000 - d.getMilliseconds() : 60000 - d.getSeconds() * 1000 - d.getMilliseconds();
      id = window.setTimeout(tick, ms + 5);
    };
    id = window.setTimeout(tick, 0);
    return () => clearTimeout(id);
  }, [seconds]);
  return now;
}

export type Release = { version: string; sizeMb: string; published: string } | null;

/** Seneste release fra GitHub. Fejler den, returneres null og UI skjuler felterne. */
export function useRelease() {
  const [state, setState] = useState<{ status: "loading" | "ok" | "error"; data: Release }>({ status: "loading", data: null });
  useEffect(() => {
    const ctl = new AbortController();
    fetch("https://api.github.com/repos/Oscar0912351/open-dock/releases/latest", { signal: ctl.signal })
      .then(r => (r.ok ? r.json() : Promise.reject(new Error(`GitHub ${r.status}`))))
      .then((j: { tag_name: string; published_at: string; assets: { name: string; size: number }[] }) => {
        const exe = j.assets.find(a => a.name.toLowerCase().endsWith(".exe"));
        setState({
          status: "ok",
          data: {
            version: j.tag_name.replace(/^v/, "").replace(/-b\d+$/, ""),
            sizeMb: exe ? (exe.size / 1e6).toLocaleString("da-DK", { maximumFractionDigits: 1 }) : "",
            published: new Date(j.published_at).toLocaleDateString("da-DK", { day: "numeric", month: "long", year: "numeric" }),
          },
        });
      })
      .catch(e => {
        if (ctl.signal.aborted) return;
        console.warn("[open-dock] could not load release", e);
        setState({ status: "error", data: null });
      });
    return () => ctl.abort();
  }, []);
  return state;
}

export function useStored<T>(key: string, initial: T) {
  const [v, setV] = useState<T>(() => {
    try {
      const raw = localStorage.getItem(key);
      return raw ? (JSON.parse(raw) as T) : initial;
    } catch {
      return initial;
    }
  });
  useEffect(() => {
    try { localStorage.setItem(key, JSON.stringify(v)); } catch { /* privat tilstand: ignorer */ }
  }, [key, v]);
  return [v, setV] as const;
}

export function useMedia(q: string) {
  const [m, setM] = useState(() => window.matchMedia(q).matches);
  useEffect(() => {
    const mq = window.matchMedia(q);
    const on = () => setM(mq.matches);
    mq.addEventListener("change", on);
    return () => mq.removeEventListener("change", on);
  }, [q]);
  return m;
}
