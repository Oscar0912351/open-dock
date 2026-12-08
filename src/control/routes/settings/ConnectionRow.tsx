import type { ReactNode } from "react";
import type { StatusTone } from "./hooks";

export function StatusPill({
  tone,
  label,
}: {
  tone: StatusTone;
  label: string;
}) {
  return (
    <span className={`cc-conn-pill is-${tone}`}>
      <span className="cc-conn-dot" aria-hidden="true" />
      <span>{label}</span>
    </span>
  );
}

export function ConnectionRow({
  title,
  meta,
  tone,
  showDot = false,
  icon,
  children,
}: {
  icon?: ReactNode;
  title: string;
  meta: ReactNode;
  tone?: StatusTone;
  showDot?: boolean;
  children?: ReactNode;
}) {
  return (
    <div className="cc-conn-row">
      {icon && (
        <span className="cc-row-icon" aria-hidden="true">
          {icon}
        </span>
      )}
      <div className="cc-conn-copy">
        <span className="cc-conn-title">{title}</span>
        <span className={`cc-conn-meta${tone ? ` is-${tone}` : ""}`}>
          {showDot && <span className="cc-conn-dot" aria-hidden="true" />}
          <span>{meta}</span>
        </span>
      </div>
      {children !== undefined && <div className="cc-conn-actions">{children}</div>}
    </div>
  );
}
