import { useEffect, useState } from "react";

export const REPO_URL = "https://github.com/Oscar0912351/open-dock";
export const RELEASE_URL = `${REPO_URL}/releases/latest`;
const INSTALLER_NAME = "Open-Dock-Setup.exe";
export const DOWNLOAD_URL = `${RELEASE_URL}/download/${INSTALLER_NAME}`;

const formatSize = new Intl.NumberFormat("en", {
  style: "unit",
  unit: "megabyte",
  maximumFractionDigits: 1,
});

export function useLatestRelease(): string | null {
  const [label, setLabel] = useState<string | null>(null);

  useEffect(() => {
    const controller = new AbortController();

    async function load() {
      try {
        const res = await fetch(
          "https://api.github.com/repos/Oscar0912351/open-dock/releases/latest",
          { signal: controller.signal, headers: { Accept: "application/vnd.github+json" } },
        );
        if (!res.ok) return;
        const data = (await res.json()) as {
          tag_name?: unknown;
          assets?: { name?: unknown; size?: unknown }[];
        } | null;
        if (typeof data?.tag_name !== "string" || !Array.isArray(data.assets)) return;
        const version = /^v\d+\.\d+\.\d+(?=-b\d+$|$)/.exec(data.tag_name)?.[0];
        const size = data.assets.find((asset) => asset?.name === INSTALLER_NAME)?.size;
        if (!version || typeof size !== "number" || !Number.isFinite(size) || size <= 0) return;

        setLabel(`${version} \u00b7 ${formatSize.format(size / 1_000_000)}`);
      } catch {
        // Release metadata is optional; the stable installer link works without the API.
      }
    }

    void load();
    return () => controller.abort();
  }, []);

  return label;
}
