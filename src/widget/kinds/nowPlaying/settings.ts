export interface NowPlayingSettings {
  preferredSource: string;
  ambient: boolean;
  showProgress: boolean;
  hideWhenIdle: boolean;
}

export const defaultNowPlayingSettings: NowPlayingSettings = {
  preferredSource: "auto",
  ambient: true,
  showProgress: true,
  hideWhenIdle: false,
};

export function resolveNowPlayingSettings(
  raw: Record<string, unknown> | undefined,
): NowPlayingSettings {
  if (!raw) return defaultNowPlayingSettings;
  return {
    preferredSource:
      typeof raw.preferredSource === "string" && raw.preferredSource.trim()
        ? raw.preferredSource
        : "auto",
    ambient: raw.ambient === undefined ? true : Boolean(raw.ambient),
    showProgress: raw.showProgress === undefined ? true : Boolean(raw.showProgress),
    hideWhenIdle: Boolean(raw.hideWhenIdle),
  };
}
