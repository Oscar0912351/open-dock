import { useCallback, useEffect, useState } from "react";
import type {
  AgentSource,
  AppStats,
  CpuSensorStatus,
  DiscordRpcStatus,
  UpdateProgress,
  UpdateStatus,
} from "../../../shared/bindings";
import { getDateTimeFormatter } from "../../../shared/format";
import { useTauriEvent } from "../../../shared/hooks/useTauriEvent";
import { t } from "../../../shared/i18n";
import { ipc, on, toAssetUrl } from "../../../shared/ipc";
import { errorMessage, reportFailure } from "../../../shared/logging";

export type StatusTone = "ok" | "warn" | "muted";

export function useCpuSensor() {
  const [status, setStatus] = useState<CpuSensorStatus | null>(null);
  const [busy, setBusy] = useState<"install" | "uninstall" | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let cancelled = false;
    void ipc
      .cpuSensorStatus()
      .then((next) => {
        if (!cancelled) setStatus(next);
      })
      .catch((err: unknown) => {
        if (!cancelled) setError(errorMessage(err));
      });
    return () => {
      cancelled = true;
    };
  }, []);

  const runAction = useCallback(async (kind: "install" | "uninstall") => {
    setBusy(kind);
    setError(null);
    try {
      const next =
        kind === "install" ? await ipc.cpuSensorInstall() : await ipc.cpuSensorUninstall();
      setStatus(next);
    } catch (err) {
      setError(errorMessage(err));
      void ipc
        .cpuSensorStatus()
        .then(setStatus)
        .catch((reason: unknown) => reportFailure("cpu_sensor_status", reason));
    } finally {
      setBusy(null);
    }
  }, []);

  const install = useCallback(() => runAction("install"), [runAction]);
  const uninstall = useCallback(() => runAction("uninstall"), [runAction]);

  const isUnsupported = status?.state === "unsupported";
  const isInstalled =
    status !== null && (status.state === "running" || status.state === "stopped");
  const isActive =
    status !== null &&
    status.state === "running" &&
    status.driverInstalled &&
    !status.outdated;
  const needsDriver =
    status !== null && status.state === "running" && !status.driverInstalled;
  const needsAttention =
    status !== null &&
    !isUnsupported &&
    (needsDriver ||
      status.state === "stopped" ||
      status.outdated ||
      status.elevatedFallback);
  const needsInstallOrRepair =
    status !== null &&
    !isUnsupported &&
    (needsDriver ||
      status.state === "notInstalled" ||
      status.state === "stopped" ||
      status.outdated);

  const tone: StatusTone =
    status === null
      ? "muted"
      : isActive
        ? "ok"
        : needsAttention || Boolean(error)
          ? "warn"
          : "muted";

  const statusLabel =
    status === null
      ? t("settings.statusChecking")
      : isUnsupported
        ? t("settings.statusUnsupported")
        : isActive
          ? t("settings.statusActive")
          : needsAttention
            ? t("settings.statusActionNeeded")
            : t("settings.statusNotSetUp");

  const summary =
    status === null
      ? t("settings.statusChecking")
      : isUnsupported
        ? t("settings.statusUnsupported")
        : isActive
          ? t("settings.cpuSensorSummaryActive")
          : needsDriver
            ? t("settings.cpuSensorSummaryNoDriver")
            : status.outdated
              ? t("settings.cpuSensorSummaryOutdated")
              : status.state === "stopped"
                ? t("settings.cpuSensorSummaryStopped")
                : status.elevatedFallback
                  ? t("settings.cpuSensorSummaryElevated")
                  : t("settings.cpuSensorSummaryNotInstalled");

  const detailHelp =
    status === null
      ? t("settings.cpuSensorHelpNotInstalled")
      : isUnsupported
        ? t("settings.cpuSensorHelpUnsupported")
        : isActive
          ? t("settings.cpuSensorHelpRunning")
          : needsDriver
            ? t("settings.cpuSensorHelpNoDriver")
            : status.outdated
              ? t("settings.cpuSensorHelpOutdated")
              : status.state === "stopped"
                ? t("settings.cpuSensorHelpStopped")
                : status.elevatedFallback
                  ? t("settings.cpuSensorHelpElevated")
                  : t("settings.cpuSensorHelpNotInstalled");

  const primaryActionLabel =
    busy === "install"
      ? t("settings.cpuSensorInstalling")
      : needsDriver
        ? t("settings.cpuSensorInstallDriver")
        : status?.state === "stopped"
          ? t("settings.cpuSensorRepair")
          : status?.outdated
            ? t("settings.cpuSensorUpdate")
            : t("settings.cpuSensorInstall");

  return {
    status,
    busy,
    error,
    install,
    uninstall,
    tone,
    statusLabel,
    summary,
    detailHelp,
    isUnsupported,
    isInstalled,
    isActive,
    needsInstallOrRepair,
    primaryActionLabel,
  };
}

export function useDiscordRpc() {
  const [status, setStatus] = useState<DiscordRpcStatus | null>(null);
  const [busy, setBusy] = useState<"connect" | "disconnect" | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [failedAvatar, setFailedAvatar] = useState<string | null>(null);

  useTauriEvent(
    on.discordRpcStatus,
    (next) => {
      setStatus(next);
      if (next.connected || next.lastError === null) {
        setError(null);
      }
    },
    "control listen (discord rpc)",
  );

  useEffect(() => {
    let cancelled = false;
    void ipc
      .discordRpcStatus()
      .then((next) => {
        if (!cancelled) setStatus(next);
      })
      .catch((reason: unknown) => reportFailure("discord_rpc_status", reason));
    return () => {
      cancelled = true;
    };
  }, []);

  const runConnect = useCallback(
    async (connect: () => Promise<DiscordRpcStatus>) => {
      if (busy !== null) return false;
      setBusy("connect");
      setError(null);
      setFailedAvatar(null);
      try {
        const next = await connect();
        setStatus(next);
        return true;
      } catch (err) {
        setError(errorMessage(err));
        return false;
      } finally {
        setBusy(null);
      }
    },
    [busy],
  );

  const connectCentral = useCallback(
    () => runConnect(() => ipc.discordRpcConnectCentral()),
    [runConnect],
  );

  const connectCustom = useCallback(
    (clientId: string, clientSecret: string) =>
      runConnect(() => ipc.discordRpcConnect(clientId, clientSecret)),
    [runConnect],
  );

  const reconnect = useCallback(
    () =>
      runConnect(() =>
        status?.viaCentral
          ? ipc.discordRpcConnectCentral()
          : ipc.discordRpcConnect(status?.clientId ?? "", ""),
      ),
    [runConnect, status?.viaCentral, status?.clientId],
  );

  const disconnect = useCallback(async () => {
    if (busy !== null) return;
    setBusy("disconnect");
    setError(null);
    setFailedAvatar(null);
    try {
      const next = await ipc.discordRpcDisconnect();
      setStatus(next);
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setBusy(null);
    }
  }, [busy]);

  const linked = Boolean(status?.configured);
  const connected = Boolean(status?.connected);
  const activeError = error || status?.lastError || null;
  const hasError = Boolean(activeError);
  const scopeRejected = activeError?.toLowerCase().includes("scope") ?? false;

  const tone: StatusTone = connected ? "ok" : hasError ? "warn" : "muted";
  const statusLabel = connected
    ? t("settings.statusActive")
    : hasError
      ? t("settings.statusActionNeeded")
      : linked
        ? t("discord.rpcStatusLinkedIdle")
        : t("settings.statusNotSetUp");

  const displayName =
    status?.displayName?.trim() || status?.username?.trim() || t("discord.rpcTitle");
  const rawHandle = status?.username?.trim() || "";
  const handle =
    rawHandle && rawHandle.toLowerCase() !== displayName.toLowerCase()
      ? `@${rawHandle}`
      : null;

  const avatarPath = status?.avatarPath ?? null;
  const avatarSrc = avatarPath && avatarPath !== failedAvatar ? toAssetUrl(avatarPath) : "";
  const avatarInitial = displayName.charAt(0).toLocaleUpperCase("da-DK") || "D";
  const redirectUri = status?.redirectUri?.trim() || "http://127.0.0.1";
  const customSecretSaved = Boolean(
    status?.configured && !status.viaCentral && status.hasSecret,
  );

  const markAvatarFailed = useCallback(() => {
    if (avatarPath) setFailedAvatar(avatarPath);
  }, [avatarPath]);

  return {
    status,
    busy,
    activeError,
    linked,
    connected,
    hasError,
    scopeRejected,
    tone,
    statusLabel,
    displayName,
    handle,
    avatarSrc,
    avatarInitial,
    redirectUri,
    customSecretSaved,
    connectCentral,
    connectCustom,
    reconnect,
    disconnect,
    markAvatarFailed,
  };
}

export function useAgentSources() {
  const [sources, setSources] = useState<AgentSource[] | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let cancelled = false;
    void ipc
      .agentsSources()
      .then((next) => {
        if (!cancelled) setSources(next);
      })
      .catch((reason: unknown) => {
        if (!cancelled) setError(errorMessage(reason));
      });
    return () => {
      cancelled = true;
    };
  }, []);

  const foundCount = sources ? sources.filter((s) => s.exists).length : 0;

  return { sources, error, foundCount };
}

export function useUpdateStatus() {
  const [info, setInfo] = useState<UpdateStatus | null>(null);
  const [busy, setBusy] = useState<"check" | "install" | null>(null);
  const [progress, setProgress] = useState<UpdateProgress | null>(null);
  const [error, setError] = useState<string | null>(null);

  useTauriEvent(
    on.updateStatus,
    (next) => {
      setInfo(next);
    },
    "control listen (update status)",
  );
  useTauriEvent(
    on.updateProgress,
    (next) => {
      setProgress(next);
    },
    "control listen (update progress)",
  );

  useEffect(() => {
    let cancelled = false;
    void ipc
      .updateStatus()
      .then((next) => {
        if (!cancelled) setInfo(next);
      })
      .catch((reason: unknown) => reportFailure("update_status", reason));
    return () => {
      cancelled = true;
    };
  }, []);

  const check = useCallback(async () => {
    if (busy !== null) return;
    setBusy("check");
    setError(null);
    try {
      const next = await ipc.updateCheck();
      setInfo(next);
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setBusy(null);
    }
  }, [busy]);

  const install = useCallback(async () => {
    if (busy !== null) return;
    setBusy("install");
    setError(null);
    setProgress(null);
    try {
      await ipc.updateInstall();
    } catch (err) {
      setError(errorMessage(err));
      setBusy(null);
      setProgress(null);
    }
  }, [busy]);

  const state = info?.state ?? null;
  const downloading = state === "downloading" || state === "available";
  const downloadPct =
    progress && progress.total > 0
      ? Math.min(100, Math.round((progress.downloaded / progress.total) * 100))
      : null;

  const tone: StatusTone =
    busy === "install" || state === "ready" || state === "failed" || downloading || Boolean(error)
      ? "warn"
      : state === "upToDate"
        ? "ok"
        : "muted";

  const statusLabel = downloading
    ? t("settings.updateStatusDownloading")
    : busy === "check"
      ? t("settings.updateChecking")
      : state === "ready"
        ? t("settings.updateStatusReady")
        : state === "failed" || Boolean(error)
          ? t("settings.updateStatusFailed")
          : state === "upToDate"
            ? t("settings.updateStatusUpToDate")
            : state === "dev"
              ? t("settings.updateStatusDev")
              : t("settings.updateStatusUnchecked");

  const buildDateFmt = getDateTimeFormatter("da-DK", "update-build", {
    day: "numeric",
    month: "short",
    hour: "2-digit",
    minute: "2-digit",
  });

  const bannerMessage =
    state === "ready" && info?.latest
      ? t("settings.updateHelpReady", {
          version: info.latest.version,
          date: buildDateFmt.format(new Date(info.latest.buildId * 1000)),
        })
      : downloading && info?.latest
        ? t("settings.updateHelpDownloading", { version: info.latest.version })
        : error || t("settings.updateHelpFailed");

  const showBanner = state === "ready" || downloading || state === "failed" || Boolean(error);

  return {
    info,
    state,
    busy,
    downloading,
    downloadPct,
    error,
    tone,
    statusLabel,
    bannerMessage,
    showBanner,
    check,
    install,
  };
}

export function useAppStats() {
  const [stats, setStats] = useState<AppStats | null>(null);

  useEffect(() => {
    let cancelled = false;
    let inFlight = false;
    let reportedError = false;

    const sample = () => {
      if (cancelled || inFlight || document.visibilityState === "hidden") return;
      inFlight = true;
      void ipc
        .appStats()
        .then((next) => {
          if (!cancelled) {
            setStats(next);
            reportedError = false;
          }
        })
        .catch((reason: unknown) => {
          if (!reportedError) {
            reportedError = true;
            reportFailure("app_stats", reason);
          }
        })
        .finally(() => {
          inFlight = false;
        });
    };

    sample();
    const timer = window.setInterval(sample, 2500);
    return () => {
      cancelled = true;
      window.clearInterval(timer);
    };
  }, []);

  return stats;
}
