import { CaretRight } from "@phosphor-icons/react";
import type { ReactNode } from "react";
import type { StatusTone } from "./hooks";

export function StatusPill({ tone, label }: { tone: StatusTone; label: string }) {
  return (
    <span className={`cc-conn-pill is-${tone}`}>
      <span className="cc-conn-dot" aria-hidden="true" />
      <span>{label}</span>
    </span>
  );
}

export function ConnectionRow({
  title,
  help,
  meta,
  tone = "muted",
  icon,
  onClick,
}: {
  icon: ReactNode;
  title: string;
  help: string;
  meta: string;
  tone?: StatusTone;
  onClick: () => void;
}) {
  return (
    <button type="button" className="cc-conn-row" aria-haspopup="dialog" onClick={onClick}>
      <span className="cc-row-icon" aria-hidden="true">
        {icon}
      </span>
      <span className="cc-setting-text">
        <span className="cc-setting-title">{title}</span>
        <span className="cc-setting-help">{help}</span>
      </span>
      <span className="cc-conn-meta">
        <StatusPill tone={tone} label={meta} />
      </span>
      <CaretRight size={14} aria-hidden="true" />
    </button>
  );
}
