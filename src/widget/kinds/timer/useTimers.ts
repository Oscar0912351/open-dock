import { useEffect, useState } from "react";
import type { TimerListSnapshot } from "../../../shared/bindings";
import { ipc, on } from "../../../shared/ipc";
import { reportFailure } from "../../../shared/logging";

export function useTimerNow(snapshot: TimerListSnapshot | null, snapshotAt: number): number {
  const [tickNowMs, setTickNowMs] = useState(() => Date.now());
  const ticking =
    snapshot !== null &&
    snapshot.items.some((item) => item.status === "running" || item.status === "finished");

  useEffect(() => {
    if (!ticking) return;
    let timer = 0;
    const schedule = () => {
      // Sov til næste hele sekund (+ lille margin) — samme mønster som useClock.
      const delay = 1000 - (Date.now() % 1000) + 30;
      timer = window.setTimeout(() => {
        if (!document.hidden) {
          setTickNowMs(Date.now());
        }
        schedule();
      }, delay);
    };
    const onVis = () => {
      if (!document.hidden) setTickNowMs(Date.now());
    };
    schedule();
    document.addEventListener("visibilitychange", onVis);
    return () => {
      window.clearTimeout(timer);
      document.removeEventListener("visibilitychange", onVis);
    };
  }, [ticking]);

  // Klokken må aldrig ligge før snapshotets ankomsttid — ellers ville et
  // nyligt commit (fx pause eller ring) vise et forældet sekund.
  return Math.max(tickNowMs, snapshotAt);
}

export interface TimerListData {
  snapshot: TimerListSnapshot | null;
  /** Epoch-ms for hvornår det seneste snapshot ankom (event eller initial hentning). */
  snapshotAt: number;
  /** Opdateres cirka hvert sekund mens en timer kører eller er færdig — bruges til lokal nedtælling. */
  nowMs: number;
}

/**
 * Data-hook til timer-widgetten (og klynge-timer-modulet). Rust ejer
 * sandheden: vi henter ét snapshot ved mount og lytter på `timer://state`.
 * Sekunderne tælles lokalt ud fra `endsAt`/`finishedAt`, så der ikke går
 * tick-trafik over IPC. `id` er widget-id eller klynge-modul-id;
 * `enabled=false` (preview) springer al IPC over.
 */
export function useTimers(id: string | null, enabled = true): TimerListData {
  const [state, setState] = useState<{ snapshot: TimerListSnapshot | null; at: number }>({
    snapshot: null,
    at: 0,
  });
  const nowMs = useTimerNow(state.snapshot, state.at);

  useEffect(() => {
    if (!id || !enabled) return;
    let active = true;
    let dispose: (() => void) | null = null;
    let gotEvent = false;

    // Lytteren registreres før timerGet, ellers kan et event overskrives af
    // et ældre get-snapshot.
    on.timerState((next) => {
      if (!active || next.widgetId !== id) return;
      gotEvent = true;
      setState({ snapshot: next, at: Date.now() });
    })
      .then((un) => {
        if (!active) {
          un();
          return;
        }
        dispose = un;
        ipc
          .timerGet(id)
          .then((initial) => {
            if (active && !gotEvent) setState({ snapshot: initial, at: Date.now() });
          })
          .catch((reason: unknown) => reportFailure(`timer_get (${id})`, reason));
      })
      .catch((reason: unknown) => reportFailure("timer://state", reason));

    return () => {
      active = false;
      dispose?.();
    };
  }, [id, enabled]);

  return { snapshot: state.snapshot, snapshotAt: state.at, nowMs };
}

export interface ClusterTimerEntry {
  snapshot: TimerListSnapshot;
  /** Epoch-ms for hvornår dette snapshot ankom. */
  at: number;
}

export interface ClusterTimerData {
  snapshots: ReadonlyMap<string, ClusterTimerEntry>;
}

/**
 * Samler timer-snapshots for alle timer-moduler i en klynge, så
 * `timerFinishedModuleIds` og pin-regler virker selv når modulet er hidden.
 * Én lytter på `timer://state` filtrerer efter id-sættet; selve sekund-tikket
 * ligger i `useTimerNow` i det synlige timer-modul.
 */
export function useClusterTimers(ids: readonly string[], enabled: boolean): ClusterTimerData {
  const [snapshots, setSnapshots] = useState<ReadonlyMap<string, ClusterTimerEntry>>(new Map());
  const idsKey = ids.join(",");

  useEffect(() => {
    if (!enabled) return;
    const idList = idsKey.split(",").filter((x) => x.length > 0);
    if (idList.length === 0) return;
    const idSet = new Set(idList);
    let active = true;
    let dispose: (() => void) | null = null;
    const gotEvent = new Set<string>();

    const applySnapshot = (entry: { snapshot: TimerListSnapshot; at: number }, key: string) => {
      setSnapshots((prev) => {
        const next = new Map(prev);
        next.set(key, entry);
        return next;
      });
    };

    // Lytteren registreres før timerGet — ellers kan events overskrives af
    // ældre get-snapshots.
    on.timerState((next) => {
      if (!active || !idSet.has(next.widgetId)) return;
      gotEvent.add(next.widgetId);
      applySnapshot({ snapshot: next, at: Date.now() }, next.widgetId);
    })
      .then((un) => {
        if (!active) {
          un();
          return;
        }
        dispose = un;
        for (const id of idList) {
          ipc
            .timerGet(id)
            .then((initial) => {
              if (!active || gotEvent.has(id)) return;
              applySnapshot({ snapshot: initial, at: Date.now() }, id);
            })
            .catch((reason: unknown) => reportFailure(`timer_get (${id})`, reason));
        }
      })
      .catch((reason: unknown) => reportFailure("timer://state", reason));

    return () => {
      active = false;
      dispose?.();
    };
  }, [idsKey, enabled]);

  return { snapshots };
}
