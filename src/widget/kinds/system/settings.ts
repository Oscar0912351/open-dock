export type SystemMetric = "cpu" | "mem" | "gpu" | "vram" | "net" | "disk";

export interface SystemSettings {
  metrics: SystemMetric[];
  primary: SystemMetric;
  showTemps: boolean;
  unitsBits: boolean;
}

export const defaultSystemSettings: SystemSettings = {
  metrics: ["cpu", "mem", "gpu"],
  primary: "cpu",
  showTemps: true,
  unitsBits: false,
};

export const VALID_METRICS: readonly SystemMetric[] = ["cpu", "mem", "gpu", "vram", "net", "disk"];

export function resolveSystemSettings(raw: Record<string, unknown> | undefined): SystemSettings {
  if (!raw) return defaultSystemSettings;
  const metrics = Array.isArray(raw.metrics)
    ? raw.metrics.filter(
        (item): item is SystemMetric =>
          typeof item === "string" && (VALID_METRICS as readonly string[]).includes(item),
      )
    : [];
  const primary =
    typeof raw.primary === "string" && (VALID_METRICS as readonly string[]).includes(raw.primary)
      ? (raw.primary as SystemMetric)
      : defaultSystemSettings.primary;
  return {
    metrics: metrics.length > 0 ? metrics : defaultSystemSettings.metrics,
    primary,
    showTemps: raw.showTemps === undefined ? true : Boolean(raw.showTemps),
    unitsBits: Boolean(raw.unitsBits),
  };
}
