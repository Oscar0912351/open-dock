import { useEffect, useState } from "react";

export type Place = { name: string; lat: number; lon: number };
export const COPENHAGEN: Place = { name: "Copenhagen", lat: 55.6761, lon: 12.5683 };

type Hour = { time: string; temp: number; code: number; day: boolean };
type Data = { temp: number; code: number; hours: Hour[] };
type State = { status: "loading" } | { status: "error" } | { status: "ok"; data: Data };

/** WMO-vejrkode → ikon fra appens WeatherSprite. */
export function wxIcon(code: number, day: boolean) {
  if (code === 0) return day ? "wx-sun" : "wx-moon";
  if (code <= 2) return day ? "wx-cloud-sun" : "wx-cloud-moon";
  if (code === 3) return "wx-cloud";
  if (code === 45 || code === 48) return "wx-fog";
  if (code >= 51 && code <= 55) return "wx-drizzle";
  if ([56, 57, 66, 67].includes(code)) return "wx-sleet";
  if ((code >= 61 && code <= 65) || (code >= 80 && code <= 82)) return "wx-rain";
  if ((code >= 71 && code <= 77) || code === 85 || code === 86) return "wx-snow";
  if (code === 95) return "wx-thunder";
  if (code === 96 || code === 99) return "wx-hail";
  return "wx-cloud";
}

export function wxLabel(code: number) {
  if (code === 0) return "Clear";
  if (code === 1) return "Mostly clear";
  if (code === 2) return "Partly cloudy";
  if (code === 3) return "Cloudy";
  if (code === 45 || code === 48) return "Fog";
  if (code >= 51 && code <= 55) return "Drizzle";
  if ([56, 57, 66, 67].includes(code)) return "Sleet";
  if (code >= 61 && code <= 65) return "Rain";
  if (code >= 80 && code <= 82) return "Showers";
  if ((code >= 71 && code <= 77) || code === 85 || code === 86) return "Snow";
  if (code === 95) return "Thunder";
  if (code === 96 || code === 99) return "Thunder and hail";
  return "—";
}

/* One request per place for the whole page, kept for 10 minutes. */
const cache = new Map<string, { at: number; p: Promise<Data> }>();
function load(url: string): Promise<Data> {
  const hit = cache.get(url);
  if (hit && Date.now() - hit.at < 600_000) return hit.p;
  const p = fetch(url)
    .then(r => (r.ok ? r.json() : Promise.reject(new Error(`Open-Meteo ${r.status}`))))
    .then(j => {
      const h = j.hourly;
      const hours: Hour[] = h.time.map((t: string, i: number) => ({ time: t, temp: h.temperature_2m[i], code: h.weather_code[i], day: h.is_day[i] === 1 }));
      hours[0] = { ...hours[0], temp: j.current.temperature_2m, code: j.current.weather_code, day: j.current.is_day === 1 };
      return { temp: j.current.temperature_2m, code: j.current.weather_code, hours: hours.slice(0, 5) };
    });
  p.catch(() => cache.delete(url));
  cache.set(url, { at: Date.now(), p });
  return p;
}

/** Rigtigt vejr fra Open-Meteo (samme udbyder som appen). Prøver igen efter 60 s ved fejl. */
export function useWeather(place: Place): State {
  const [state, setState] = useState<State>({ status: "loading" });
  const [attempt, setAttempt] = useState(0);
  useEffect(() => {
    let live = true;
    setState({ status: "loading" });
    const url = `https://api.open-meteo.com/v1/forecast?latitude=${place.lat.toFixed(3)}&longitude=${place.lon.toFixed(3)}`
      + "&current=temperature_2m,weather_code,is_day&hourly=temperature_2m,weather_code,is_day&forecast_hours=5&timezone=auto";
    load(url)
      .then(data => { if (live) setState({ status: "ok", data }); })
      .catch(e => {
        if (!live) return;
        console.warn("[open-dock] weather failed", e);
        setState({ status: "error" });
      });
    return () => { live = false; };
  }, [place.lat, place.lon, attempt]);
  useEffect(() => {
    if (state.status !== "error") return;
    const id = window.setTimeout(() => setAttempt(a => a + 1), 60000);
    return () => clearTimeout(id);
  }, [state.status]);
  return state;
}
