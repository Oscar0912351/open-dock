import {
  ArrowCounterClockwise,
  Camera,
  CaretRight,
  Check,
  Copy,
  FolderOpen,
  Headset,
  Lifebuoy,
  Palette,
  Power,
  Robot,
  SignOut,
  Stack,
  Thermometer,
  Translate,
} from "@phosphor-icons/react";
import { useState } from "react";
import type { ControlTheme, Language, Layer } from "../../shared/bindings";
import { formatBytes } from "../../shared/format";
import { t } from "../../shared/i18n";
import { DockLogo } from "../../shared/icons/DockLogo";
import { ipc } from "../../shared/ipc";
import { errorMessage, fireIpc, reportFailure } from "../../shared/logging";
import { Button } from "../components/Button";
import { Card, SettingRow } from "../components/Card";
import { ConfirmDialog, Drawer } from "../components/Drawer";
import { LogViewer } from "../components/LogViewer";
import { Segmented } from "../components/Segmented";
import { Select } from "../components/Select";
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
import { UpdateBanner } from "./settings/UpdateBanner";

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
  const LAYER_HELP: Record<Layer, string> = {
    desktop: t("layer.desktopHelp"),
    top: t("layer.topHelp"),
  };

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

  const discordMeta = discord.linked
    ? `${discord.displayName} · ${discord.statusLabel}`
    : discord.hasError
      ? t("settings.statusActionNeeded")
      : t("discord.rowSummary");

  const agentsMeta = !general.agentsEnabled
    ? t("agents.summaryDisabled")
    : agentSources.error
      ? t("agents.summaryError")
      : agentSources.sources === null
        ? t("settings.statusChecking")
        : t("agents.summaryFound", { n: agentSources.foundCount });

  const statsText = appStats
    ? `${CPU_FMT.format(appStats.cpuPct)}\u202F% CPU · ${formatBytes(appStats.memBytes)}`
    : null;

  return (
    <div className="cc-route is-narrow">
      <div className="cc-page-header">
        <div className="cc-page-header-copy">
          <h1 className="cc-page-title">{t("settings.title")}</h1>
          <p className="cc-page-subtitle">{t("settings.subtitle")}</p>
        </div>
      </div>

      <UpdateBanner update={update} />

      {/* Generelt */}
      <section className="cc-section">
        <span className="cc-section-label">{t("settings.general")}</span>
        <Card compact>
          <SettingRow
            icon={<Palette size={18} />}
            title={t("settings.uiTheme")}
            help={t("settings.uiThemeHelp")}
          >
            <Segmented<ControlTheme>
              value={general.controlTheme}
              ariaLabel={t("settings.uiTheme")}
              options={[
                { value: "dark", label: t("settings.uiThemeDark") },
                { value: "light", label: t("settings.uiThemeLight") },
              ]}
              onChange={(controlTheme) => runIpc(ipc.generalPatch({ controlTheme }), "general_patch")}
            />
          </SettingRow>

          <SettingRow icon={<Translate size={18} />} title={t("settings.language")}>
            <div style={{ width: 170 }}>
              <Select<Language>
                value={general.language}
                ariaLabel={t("settings.language")}
                options={[
                  { value: "da", label: "Dansk" },
                  { value: "en", label: "English" },
                ]}
                onChange={(language) => runIpc(ipc.generalPatch({ language }), "general_patch")}
              />
            </div>
          </SettingRow>

          <SettingRow
            icon={<Power size={18} />}
            title={t("settings.autostart")}
            help={t("settings.autostartHelp")}
          >
            <Switch
              checked={general.autostart}
              ariaLabel={t("settings.autostart")}
              onChange={(autostart) => runIpc(ipc.generalPatch({ autostart }), "general_patch")}
            />
          </SettingRow>

          <SettingRow
            icon={<Camera size={18} />}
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

          {widgetLayer !== null && (
            <SettingRow
              icon={<Stack size={18} />}
              title={t("settings.widgetLayer")}
              help={layersMixed ? t("settings.widgetLayerMixed") : LAYER_HELP[widgetLayer]}
              stacked
            >
              <Segmented<Layer>
                value={widgetLayer}
                ariaLabel={t("settings.widgetLayer")}
                fullWidth
                options={[
                  { value: "desktop", label: t("layer.desktop") },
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
        </Card>
      </section>

      {/* Forbindelser */}
      <section className="cc-section">
        <span className="cc-section-label">{t("discord.rpcSection")}</span>
        <Card compact>
          <ConnectionRow
            icon={<Headset size={18} />}
            title={t("discord.rpcTitle")}
            meta={discordMeta}
            tone={discord.linked || discord.hasError ? discord.tone : undefined}
            showDot={discord.linked || discord.hasError}
          >
            {discord.linked || discord.hasError ? (
              <Button variant="ghost" onClick={() => setOpenDrawer("discord")}>
                {t("settings.manage")}
                <CaretRight className="cc-btn-caret" size={12} weight="bold" aria-hidden="true" />
              </Button>
            ) : (
              <>
                <Button variant="ghost" onClick={() => setOpenDrawer("discord")}>
                  {t("settings.setUp")}
                  <CaretRight className="cc-btn-caret" size={12} weight="bold" aria-hidden="true" />
                </Button>
                <Button
                  variant="secondary"
                  disabled={discord.busy !== null || discord.status === null}
                  onClick={() => {
                    void discord.connectCentral().then((ok) => {
                      if (!ok) setOpenDrawer("discord");
                    });
                  }}
                >
                  {discord.busy === "connect"
                    ? t("discord.rpcConnectingShort")
                    : t("discord.rpcConnectShort")}
                </Button>
              </>
            )}
          </ConnectionRow>

          <ConnectionRow
            icon={<Thermometer size={18} />}
            title={t("settings.cpuSensor")}
            meta={sensor.summary}
            tone={sensor.tone}
            showDot={sensor.isActive || sensor.tone === "warn"}
          >
            <Button variant="ghost" onClick={() => setOpenDrawer("sensor")}>
              {sensor.isInstalled || sensor.isUnsupported
                ? t("settings.manage")
                : t("settings.setUp")}
              <CaretRight className="cc-btn-caret" size={12} weight="bold" aria-hidden="true" />
            </Button>
          </ConnectionRow>

          <ConnectionRow
            icon={<Robot size={18} />}
            title={t("agents.drawerTitle")}
            meta={agentsMeta}
            tone={agentSources.error ? "warn" : undefined}
            showDot={Boolean(agentSources.error)}
          >
            <Switch
              checked={general.agentsEnabled}
              ariaLabel={t("agents.enabled")}
              onChange={(agentsEnabled) =>
                runIpc(ipc.generalPatch({ agentsEnabled }), "general_patch")
              }
            />
            <Button variant="ghost" onClick={() => setOpenDrawer("agents")}>
              {t("agents.sourcesBtn")}
              <CaretRight className="cc-btn-caret" size={12} weight="bold" aria-hidden="true" />
            </Button>
          </ConnectionRow>
        </Card>
      </section>

      {/* Hjælp */}
      <section className="cc-section">
        <span className="cc-section-label">{t("settings.support")}</span>
        <Card compact>
          <SettingRow
            icon={<Lifebuoy size={18} />}
            title={t("settings.supportTitle")}
            help={t("logs.help")}
          >
            <div className="cc-support-actions">
              <Button
                variant="secondary"
                disabled={reportState === "copying"}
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
              <Button variant="ghost" onClick={() => setOpenDrawer("logs")}>
                {t("settings.viewLog")}
                <CaretRight className="cc-btn-caret" size={12} weight="bold" aria-hidden="true" />
              </Button>
            </div>
          </SettingRow>
          {reportError && (
            <div className="cc-inline-error is-flush" role="alert">
              {reportError}
            </div>
          )}
        </Card>
      </section>

      {/* Om */}
      <section className="cc-section">
        <span className="cc-section-label">{t("settings.about")}</span>
        <Card compact>
          <div className="cc-about-hero">
            <div className="cc-about-brand">
              <DockLogo size={32} />
              <div className="cc-about-meta">
                <h3>
                  <span>{t("app.name")}</span>
                  <span className="cc-titlebar-version">v{appVersion}</span>
                </h3>
                <p className="cc-about-sub">
                  <span>{update.statusLabel}</span>
                  {update.info?.currentBuildId != null && (
                    <span className="cc-about-stats">
                      · {t("settings.aboutBuild", { date: formatBuildDate(update.info.currentBuildId) })}
                    </span>
                  )}
                  {statsText && <span className="cc-about-stats">· {statsText}</span>}
                </p>
              </div>
            </div>

            {update.state !== "dev" && (
              <div className="cc-about-update">
                {update.state === "ready" ? (
                  <Button
                    variant="primary"
                    size="sm"
                    disabled={update.busy !== null}
                    onClick={() => void update.install()}
                  >
                    {update.busy === "install"
                      ? t("settings.updateInstalling")
                      : t("settings.updateRestart")}
                  </Button>
                ) : update.downloading ? (
                  <Button variant="secondary" size="sm" disabled>
                    {update.downloadPct !== null
                      ? t("settings.updateDownloading", { pct: update.downloadPct })
                      : t("settings.updateStatusDownloading")}
                  </Button>
                ) : (
                  <Button
                    variant="secondary"
                    size="sm"
                    disabled={update.busy !== null}
                    onClick={() => void update.check()}
                  >
                    {update.busy === "check"
                      ? t("settings.updateChecking")
                      : update.state === "failed"
                        ? t("settings.updateRetry")
                        : t("settings.updateCheck")}
                  </Button>
                )}
              </div>
            )}
          </div>

          {update.error && (
            <div className="cc-inline-error is-flush" role="alert">
              {update.error}
            </div>
          )}

          <div className="cc-about-footer">
            <div className="cc-about-footer-group">
              <Button
                variant="ghost"
                size="sm"
                onClick={() => fireIpc(ipc.appOpenFolder("data"), "app_open_folder (data)")}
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
