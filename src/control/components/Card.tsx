import type { ReactNode } from "react";

export function Card({
  children,
  compact = false,
  className = "",
}: {
  children: ReactNode;
  compact?: boolean;
  className?: string;
}) {
  return (
    <div className={`cc-card${compact ? " is-compact" : ""}${className ? ` ${className}` : ""}`}>
      {children}
    </div>
  );
}

export function SettingRow({
  title,
  help,
  meta,
  stacked = false,
  icon,
  children,
}: {
  title: string;
  help?: string;
  meta?: ReactNode;
  stacked?: boolean;
  icon?: ReactNode;
  children?: ReactNode;
}) {
  const text = (
    <div className="cc-setting-text">
      <div className="cc-setting-head">
        <span className="cc-setting-title">{title}</span>
        {meta !== undefined && <span className="cc-setting-meta">{meta}</span>}
      </div>
      {help && <span className="cc-setting-help">{help}</span>}
    </div>
  );
  return (
    <div className={`cc-setting-row${stacked ? " is-stacked" : ""}`}>
      {icon ? (
        <div className="cc-setting-lead">
          <span className="cc-row-icon" aria-hidden="true">
            {icon}
          </span>
          {text}
        </div>
      ) : (
        text
      )}
      {children !== undefined && <div>{children}</div>}
    </div>
  );
}
