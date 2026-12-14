import { useState } from "react";
import { useMedia } from "../lib/hooks";
import { copy } from "../shared/i18n/da";
import { Screen, WALLS, type Placed, type Scene, type Theme, type WallId } from "./Screen";
import { ClockM, ClockPill, DiscordM, FocusS, Ic, NoteL, PlayerM, PlayerPill, SystemM } from "./widgets";

type Setup = { wall: WallId; theme: Theme; widgets: Placed[] };
const setups: Setup[] = [
  {
    wall: "glacier", theme: "laerk",
    widgets: [
      { id: "clock", kind: "clockM", x: 660, y: 180 },
      { id: "system", kind: "systemM", x: 660, y: 324 },
      { id: "checklist", kind: "noteL", x: 948, y: 180 },
    ],
  },
  {
    wall: "earth", theme: "grafit",
    widgets: [
      { id: "clock", kind: "clockM", x: 84, y: 192 },
      { id: "player", kind: "playerM", x: 84, y: 336 },
      { id: "discord", kind: "discordM", x: 84, y: 480 },
    ],
  },
  {
    wall: "facade", theme: "aurora",
    widgets: [
      { id: "checklist", kind: "noteL", x: 504, y: 108 },
      { id: "clock", kind: "clockS", x: 504, y: 396 },
      { id: "focus", kind: "focusS", x: 648, y: 396 },
    ],
  },
  {
    wall: "towers", theme: "grafit",
    widgets: [
      { id: "clock", kind: "clockPill", x: 996, y: 84 },
      { id: "player", kind: "playerPill", x: 996, y: 144 },
    ],
  },
];

const sceneFor = (index: number, round = 0): Scene => ({
  ...setups[index], round, player: "play",
  note: { state: "closed", x: 300, y: 130, max: false }, cc: "closed", edit: false, selected: null, menu: null,
});

export function Setups() {
  const narrow = useMedia("(max-width: 760px)");
  const [index, setIndex] = useState(0);
  const [scene, setScene] = useState(() => sceneFor(0));
  const pick = (i: number) => {
    setIndex(i);
    setScene(s => sceneFor(i, s.round + 1));
  };

  return (
    <section id="widgets" className="setups wrap" aria-labelledby="examples">
      <div className="setups-head">
        <h2 id="examples">{copy.explore}</h2>
        <p>{copy.exploreIntro} <span className="fine-only">{copy.drag}</span></p>
      </div>
      <div className="setups-tabs" role="group" aria-label={copy.explore}>
        {copy.setups.map((name, i) => <button key={name} type="button" aria-pressed={i === index} onClick={() => pick(i)}>{name}</button>)}
        {!narrow && <button type="button" title={copy.resetLayout} aria-label={copy.resetLayout} onClick={() => pick(index)}><Ic id="i-reset" s={18} /></button>}
      </div>
      <div className="setups-stage">
        {narrow ? (
          <div className={`mobile-scene theme-${scene.theme}`} style={{ backgroundImage: `url(${WALLS[scene.wall].src})` }} key={scene.round}>
            {index === 0 && <><ClockM /><SystemM /><NoteL /></>}
            {index === 1 && <><ClockM /><PlayerM /><DiscordM /></>}
            {index === 2 && <><NoteL /><FocusS /></>}
            {index === 3 && <><ClockPill /><PlayerPill /></>}
          </div>
        ) : (
          <Screen scene={scene} setScene={setScene} label={copy.setups[index]} />
        )}
      </div>
    </section>
  );
}
