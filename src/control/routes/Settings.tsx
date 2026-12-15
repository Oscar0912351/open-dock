import {
  ArrowCounterClockwise,
  ArrowRight,
  Check,
  Copy,
  FolderOpen,
  Headset,
  Power,
  Robot,
  SignOut,
  Thermometer,
  Translate,
} from "@phosphor-icons/react";
import { useState, type ReactNode } from "react";
import type { ControlTheme, Language, Layer } from "../../shared/bindings";
import { formatBytes } from "../../shared/format";
import { t } from "../../shared/i18n";
import { ipc } from "../../shared/ipc";
import { errorMessage, reportFailure } from "../../shared/logging";
import { Button } from "../components/Button";
import { SettingRow } from "../components/Card";
import { ProfileSetting } from "../components/CentralProfile";
import { updateProfile } from "../centralProfile";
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
import { PreviewChoice } from "./settings/PreviewChoice";
import { UpdateAction, UpdateBanner } from "./settings/UpdateBanner";

const TABS = ["general", "widgets", "sources", "help"] as const;
type Tab = (typeof TABS)[number];
const CPU_FMT = new Intl.NumberFormat("da-DK", {
  minimumFractionDigits: 1,
  maximumFractionDigits: 1,
});

function Panel({ id, active, children }: { id: Tab; active: Tab; children: ReactNode }) {
  return (
    <section
      role="tabpanel"
      id={`settings-panel-${id}`}
      aria-labelledby={`settings-tab-${id}`}
      hidden={active !== id}
      className="cc-settings-panel"
    >
      {active === id && children}
    </section>
  );
}

export function Settings() {
  useControlStore((s) => s.locale);
  const config = useControlStore((s) => s.config);
  const setRoute = useControlStore((s) => s.setRoute);
  const [tab, setTab] = useState<Tab>("general");
  const update = useUpdateStatus();
  if (!config) return null;

  const { general, widgets } = config;
  const layer = widgets[0]?.layer;
  const mixed = widgets.some((widget) => widget.layer !== layer);

  function changeLayer(next: Layer) {
    for (const widget of widgets) {
      if (widget.layer !== next) {
        runIpc(ipc.widgetUpdate(widget.id, { layer: next }), `widget_update (${widget.id})`);
      }
    }
  }

  return (
    <div className="cc-route cc-settings">
      <h1 className="cc-page-title">{t("settings.title")}</h1>
      <div className="cc-settings-tabs" role="tablist" aria-label={t("settings.title")}>
        {TABS.map((id, index) => (
          <button
            key={id}
            type="button"
            role="tab"
            id={`settings-tab-${id}`}
            aria-selected={tab === id}
            aria-controls={`settings-panel-${id}`}
            tabIndex={tab === id ? 0 : -1}
            onClick={() => setTab(id)}
            onKeyDown={(event) => {
              const last = TABS.length - 1;
              let next: number;
              switch (event.key) {
                case "Home":
                  next = 0;
                  break;
                case "End":
                  next = last;
                  break;
                case "ArrowLeft":
                  next = index === 0 ? last : index - 1;
                  break;
                case "ArrowRight":
                  next = index === last ? 0 : index + 1;
                  break;
                default:
                  return;
              }
              event.preventDefault();
              const target = TABS[next];
              if (target) {
                setTab(target);
                document.getElementById(`settings-tab-${target}`)?.focus();
              }
            }}
          >
            {t(`settings.${id}`)}
          </button>
        ))}
      </div>
      <UpdateBanner update={update} />
      <Panel id="general" active={tab}>
        <ProfileSetting />
        <PreviewChoice<ControlTheme>
          title={t("settings.uiTheme")}
          description={t("settings.uiThemeHelp")}
          value={general.controlTheme}
          options={[
            { value: "dark", label: t("settings.uiThemeDark") },
            { value: "light", label: t("settings.uiThemeLight") },
          ]}
          onChange={(controlTheme) => runIpc(ipc.generalPatch({ controlTheme }), "general_patch")}
        />
        <SettingRow title={t("settings.language")} icon={<Translate size={20} />}>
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
        <SettingRow title={t("settings.autostart")} icon={<Power size={20} />}>
          <Switch
            checked={general.autostart}
            ariaLabel={t("settings.autostart")}
            onChange={(autostart) => runIpc(ipc.generalPatch({ autostart }), "general_patch")}
          />
        </SettingRow>
      </Panel>
      <Panel id="widgets" active={tab}>
        {layer ? (
          <PreviewChoice<Layer>
            title={t("settings.widgetLayer")}
            description={mixed ? t("settings.widgetLayerMixed") : t("settings.widgetLayerHelp")}
            value={mixed ? null : layer}
            options={[
              { value: "desktop", label: t("settings.behindWindows") },
              { value: "top", label: t("layer.top") },
            ]}
            onChange={changeLayer}
          />
        ) : (
          <SettingRow title={t("settings.noWidgets")} help={t("settings.noWidgetsHelp")}>
            <Button onClick={() => setRoute("gallery")}>
              {t("settings.openGallery")} <ArrowRight size={16} aria-hidden />
            </Button>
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
        {layer && (
          <SettingRow title={t("settings.individualWidgets")}>
            <Button onClick={() => setRoute("desktop")}>
              {t("settings.openDesktop")} <ArrowRight size={16} aria-hidden />
            </Button>
          </SettingRow>
        )}
      </Panel>
      <Panel id="sources" active={tab}>
        <Connections agentsEnabled={general.agentsEnabled} />
      </Panel>
      <Panel id="help" active={tab}>
        <Help update={update} />
      </Panel>
    </div>
  );
}

function Connections({ agentsEnabled }: { agentsEnabled: boolean }) {
  const sensor = useCpuSensor();
  const discord = useDiscordRpc();
  const agentSources = useAgentSources();
  const [openDrawer, setOpenDrawer] = useState<"discord" | "sensor" | "agents" | null>(null);
  const [prevScopeRejected, setPrevScopeRejected] = useState(false);
  if (discord.scopeRejected !== prevScopeRejected) {
    setPrevScopeRejected(discord.scopeRejected);
    if (discord.scopeRejected) setOpenDrawer("discord");
  }

  const discordMeta =
    discord.busy === "connect"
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
    <>
      <h2>{t("settings.sourcesTitle")}</h2>
      <div className="cc-connections">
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
          meta={agentStatusLabel(agentsEnabled)}
          tone={agentsEnabled && agentSources.error ? "warn" : undefined}
          onClick={() => setOpenDrawer("agents")}
        />
      </div>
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
        enabled={agentsEnabled}
        agentSources={agentSources}
      />
    </>
  );
}

function Help({ update }: { update: ReturnType<typeof useUpdateStatus> }) {
  const appVersion = useControlStore((s) => s.appVersion);
  const appStats = useAppStats();
  const [logsOpen, setLogsOpen] = useState(false);
  const [resetConfirmOpen, setResetConfirmOpen] = useState(false);
  const [reportState, setReportState] = useState<"idle" | "copying" | "copied">("idle");
  const [reportError, setReportError] = useState<string | null>(null);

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

  return (
    <>
      <section>
        <h2>{t("settings.about")}</h2>
        <SettingRow
          title={t("settings.version", { version: appVersion })}
          meta={
            update.info?.currentBuildId != null
              ? formatBuildDate(update.info.currentBuildId)
              : undefined
          }
          help={update.showBanner ? undefined : update.statusLabel}
        >
          {!update.showBanner && <UpdateAction update={update} />}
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
      </section>
      <section>
        <h2>{t("settings.support")}</h2>
        <SettingRow title={t("logs.title")} help={t("logs.help")}>
          <Button onClick={() => setLogsOpen(true)} aria-haspopup="dialog">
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
      </section>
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
          <Button variant="ghost" size="sm" onClick={() => runIpc(ipc.appQuit(), "app_quit")}>
            <SignOut size={14} aria-hidden="true" />
            {t("settings.quitApp")}
          </Button>
        </div>
        <button type="button" className="cc-danger-link" onClick={() => setResetConfirmOpen(true)}>
          <ArrowCounterClockwise size={14} aria-hidden="true" />
          {t("settings.resetAll")}…
        </button>
      </div>
      <Drawer
        open={logsOpen}
        title={t("logs.title")}
        subtitle={t("logs.drawerSubtitle")}
        wide
        onClose={() => setLogsOpen(false)}
      >
        {logsOpen && <LogViewer inDrawer />}
      </Drawer>

      <ConfirmDialog
        open={resetConfirmOpen}
        danger
        title={t("settings.resetConfirmTitle")}
        body={t("settings.resetConfirmBody")}
        confirmLabel={t("settings.resetConfirmAction")}
        onConfirm={() => runIpc(ipc.appReset().finally(() => updateProfile("load")), "app_reset")}
        onClose={() => setResetConfirmOpen(false)}
      />
    </>
  );
}
