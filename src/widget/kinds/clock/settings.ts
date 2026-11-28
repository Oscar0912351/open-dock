export type ClockSize = "pill" | "s" | "m";

export interface ClockSettings {
  style: "digital" | "analog";
  showSeconds: boolean;
  showDate: boolean;
  timezone: string | null;
  label: string;
  extraZones: string[];
}

export const defaultClockSettings: ClockSettings = {
  style: "digital",
  showSeconds: false,
  showDate: true,
  timezone: null,
  label: "",
  extraZones: [],
};

export function resolveClockSettings(raw: Record<string, unknown> | undefined): ClockSettings {
  if (!raw) return defaultClockSettings;
  return {
    style: raw.style === "analog" ? "analog" : "digital",
    showSeconds: Boolean(raw.showSeconds),
    showDate: raw.showDate === undefined ? true : Boolean(raw.showDate),
    timezone: typeof raw.timezone === "string" ? raw.timezone : null,
    label: typeof raw.label === "string" ? raw.label : "",
    extraZones: Array.isArray(raw.extraZones)
      ? raw.extraZones.filter((item): item is string => typeof item === "string")
      : [],
  };
}
