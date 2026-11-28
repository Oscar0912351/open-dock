import type { TimerItem } from "../../../shared/bindings";
import { sortTimers } from "./sortTimers";

export interface TimerSettings {
  sound: "chime" | "marimba" | "crystal";
  volume: number;
  notify: boolean;
}

export const defaultTimerSettings: TimerSettings = {
  sound: "chime",
  volume: 80,
  notify: true,
};

export function resolveTimerSettings(raw: Record<string, unknown> | undefined): TimerSettings {
  if (!raw) return defaultTimerSettings;
  return {
    sound:
      raw.sound === "marimba" || raw.sound === "crystal" || raw.sound === "chime"
        ? raw.sound
        : "chime",
    volume: typeof raw.volume === "number" ? Math.min(100, Math.max(0, raw.volume)) : 80,
    notify: raw.notify === undefined ? true : Boolean(raw.notify),
  };
}

export function computeTimerExpandedHeight(
  items: readonly TimerItem[],
  isEditing: boolean,
): number {
  const pad = 16;
  const input = 22 + (isEditing ? 14 : 0);
  const gap = 6;
  if (items.length === 0) {
    return Math.max(84, pad + input + gap + 22);
  }
  const sorted = sortTimers(items);
  const shown = sorted.slice(0, 3);
  let bodyH = shown.reduce((sum, item) => sum + (item.status === "finished" ? 40 : 26), 0);
  bodyH += (shown.length - 1) * gap;
  if (items.length > 3) bodyH += gap + 12;
  return Math.max(84, pad + input + gap + bodyH);
}
