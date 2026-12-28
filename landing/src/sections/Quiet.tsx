import { Minus, Square, X } from "@phosphor-icons/react";
import { useRef, useState } from "react";
import { useVisible } from "../lib/hooks";
import type { Wall } from "../scene/walls";
import { da } from "../shared/i18n/da";

const copy = da.quiet;

export function Quiet({ wall }: { wall: Wall }) {
  const [covered, setCovered] = useState(false);
  const screen = useRef<HTMLDivElement>(null);
  const visible = useVisible(screen);

  return (
    <section className="quiet" aria-labelledby="quiet-title">
      <div ref={screen} className={`quiet-screen${covered ? " is-covered" : ""}${visible ? "" : " is-away"}`}>
        <img src={wall.src} alt="" loading="lazy" />
        <div className="quiet-game" inert={!covered}>
          <header className="win-bar">
            <span>{copy.game}</span>
            <button type="button" aria-label={`${da.windows.minimize}: ${copy.game}`} onClick={() => setCovered(false)}>
              <Minus aria-hidden="true" />
            </button>
            <button type="button" aria-label={`${da.windows.restore}: ${copy.game}`} onClick={() => setCovered(false)}>
              <Square aria-hidden="true" />
            </button>
            <button type="button" className="win-close" aria-label={`${da.windows.close}: ${copy.game}`} onClick={() => setCovered(false)}>
              <X aria-hidden="true" />
            </button>
          </header>
          <Board />
        </div>
      </div>
      <div className="quiet-text">
        <h2 id="quiet-title">{copy.title}</h2>
        <p>{copy.text}</p>
        <button type="button" role="switch" className="switch" aria-checked={covered} onClick={() => setCovered((v) => !v)}>
          <span aria-hidden="true" />
          {copy.toggle}
        </button>
        <p className="quiet-status" role="status">{covered ? copy.paused : copy.running}</p>
      </div>
    </section>
  );
}

// Stillingen efter 1. e4 e5 2. Sf3 Sc6 3. Lb5.
const ROWS = ["r.bqkbnr", "pppp.ppp", "..n.....", ".B..p...", "....P...", ".....N..", "PPPP.PPP", "RNBQK..R"];
const PIECES: Record<string, string> = { k: "♚", q: "♛", r: "♜", b: "♝", n: "♞", p: "♟︎" };

function Board() {
  return (
    <div className="board" aria-hidden="true">
      {ROWS.join("").split("").map((piece, i) => (
        <i key={i} className={(Math.floor(i / 8) + i) % 2 ? "is-dark" : undefined}>
          {piece !== "." && <b className={piece === piece.toUpperCase() ? "is-white" : undefined}>{PIECES[piece.toLowerCase()]}</b>}
        </i>
      ))}
    </div>
  );
}
