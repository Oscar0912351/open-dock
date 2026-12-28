import { da } from "./shared/i18n/da";
import { DOWNLOAD } from "./lib/hooks";

export function Mark({ size = 20 }: { size?: number }) {
  return (
    <svg width={size} height={size} viewBox="0 0 28 28" fill="currentColor" aria-hidden="true">
      <rect width="12.5" height="12.5" rx="3" />
      <rect x="15.5" width="12.5" height="12.5" rx="3" />
      <rect y="15.5" width="28" height="12.5" rx="3" />
    </svg>
  );
}

export function Download() {
  return (
    <a className="btn btn-primary" href={DOWNLOAD}>
      <svg width="16" height="16" viewBox="0 0 20 20" fill="currentColor" aria-hidden="true">
        <path d="M0 0h9v9H0zM11 0h9v9h-9zM0 11h9v9H0zM11 11h9v9h-9z" />
      </svg>
      {da.download}
    </a>
  );
}
