// Vært for appens egne widgetkomponenter. Intet her tegner en widget selv.
import { useMemo, useState, type CSSProperties } from "react";
import type { WidgetSize } from "../../../src/shared/bindings";
import { renderWidget, WIDGET_REGISTRY, type FreeWidgetKind } from "../../../src/widget/registry";
import { WidgetShell } from "../../../src/widget/WidgetShell";
import { LOCATIONS } from "./data";

const EXTRA_SETTINGS: Partial<Record<FreeWidgetKind, Record<string, unknown>>> = {
  clock: { extraZones: ["America/New_York", "Asia/Tokyo"] },
  note: { mode: "checklist", title: "Huskeliste" },
};

/** `u` er pixels pr. widgetenhed; appen bruger 1 ved 100 % skalering. */
export function DemoWidget({ kind, size, u }: { kind: FreeWidgetKind; size: WidgetSize; u: number }) {
  const [ambient, setAmbient] = useState<[number, number, number] | null>(null);
  const settings = useMemo(() => ({ ...WIDGET_REGISTRY[kind].defaultSettings, ...EXTRA_SETTINGS[kind] }), [kind]);
  return (
    <div className="demo" style={{ "--demo-u": `${u}px` } as CSSProperties}>
      <WidgetShell size={size} kind={kind} theme="aurora" engine="wallpaper" paused={false} preview
        ambientColor={kind === "nowPlaying" ? ambient : null}>
        {renderWidget(kind, {
          id: `demo-${kind}`,
          size,
          theme: "aurora",
          settings,
          editMode: false,
          preview: false,
          pausedApp: false,
          locations: LOCATIONS,
          onAmbientChange: setAmbient,
        })}
      </WidgetShell>
    </div>
  );
}
