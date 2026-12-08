import type {
  MonitorWallpaper,
  WallpaperEngineSettings,
  WallpaperEngineStatus,
  WallpaperFit,
  WallpaperResolution,
  WindowsQualityStatus,
} from "../../../shared/bindings";
import { t } from "../../../shared/i18n";
import { ipc } from "../../../shared/ipc";
import { Card, SettingRow } from "../../components/Card";
import { Drawer } from "../../components/Drawer";
import { Segmented } from "../../components/Segmented";
import { Switch } from "../../components/Switch";
import { runIpc } from "../../runIpc";

const FPS_OPTIONS = [
  { value: "24", label: "24 FPS" },
  { value: "30", label: "30 FPS" },
  { value: "60", label: "60 FPS" },
] as const;

interface WallpaperSettingsDrawerProps {
  open: boolean;
  onClose: () => void;
  engine: WallpaperEngineSettings;
  engineStatus: WallpaperEngineStatus;
  statusText: string;
  winQuality: WindowsQualityStatus | null;
  onToggleWindowsQuality: (enabled: boolean) => void;
  showScalingControl: boolean;
  activeAssignment: MonitorWallpaper | null;
  scalingOptions: ReadonlyArray<{ value: WallpaperFit; label: string }>;
  effectiveTarget: string;
  targetMonitorLabel?: string;
}

export function WallpaperSettingsDrawer({
  open,
  onClose,
  engine,
  engineStatus,
  statusText,
  winQuality,
  onToggleWindowsQuality,
  showScalingControl,
  activeAssignment,
  scalingOptions,
  effectiveTarget,
  targetMonitorLabel,
}: WallpaperSettingsDrawerProps) {
  const showEngineStatus = engineStatus.runState !== "idle";
  const statusTone =
    engineStatus.runState === "running"
      ? "is-ok"
      : engineStatus.runState === "error"
        ? "is-error"
        : "is-warn";

  return (
    <Drawer open={open} title={t("wallpapers.sections.engine")} onClose={onClose}>
      <section className="cc-wp-drawer-section">
        <span className="cc-section-label">{t("wallpapers.sections.display")}</span>
        <Card compact className="cc-wp-drawer-card">
          {showScalingControl && activeAssignment && (
            <SettingRow
              title={t("wallpapers.controls.fit")}
              meta={targetMonitorLabel}
              stacked
            >
              <Segmented<WallpaperFit>
                fullWidth
                value={activeAssignment.fit}
                ariaLabel={t("wallpapers.controls.fit")}
                options={scalingOptions}
                onChange={(fit) =>
                  runIpc(
                    ipc.wallpaperUpdateAssignment(effectiveTarget, { fit }),
                    `wallpaper_update_assignment (${effectiveTarget})`,
                  )
                }
              />
            </SettingRow>
          )}
          <SettingRow
            title={t("wallpapers.settings.syncGlass")}
            help={t("wallpapers.settings.syncGlassHelp")}
          >
            <Switch
              checked={engine.syncGlassPlates}
              ariaLabel={t("wallpapers.settings.syncGlass")}
              onChange={(syncGlassPlates) =>
                runIpc(ipc.wallpaperEnginePatch({ syncGlassPlates }), "wallpaper_engine_patch")
              }
            />
          </SettingRow>
          <SettingRow
            title={t("wallpapers.settings.windowsQuality")}
            help={t("wallpapers.settings.windowsQualityHelp")}
          >
            <Switch
              checked={winQuality?.losslessEnabled ?? false}
              disabled={!winQuality}
              ariaLabel={t("wallpapers.settings.windowsQuality")}
              onChange={onToggleWindowsQuality}
            />
          </SettingRow>
        </Card>
      </section>

      <section className="cc-wp-drawer-section">
        <div className="cc-section-head">
          <span className="cc-section-label">{t("wallpapers.sections.animation")}</span>
          {showEngineStatus && (
            <span className={`cc-wp-engine-status ${statusTone}`}>
              <span className="cc-wp-engine-dot" aria-hidden="true" />
              <span className="trunc">{statusText}</span>
            </span>
          )}
        </div>

        {engineStatus.lastError && (
          <div className="cc-inline-error" role="alert">
            {engineStatus.lastError}
          </div>
        )}

        <Card compact className="cc-wp-drawer-card">
          <SettingRow title={t("wallpapers.settings.fpsCap")}>
            <Segmented<string>
              value={String(engine.fpsCap)}
              ariaLabel={t("wallpapers.settings.fpsCap")}
              options={FPS_OPTIONS}
              onChange={(val) =>
                runIpc(ipc.wallpaperEnginePatch({ fpsCap: Number(val) }), "wallpaper_engine_patch")
              }
            />
          </SettingRow>
          <SettingRow title={t("wallpapers.settings.resolution")}>
            <Segmented<WallpaperResolution>
              value={engine.resolution}
              ariaLabel={t("wallpapers.settings.resolution")}
              options={[
                { value: "native", label: t("wallpapers.settings.resolutionNative") },
                { value: "balanced", label: t("wallpapers.settings.resolutionBalanced") },
              ]}
              onChange={(resolution) =>
                runIpc(ipc.wallpaperEnginePatch({ resolution }), "wallpaper_engine_patch")
              }
            />
          </SettingRow>
        </Card>
      </section>

      <section className="cc-wp-drawer-section">
        <span className="cc-section-label">{t("wallpapers.sections.autoPause")}</span>
        <Card compact className="cc-wp-drawer-card">
          <SettingRow title={t("wallpapers.settings.pauseCovered")}>
            <Switch
              checked={engine.pauseWhenCovered}
              ariaLabel={t("wallpapers.settings.pauseCovered")}
              onChange={(pauseWhenCovered) =>
                runIpc(ipc.wallpaperEnginePatch({ pauseWhenCovered }), "wallpaper_engine_patch")
              }
            />
          </SettingRow>
          <SettingRow title={t("wallpapers.settings.pauseFullscreen")}>
            <Switch
              checked={engine.pauseOnFullscreen}
              ariaLabel={t("wallpapers.settings.pauseFullscreen")}
              onChange={(pauseOnFullscreen) =>
                runIpc(ipc.wallpaperEnginePatch({ pauseOnFullscreen }), "wallpaper_engine_patch")
              }
            />
          </SettingRow>
          <SettingRow title={t("wallpapers.settings.pauseBattery")}>
            <Switch
              checked={engine.pauseOnBattery}
              ariaLabel={t("wallpapers.settings.pauseBattery")}
              onChange={(pauseOnBattery) =>
                runIpc(ipc.wallpaperEnginePatch({ pauseOnBattery }), "wallpaper_engine_patch")
              }
            />
          </SettingRow>
        </Card>
      </section>
    </Drawer>
  );
}
