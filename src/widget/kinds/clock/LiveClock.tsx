import type { ThemeId } from "../../../shared/bindings";
import { Clock } from "./Clock";
import { resolveClockSettings, type ClockSize } from "./settings";
import { useClock } from "./useClock";

export function LiveClock({
  settings,
  size,
  theme,
}: {
  settings: Record<string, unknown>;
  size: ClockSize;
  theme: ThemeId;
}) {
  const resolved = resolveClockSettings(settings);
  const now = useClock(resolved.showSeconds);
  return <Clock now={now} settings={resolved} size={size} theme={theme} />;
}
