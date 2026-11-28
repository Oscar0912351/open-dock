import { useEffect, useRef, useState, type Dispatch, type RefObject, type SetStateAction } from "react";
import type { Location } from "../../shared/bindings";
import type { MonitorInfo } from "../../shared/bindings";
import type { WidgetBoot } from "../../shared/bindings";
import type { WidgetLiveLuma } from "../../shared/bindings";
import { setLocale, t } from "../../shared/i18n";
import { ipc, on, subscribeAll, toAssetUrl } from "../../shared/ipc";
import { reportFailure } from "../../shared/logging";
import { preloadKind, type FreeWidgetKind } from "../registry";
import { computeScrimAlpha } from "../WidgetShell";
import { fireIpc } from "../../shared/logging";

interface UseWidgetEventsOptions {
  id: string;
  plateRef: RefObject<HTMLDivElement | null>;
  scrimRef: RefObject<HTMLDivElement | null>;
  boot: WidgetBoot | null;
  setBoot: Dispatch<SetStateAction<WidgetBoot | null>>;
  setHoverInsideImmediate: (inside: boolean) => void;
  handleHoverEvent: (inside: boolean) => void;
}

export function useWidgetEvents({
  id,
  boot,
  setBoot,
  plateRef,
  scrimRef,
  setHoverInsideImmediate,
  handleHoverEvent,
}: UseWidgetEventsOptions) {
  // Paused-tilstand ejes her — boot-værdien og app://paused-events lander i
  // samme state, så der ikke er to hooks om at skrive den.
  const [paused, setPaused] = useState(false);
  const [error, setError] = useState<string | null>(() => (id ? null : t("error.widgetBoot")));
  const [monitor, setMonitor] = useState<MonitorInfo | null>(null);
  const [locations, setLocations] = useState<Location[]>([]);
  const [selectedWidgetId, setSelectedWidgetId] = useState<string | null>(null);
  const [draggingWidgetId, setDraggingWidgetId] = useState<string | null>(null);
  const [placementState, setPlacementState] = useState<{
    monitor: string;
    wx: number;
    wy: number;
    luma: number;
  } | null>(null);
  const [liveLuma, setLiveLuma] = useState<number | null>(null);

  const placementRef = useRef<{ monitor: string; wx: number; wy: number; luma: number } | null>(null);
  const liveLumaRef = useRef<number | null>(null);
  const liveLumaSeqRef = useRef(-1);
  const bootRef = useRef<WidgetBoot | null>(null);
  const lastDragEndRef = useRef(0);
  const draggingIdRef = useRef<string | null>(null);

  useEffect(() => {
    bootRef.current = boot;
  }, [boot]);

  useEffect(() => {
    draggingIdRef.current = draggingWidgetId;
  }, [draggingWidgetId]);

  useEffect(() => {
    let active = true;
    if (!id) return;

    const bootWhenReady = () => {
      ipc
      .widgetReady(id)
      .then((nextBoot) => {
        if (!active) return;
        setBoot(nextBoot);
        setMonitor(nextBoot.monitor);
        setPaused(nextBoot.paused);
        setHoverInsideImmediate(nextBoot.hoverInside);
        if (nextBoot.placement) {
          const initial = {
            monitor: nextBoot.placement.monitor,
            wx: nextBoot.placement.rect.x,
            wy: nextBoot.placement.rect.y,
            luma: nextBoot.placement.luma,
          };
          placementRef.current = initial;
          setPlacementState(initial);
        }
      })
      .catch((reason: unknown) => {
        if (!active) return;
        reportFailure(`widget_ready (${id})`, reason);
        setError(t("error.widgetBoot"));
      });
    };

    ipc
      .configGet()
      .then((cfg) => {
        if (!active) return;
        setLocations(cfg.weather.locations);
        setLocale(cfg.general.language);
        // Kind-koden skal være parset før widgetReady signalerer visning,
        // ellers flasher en tom ramme. Ved preload-fejl fortsætter vi alligevel
        // (Suspense viser ingenting til chunken eventuelt alligevel lander).
        const instance = cfg.widgets.find((w) => w.id === id);
        const preloads: Array<[FreeWidgetKind, "widget" | "cluster"]> = [];
        if (instance) {
          if (instance.kind === "cluster") {
            const seen = new Set<FreeWidgetKind>();
            for (const mod of instance.cluster?.modules ?? []) {
              if (mod.kind !== "cluster" && !seen.has(mod.kind as FreeWidgetKind)) {
                seen.add(mod.kind as FreeWidgetKind);
                preloads.push([mod.kind as FreeWidgetKind, "cluster"]);
              }
            }
          } else {
            preloads.push([instance.kind as FreeWidgetKind, "widget"]);
          }
        }
        return Promise.all(
          preloads.map(([kind, variant]) =>
            preloadKind(kind, variant).catch((reason: unknown) =>
              reportFailure(`preloadKind (${kind})`, reason),
            ),
          ),
        );
      })
      .then(() => {
        if (active) bootWhenReady();
      })
      .catch((reason: unknown) => {
        reportFailure("config_get", reason);
        if (active) bootWhenReady();
      });

    return () => {
      active = false;
    };
  }, [id, setBoot, setPaused, setHoverInsideImmediate]);

  useEffect(() => {
    if (!id) return;
    let active = true;
    let unlistenLiveLuma: (() => void) | null = null;

    const applyLiveLuma = (payload: WidgetLiveLuma) => {
      if (!active || payload.seq <= liveLumaSeqRef.current) return;
      liveLumaSeqRef.current = payload.seq;
      const next = payload.luma ?? null;
      liveLumaRef.current = next;
      setLiveLuma(next);
    };

    const pullLiveLuma = () => {
      if (!active) return;
      void ipc
        .widgetLiveLuma(id)
        .then(applyLiveLuma)
        .catch((reason: unknown) => {
          if (active) reportFailure(`widget_live_luma (${id})`, reason);
        });
    };

    on.liveLuma(applyLiveLuma).then((dispose) => {
      if (active) {
        unlistenLiveLuma = dispose;
        pullLiveLuma();
      } else {
        dispose();
      }
    }).catch((reason: unknown) => {
      reportFailure("widget://live-luma", reason);
    });

    const disposeListeners = subscribeAll([
      [
        "widget://placement",
        on.placement((placement) => {
          if (!active || placement.id !== id) return;
          const prev = placementRef.current;
          const next = {
            monitor: placement.monitor,
            wx: placement.rect.x,
            wy: placement.rect.y,
            luma: placement.luma,
          };
          placementRef.current = next;
          if (!draggingIdRef.current) {
            setPlacementState(next);
          }

          const plate = plateRef.current;
          if (plate) {
            plate.style.setProperty("--wx", `${placement.rect.x}px`);
            plate.style.setProperty("--wy", `${placement.rect.y}px`);
          }

          const currentBoot = bootRef.current;
          const scrimNode = scrimRef.current;
          if (draggingIdRef.current && scrimNode && currentBoot && liveLumaRef.current == null) {
            const theme = currentBoot.instance.themeOverride ?? currentBoot.appearance.themeId;
            const scrim = computeScrimAlpha(
              theme,
              placement.luma,
              currentBoot.appearance.autoContrast,
            );
            scrimNode.style.setProperty("--scrim-a", scrim.toFixed(4));
          }

          if (prev && prev.monitor !== placement.monitor) {
            void ipc
              .monitorsList()
              .then((monitors) => {
                if (!active) return;
                const matched = monitors.find((m) => m.name === placement.monitor);
                if (matched) setMonitor(matched);
              })
              .catch((reason: unknown) => reportFailure("monitors_list", reason));
          }
        }),
      ],
      [
        "desktop://monitors",
        on.monitors((monitors) => {
          if (!active) return;
          const targetName = placementRef.current?.monitor;
          const matched =
            (targetName ? monitors.find((m) => m.name === targetName) : undefined) ??
            monitors.find((m) => m.isPrimary) ??
            monitors[0] ??
            null;
          if (!matched) return;
          setMonitor(matched);
          const plate = plateRef.current;
          if (plate) {
            const pathToUse =
              plate.classList.contains("is-preblurred") && matched.glassPlatePath
                ? matched.glassPlatePath
                : matched.platePath;
            plate.style.setProperty("--plate", pathToUse ? `url("${toAssetUrl(pathToUse)}")` : "none");
            plate.style.setProperty("--mon-w", `${matched.logicalSize.width}px`);
            plate.style.setProperty("--mon-h", `${matched.logicalSize.height}px`);
          }
        }),
      ],
      [
        "widget://glass",
        on.glass((glassState) => {
          if (!active) return;
          setBoot((prev) =>
            prev
              ? {
                  ...prev,
                  appearance: glassState.appearance,
                  effectiveEngine: glassState.effectiveEngine,
                  liveBackdrop: glassState.liveBackdrop,
                }
              : prev,
          );
          pullLiveLuma();
        }),
      ],
      [
        "widget://config",
        on.widgetConfig((payload) => {
          if (!active) return;
          setLocations(payload.locations);
          setLocale(payload.language);
          setBoot((prev) =>
            prev
              ? { ...prev, instance: payload.instance, appearance: payload.appearance }
              : prev,
          );
        }),
      ],
      [
        "edit://mode",
        on.editMode((state) => {
          if (!active) return;
          setBoot((prev) => (prev ? { ...prev, editMode: state.on } : prev));
          if (!state.on) {
            setSelectedWidgetId(null);
            setDraggingWidgetId(null);
          }
        }),
      ],
      [
        "edit://selected",
        on.editSelected((state) => {
          if (!active) return;
          setSelectedWidgetId(state.id);
        }),
      ],
      [
        "edit://dragging",
        on.editDragging((state) => {
          if (!active) return;
          if (state.id === null && draggingIdRef.current !== null) {
            lastDragEndRef.current = Date.now();
            if (placementRef.current) {
              setPlacementState(placementRef.current);
            }
          }
          setDraggingWidgetId(state.id);
        }),
      ],
      [
        "widget://hover",
        on.widgetHover((state) => {
          if (!active) return;
          handleHoverEvent(state.inside);
        }),
      ],
      [
        "app://paused",
        on.paused((state) => {
          if (active) setPaused(state.paused);
        }),
      ],
      [
        "app://game-overlay",
        on.gameOverlay((payload) => {
          if (!active) return;
          setBoot((prev) => (prev ? { ...prev, gameOverlayActive: payload.active } : prev));
        }),
      ],
    ]);

    return () => {
      active = false;
      unlistenLiveLuma?.();
      disposeListeners();
    };
  }, [id, plateRef, scrimRef, handleHoverEvent, setBoot]);

  const isEditing = boot?.editMode ?? false;

  useEffect(() => {
    if (!isEditing || !id) return;

    let leftMouseDown = false;
    const handlePointerDown = (event: PointerEvent) => {
      if (event.button === 0) leftMouseDown = true;
    };
    const handlePointerUp = (event: PointerEvent) => {
      if (event.button === 0) leftMouseDown = false;
    };
    const handlePointerCancel = () => {
      leftMouseDown = false;
    };

    const handleKeyDown = (event: KeyboardEvent) => {
      const step = event.shiftKey ? 8 : 1;
      switch (event.key) {
        case "ArrowLeft":
          event.preventDefault();
          fireIpc(ipc.editNudge(id, -step, 0), `edit_nudge (${id})`);
          break;
        case "ArrowRight":
          event.preventDefault();
          fireIpc(ipc.editNudge(id, step, 0), `edit_nudge (${id})`);
          break;
        case "ArrowUp":
          event.preventDefault();
          fireIpc(ipc.editNudge(id, 0, -step), `edit_nudge (${id})`);
          break;
        case "ArrowDown":
          event.preventDefault();
          fireIpc(ipc.editNudge(id, 0, step), `edit_nudge (${id})`);
          break;
        case "Delete":
          event.preventDefault();
          fireIpc(ipc.widgetRemove(id), `widget_remove (${id})`);
          break;
        case "Escape":
          if (
            !leftMouseDown &&
            draggingIdRef.current === null &&
            Date.now() - lastDragEndRef.current > 250
          ) {
            event.preventDefault();
            fireIpc(ipc.editSet(false), "edit_set");
          }
          break;
      }
    };

    window.addEventListener("pointerdown", handlePointerDown);
    window.addEventListener("pointerup", handlePointerUp);
    window.addEventListener("pointercancel", handlePointerCancel);
    window.addEventListener("keydown", handleKeyDown);
    return () => {
      window.removeEventListener("pointerdown", handlePointerDown);
      window.removeEventListener("pointerup", handlePointerUp);
      window.removeEventListener("pointercancel", handlePointerCancel);
      window.removeEventListener("keydown", handleKeyDown);
    };
  }, [isEditing, id]);

  return {
    error,
    monitor,
    locations,
    paused,
    selectedWidgetId,
    draggingWidgetId,
    placementState,
    liveLuma,
  };
}
