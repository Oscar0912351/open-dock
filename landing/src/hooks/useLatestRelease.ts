import { useEffect, useState } from "react";

export const REPO_URL = "https://github.com/Oscar0912351/open-dock";

export interface ReleaseInfo {
  version: string;
  downloadUrl: string;
  releaseUrl: string;
  assetSizeLabel: string | null;
  live: boolean;
}

const FALLBACK: ReleaseInfo = {
  version: "0.1.0",
  downloadUrl:
    "https://github.com/Oscar0912351/open-dock/releases/latest/download/Open-Dock-Setup.exe",
  releaseUrl: "https://github.com/Oscar0912351/open-dock/releases/latest",
  assetSizeLabel: null,
  live: false,
};

interface GitHubAsset {
  name: string;
  size: number;
  browser_download_url: string;
}

interface GitHubRelease {
  tag_name: string;
  html_url: string;
  assets: GitHubAsset[];
}

function formatSize(bytes: number): string {
  const mb = bytes / (1024 * 1024);
  return `${mb.toFixed(1)} MB`;
}

export function useLatestRelease(): ReleaseInfo {
  const [release, setRelease] = useState<ReleaseInfo>(FALLBACK);

  useEffect(() => {
    const controller = new AbortController();

    async function load() {
      try {
        const res = await fetch(
          "https://api.github.com/repos/Oscar0912351/open-dock/releases/latest",
          { signal: controller.signal, headers: { Accept: "application/vnd.github+json" } },
        );
        if (!res.ok) return;
        const data = (await res.json()) as GitHubRelease;
        const installer =
          data.assets.find((a) => a.name.endsWith(".exe")) ?? data.assets[0] ?? null;
        setRelease({
          version: data.tag_name.replace(/^v/, "").replace(/-b\d+$/, "") || FALLBACK.version,
          downloadUrl: installer?.browser_download_url ?? FALLBACK.downloadUrl,
          releaseUrl: data.html_url || FALLBACK.releaseUrl,
          assetSizeLabel: installer ? formatSize(installer.size) : null,
          live: true,
        });
      } catch {
        // Network or rate-limit failure: keep the honest fallback.
      }
    }

    void load();
    return () => controller.abort();
  }, []);

  return release;
}
