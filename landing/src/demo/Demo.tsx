// Værter for appens egne widgetkomponenter. Intet her tegner en widget selv.
import { useCallback, useLayoutEffect, useMemo, useRef, useState, type CSSProperties, type ReactNode } from "react";
import type { ClusterConfig, ThemeId, WidgetInstance, WidgetKind, WidgetSize } from "../../../src/shared/bindings";
import { ClusterShell } from "../../../src/widget/cluster/ClusterShell";
import { renderWidget, WIDGET_REGISTRY, type FreeWidgetKind } from "../../../src/widget/registry";
import { SceneContext, type DesktopScene } from "../../../src/widget/scene";
import { WidgetShell, type ClusterFrameInfo, type GlassPlacementInfo } from "../../../src/widget/WidgetShell";
import type { Wall } from "../scene/walls";
import { LOCATIONS } from "./data";

type Rgb = [number, number, number] | null;

/** Appens glas viser baggrunden sløret. Her måles, hvor widgetten står i forhold til billedet. */
function useGlass(wall: Wall) {
  const ref = useRef<HTMLDivElement>(null);
  const [glass, setGlass] = useState<GlassPlacementInfo | null>(null);

  useLayoutEffect(() => {
    const host = ref.current;
    const plate = host?.closest<HTMLElement>("[data-plate]");
    if (!host || !plate) return;
    const measure = () => {
      const box = plate.getBoundingClientRect();
      const own = host.getBoundingClientRect();
      const scale = Math.max(box.width / wall.width, box.height / wall.height);
      const width = wall.width * scale;
      const height = wall.height * scale;
      const next = {
        platePath: wall.src,
        monitorLogicalW: Math.round(width),
        monitorLogicalH: Math.round(height),
        wx: Math.round(own.left - box.left + (width - box.width) / 2),
        wy: Math.round(own.top - box.top + (height - box.height) * Number(plate.dataset.plate || 0.5)),
        luma: wall.luma,
      };
      setGlass((prev) => (prev && JSON.stringify(prev) === JSON.stringify(next) ? prev : next));
    };
    const observer = new ResizeObserver(measure);
    observer.observe(plate);
    observer.observe(host);
    measure();
    return () => observer.disconnect();
  }, [wall]);

  return [ref, glass] as const;
}

interface ShellProps {
  size: WidgetSize;
  kind: WidgetKind | "cluster";
  theme: ThemeId;
  wall: Wall;
  /** Pixels pr. widgetenhed; appen bruger 1 ved 100 % skalering. */
  u: number;
  ambient: Rgb;
  clusterFrame?: ClusterFrameInfo | null;
  children: ReactNode;
}

function Shell({ size, kind, theme, wall, u, ambient, clusterFrame = null, children }: ShellProps) {
  const [ref, glass] = useGlass(wall);
  return (
    <div ref={ref} className="demo" style={{ "--demo-u": `${u}px` } as CSSProperties}>
      <WidgetShell size={size} kind={kind} theme={theme} engine="wallpaper" glass={glass} paused={false}
        preview ambientColor={ambient} clusterFrame={clusterFrame}>
        {children}
      </WidgetShell>
    </div>
  );
}

const EXTRA_SETTINGS: Partial<Record<FreeWidgetKind, Record<string, unknown>>> = {
  clock: { extraZones: ["America/New_York", "Asia/Tokyo"] },
  note: { mode: "checklist", title: "Huskeliste" },
};

interface WidgetProps {
  kind: FreeWidgetKind;
  size: WidgetSize;
  theme: ThemeId;
  wall: Wall;
  u: number;
}

export function DemoWidget({ kind, size, theme, wall, u }: WidgetProps) {
  const [ambient, setAmbient] = useState<Rgb>(null);
  const settings = useMemo(() => ({ ...WIDGET_REGISTRY[kind].defaultSettings, ...EXTRA_SETTINGS[kind] }), [kind]);
  return (
    <Shell size={size} kind={kind} theme={theme} wall={wall} u={u} ambient={kind === "nowPlaying" ? ambient : null}>
      {renderWidget(kind, {
        id: `demo-${kind}`,
        size,
        theme,
        settings,
        editMode: false,
        preview: false,
        pausedApp: false,
        locations: LOCATIONS,
        onAmbientChange: setAmbient,
      })}
    </Shell>
  );
}

function instanceFor(id: string, cluster: ClusterConfig): WidgetInstance {
  return {
    id,
    kind: "cluster",
    size: "m",
    scale: 1,
    placement: { monitor: { name: "demo", rect: { x: 0, y: 0, width: 1920, height: 1080 } }, x: 0, y: 0 },
    layer: "desktop",
    clickThrough: false,
    revealOnHover: false,
    themeOverride: null,
    glassOverride: null,
    glassOverrideEngine: null,
    settings: {},
    cluster,
    createdAt: 0,
  };
}

function useClusterHost(id: string, cluster: ClusterConfig, scene: boolean, theme: ThemeId = "aurora") {
  const [frame, setFrame] = useState<ClusterFrameInfo | null>(null);
  const [ambient, setAmbient] = useState<Rgb>(null);
  const transitionEnd = useRef<(() => void) | null>(null);
  const register = useCallback((handler: (() => void) | null) => {
    transitionEnd.current = handler;
  }, []);
  const instance = useMemo(() => instanceFor(id, cluster), [id, cluster]);
  const shellFrame = useMemo(
    () => (frame ? { ...frame, onHeightTransitionEnd: () => transitionEnd.current?.() } : null),
    [frame],
  );
  const content = (
    <ClusterShell instance={instance} cluster={cluster} theme={theme} motion="full" editMode={false}
      desktopScene={scene} locations={LOCATIONS} onClusterFrameChange={setFrame} onAmbientChange={setAmbient}
      onAriaChange={noop} registerTransitionEnd={register} />
  );
  return { content, ambient, shellFrame };
}

const noop = () => {};

/** En dock på glas, præcis som appen tegner den oven på et billede. */
export function DemoDock({ id, cluster, wall, u }: { id: string; cluster: ClusterConfig; wall: Wall; u: number }) {
  const { content, ambient, shellFrame } = useClusterHost(id, cluster, false, wall.glass);
  return (
    <Shell size="m" kind="cluster" theme={wall.glass} wall={wall} u={u} ambient={ambient} clusterFrame={shellFrame}>
      {content}
    </Shell>
  );
}

/** Modulerne uden glas, direkte på baggrunden, som når skrivebordet er ryddet. */
export function DemoScene({ cluster, wall, u }: { cluster: ClusterConfig; wall: Wall; u: number }) {
  const { content } = useClusterHost("scene", cluster, true);
  const scene = useMemo<DesktopScene>(
    () => ({
      monitor: null,
      placement: { id: "scene", monitor: "demo", rect: { x: 0, y: 0, width: 1, height: 1 }, luma: wall.luma, detail: 0 },
      plan: null,
      scale: u,
      look: 0,
    }),
    [wall, u],
  );
  return (
    <div className="demo demo-scene">
      <SceneContext.Provider value={scene}>
        <WidgetShell size="m" kind="cluster" theme="aurora" engine="wallpaper" paused={false} preview scene={scene}>
          {content}
        </WidgetShell>
      </SceneContext.Provider>
    </div>
  );
}
