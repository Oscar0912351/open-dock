import {
  ArrowCounterClockwise,
  Check,
  Copy,
  FolderOpen,
  Headset,
  Moon,
  Robot,
  SignOut,
  Sun,
  Thermometer,
} from "@phosphor-icons/react";
import { useState } from "react";
import type { ControlTheme, Language, Layer } from "../../shared/bindings";
import { formatBytes } from "../../shared/format";
import { t } from "../../shared/i18n";
import { ipc } from "../../shared/ipc";
import { errorMessage, reportFailure } from "../../shared/logging";
import { Button } from "../components/Button";
import { Card, SettingRow } from "../components/Card";
import { ConfirmDialog, Drawer } from "../components/Drawer";
import { LogViewer } from "../components/LogViewer";
import { Segmented } from "../components/Segmented";
import { Switch } from "../components/Switch";
import { runIpc } from "../runIpc";
import { useControlStore } from "../store";
import { formatBuildDate } from "../updateBuild";
import { AgentsDrawer } from "./settings/AgentsDrawer";
import { buildBugReport } from "./settings/bugReport";
import { ConnectionRow } from "./settings/ConnectionRow";
import { CpuSensorDrawer } from "./settings/CpuSensorDrawer";
import { DiscordDrawer } from "./settings/DiscordDrawer";
import {
  useAgentSources,
  useAppStats,
  useCpuSensor,
  useDiscordRpc,
  useUpdateStatus,
} from "./settings/hooks";
import { UpdateAction, UpdateBanner } from "./settings/UpdateBanner";

type SettingsDrawer = "discord" | "sensor" | "agents" | "logs" | null;

const EMPTY_WIDGETS: never[] = [];
const CPU_FMT = new Intl.NumberFormat("da-DK", {
  minimumFractionDigits: 1,
  maximumFractionDigits: 1,
});

export function Settings() {
  useControlStore((s) => s.locale);
  const general = useControlStore((s) => s.config?.general);
  const widgets = useControlStore((s) => s.config?.widgets ?? EMPTY_WIDGETS);
  const appVersion = useControlStore((s) => s.appVersion);

  const sensor = useCpuSensor();
  const discord = useDiscordRpc();
  const agentSources = useAgentSources();
  const update = useUpdateStatus();
  const appStats = useAppStats();

  const [openDrawer, setOpenDrawer] = useState<SettingsDrawer>(null);
  const [resetConfirmOpen, setResetConfirmOpen] = useState(false);
  const [prevScopeRejected, setPrevScopeRejected] = useState(false);
  const [reportState, setReportState] = useState<"idle" | "copying" | "copied">("idle");
  const [reportError, setReportError] = useState<string | null>(null);

  if (discord.scopeRejected !== prevScopeRejected) {
    setPrevScopeRejected(discord.scopeRejected);
    if (discord.scopeRejected) setOpenDrawer("discord");
  }

  if (!general) return null;

  const widgetLayer: Layer | null = widgets.at(0)?.layer ?? null;
  const layersMixed = widgets.some((w) => w.layer !== widgetLayer);

  const handleCopyReport = async () => {
    if (reportState === "copying") return;
    setReportState("copying");
    setReportError(null);
    try {
      const text = await buildBugReport(appVersion);
      await navigator.clipboard.writeText(text);
      setReportState("copied");
      window.setTimeout(() => setReportState("idle"), 2000);
    } catch (err) {
      reportFailure("copy_bug_report", err);
      setReportError(errorMessage(err));
      setReportState("idle");
    }
  };

  const discordMeta = discord.busy === "connect"
    ? t("discord.rpcConnectingShort")
    : discord.connected
      ? discord.displayName
      : discord.statusLabel;

  function agentStatusLabel(enabled: boolean) {
    if (!enabled) return t("agents.summaryDisabled");
    if (agentSources.error) return t("agents.summaryError");
    if (!agentSources.sources) return t("settings.statusChecking");
    if (!agentSources.foundCount) return t("agents.summaryEmpty");
    return t("agents.summaryFound", { n: agentSources.foundCount });
  }

  return (
    <div className="cc-route cc-settings">
      <h1 className="cc-page-title">{t("settings.title")}</h1>
      <UpdateBanner update={update} />

      <section className="cc-settings-group">
        <h2>{t("settings.general")}</h2>
        <Card compact>
          <SettingRow title={t("settings.uiTheme")} help={t("settings.uiThemeHelp")}>
            <Segmented<ControlTheme>
              fullWidth
              value={general.controlTheme}
              ariaLabel={t("settings.uiTheme")}
              options={[
                { value: "dark", label: t("settings.uiThemeDark"), icon: <Moon size={14} aria-hidden /> },
                { value: "light", label: t("settings.uiThemeLight"), icon: <Sun size={14} aria-hidden /> },
              ]}
              onChange={(controlTheme) => runIpc(ipc.generalPatch({ controlTheme }), "general_patch")}
            />
          </SettingRow>

          <SettingRow title={t("settings.language")}>
            <Segmented<Language>
              fullWidth
              value={general.language}
              ariaLabel={t("settings.language")}
              options={[
                { value: "da", label: t("settings.danish") },
                { value: "en", label: t("settings.english") },
              ]}
              onChange={(language) => runIpc(ipc.generalPatch({ language }), "general_patch")}
            />
          </SettingRow>

          <SettingRow title={t("settings.autostart")} help={t("settings.autostartHelp")}>
            <Switch
              checked={general.autostart}
              ariaLabel={t("settings.autostart")}
              onChange={(autostart) => runIpc(ipc.generalPatch({ autostart }), "general_patch")}
            />
          </SettingRow>
        </Card>
      </section>

      <section className="cc-settings-group">
        <h2>{t("settings.widgets")}</h2>
        <Card compact>
          {widgetLayer !== null && (
            <SettingRow
              title={t("settings.widgetLayer")}
              help={layersMixed ? t("settings.widgetLayerMixed") : t("settings.widgetLayerHelp")}
            >
              <Segmented<Layer>
                value={layersMixed ? null : widgetLayer}
                ariaLabel={t("settings.widgetLayer")}
                fullWidth
                options={[
                  { value: "desktop", label: t("settings.behindWindows") },
                  { value: "top", label: t("layer.top") },
                ]}
                onChange={(layer) => {
                  for (const w of widgets) {
                    if (w.layer !== layer) {
                      runIpc(ipc.widgetUpdate(w.id, { layer }), `widget_update (${w.id})`);
                    }
                  }
                }}
              />
            </SettingRow>
          )}
          <SettingRow
            title={t("settings.includeInCapture")}
            help={t("settings.includeInCaptureHelp")}
          >
            <Switch
              checked={general.includeInCapture}
              ariaLabel={t("settings.includeInCapture")}
              onChange={(includeInCapture) =>
                runIpc(ipc.generalPatch({ includeInCapture }), "general_patch")
              }
            />
          </SettingRow>
        </Card>
      </section>

      <section className="cc-settings-group">
        <h2>{t("settings.sources")}</h2>
        <Card compact>
          <ConnectionRow
            icon={<Headset size={18} />}
            title={t("discord.rpcTitle")}
            help={t("discord.rowSummary")}
            meta={discordMeta}
            tone={discord.tone}
            onClick={() => setOpenDrawer("discord")}
          />
          <ConnectionRow
            icon={<Thermometer size={18} />}
            title={t("settings.cpuSensor")}
            help={t("settings.cpuSensorDrawerSubtitle")}
            meta={sensor.statusLabel}
            tone={sensor.tone}
            onClick={() => setOpenDrawer("sensor")}
          />
          <ConnectionRow
            icon={<Robot size={18} />}
            title={t("agents.drawerTitle")}
            help={t("agents.drawerSubtitle")}
            meta={agentStatusLabel(general.agentsEnabled)}
            tone={general.agentsEnabled && agentSources.error ? "warn" : undefined}
            onClick={() => setOpenDrawer("agents")}
          />
        </Card>
      </section>

      <section className="cc-settings-group">
        <h2>{t("settings.support")}</h2>
        <Card compact>
          <SettingRow title={t("logs.title")} help={t("logs.help")}>
            <Button onClick={() => setOpenDrawer("logs")} aria-haspopup="dialog">
              {t("settings.viewLog")}
            </Button>
          </SettingRow>
          <SettingRow title={t("settings.supportTitle")} help={t("settings.reportHelp")}>
            <Button
              disabled={reportState === "copying"}
              aria-live="polite"
              onClick={() => void handleCopyReport()}
            >
              {reportState === "copied" ? (
                <Check size={14} weight="bold" aria-hidden="true" />
              ) : (
                <Copy size={14} aria-hidden="true" />
              )}
              {reportState === "copied"
                ? t("settings.reportCopied")
                : reportState === "copying"
                  ? t("settings.reportCopying")
                  : t("settings.copyReport")}
            </Button>
          </SettingRow>
          {reportError && (
            <div className="cc-inline-error is-flush" role="alert">
              {reportError}
            </div>
          )}
        </Card>
      </section>

      <section className="cc-settings-group">
        <h2>{t("settings.about")}</h2>
        <Card compact>
          <SettingRow
            title={t("settings.version", { version: appVersion })}
            meta={update.info?.currentBuildId != null
              ? formatBuildDate(update.info.currentBuildId)
              : undefined}
            help={update.error || update.statusLabel}
          >
            <UpdateAction update={update} />
          </SettingRow>
          {appStats && (
            <SettingRow title={t("settings.resources")}>
              <span className="cc-about-stats">
                {t("settings.usage", {
                  cpu: CPU_FMT.format(appStats.cpuPct),
                  memory: formatBytes(appStats.memBytes),
                })}
              </span>
            </SettingRow>
          )}

          <div className="cc-about-footer">
            <div className="cc-about-footer-group">
              <Button
                variant="ghost"
                size="sm"
                onClick={() => runIpc(ipc.appOpenFolder("data"), "app_open_folder (data)")}
              >
                <FolderOpen size={14} aria-hidden="true" />
                {t("settings.openDataFolder")}
              </Button>
              <Button
                variant="ghost"
                size="sm"
                onClick={() => runIpc(ipc.appQuit(), "app_quit")}
              >
                <SignOut size={14} aria-hidden="true" />
                {t("settings.quitApp")}
              </Button>
            </div>
            <button
              type="button"
              className="cc-danger-link"
              onClick={() => setResetConfirmOpen(true)}
            >
              <ArrowCounterClockwise size={14} aria-hidden="true" />
              {t("settings.resetAll")}…
            </button>
          </div>
        </Card>
      </section>

      <DiscordDrawer
        open={openDrawer === "discord"}
        onClose={() => setOpenDrawer(null)}
        discord={discord}
      />

      <CpuSensorDrawer
        open={openDrawer === "sensor"}
        onClose={() => setOpenDrawer(null)}
        sensor={sensor}
      />

      <AgentsDrawer
        open={openDrawer === "agents"}
        onClose={() => setOpenDrawer(null)}
        enabled={general.agentsEnabled}
        agentSources={agentSources}
      />

      <Drawer
        open={openDrawer === "logs"}
        title={t("logs.title")}
        subtitle={t("logs.drawerSubtitle")}
        wide
        onClose={() => setOpenDrawer(null)}
      >
        {openDrawer === "logs" && <LogViewer inDrawer />}
      </Drawer>

      <ConfirmDialog
        open={resetConfirmOpen}
        danger
        title={t("settings.resetConfirmTitle")}
        body={t("settings.resetConfirmBody")}
        confirmLabel={t("settings.resetConfirmAction")}
        onConfirm={() => runIpc(ipc.appReset(), "app_reset")}
        onClose={() => setResetConfirmOpen(false)}
      />
    </div>
  );
}
