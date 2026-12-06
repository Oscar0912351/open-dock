import { useEffect, useMemo, useState, type CSSProperties, type HTMLAttributes, type ReactNode } from "react";
import { hhmm, isoWeek, useNow, useStored } from "../lib/hooks";
import { useWeather, wxIcon, wxLabel, type Place } from "../lib/weather";
import coverDunes from "../assets/cover-dunes.webp";
import coverCeramic from "../assets/cover-ceramic.webp";
import coverWaves from "../assets/cover-waves.webp";

type Size = "pill" | "s" | "m" | "l";
const st = (o: Record<string, string | number>) => o as CSSProperties;

export function Ic({ id, s, className }: { id: string; s: number; className?: string }) {
  return (
    <svg className={`ic ${className ?? ""}`} style={st({ "--s": s })} aria-hidden="true">
      <use href={`#${id}`} />
    </svg>
  );
}

function Btn({ id, b, label, primary, ink3, onClick, disabled }: { id: string; b: number; label: string; primary?: boolean; ink3?: boolean; onClick?: () => void; disabled?: boolean }) {
  return (
    <button type="button" className={`btn ${primary ? "primary" : ""} ${ink3 ? "ink3" : ""}`} style={st({ "--b": b })} aria-label={label} title={label} data-enter="pop" onClick={onClick} disabled={disabled}>
      <Ic id={id} s={b} />
    </button>
  );
}

export type ShellProps = HTMLAttributes<HTMLElement> & { size: Size; kind: string; label: string; ambient?: string; t0?: number; children: ReactNode };

export function W({ size, kind, label, ambient, t0 = 0, children, className, style, ...rest }: ShellProps) {
  return (
    <section {...rest} className={`w ${size} ${className ?? ""}`} data-kind={kind} role="group" aria-label={label} style={{ ...style, ...st({ "--t0": `${t0}ms` }) }}>
      <div className="glass" />
      <div className="scrim" />
      {ambient && <div className="ambient" style={st({ "--art-rgb": ambient })} />}
      <div className="veil" />
      <div className="content">{children}</div>
      <div className="sheen" />
    </section>
  );
}

function Ring({ size, stroke, pct, children }: { size: number; stroke: number; pct: number; children?: ReactNode }) {
  const sw = (stroke / size) * 100, r = 50 - sw / 2;
  const a = (pct / 100) * Math.PI * 2;
  return (
    <div className="ring" style={st({ "--s": size })}>
      <svg viewBox="0 0 100 100">
        <circle className="r-track" cx="50" cy="50" r={r} strokeWidth={sw} />
        <circle className="r-fill" cx="50" cy="50" r={r} strokeWidth={sw} pathLength={100} strokeDasharray={`${pct} 100`} />
        <circle className="r-knob" cx={50 + r * Math.cos(a)} cy={50 + r * Math.sin(a)} r={sw * 0.62} />
      </svg>
      <div className="ring-in">{children}</div>
    </div>
  );
}

function Eq({ playing, h = 13 }: { playing: boolean; h?: number }) {
  const bars: [string, string, number][] = [[".9s", "-.2s", .3], ["1.1s", "-.5s", .55], [".8s", "-.1s", .4], ["1.25s", "-.7s", .25]];
  return (
    <div className={`eq ${playing ? "" : "paused"}`} style={st({ "--eqh": h })} aria-hidden="true">
      {bars.map(([d, dl, hh], i) => <i key={i} style={st({ "--d": d, "--dl": dl, "--h": hh })} />)}
    </div>
  );
}

/** Cifre der ruller ind når de ændrer sig (plan/03 §9.4). */
function Digits({ text }: { text: string }) {
  return <>{text.split("").map((c, i) => <span key={`${i}-${c}`} className="digit">{c}</span>)}</>;
}


const tzCity = (tz: string) => tz.split("/").pop()!.replace(/_/g, " ");
const longDate = (d: Date) => d.toLocaleDateString("en-GB", { weekday: "long", day: "numeric", month: "short" });
const zoneTime = (d: Date, tz: string) => new Intl.DateTimeFormat("en-GB", { hour: "2-digit", minute: "2-digit", hour12: false, timeZone: tz }).format(d);
const zoneOffsetH = (d: Date, tz: string) => {
  const p = new Intl.DateTimeFormat("en-US", { timeZone: tz, hourCycle: "h23", year: "numeric", month: "numeric", day: "numeric", hour: "numeric", minute: "numeric" }).formatToParts(d);
  const g = (t: string) => Number(p.find(x => x.type === t)!.value);
  const asUtc = Date.UTC(g("year"), g("month") - 1, g("day"), g("hour"), g("minute"));
  return Math.round((asUtc - Date.UTC(d.getFullYear(), d.getMonth(), d.getDate(), d.getHours(), d.getMinutes())) / 36e5);
};

/* ───── Ur (m) – visitorens egen tid, rigtige tidszoner ───── */
export function ClockM(p: Omit<ShellProps, "size" | "kind" | "label" | "children">) {
  const now = useNow();
  const tz = Intl.DateTimeFormat().resolvedOptions().timeZone || "Europe/Copenhagen";
  const zones = ["Asia/Tokyo", "America/New_York", "Europe/London"].filter(z => z !== tz).slice(0, 3);
  return (
    <W {...p} size="m" kind="clock" label={`Clock: ${hhmm(now)}`}>
      <div className="row" style={{ height: "100%", gap: "calc(14 * var(--u))" }}>
        <div className="col" style={{ width: "calc(104 * var(--u))", height: "100%" }}>
          <span className="label trunc" data-enter>{tzCity(tz)}</span>
          <div className="grow" />
          <div className="d-l" data-enter style={{ fontSize: "calc(36 * var(--u))" }}><Digits text={hhmm(now)} /></div>
          <div className="meta trunc" data-enter style={{ marginTop: "calc(6 * var(--u))" }}>{longDate(now)}</div>
          <div className="micro" data-enter style={{ marginTop: "calc(2 * var(--u))" }}>Week {isoWeek(now)}</div>
        </div>
        <div className="col grow" style={{ justifyContent: "center" }}>
          {zones.map((z, i) => {
            const off = zoneOffsetH(now, z);
            return (
              <div key={z} className="row between" data-enter style={{ height: "calc(32 * var(--u))", borderTop: i ? "1px solid var(--track)" : undefined, ...st({ "--i": i + 3 }) }}>
                <div className="col"><div className="title-s">{tzCity(z)}</div><div className="micro">{off === 0 ? "same time" : `${off > 0 ? "+" : "−"}${Math.abs(off)} h`}</div></div>
                <div className="value">{zoneTime(now, z)}</div>
              </div>
            );
          })}
        </div>
      </div>
    </W>
  );
}

/* ───── Vejr (m) – rigtige data fra Open-Meteo, samme kilde som appen ───── */
export function WeatherM({ place, ...p }: { place: Place } & Omit<ShellProps, "size" | "kind" | "label" | "children">) {
  const wx = useWeather(place);
  const t = (n: number) => `${n < 0 ? "−" : ""}${Math.abs(Math.round(n))}°`;
  const label = wx.status === "ok" ? `Weather in ${place.name}: ${t(wx.data.temp)}, ${wxLabel(wx.data.code)}` : `Weather in ${place.name}`;
  return (
    <W {...p} size="m" kind="weather" label={label}>
      {wx.status === "loading" && (
        <div className="row g10" style={{ height: "100%" }} aria-busy="true">
          <div className="col g8" style={{ width: "calc(100 * var(--u))", height: "100%", justifyContent: "space-between" }}>
            <div className="sk" style={{ height: "calc(12 * var(--u))", width: "70%" }} />
            <div className="sk" style={{ height: "calc(36 * var(--u))", width: "80%" }} />
          </div>
          <div className="sk grow" style={{ height: "100%" }} />
        </div>
      )}
      {wx.status === "error" && (
        <div className="col" style={{ height: "100%", justifyContent: "center", gap: "calc(4 * var(--u))" }}>
          <span className="ink3"><Ic id="i-warn" s={18} /></span>
          <div className="meta">Couldn't load the weather</div>
          <div className="micro">Trying again in a minute</div>
        </div>
      )}
      {wx.status === "ok" && (
        <div className="row g10" style={{ height: "100%" }}>
          <div className="col" style={{ width: "calc(100 * var(--u))", height: "100%" }}>
            <span className="row g4 title-s trunc" data-enter><Ic id="i-pin" s={11} />{place.name}</span>
            <div className="grow" />
            <div className="d-l" data-enter>{t(wx.data.temp)}</div>
            <div className="meta ink2 trunc" style={{ marginTop: "calc(6 * var(--u))" }} data-enter>{wxLabel(wx.data.code)}</div>
          </div>
          <div className="row grow between" style={{ alignItems: "stretch" }}>
            {wx.data.hours.map((h, i) => (
              <div key={h.time} className="col" data-enter style={{ alignItems: "center", justifyContent: "space-between", width: "calc(24 * var(--u))", ...st({ "--i": i }) }}>
                <span className="micro" style={i ? undefined : { color: "var(--ink-1)" }}>{i ? h.time.slice(11, 13) : "Now"}</span>
                <Ic id={wxIcon(h.code, h.day)} s={17} />
                <span className="value" style={{ fontSize: "calc(12.5 * var(--u))" }}>{t(h.temp)}</span>
              </div>
            ))}
          </div>
        </div>
      )}
    </W>
  );
}

/* ───── System (m) – det browseren faktisk må fortælle om maskinen ───── */
function gpuName(): string | null {
  try {
    const gl = document.createElement("canvas").getContext("webgl");
    const ext = gl?.getExtension("WEBGL_debug_renderer_info");
    const raw = ext ? String(gl!.getParameter(ext.UNMASKED_RENDERER_WEBGL)) : "";
    if (!raw) return null;
    const m = raw.match(/ANGLE \([^,]+,\s*([^()]+?)(?:\s*\(|\s*Direct3D|,|\))/);
    return (m ? m[1] : raw).replace(/\s+/g, " ").trim();
  } catch {
    return null;
  }
}

export function SystemM(p: Omit<ShellProps, "size" | "kind" | "label" | "children">) {
  const info = useMemo(() => {
    const nav = navigator as Navigator & { deviceMemory?: number };
    return {
      cores: nav.hardwareConcurrency || null,
      mem: nav.deviceMemory ?? null,
      screen: `${Math.round(screen.width * devicePixelRatio)}×${Math.round(screen.height * devicePixelRatio)}`,
      dpr: Math.round(devicePixelRatio * 100),
      gpu: gpuName(),
    };
  }, []);
  const cells: [string, string, string, string][] = [
    ["CPU", info.cores ? String(info.cores) : "—", "threads", "i-cpu"],
    ["RAM", info.mem ? String(info.mem) : "—", info.mem ? "GB, rounded" : "not shared", "i-mem"],
    ["Display", `${info.dpr}%`, "scaling", "i-monitor"],
  ];
  return (
    <W {...p} size="m" kind="system" label="System: info from your browser">
      <div className="row between" data-enter><span className="label">Your PC</span><span className="micro">via your browser</span></div>
      <div className="row g10 grow" style={{ alignItems: "flex-end" }}>
        {cells.map(([lab, val, sub, icon], i) => (
          <div key={lab} className="col grow" data-enter style={st({ "--i": i + 1 })}>
            <div className="row between"><span className="label">{lab}</span><span className="ink3"><Ic id={icon} s={12} /></span></div>
            <div className="d-s" style={{ margin: "calc(6 * var(--u)) 0 calc(6 * var(--u))" }}>{val}</div>
            <div className="micro trunc">{sub}</div>
          </div>
        ))}
      </div>
      <div className="micro trunc" data-enter style={{ marginTop: "calc(8 * var(--u))", ...st({ "--i": 4 }) }} title={info.gpu ?? undefined}>
        {info.screen} · {info.gpu ?? "GPU not shared by your browser"}
      </div>
    </W>
  );
}

/* ───── Note (l) – rigtig tjekliste, gemt lokalt i browseren ───── */
type Todo = { id: number; text: string; done: boolean };
const START: Todo[] = [
  { id: 1, text: "Send the report to Sam", done: true },
  { id: 2, text: "Buy coffee beans", done: false },
  { id: 3, text: "Book a haircut", done: false },
  { id: 4, text: "Gift for Mia", done: false },
];
const MAX_TODOS = 6;

export function NoteL(p: Omit<ShellProps, "size" | "kind" | "label" | "children">) {
  const [todos, setTodos] = useStored<Todo[]>("od-landing-todos-en", START);
  const [draft, setDraft] = useState("");
  const done = todos.filter(t => t.done).length;
  const full = todos.length >= MAX_TODOS;
  const add = () => {
    const text = draft.trim();
    if (!text || full) return;
    setTodos(ts => [...ts, { id: Date.now(), text, done: false }]);
    setDraft("");
  };
  return (
    <W {...p} size="l" kind="note" label={`Checklist: ${done} of ${todos.length} done`}>
      <div className="row between" data-enter>
        <span className="label">Checklist</span>
        <span className="row g8">
          <span className="micro">{done}/{todos.length}</span>
          {done > 0 && <button type="button" className="btn ink3" style={st({ "--b": 20 })} aria-label="Clear done" title="Clear done" onClick={() => setTodos(ts => ts.filter(t => !t.done))}><Ic id="i-x" s={20} /></button>}
        </span>
      </div>
      <div className="col" style={{ marginTop: "calc(6 * var(--u))" }}>
        {todos.map((t, i) => (
          <button key={t.id} type="button" className={`todo ${t.done ? "done" : ""}`} data-enter style={st({ "--i": i + 1 })} aria-pressed={t.done}
            onClick={() => setTodos(ts => ts.map(x => (x.id === t.id ? { ...x, done: !x.done } : x)))}>
            <span className={t.done ? "" : "ink2"}><Ic id={t.done ? "i-check-sq" : "i-sq"} s={16} /></span>
            <span>{t.text}</span>
          </button>
        ))}
        {todos.length === 0 && <div className="meta" style={{ padding: "calc(8 * var(--u)) 0" }}>Nothing here yet. Add a task below.</div>}
      </div>
      <div className="grow" />
      <label className="todo-add">
        <Ic id="i-plus" s={16} />
        <input className="todo-in" value={draft} maxLength={40} disabled={full} placeholder={full ? "The list is full" : "New task…"}
          onChange={e => setDraft(e.target.value)} onKeyDown={e => { if (e.key === "Enter") add(); }} aria-label="New task" />
      </label>
    </W>
  );
}

/* ───── Fokus (s) – en timer der virker ───── */
const FOCUS_S = 25 * 60;
export function FocusS(p: Omit<ShellProps, "size" | "kind" | "label" | "children">) {
  const [left, setLeft] = useState(FOCUS_S);
  const [end, setEnd] = useState<number | null>(null);
  useEffect(() => {
    if (end === null) return;
    const id = window.setInterval(() => {
      const l = Math.max(0, Math.round((end - Date.now()) / 1000));
      setLeft(l);
      if (l === 0) setEnd(null);
    }, 250);
    return () => clearInterval(id);
  }, [end]);
  const running = end !== null;
  const mmss = `${String(Math.floor(left / 60)).padStart(2, "0")}:${String(left % 60).padStart(2, "0")}`;
  const toggle = () => (running ? setEnd(null) : setEnd(Date.now() + (left || FOCUS_S) * 1000));
  return (
    <W {...p} size="s" kind="focus" label={`Focus: ${mmss} left${running ? "" : ", paused"}`}>
      <div className="row between" data-enter><span className="label">Focus</span><span className="micro">{left === 0 ? "done" : running ? "running" : "ready"}</span></div>
      <div className="grow" style={{ display: "grid", placeItems: "center" }}>
        <Ring size={66} stroke={5.5} pct={Math.max(0.01, (1 - left / FOCUS_S) * 100)}>
          <div className="d-s" style={{ fontSize: "calc(18 * var(--u))" }}>{mmss}</div>
        </Ring>
      </div>
      <div className="row" style={{ justifyContent: "center", gap: "calc(4 * var(--u))" }}>
        <Btn id="i-reset" b={24} label="Reset" onClick={() => { setEnd(null); setLeft(FOCUS_S); }} />
        <Btn id={running ? "i-pause" : "i-play"} b={28} label={running ? "Pause" : "Start focus"} primary onClick={toggle} />
      </div>
    </W>
  );
}

/* ───── Afspiller (m) – tydeligt markeret eksempel; browseren kan ikke læse dine medier ───── */
/* Public-domain pieces. Covers are photos from the app's own wallpaper catalog (Unsplash). */
const TRACKS = [
  { title: "Clair de lune", artist: "Claude Debussy", dur: 304, rgb: "214,142,96", src: coverDunes },
  { title: "Gymnopédie No. 1", artist: "Erik Satie", dur: 202, rgb: "196,200,206", src: coverCeramic },
  { title: "Arabesque No. 1", artist: "Claude Debussy", dur: 258, rgb: "104,140,160", src: coverWaves },
];
const mss = (s: number) => `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`;
export type PlayState = "idle" | "play" | "pause";

/** Fælles afspiller-tilstand. `start` styres udefra af demoen; knapperne virker altid. */
function usePlayer(start: PlayState) {
  const [ti, setTi] = useState(0);
  const [pos, setPos] = useState(38);
  const [state, setState] = useState<PlayState>(start);
  useEffect(() => {
    setState(start);
    if (start === "idle") { setTi(0); setPos(38); }
  }, [start]);
  const playing = state === "play";
  const tr = TRACKS[ti];
  useEffect(() => {
    if (!playing) return;
    const id = window.setInterval(() => setPos(x => x + 1), 1000);
    return () => clearInterval(id);
  }, [playing]);
  useEffect(() => {
    if (pos < tr.dur) return;
    setTi(i => (i + 1) % TRACKS.length);
    setPos(0);
  }, [pos, tr.dur]);
  const go = (d: number) => { setTi(i => (i + d + TRACKS.length) % TRACKS.length); setPos(0); };
  return { ti, tr, pos, state, playing, go, toggle: () => setState(s => (s === "play" ? "pause" : "play")) };
}

type Plain = Omit<ShellProps, "size" | "kind" | "label" | "children" | "ambient">;

export function PlayerM({ start = "play", ...p }: { start?: PlayState } & Plain) {
  const { ti, tr, pos, state, playing, go, toggle } = usePlayer(start);
  if (state === "idle") {
    return (
      <W {...p} size="m" kind="nowPlaying" label="Now playing: nothing playing">
        <div className="row g12" style={{ height: "100%" }}>
          <div className="panel" style={{ width: "calc(104 * var(--u))", height: "calc(104 * var(--u))", display: "grid", placeItems: "center", flex: "none" }} data-enter="pop">
            <span className="ink3"><Ic id="i-music" s={30} /></span>
          </div>
          <div className="col grow" style={{ height: "100%", minWidth: 0 }}>
            <div className="row between">
              <span className="label" data-enter>Now playing</span>
              <Btn id="i-play" b={28} label="Play example" primary onClick={toggle} />
            </div>
            <div className="grow" />
            <div className="title trunc" data-enter>Nothing playing</div>
            <div className="meta clamp2" data-enter style={{ marginTop: "calc(3 * var(--u))" }}>Put some music on in Spotify or your browser</div>
          </div>
        </div>
      </W>
    );
  }
  return (
    <W {...p} size="m" kind="nowPlaying" ambient={tr.rgb} label={`Now playing, example: ${tr.title} by ${tr.artist}${playing ? "" : ", paused"}`}>
      <div className="row g12" style={{ height: "100%" }}>
        <div className="cover" key={ti} style={st({ "--cs": 104, "--cr": 16 })} data-enter="pop"><img src={tr.src} alt="" draggable={false} /></div>
        <div className="col grow" style={{ height: "100%", minWidth: 0 }}>
          <div className="row between">
            <span className="chip" data-enter title="Your browser can't see what your PC is playing. In the app it comes straight from Windows."><span className="dot" style={playing ? undefined : { background: "var(--ink-4)" }} />Example</span>
            <Eq playing={playing} h={11} />
          </div>
          <div className="col" key={`t${ti}`} style={{ gap: "calc(1 * var(--u))", marginTop: "calc(6 * var(--u))" }} data-enter>
            <div className="title trunc">{tr.title}</div>
            <div className="body trunc">{tr.artist}</div>
          </div>
          <div className="grow" />
          <div className="row g6" data-enter>
            <span className="micro">{mss(pos)}</span>
            <div className="grow"><div className="prog"><i style={st({ "--p": pos / tr.dur })} /></div></div>
            <span className="micro">−{mss(tr.dur - pos)}</span>
          </div>
          <div className="row g4" style={{ marginTop: "calc(5 * var(--u))", marginLeft: "calc(-4 * var(--u))" }}>
            <Btn id="i-prev" b={24} label="Previous" onClick={() => go(-1)} />
            <Btn id={playing ? "i-pause" : "i-play"} b={30} label={playing ? "Pause" : "Play"} primary onClick={toggle} />
            <Btn id="i-next" b={24} label="Next" onClick={() => go(1)} />
          </div>
        </div>
      </div>
    </W>
  );
}

/* ───── Kapsler (pill) ───── */
export function ClockPill(p: Plain) {
  const now = useNow();
  return (
    <W {...p} size="pill" kind="clock" label={`Clock: ${hhmm(now)}`}>
      <div className="row g10" style={{ height: "100%" }}>
        <div className="d-s" data-enter style={{ fontSize: "calc(20 * var(--u))" }}><Digits text={hhmm(now)} /></div>
        <div className="col" data-enter style={{ minWidth: 0 }}>
          <span className="title-s trunc">{now.toLocaleDateString("en-GB", { weekday: "short", day: "numeric" })}</span>
          <span className="micro">Week {isoWeek(now)}</span>
        </div>
      </div>
    </W>
  );
}

export function PlayerPill({ start = "play", ...p }: { start?: PlayState } & Plain) {
  const { ti, tr, playing, toggle } = usePlayer(start);
  return (
    <W {...p} size="pill" kind="nowPlaying" ambient={tr.rgb} label={`Now playing, example: ${tr.title}`}>
      <div className="row g8" style={{ height: "100%" }}>
        <div className="cover" key={ti} style={st({ "--cs": 32, "--cr": 10 })} data-enter="pop"><img src={tr.src} alt="" draggable={false} /></div>
        <div className="col grow" data-enter style={{ minWidth: 0 }}>
          <span className="title-s trunc">{tr.title}</span>
          <span className="micro trunc">Example · {tr.artist}</span>
        </div>
        <Btn id={playing ? "i-pause" : "i-play"} b={26} label={playing ? "Pause" : "Play"} onClick={toggle} />
      </div>
    </W>
  );
}

export function WeatherPill({ place, ...p }: { place: Place } & Plain) {
  const wx = useWeather(place);
  const ok = wx.status === "ok";
  const t = ok ? `${wx.data.temp < 0 ? "−" : ""}${Math.abs(Math.round(wx.data.temp))}°` : "—";
  return (
    <W {...p} size="pill" kind="weather" label={ok ? `Weather in ${place.name}: ${t}` : `Weather in ${place.name}`}>
      <div className="row g8" style={{ height: "100%" }}>
        <span data-enter="pop"><Ic id={ok ? wxIcon(wx.data.code, wx.data.hours[0]?.day ?? true) : "wx-cloud"} s={22} /></span>
        <div className="col grow" data-enter style={{ minWidth: 0 }}>
          <span className="title-s trunc">{place.name}</span>
          <span className="micro trunc">{ok ? wxLabel(wx.data.code) : wx.status === "loading" ? "Loading…" : "Couldn't load"}</span>
        </div>
        <div className="d-s" data-enter style={{ fontSize: "calc(20 * var(--u))" }}>{t}</div>
      </div>
    </W>
  );
}

/* ───── Discord (m) – eksempel; i appen kommer opkaldet fra Discord selv ───── */
const PEOPLE = [
  { name: "You", c: "#5B8DEF" },
  { name: "Sam", c: "#E07A5F" },
  { name: "Mia", c: "#81B29A" },
];
export function DiscordM(p: Plain) {
  const [t0] = useState(() => Date.now() - 754_000);
  const now = useNow(true);
  const secs = Math.max(0, Math.round((now.getTime() - t0) / 1000));
  const [speaker, setSpeaker] = useState(1);
  useEffect(() => {
    const id = window.setInterval(() => setSpeaker(x => (x + 1) % PEOPLE.length), 2600);
    return () => clearInterval(id);
  }, []);
  return (
    <W {...p} size="m" kind="discord" label={`Discord, example: in a call with ${PEOPLE.length} people`}>
      <div className="row g12" style={{ height: "100%" }}>
        <div className="col" style={{ flex: "0 0 44%", height: "100%", minWidth: 0 }}>
          <div className="row g6" data-enter><span className="dot dc-live" /><span className="meta">In a call</span></div>
          <div className="grow" />
          <div className="d-s" data-enter>{mss(secs)}</div>
          <div className="micro trunc" data-enter style={{ marginTop: "calc(6 * var(--u))" }}>Lounge · {PEOPLE.length} in call</div>
          <span className="chip" data-enter style={{ alignSelf: "flex-start", marginTop: "calc(8 * var(--u))" }} title="Example. In the app, the people come from Discord.">Example</span>
        </div>
        <div className="col grow" style={{ justifyContent: "center", gap: "calc(4 * var(--u))" }}>
          {PEOPLE.map((x, i) => (
            <div key={x.name} className={`row g8 dc-row ${speaker === i ? "on" : ""}`} data-enter style={st({ "--i": i + 1 })}>
              <span className="dc-av" style={st({ "--c": x.c })}>{x.name[0]}</span>
              <span className="title-s trunc grow">{x.name}</span>
              <span className="dc-bars" aria-hidden="true"><i /><i /><i /></span>
            </div>
          ))}
        </div>
      </div>
    </W>
  );
}

/* ───── Lille ur (s) til demoer ───── */
export function ClockS(p: Omit<ShellProps, "size" | "kind" | "label" | "children">) {
  const now = useNow();
  return (
    <W {...p} size="s" kind="clock" label={`Clock: ${hhmm(now)}`}>
      <div className="label" data-enter>Today</div>
      <div className="grow" />
      <div className="d-l" data-enter style={{ fontSize: "calc(40 * var(--u))" }}><Digits text={hhmm(now)} /></div>
      <div className="meta trunc" data-enter style={{ marginTop: "calc(6 * var(--u))" }}>{longDate(now)}</div>
    </W>
  );
}
