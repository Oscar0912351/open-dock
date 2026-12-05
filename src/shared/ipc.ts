import { convertFileSrc } from "@tauri-apps/api/core";
import type { UnlistenFn } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import { reportFailure } from "./logging";
import { commands, events } from "./bindings";
import type { WidgetKind, WidgetSize } from "./bindings";

export function toAssetUrl(path: string): string {
  return path ? convertFileSrc(path) : "";
}

// Timer-mutationer kører nu async på Rusts trådpulje og kan derfor bytte
// rækkefølge (fx pause→resume). De serieliseres her i ankomstorden; hver kaldende
// får stadig sin egen rejection, og kæden knækker ikke ved en fejl.
let timerMutationChain: Promise<unknown> = Promise.resolve();

function serializeTimerMutation<T>(fn: () => Promise<T>): Promise<T> {
  const run = timerMutationChain.then(() => fn());
  timerMutationChain = run.catch(() => {});
  return run;
}

// Kommandoer og signaturer genereres fra Rust (tauri-specta) i bindings.ts.
// Adaptere nedenunder fylder kun null for Option-args, så kaldsteder kan
// udelade dem; typerne kommer udelukkende fra den genererede fil.
export const ipc = {
  ...commands,
  providerSubscribe: (kind: Parameters<typeof commands.providerSubscribe>[0], key: string | null = null) =>
    commands.providerSubscribe(kind, key),
  providerUnsubscribe: (kind: Parameters<typeof commands.providerUnsubscribe>[0], key: string | null = null) =>
    commands.providerUnsubscribe(kind, key),
  appOpenControl: (route: string | null = null) => commands.appOpenControl(route),
  appLogTail: (maxLines: number | null = null) => commands.appLogTail(maxLines),
  widgetAdd: (kind: WidgetKind, size: WidgetSize, monitor: string | null = null) =>
    commands.widgetAdd(kind, size, monitor),
  widgetRestore: (instance: Parameters<typeof commands.widgetRestore>[0] = null) =>
    commands.widgetRestore(instance),
  clusterAddPreset: (presetId: string, monitor: string | null = null) =>
    commands.clusterAddPreset(presetId, monitor),
  clusterAdd: (clusters: Parameters<typeof commands.clusterAdd>[0], monitor: string | null = null) =>
    commands.clusterAdd(clusters, monitor),
  mediaControl: (action: Parameters<typeof commands.mediaControl>[0], source: string | null = null) =>
    commands.mediaControl(action, source),
  wallpaperApply: (
    wallpaperId: string,
    monitor: string | null = null,
    fit: Parameters<typeof commands.wallpaperApply>[2] = null,
  ) => commands.wallpaperApply(wallpaperId, monitor, fit),
  wallpaperStopLive: (monitor: string | null = null) => commands.wallpaperStopLive(monitor),
  agentFocus: (agent: string, pid: number | null = null, project: string | null = null) =>
    commands.agentFocus(agent, pid, project),
  discordRpcConnect: (clientId: string, clientSecret: string, redirectUri: string | null = null) =>
    commands.discordRpcConnect(clientId, clientSecret, redirectUri),
  timerAdd: (id: string, label: string, durationMs: number) =>
    serializeTimerMutation(() => commands.timerAdd(id, label, durationMs)),
  timerPause: (id: string, item: string) =>
    serializeTimerMutation(() => commands.timerPause(id, item)),
  timerResume: (id: string, item: string) =>
    serializeTimerMutation(() => commands.timerResume(id, item)),
  timerAdjust: (id: string, item: string, deltaMs: number) =>
    serializeTimerMutation(() => commands.timerAdjust(id, item, deltaMs)),
  timerRemove: (id: string, item: string) =>
    serializeTimerMutation(() => commands.timerRemove(id, item)),
};

type EventPayload<E> = E extends (target: never) => {
  listen: (cb: (event: { payload: infer P }) => void) => Promise<UnlistenFn>;
}
  ? P
  : never;

// Lyt på en event i det aktuelle webview-vindue. Typen udledes af den
// genererede event-definition, så payload aldrig skrives i hånden.
function here<E extends (target: ReturnType<typeof getCurrentWebviewWindow>) => {
  listen: (cb: (event: { payload: unknown }) => void) => Promise<UnlistenFn>;
}>(ev: E): (callback: (payload: EventPayload<E>) => void) => Promise<UnlistenFn> {
  return (callback) =>
    ev(getCurrentWebviewWindow()).listen((event) =>
      callback((event as { payload: EventPayload<E> }).payload),
    );
}

export const on = {
  config: here(events.configChanged),
  widgetConfig: here(events.widgetConfig),
  configRestored: here(events.configRestored),
  editMode: here(events.editMode),
  editSelected: here(events.editSelected),
  editDragging: here(events.editDragging),
  editGuides: here(events.editGuides),
  paused: here(events.appPaused),
  visible: here(events.appVisible),
  gameOverlay: here(events.appGameOverlay),
  monitors: here(events.desktopMonitors),
  placement: here(events.widgetPlacement),
  glass: here(events.widgetGlass),
  widgetRemoved: here(events.widgetRemoved),
  widgetHover: here(events.widgetHover),
  liveLuma: here(events.widgetLiveLuma),
  navigate: here(events.appNavigate),
  media: here(events.providerMedia),
  mediaLevels: here(events.providerMediaLevels),
  system: here(events.providerSystem),
  weather: here(events.providerWeather),
  discord: here(events.providerDiscord),
  discordLevels: here(events.providerDiscordLevels),
  discordRpcStatus: here(events.discordRpcStatus),
  timerState: here(events.timerState),
  agents: here(events.providerAgents),
  wallpaperStatus: here(events.wallpaperStatus),
  wallpaperThumbsReady: here(events.wallpaperThumbsReady),
  updateStatus: here(events.updateStatus),
  updateProgress: here(events.updateProgress),
};

/** Registrerer flere lyttere; returnerer én dispose. Lyttere der når at
    resolve efter dispose afmeldes straks; registreringsfejl logges. */
export function subscribeAll(entries: ReadonlyArray<readonly [context: string, pending: Promise<UnlistenFn>]>): () => void {
  let disposed = false;
  const unlisteners: UnlistenFn[] = [];
  for (const [context, pending] of entries) {
    pending.then(
      (un) => { if (disposed) un(); else unlisteners.push(un); },
      (reason: unknown) => reportFailure(context, reason),
    );
  }
  return () => { disposed = true; for (const un of unlisteners.splice(0)) un(); };
}

export const windowControls = {
  minimize: () => getCurrentWindow().minimize(),
  toggleMaximize: () => getCurrentWindow().toggleMaximize(),
  isMaximized: () => getCurrentWindow().isMaximized(),
  onResized: (cb: () => void) => getCurrentWindow().onResized(cb),
  close: () => getCurrentWindow().close(),
};
