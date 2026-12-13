import {
  Check,
  GearSix,
  Image,
  Minus,
  Monitor,
  Square,
  SquaresFour,
  X,
} from "@phosphor-icons/react";
import { useId } from "react";
import type { ControlTheme, Layer } from "../../../shared/bindings";
import { formatTime } from "../../../shared/format";
import { t } from "../../../shared/i18n";
import { DockLogo } from "../../../shared/icons/DockLogo";
import { useClock } from "../../../widget/kinds/clock/useClock";

function MiniWindow() {
  return (
    <span className="cc-mini-window">
      <span className="cc-mini-nav">
        <strong>
          <DockLogo size={12} />
          {t("app.name")}
        </strong>
        <span>
          <SquaresFour />
          {t("nav.gallery")}
        </span>
        <span>
          <Monitor />
          {t("nav.desktop")}
        </span>
        <span className="is-current">
          <Image />
          {t("nav.wallpapers")}
        </span>
        <span>
          <GearSix />
          {t("nav.settings")}
        </span>
      </span>
      <span className="cc-mini-content">
        <span>
          <Minus />
          <Square />
          <X />
        </span>
        <strong>{t("nav.wallpapers")}</strong>
        <span className="cc-mini-images">
          <i />
          <i />
          <i />
        </span>
      </span>
    </span>
  );
}

interface PreviewChoiceProps<T> {
  title: string;
  description: string;
  value: T | null;
  options: { value: T; label: string }[];
  onChange: (value: T) => void;
}

export function PreviewChoice<T extends ControlTheme | Layer>({
  title,
  description,
  value,
  options,
  onChange,
}: PreviewChoiceProps<T>) {
  const name = useId();
  const showClock = options.some((option) => option.value === "desktop");
  const now = useClock(false, showClock);

  return (
    <fieldset className="cc-preview-choice" aria-describedby={`${name}-description`}>
      <legend>{title}</legend>
      <p id={`${name}-description`}>{description}</p>
      <div className="cc-preview-options">
        {options.map((option) => (
          <label key={option.value}>
            <input
              type="radio"
              name={name}
              value={option.value}
              checked={value === option.value}
              onChange={() => onChange(option.value)}
            />
            <span
              className="cc-preview-scene"
              data-ui-theme={showClock ? undefined : option.value}
              data-layer={showClock ? option.value : undefined}
              aria-hidden="true"
            >
              <MiniWindow />
              {showClock && <span className="cc-mini-clock">{formatTime(now)}</span>}
            </span>
            <span className="cc-preview-label">
              {option.label}
              <span aria-hidden="true">
                <Check size={14} weight="bold" />
              </span>
            </span>
          </label>
        ))}
      </div>
    </fieldset>
  );
}
