import { useId, useRef, useState, type KeyboardEvent } from "react";
import type { WidgetSize } from "../../../src/shared/bindings";
import { WIDGET_REGISTRY, type FreeWidgetKind } from "../../../src/widget/registry";
import { WIDGET_SIZES } from "../../../src/widget/WidgetShell";
import { DemoWidget } from "../demo/Demo";
import { useMedia, useSize } from "../lib/hooks";
import type { Wall } from "../scene/walls";
import { da } from "../shared/i18n/da";

const copy = da.index;
const KINDS = Object.keys(copy.items) as FreeWidgetKind[];
const THEMES = Object.keys(copy.themes) as (keyof typeof copy.themes)[];

function Choice<T extends string>({ legend, options, value, label, onChange }: {
  legend: string;
  options: readonly T[];
  value: T;
  label: (option: T) => string;
  onChange: (option: T) => void;
}) {
  const name = useId();
  return (
    <fieldset className="choice">
      <legend>{legend}</legend>
      {options.map((option) => (
        <label key={option}>
          <input type="radio" name={name} checked={option === value} onChange={() => onChange(option)} />
          <span>{label(option)}</span>
        </label>
      ))}
    </fieldset>
  );
}

function Panel({ kind, wall, size, theme, onSize, onTheme }: {
  kind: FreeWidgetKind;
  wall: Wall;
  size: WidgetSize;
  theme: keyof typeof copy.themes;
  onSize: (size: WidgetSize) => void;
  onTheme: (theme: keyof typeof copy.themes) => void;
}) {
  const stage = useRef<HTMLDivElement>(null);
  const area = useSize(stage);
  const base = WIDGET_SIZES[size];
  const u = Math.min(2, (area.width - 32) / base.width, (area.height - 48) / base.height);

  return (
    <>
      <div ref={stage} className="stage" data-plate={wall.focus} style={{ backgroundImage: `url("${wall.src}")`, backgroundPosition: `50% ${wall.focus * 100}%` }}>
        {u > 0 && <DemoWidget key={kind} kind={kind} size={size} theme={theme} wall={wall} u={u} />}
      </div>
      <div className="stage-foot">
        <p>{copy.items[kind].text}</p>
        <Choice legend={copy.size} options={WIDGET_REGISTRY[kind].allowedSizes} value={size}
          label={(option) => copy.sizes[option]} onChange={onSize} />
        <Choice legend={copy.glass} options={THEMES} value={theme}
          label={(option) => copy.themes[option]} onChange={onTheme} />
      </div>
    </>
  );
}

export function WidgetIndex({ wall }: { wall: Wall }) {
  const narrow = useMedia("(max-width: 800px)");
  const [kind, setKind] = useState<FreeWidgetKind | null>("clock");
  const [sizes, setSizes] = useState<Partial<Record<FreeWidgetKind, WidgetSize>>>({});
  const [picked, setTheme] = useState<keyof typeof copy.themes | null>(null);
  const theme = picked ?? wall.glass;
  const tabs = useRef<HTMLDivElement>(null);
  const selected = kind ?? "clock";

  const panel = (current: FreeWidgetKind) => (
    <Panel kind={current} wall={wall} theme={theme} onTheme={setTheme}
      size={sizes[current] ?? WIDGET_REGISTRY[current].defaultSize}
      onSize={(size) => setSizes((prev) => ({ ...prev, [current]: size }))} />
  );

  const onKeyDown = (event: KeyboardEvent) => {
    const step = { ArrowDown: 1, ArrowRight: 1, ArrowUp: -1, ArrowLeft: -1 }[event.key];
    const index = KINDS.indexOf(selected);
    const next = event.key === "Home" ? 0 : event.key === "End" ? KINDS.length - 1
      : step ? (index + step + KINDS.length) % KINDS.length : null;
    if (next === null) return;
    event.preventDefault();
    setKind(KINDS[next]!);
    tabs.current?.querySelectorAll("button")[next]?.focus();
  };

  const name = (item: FreeWidgetKind) => copy.items[item].name;

  return (
    <section className="index" id="widgets" aria-labelledby="index-title">
      <h2 id="index-title">{copy.title}</h2>
      {narrow ? (
        <div className="index-acc">
          {KINDS.map((item) => (
            <div key={item}>
              <h3>
                <button type="button" className="index-name" aria-expanded={item === kind}
                  onClick={() => setKind(item === kind ? null : item)}>
                  {name(item)}
                </button>
              </h3>
              {item === kind && <div className="index-panel">{panel(item)}</div>}
            </div>
          ))}
        </div>
      ) : (
        <div className="index-split">
          <div ref={tabs} className="index-tabs" role="tablist" aria-label={copy.list} aria-orientation="vertical" onKeyDown={onKeyDown}>
            {KINDS.map((item) => (
              <button key={item} type="button" role="tab" id={`tab-${item}`} className="index-name"
                aria-selected={item === selected} aria-controls="index-panel" tabIndex={item === selected ? 0 : -1}
                onClick={() => setKind(item)}
                onPointerEnter={(event) => event.pointerType === "mouse" && setKind(item)}>
                {name(item)}
              </button>
            ))}
          </div>
          <div className="index-panel" id="index-panel" role="tabpanel" aria-labelledby={`tab-${selected}`}>
            {panel(selected)}
          </div>
        </div>
      )}
    </section>
  );
}
