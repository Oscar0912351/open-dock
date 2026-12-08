import { CaretDown, Check, Copy, Headset } from "@phosphor-icons/react";
import { useState } from "react";
import { t } from "../../../shared/i18n";
import { Button } from "../../components/Button";
import { Drawer } from "../../components/Drawer";
import { Input } from "../../components/Input";
import { StatusPill } from "./ConnectionRow";
import type { useDiscordRpc } from "./hooks";

export function DiscordDrawer({
  open,
  onClose,
  discord,
}: {
  open: boolean;
  onClose: () => void;
  discord: ReturnType<typeof useDiscordRpc>;
}) {
  const [showCustomApp, setShowCustomApp] = useState(false);
  const [customClientId, setCustomClientId] = useState("");
  const [customSecret, setCustomSecret] = useState("");
  const [prefilledClientId, setPrefilledClientId] = useState<string | null>(null);
  const [prevScopeRejected, setPrevScopeRejected] = useState(false);
  const [copiedRedirect, setCopiedRedirect] = useState(false);

  // Fold egen-app-formularen ud når Discord afviser scopes (rammer brugere der
  // ikke er testere på den ikke-godkendte Central-app).
  if (discord.scopeRejected !== prevScopeRejected) {
    setPrevScopeRejected(discord.scopeRejected);
    if (discord.scopeRejected) setShowCustomApp(true);
  }

  if (
    showCustomApp &&
    !customClientId &&
    discord.status &&
    !discord.status.viaCentral &&
    discord.status.clientId &&
    discord.status.clientId !== prefilledClientId
  ) {
    setPrefilledClientId(discord.status.clientId);
    setCustomClientId(discord.status.clientId);
  }

  const handleCopyRedirect = async () => {
    try {
      await navigator.clipboard.writeText(discord.redirectUri);
      setCopiedRedirect(true);
      window.setTimeout(() => setCopiedRedirect(false), 1600);
    } catch {
      // Uden clipboard-adgang kan brugeren stadig markere og kopiere adressen.
    }
  };

  const handleConnectCustom = async () => {
    const ok = await discord.connectCustom(customClientId, customSecret);
    if (ok) {
      setCustomSecret("");
      setShowCustomApp(false);
    }
  };

  const showReconnect =
    discord.linked &&
    !discord.connected &&
    (discord.hasError || discord.busy === "connect");

  return (
    <Drawer
      open={open}
      title={t("discord.rpcTitle")}
      subtitle={t("discord.drawerSubtitle")}
      onClose={onClose}
    >
      <div className="cc-drawer-panel">
        <div className="cc-discord-profile">
          {discord.linked ? (
            <div
              className={`cc-discord-avatar-wrap${discord.avatarSrc ? "" : " is-fallback"}`}
            >
              {discord.avatarSrc ? (
                <img
                  className="cc-discord-avatar"
                  src={discord.avatarSrc}
                  alt={discord.displayName}
                  draggable={false}
                  onError={discord.markAvatarFailed}
                />
              ) : (
                <span className="cc-discord-avatar-fallback" aria-hidden="true">
                  {discord.avatarInitial}
                </span>
              )}
            </div>
          ) : (
            <div className="cc-conn-icon is-lg" aria-hidden="true">
              <Headset size={18} />
            </div>
          )}

          <div className="cc-discord-copy">
            <div className="cc-discord-name-row">
              <span className="cc-discord-name">
                {discord.linked ? discord.displayName : t("discord.rpcTitle")}
              </span>
              {discord.linked && discord.handle && (
                <span className="cc-discord-handle">{discord.handle}</span>
              )}
            </div>
            <StatusPill tone={discord.tone} label={discord.statusLabel} />
          </div>
        </div>

        <p className="cc-drawer-note">
          {discord.connected
            ? t("discord.rpcHelpConnected")
            : discord.linked
              ? t("discord.rpcHelpWaiting")
              : t("discord.rpcViaCentralHelp")}
        </p>

        <div className="cc-drawer-actions">
          {discord.linked ? (
            <>
              {showReconnect && (
                <Button
                  variant="primary"
                  disabled={discord.busy !== null}
                  onClick={() => void discord.reconnect()}
                >
                  {discord.busy === "connect"
                    ? t("discord.rpcConnecting")
                    : t("discord.rpcReconnect")}
                </Button>
              )}
              <Button
                variant="secondary"
                disabled={discord.busy !== null}
                onClick={() => void discord.disconnect()}
              >
                {t("discord.rpcDisconnect")}
              </Button>
            </>
          ) : (
            <Button
              variant="primary"
              disabled={discord.busy !== null || discord.status === null}
              onClick={() => void discord.connectCentral()}
            >
              {discord.busy === "connect"
                ? t("discord.rpcConnecting")
                : t("discord.rpcConnect")}
            </Button>
          )}
        </div>
      </div>

      {discord.activeError && (
        <div className="cc-inline-error" role="alert">
          {discord.activeError}
        </div>
      )}

      <div className="cc-disclosure">
        <button
          type="button"
          className="cc-disclosure-trigger"
          aria-expanded={showCustomApp}
          onClick={() => setShowCustomApp((v) => !v)}
        >
          <span>{t("discord.advancedCustomApp")}</span>
          <CaretDown
            size={14}
            className={`cc-disclosure-caret${showCustomApp ? " is-open" : ""}`}
            aria-hidden="true"
          />
        </button>

        {showCustomApp && (
          <div className="cc-disclosure-body">
            <p className="cc-drawer-note">{t("discord.rpcHelpDisconnected")}</p>
            <div className="cc-discord-guide">
              <span>{t("discord.rpcGuideStep1")}</span>
              <div>
                <span>{t("discord.rpcGuideStep2")}</span>
                <div className="cc-discord-redirect">
                  <code className="cc-mono">{discord.redirectUri}</code>
                  <button
                    type="button"
                    className="cc-link-btn"
                    onClick={() => void handleCopyRedirect()}
                  >
                    {copiedRedirect ? (
                      <>
                        <Check size={12} aria-hidden="true" />
                        <span>{t("discord.rpcCopied")}</span>
                      </>
                    ) : (
                      <>
                        <Copy size={12} aria-hidden="true" />
                        <span>{t("discord.rpcCopy")}</span>
                      </>
                    )}
                  </button>
                </div>
              </div>
              <span>{t("discord.rpcGuideStep3")}</span>
            </div>

            <div className="cc-discord-fields">
              <label className="cc-discord-field">
                <span className="cc-field-label">{t("discord.rpcClientId")}</span>
                <Input
                  value={customClientId}
                  onChange={(e) => setCustomClientId(e.target.value)}
                  inputMode="numeric"
                  autoComplete="off"
                  spellCheck={false}
                />
              </label>
              <label className="cc-discord-field">
                <span className="cc-field-label">{t("discord.rpcClientSecret")}</span>
                <Input
                  type="password"
                  value={customSecret}
                  onChange={(e) => setCustomSecret(e.target.value)}
                  autoComplete="off"
                  spellCheck={false}
                />
                {discord.customSecretSaved && (
                  <span className="cc-field-help">{t("discord.rpcClientSecretSaved")}</span>
                )}
              </label>
            </div>

            <div className="cc-drawer-actions">
              <Button
                variant="primary"
                disabled={
                  discord.busy !== null ||
                  !customClientId.trim() ||
                  (!discord.customSecretSaved && !customSecret.trim())
                }
                onClick={() => void handleConnectCustom()}
              >
                {discord.busy === "connect"
                  ? t("discord.rpcConnecting")
                  : t("discord.rpcConnect")}
              </Button>
            </div>
          </div>
        )}
      </div>
    </Drawer>
  );
}
