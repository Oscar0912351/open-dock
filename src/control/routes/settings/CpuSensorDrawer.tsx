import { t } from "../../../shared/i18n";
import { Button } from "../../components/Button";
import { Drawer } from "../../components/Drawer";
import { StatusPill } from "./ConnectionRow";
import type { useCpuSensor } from "./hooks";

export function CpuSensorDrawer({
  open,
  onClose,
  sensor,
}: {
  open: boolean;
  onClose: () => void;
  sensor: ReturnType<typeof useCpuSensor>;
}) {
  return (
    <Drawer
      open={open}
      title={t("settings.cpuSensor")}
      subtitle={t("settings.cpuSensorDrawerSubtitle")}
      onClose={onClose}
    >
      <div className="cc-drawer-panel">
        <div className="cc-drawer-status-row">
          <span className="cc-drawer-status-label">{t("settings.statusLabel")}</span>
          <StatusPill tone={sensor.tone} label={sensor.statusLabel} />
        </div>
        {sensor.detailHelp && <p className="cc-drawer-note">{sensor.detailHelp}</p>}

        {!sensor.isUnsupported && (
          <div className="cc-drawer-actions">
            {sensor.needsInstallOrRepair && (
              <Button
                variant={sensor.isInstalled ? "secondary" : "primary"}
                disabled={sensor.busy !== null || sensor.status === null}
                onClick={() => void sensor.install()}
              >
                {sensor.primaryActionLabel}
              </Button>
            )}
            {sensor.isInstalled && (
              <Button
                variant="secondary"
                disabled={sensor.busy !== null}
                onClick={() => void sensor.uninstall()}
              >
                {sensor.busy === "uninstall"
                  ? t("settings.cpuSensorUninstalling")
                  : t("settings.cpuSensorUninstall")}
              </Button>
            )}
          </div>
        )}
      </div>

      {sensor.error && (
        <div className="cc-inline-error" role="alert">
          {sensor.error}
        </div>
      )}
    </Drawer>
  );
}
