import { CaretDown } from "@phosphor-icons/react";
import { useMemo, useState } from "react";
import { t } from "../../../shared/i18n";
import { ipc } from "../../../shared/ipc";
import { Card, SettingRow } from "../../components/Card";
import { Drawer } from "../../components/Drawer";
import { Switch } from "../../components/Switch";
import { runIpc } from "../../runIpc";
import type { useAgentSources } from "./hooks";

export function AgentsDrawer({
  open,
  onClose,
  enabled,
  agentSources,
}: {
  open: boolean;
  onClose: () => void;
  enabled: boolean;
  agentSources: ReturnType<typeof useAgentSources>;
}) {
  const [expandedId, setExpandedId] = useState<string | null>(null);

  const sortedSources = useMemo(() => {
    if (!agentSources.sources) return [];
    return [...agentSources.sources].sort((a, b) => {
      if (a.exists !== b.exists) return a.exists ? -1 : 1;
      return a.label.localeCompare(b.label, "da-DK");
    });
  }, [agentSources.sources]);

  return (
    <Drawer
      open={open}
      title={t("agents.drawerTitle")}
      subtitle={t("agents.drawerSubtitle")}
      onClose={onClose}
    >
      <Card compact>
        <SettingRow title={t("agents.enabled")} help={t("agents.enabledHelp")}>
          <Switch
            checked={enabled}
            ariaLabel={t("agents.enabled")}
            onChange={(agentsEnabled) =>
              runIpc(ipc.generalPatch({ agentsEnabled }), "general_patch")
            }
          />
        </SettingRow>
      </Card>

      {agentSources.error && (
        <div className="cc-inline-error" role="alert">
          {agentSources.error}
        </div>
      )}

      {agentSources.sources === null && !agentSources.error && (
        <p className="cc-drawer-note">{t("agents.loading")}</p>
      )}

      {agentSources.sources !== null && (
        <div className="cc-agent-drawer-section">
          <div className="cc-section-head">
            <span className="cc-section-label">{t("agents.sourcesTitle")}</span>
            <span className="cc-agent-count">
              {t("agents.foundCount", { n: agentSources.foundCount })}
            </span>
          </div>

          <ul className="cc-agent-list">
            {sortedSources.map((source) => {
              const isOpen = expandedId === source.id;
              return (
                <li key={source.id} className={source.exists ? "" : "is-missing"}>
                  <button
                    type="button"
                    className="cc-agent-row-btn"
                    aria-expanded={isOpen}
                    onClick={() => setExpandedId(isOpen ? null : source.id)}
                  >
                    <span className="cc-agent-label">{source.label}</span>
                    <span className="cc-agent-row-right">
                      <span className="cc-agent-state">
                        {source.exists ? t("agents.found") : t("agents.notInstalled")}
                      </span>
                      <CaretDown
                        size={12}
                        className={`cc-disclosure-caret${isOpen ? " is-open" : ""}`}
                        aria-hidden="true"
                      />
                    </span>
                  </button>
                  {isOpen && (
                    <div className="cc-agent-path-box">
                      <span className="cc-agent-path-kind">
                        {source.isDir ? t("agents.dir") : t("agents.file")}
                      </span>
                      <span className="cc-agent-path">{source.path}</span>
                    </div>
                  )}
                </li>
              );
            })}
          </ul>

          <p className="cc-drawer-note">{t("agents.processNote")}</p>
        </div>
      )}
    </Drawer>
  );
}
