// Eksempeldata til demoen. Uret er det eneste, der er ægte.
import type {
  AgentsSnapshot,
  DiscordSnapshot,
  Location,
  MediaSnapshot,
  SystemSample,
  WeatherSnapshot,
} from "../../../src/shared/bindings";
import ceramic from "../assets/cover-ceramic.webp";
import dunes from "../assets/cover-dunes.webp";
import waves from "../assets/cover-waves.webp";

const TRACKS = [
  { title: "Clair de lune", artist: "Claude Debussy", album: "Suite bergamasque", durationMs: 302_000, artUrl: waves, artColor: [52, 98, 140] as [number, number, number] },
  { title: "Gymnopédie nr. 1", artist: "Erik Satie", album: "Gymnopédies", durationMs: 205_000, artUrl: ceramic, artColor: [150, 112, 86] as [number, number, number] },
  { title: "Morgenstemning", artist: "Edvard Grieg", album: "Peer Gynt", durationMs: 236_000, artUrl: dunes, artColor: [190, 116, 62] as [number, number, number] },
];

export const TRACK_COUNT = TRACKS.length;

export function trackAt(index: number) {
  const track = TRACKS[index]!;
  return { ...track, titleClean: track.title, artistClean: track.artist };
}

export function media(): MediaSnapshot {
  return {
    ...trackAt(0),
    status: "paused",
    source: "Spotify",
    featuring: [],
    positionMs: 74_000,
    positionKnown: true,
    updatedAt: Date.now(),
    canPlayPause: true,
    canNext: true,
    canPrev: true,
    canSeek: true,
    shuffle: false,
    repeat: "none",
    availableSources: ["Spotify", "VLC"],
    sessions: [
      { source: "Spotify", title: "Clair de lune", artist: "Claude Debussy", status: "paused" },
      { source: "VLC", title: "Morgenstemning", artist: "Edvard Grieg", status: "paused" },
    ],
  };
}

const GB = 1024 ** 3;

function sample(t: number, step: number): SystemSample {
  const wave = (speed: number, phase: number) => Math.sin(step * speed + phase);
  return {
    t,
    uptimeS: 3 * 3600 + 24 * 60,
    cpu: { usage: Math.round(17 + 8 * wave(0.21, 1) + 4 * wave(0.83, 0)), coreCount: 16, perCore: [], freqMhz: 4200, tempC: 48 },
    mem: { usedBytes: 11.4 * GB, totalBytes: 32 * GB },
    gpu: { usage: Math.round(11 + 5 * wave(0.17, 3)), vramUsedBytes: 2.3 * GB, vramTotalBytes: 12 * GB, tempC: 41, name: "Grafikkort" },
    net: { rxBps: 2.4 * 1024 ** 2, txBps: 186 * 1024 },
    disk: { readBps: 14 * 1024 ** 2, writeBps: 3 * 1024 ** 2, activePct: 6 },
  };
}

const started = Date.now();
export const systemHistory = Array.from({ length: 60 }, (_, i) => sample(started - (60 - i) * 1000, i));
export const system = sample(started, 60);

export const LOCATIONS: Location[] = [
  { id: "cph", name: "København", admin: null, country: "Danmark", lat: 55.68, lon: 12.57, tz: "Europe/Copenhagen" },
];

const isoDay = (date: Date) =>
  `${date.getFullYear()}-${String(date.getMonth() + 1).padStart(2, "0")}-${String(date.getDate()).padStart(2, "0")}`;

export function weather(): WeatherSnapshot {
  const hour = new Date();
  hour.setMinutes(0, 0, 0);
  const isDay = (ms: number) => {
    const h = new Date(ms).getHours();
    return h >= 8 && h < 16;
  };
  const temps = [3, 3, 4, 4, 3, 3, 2, 2, 1, 1, 0, 0, 1, 1, 2, 3, 3, 4, 5, 5, 4, 4, 3, 3];
  const codes = [2, 2, 2, 3, 3, 3, 61, 61, 3, 3, 2, 2, 1, 1, 1, 2, 2, 3, 3, 61, 61, 3, 3, 2];
  const hourly = temps.map((tempC, i) => {
    const t = hour.getTime() + i * 3_600_000;
    return { t, tempC, code: codes[i]!, precipProb: codes[i] === 61 ? 70 : 10, isDay: isDay(t) };
  });
  const daily = [
    [0, 5, 2], [1, 4, 61], [-2, 2, 71], [-3, 1, 1], [0, 4, 3], [2, 6, 61],
  ].map(([minC, maxC, code], i) => {
    const date = new Date(hour.getTime() + i * 86_400_000);
    return { date: isoDay(date), minC: minC!, maxC: maxC!, code: code!, precipProb: code! >= 61 ? 70 : 10, sunrise: 0, sunset: 0 };
  });
  return {
    locationId: "cph",
    fetchedAt: Date.now(),
    stale: false,
    error: null,
    current: { tempC: 3, feelsC: 0, code: 2, isDay: isDay(Date.now()), windKmh: 14, gustKmh: 26, windDir: 240, humidity: 82, precipMm: 0 },
    hourly,
    daily,
    source: "Eksempel",
  };
}

export function discord(): DiscordSnapshot {
  const person = (id: string, displayName: string, extra: Partial<DiscordSnapshot["participants"][number]> = {}) => ({
    id, username: displayName, displayName, avatarPath: null, speaking: false, muted: false, deafened: false, isSelf: false, streaming: false, ...extra,
  });
  return {
    running: true,
    inCall: true,
    mode: "rpc",
    channelName: "Fredagsholdet",
    participants: [
      person("1", "Mikkel", { speaking: true }),
      person("2", "Sara"),
      person("3", "Jonas", { muted: true }),
      person("4", "Freja", { isSelf: true }),
    ],
    selfMute: false,
    selfDeaf: false,
    canControlVoice: true,
    callStartedAt: Date.now() - 754_000,
    updatedAt: Date.now(),
  };
}

export function agents(): AgentsSnapshot {
  const now = Date.now();
  const session = (agent: string, agentLabel: string, extra: Partial<AgentsSnapshot["sessions"][number]>) => ({
    id: agent, agent, agentLabel, title: null, project: null, status: "ready" as const, lastActiveMs: now, detail: null,
    subagentCount: 0, todo: null, pid: null, processRunning: true, ...extra,
  });
  return {
    sessions: [
      session("claude-code", "Claude Code", { title: "Ret betalingsflowet", project: "webshop", status: "working", todo: { done: 3, total: 5, current: "Kører tests" } }),
      session("codex", "Codex", { title: "Opdatér afhængigheder", project: "api", status: "waiting", detail: "Stiller et spørgsmål" }),
      session("cursor", "Cursor", { title: "Ny forside", project: "portfolio", lastActiveMs: now - 4 * 60_000 }),
    ],
    updatedAt: now,
  };
}
