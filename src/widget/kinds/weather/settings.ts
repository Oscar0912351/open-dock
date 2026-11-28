export interface WeatherSettings {
  locationId: string | null;
  unit: "c" | "f";
  chart: "hourly" | "daily";
}

export const defaultWeatherSettings: WeatherSettings = {
  locationId: null,
  unit: "c",
  chart: "hourly",
};

export function resolveWeatherSettings(raw: Record<string, unknown> | undefined): WeatherSettings {
  if (!raw) return defaultWeatherSettings;
  return {
    locationId:
      typeof raw.locationId === "string" && raw.locationId.trim() ? raw.locationId.trim() : null,
    unit: raw.unit === "f" ? "f" : "c",
    chart: raw.chart === "daily" ? "daily" : "hourly",
  };
}
