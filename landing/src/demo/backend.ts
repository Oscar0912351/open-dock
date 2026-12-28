import type {
  AgentsSnapshot,
  DiscordSnapshot,
  DiscordVoiceAction,
  MediaAction,
  MediaSnapshot,
  ProviderKind,
  SystemSample,
  TimerItem,
  TimerListSnapshot,
  WeatherSnapshot,
} from "../../../src/shared/bindings";
import { emit } from "./tauri/event";
import { agents, discord, media, system, systemHistory, trackAt, TRACK_COUNT, weather } from "./data";

let mediaState: MediaSnapshot = media();
let discordState: DiscordSnapshot = discord();
let trackIndex = 0;

function position(): number {
  if (mediaState.status !== "playing") return mediaState.positionMs;
  return Math.min(mediaState.durationMs, mediaState.positionMs + Date.now() - mediaState.updatedAt);
}

function setMedia(patch: Partial<MediaSnapshot>) {
  mediaState = { ...mediaState, positionMs: position(), ...patch, updatedAt: Date.now() };
  mediaState.sessions = mediaState.sessions.map((session) =>
    session.source === mediaState.source
      ? { ...session, title: mediaState.title, artist: mediaState.artist, status: mediaState.status }
      : session,
  );
  void emit("provider://media", mediaState);
}

export function setPlaying(playing: boolean) {
  setMedia({ status: playing ? "playing" : "paused" });
}

function mediaControl(action: MediaAction) {
  switch (action.type) {
    case "playPause":
      return setPlaying(mediaState.status !== "playing");
    case "next":
    case "previous":
      trackIndex = (trackIndex + (action.type === "next" ? 1 : TRACK_COUNT - 1)) % TRACK_COUNT;
      return setMedia({ ...trackAt(trackIndex), positionMs: 0 });
    case "seek":
      return setMedia({ positionMs: action.ms });
    case "shuffle":
      return setMedia({ shuffle: !mediaState.shuffle });
    case "repeat":
      return setMedia({ repeat: mediaState.repeat === "none" ? "list" : mediaState.repeat === "list" ? "track" : "none" });
  }
}

/* ── Timere ─────────────────────────────────────────────────────────── */

const timers = new Map<string, TimerItem[]>();
const finishing = new Map<string, number>();
const timerListeners = new Set<() => void>();
let serial = 0;

function newTimer(label: string, durationMs: number): TimerItem {
  const now = Date.now();
  return {
    id: `t${++serial}`,
    label,
    status: "running",
    endsAt: now + durationMs,
    remainingMs: durationMs,
    totalMs: durationMs,
    initialMs: durationMs,
    createdAt: now,
    finishedAt: null,
  };
}

function timerList(id: string): TimerListSnapshot {
  let items = timers.get(id);
  if (!items) {
    items = id === "demo-timer" ? [newTimer("Pasta", 9 * 60_000)] : [];
    timers.set(id, items);
    items.forEach((item) => schedule(id, item));
  }
  return { widgetId: id, items, recents: [{ label: "Te", durationMs: 4 * 60_000 }] };
}

function schedule(id: string, item: TimerItem) {
  window.clearTimeout(finishing.get(item.id));
  if (item.status !== "running" || item.endsAt === null) return;
  finishing.set(
    item.id,
    window.setTimeout(() => {
      updateTimer(id, item.id, (current) => ({ ...current, status: "finished", endsAt: null, remainingMs: 0, finishedAt: Date.now() }));
    }, item.endsAt - Date.now()),
  );
}

function publishTimers(id: string, items: TimerItem[]) {
  timers.set(id, items);
  void emit("timer://state", timerList(id));
  timerListeners.forEach((listener) => listener());
}

function updateTimer(id: string, itemId: string, change: (item: TimerItem) => TimerItem) {
  const items = timerList(id).items.map((item) => {
    if (item.id !== itemId) return item;
    const next = change(item);
    schedule(id, next);
    return next;
  });
  publishTimers(id, items);
}

const rest = (item: TimerItem) =>
  item.status === "running" && item.endsAt !== null ? Math.max(0, item.endsAt - Date.now()) : item.remainingMs;

export function addTimer(id: string, label: string, durationMs: number) {
  const item = newTimer(label, durationMs);
  schedule(id, item);
  publishTimers(id, [...timerList(id).items, item]);
}

export function clearTimers(id: string) {
  timerList(id).items.forEach((item) => window.clearTimeout(finishing.get(item.id)));
  publishTimers(id, []);
}

export const timerCount = (id: string) => timers.get(id)?.length ?? 0;

export function onTimersChanged(listener: () => void) {
  timerListeners.add(listener);
  return () => void timerListeners.delete(listener);
}

/* ── Noter ──────────────────────────────────────────────────────────── */

const notes = new Map<string, string>();
const DEMO_NOTE = "- [x] Hent pakken\n- [ ] Ring til tandlægen\n- [ ] Vand planterne";

/* ── Kommandoer ─────────────────────────────────────────────────────── */

function snapshot(kind: ProviderKind): MediaSnapshot | SystemSample | WeatherSnapshot | DiscordSnapshot | AgentsSnapshot {
  switch (kind) {
    case "media":
      return mediaState;
    case "system":
      return system;
    case "weather":
      return weather();
    case "discord":
      return discordState;
    case "agents":
      return agents() satisfies AgentsSnapshot;
  }
}

// Argumenterne har den form, bindings.ts sender dem i.
type Args = Record<string, any>;
const nothing = () => null;

const COMMANDS: Record<string, (args: Args) => unknown> = {
  provider_subscribe: ({ kind }) => snapshot(kind),
  provider_unsubscribe: nothing,
  media_control: ({ action }) => (mediaControl(action), null),
  media_select_source: ({ source }) => {
    const picked = mediaState.sessions.find((session) => session.source === (source ?? "Spotify"));
    if (picked) setMedia({ source: picked.source, title: picked.title, titleClean: picked.title, artist: picked.artist, artistClean: picked.artist, status: picked.status, positionMs: 0 });
    return null;
  },
  system_caps: () => ({ gpu: true, vram: true, gpuTemp: true, cpuTemp: true, disk: true, battery: false }),
  system_history: () => systemHistory,
  discord_voice_action: ({ action }) => {
    discordState = (action as DiscordVoiceAction) === "toggleMute"
      ? { ...discordState, selfMute: !discordState.selfMute }
      : { ...discordState, selfDeaf: !discordState.selfDeaf };
    discordState.participants = discordState.participants.map((p) =>
      p.isSelf ? { ...p, muted: discordState.selfMute, deafened: discordState.selfDeaf } : p,
    );
    void emit("provider://discord", discordState);
    return null;
  },
  timer_get: ({ id }) => timerList(id),
  timer_add: ({ id, label, durationMs }) => (addTimer(id, label, durationMs), null),
  timer_pause: ({ id, item }) => {
    updateTimer(id, item, (t) => {
      const remainingMs = rest(t);
      return { ...t, status: "paused", endsAt: null, remainingMs };
    });
    return null;
  },
  timer_resume: ({ id, item }) => {
    updateTimer(id, item, (t) => ({ ...t, status: "running", endsAt: Date.now() + t.remainingMs }));
    return null;
  },
  timer_adjust: ({ id, item, deltaMs }) => {
    updateTimer(id, item, (t) => {
      const remainingMs = Math.max(1000, rest(t) + (deltaMs as number));
      const status = t.status === "finished" ? "running" : t.status;
      return {
        ...t,
        status,
        remainingMs,
        totalMs: Math.max(remainingMs, t.totalMs),
        endsAt: status === "running" ? Date.now() + remainingMs : null,
        finishedAt: null,
      };
    });
    return null;
  },
  timer_remove: ({ id, item }) => {
    window.clearTimeout(finishing.get(item));
    publishTimers(id, timerList(id).items.filter((t) => t.id !== item));
    return null;
  },
  note_load: ({ id }) => notes.get(id) ?? DEMO_NOTE,
  note_save: ({ id, text }) => (notes.set(id, text), null),
  // Vindueskommandoer, der ikke har noget at gøre i en browser.
  widget_set_focusable: nothing,
  widget_scene_regions: nothing,
  widget_dock_shown: nothing,
  cluster_set_window_size: nothing,
  widget_animate_backdrop_box: nothing,
  agent_focus: () => false,
};

export function handleCommand(command: string, args: Record<string, unknown>): Promise<unknown> {
  const run = COMMANDS[command];
  if (!run) {
    console.warn(`[open-dock demo] ukendt kommando: ${command}`);
    return Promise.reject(new Error(`Demoen kender ikke kommandoen ${command}`));
  }
  return Promise.resolve(run(args));
}
