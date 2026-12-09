import type { ClusterModuleRenderProps } from "../../cluster/clusterModuleShared";
import { DepthInk } from "../../DepthInk";
import { memo, useState, type MouseEvent } from "react";
import type { ClusterModule } from "../../../shared/bindings";
import type { SystemCaps } from "../../../shared/bindings";
import type { SystemSample } from "../../../shared/bindings";
import type { ThemeId } from "../../../shared/bindings";
import { formatBytes, formatFrequencyGhz, formatTemperature } from "../../../shared/format";
import { t, useLocale } from "../../../shared/i18n";
import { Sparkline } from "./Sparkline";
import { resolveSystemSettings } from "./settings";
import { shouldIgnoreExpand, viewTransitionStyle, HintBadge } from "../../cluster/clusterModuleShared";

type SysGraphKey = "cpu" | "mem" | "gpu";

function graphPct(s: SystemSample, key: SysGraphKey): number | null {
  if (key === "cpu") return Math.min(100, Math.max(0, s.cpu.usage));
  if (key === "mem") {
    if (s.mem.totalBytes <= 0) return null;
    return Math.min(100, Math.max(0, (s.mem.usedBytes / s.mem.totalBytes) * 100));
  }
  const usage = s.gpu?.usage;
  return usage === null || usage === undefined ? null : Math.min(100, Math.max(0, usage));
}

const SystemClusterMod = memo(function SystemClusterMod({
  mod,
  mode,
  theme,
  sample,
  history,
  caps,
  preview,
  onToggleExpand,
}: {
  mod: ClusterModule;
  mode: "compact" | "expanded";
  theme: ThemeId;
  sample: SystemSample | null;
  history: SystemSample[];
  caps: SystemCaps | null;
  preview?: boolean;
  onToggleExpand: (id: string) => void;
}) {
  useLocale();
  const [graphMetric, setGraphMetric] = useState<SysGraphKey>("cpu");
  const onClick = (e: MouseEvent<HTMLDivElement>) => {
    if (shouldIgnoreExpand(e)) return;
    const hit = (e.target as HTMLElement | null)?.closest("[data-sys-metric]");
    const pick = hit instanceof HTMLElement ? hit.dataset.sysMetric : undefined;
    if (pick === "cpu" || pick === "mem" || pick === "gpu") setGraphMetric(pick);
    onToggleExpand(mod.id);
  };
  const settings = resolveSystemSettings(mod.settings);
  const cpuPct = sample ? Math.round(sample.cpu.usage) : 0;
  const memPct = sample && sample.mem.totalBytes > 0
    ? Math.round((sample.mem.usedBytes / sample.mem.totalBytes) * 100)
    : 0;
  const gpuSupported = caps?.gpu ?? Boolean(sample?.gpu);
  const gpuPct = sample?.gpu?.usage !== null && sample?.gpu?.usage !== undefined
    ? Math.round(sample.gpu.usage)
    : null;

  const [barSmooth, setBarSmooth] = useState<{
    cpu: number;
    mem: number;
    gpu: number;
    smoothCpu: boolean;
    smoothMem: boolean;
    smoothGpu: boolean;
  }>({ cpu: cpuPct, mem: memPct, gpu: gpuPct ?? 0, smoothCpu: false, smoothMem: false, smoothGpu: false });

  const gpuNum = gpuPct ?? 0;
  if (barSmooth.cpu !== cpuPct || barSmooth.mem !== memPct || barSmooth.gpu !== gpuNum) {
    setBarSmooth({
      cpu: cpuPct,
      mem: memPct,
      gpu: gpuNum,
      smoothCpu: Math.abs(cpuPct - barSmooth.cpu) >= 3,
      smoothMem: Math.abs(memPct - barSmooth.mem) >= 3,
      smoothGpu: Math.abs(gpuNum - barSmooth.gpu) >= 3,
    });
  }

  const barClass = (pct: number, smooth: boolean) => {
    const tone = pct >= 95 ? "is-crit" : pct >= 85 ? "is-warn" : "";
    return [tone, smooth ? "is-smooth" : ""].filter(Boolean).join(" ");
  };

  if (mode === "expanded") {
    const metricLabels: Record<SysGraphKey, string> = {
      cpu: t("system.cpu"),
      mem: t("system.mem"),
      gpu: t("system.gpu"),
    };
    const currentPct = graphMetric === "cpu" ? cpuPct : graphMetric === "mem" ? memPct : gpuPct;
    const measurable = graphMetric !== "gpu" || (gpuSupported && gpuPct !== null);
    const pts = history
      .slice(-60)
      .map((s) => graphPct(s, graphMetric))
      .filter((v): v is number => v !== null);

    const freqText = sample?.cpu.freqMhz ? formatFrequencyGhz(sample.cpu.freqMhz) : "";
    const cpuTempText =
      settings.showTemps && sample?.cpu.tempC !== null && sample?.cpu.tempC !== undefined
        ? `${t("system.cpu")} ${formatTemperature(sample.cpu.tempC)}`
        : "";
    const gpuTempText =
      settings.showTemps && sample?.gpu?.tempC !== null && sample?.gpu?.tempC !== undefined
        ? `${t("system.gpu")} ${formatTemperature(sample.gpu.tempC)}`
        : "";

    let rightMeta = "";
    if (graphMetric === "cpu") {
      rightMeta = [freqText, cpuTempText, gpuTempText].filter(Boolean).join(" · ");
    } else if (graphMetric === "mem") {
      rightMeta = sample
        ? `${formatBytes(sample.mem.usedBytes).replace(/\u202F?(B|kB|MB|GB|TB)$/, "")} / ${formatBytes(sample.mem.totalBytes)}`
        : "";
    } else if (!measurable) {
      rightMeta = t("system.unsupported");
    } else if (settings.showTemps && sample?.gpu?.tempC !== null && sample?.gpu?.tempC !== undefined) {
      rightMeta = formatTemperature(sample.gpu.tempC);
    }

    const chipKeys = (["cpu", "mem", "gpu"] as SysGraphKey[]).filter((k) => k !== graphMetric);
    const chipText = (key: SysGraphKey): string => {
      const pct = key === "cpu" ? cpuPct : key === "mem" ? memPct : gpuPct;
      const val = sample && pct !== null ? `${pct} %` : t("state.dash");
      return `${metricLabels[key]} ${val}`;
    };

    return (
      <div
        className="c-mod is-exp c-mod-sys-exp"
        style={viewTransitionStyle(mod.id, preview)}
        onClick={onClick}
      >
        <div className="row between g8">
          <span className="label">{metricLabels[graphMetric]}</span>
          <span className="micro trunc">{rightMeta}</span>
        </div>
        <div className="row between" style={{ alignItems: "flex-end", marginTop: "calc(2 * var(--u))" }}>
          <span className="display-s" style={{ fontSize: "calc(24 * var(--u))" }}>
            {sample && measurable && currentPct !== null ? (
              <DepthInk>{currentPct}<span className="unit">%</span></DepthInk>
            ) : (
              <DepthInk>{t("state.dash")}</DepthInk>
            )}
          </span>
          <span className="c-sys-chips">
            {chipKeys.map((key) => (
              <button
                key={key}
                type="button"
                className="c-sys-chip"
                aria-label={t("system.showGraph", { metric: metricLabels[key] })}
                onClick={() => setGraphMetric(key)}
              >
                {chipText(key)}
              </button>
            ))}
          </span>
        </div>
        {pts.length > 0 && measurable && (
          <div className="c-spark" style={{ marginTop: "calc(4 * var(--u))" }}>
            <Sparkline
              values={pts.length >= 2 ? pts : [currentPct ?? 0, currentPct ?? 0]}
              width={200}
              height={36}
              theme={theme}
            />
          </div>
        )}
      </div>
    );
  }

  return (
    <div
      className="c-mod c-mod-sys-cmp"
      style={viewTransitionStyle(mod.id, preview)}
      onClick={onClick}
    >
      <div className="row between g8">
        <div className="c-sys-stat" data-sys-metric="cpu">
          <span className="micro">
            CPU <b style={{ color: "var(--ink-1)" }}>{sample ? `${cpuPct}%` : "—"}</b>
          </span>
          <div className="c-mini-bar">
            <i className={barClass(cpuPct, barSmooth.smoothCpu)} style={{ transform: `scaleX(${Math.min(1, cpuPct / 100)})` }} />
          </div>
        </div>
        <div className="c-sys-stat" data-sys-metric="mem">
          <span className="micro">
            RAM <b style={{ color: "var(--ink-1)" }}>{sample ? `${memPct}%` : "—"}</b>
          </span>
          <div className="c-mini-bar">
            <i className={barClass(memPct, barSmooth.smoothMem)} style={{ transform: `scaleX(${Math.min(1, memPct / 100)})` }} />
          </div>
        </div>
        <div className="c-sys-stat" data-sys-metric="gpu">
          <span className="micro">
            GPU{" "}
            <b style={{ color: "var(--ink-1)" }}>
              {gpuSupported && gpuPct !== null ? `${gpuPct}%` : t("state.dash")}
            </b>
          </span>
          <div className="c-mini-bar">
            <i
              className={gpuPct !== null ? barClass(gpuPct, barSmooth.smoothGpu) : ""}
              style={{ transform: `scaleX(${gpuPct !== null ? Math.min(1, gpuPct / 100) : 0})` }}
            />
          </div>
        </div>
        <HintBadge label={t("cluster.graph")} />
      </div>
    </div>
  );
});

export function SystemClusterModule({ mod, mode, shared, onToggleExpand }: ClusterModuleRenderProps) {
  return (
    <SystemClusterMod
      mod={mod}
      mode={mode}
      theme={shared.theme}
      sample={shared.system.data}
      history={shared.systemHistory}
      caps={shared.systemCaps}
      preview={shared.preview}
      onToggleExpand={onToggleExpand}
    />
  );
}
