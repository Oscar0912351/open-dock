import { Story } from "./components/Story";
import { Setups } from "./components/Setups";
import { DOWNLOAD, REPO, useRelease } from "./lib/hooks";
import { SPRITE } from "./lib/sprite";
import logo from "./assets/logo.png";
import finalBg from "./assets/monolith-towers.webp";

const FACTS: [string, string][] = [
  ["No account", "Install it and you're done."],
  ["No tracking", "Open Dock doesn't collect anything about you."],
  ["Easy on your PC", "The wallpaper pauses when it's covered, in full screen, on battery and when your PC is locked."],
  ["Free and open source", "MIT licensed. All the code is on GitHub."],
];

export default function App() {
  const rel = useRelease();
  const r = rel.status === "ok" ? rel.data : null;
  const ver = r ? `v${r.version}${r.sizeMb ? ` · ${r.sizeMb} MB` : ""}` : "Windows 10 & 11";

  return (
    <>
      <svg width="0" height="0" style={{ position: "absolute" }} aria-hidden="true" dangerouslySetInnerHTML={{ __html: SPRITE }} />
      <a className="skip" href="#content">Skip to content</a>

      <header className="top">
        <a href="#" className="top-brand" aria-label="Open Dock, back to top">
          <img src={logo} alt="" width={28} height={28} />
          Open Dock
        </a>
        <nav aria-label="Sections">
          <a href="#examples">Examples</a>
          <a href={REPO}>GitHub</a>
          <a href={DOWNLOAD} className="top-cta">Download</a>
        </nav>
      </header>

      <main id="content">
        <Story
          hero={<>
            <p className="eyebrow">Free for Windows 10 and 11</p>
            <h1>Widgets for your Windows desktop.</h1>
            <p className="hero-lead">A clock, the weather, your music and notes, right on your wallpaper. They stay behind your windows, so they never get in the way.</p>
            <div className="ctas">
              <a className="btn-solid" href={DOWNLOAD}><WinGlyph /> Download for Windows <span className="btn-meta">{ver}</span></a>
            </div>
            <p className="honest">Running live in your browser, not a video. The music is an example.</p>
          </>}
        />

        <Setups />

        <section className="facts" aria-label="The short version">
          {FACTS.map(([h, t]) => (
            <div key={h} className="fact"><b>{h}</b><p>{t}</p></div>
          ))}
        </section>

        <section className="final" aria-labelledby="final-h">
          <img src={finalBg} alt="" className="final-bg" loading="lazy" />
          <div className="final-copy">
            <img src={logo} alt="" width={64} height={64} className="final-logo" />
            <h2 id="final-h">Try it on your own desktop.</h2>
            <a className="btn-solid big" href={DOWNLOAD}><WinGlyph /> Download Open Dock <span className="btn-meta">{ver}</span></a>
            <p className="final-meta">
              Windows 10 and 11 · 64-bit · Free{r ? ` · Released ${r.published}` : ""} · <a href={`${REPO}/releases`}>All releases</a>
            </p>
          </div>
        </section>
      </main>

      <footer className="foot">
        <span>Open Dock</span>
        <span><a href={REPO}>GitHub</a> · <a href={`${REPO}/blob/main/LICENSE`}>License</a> · <a href={`${REPO}/blob/main/README.md`}>README</a></span>
      </footer>
    </>
  );
}

function WinGlyph() {
  return (
    <svg width="16" height="16" viewBox="0 0 24 24" aria-hidden="true" fill="currentColor">
      <rect x="2" y="2" width="9.5" height="9.5" rx="1" /><rect x="12.5" y="2" width="9.5" height="9.5" rx="1" />
      <rect x="2" y="12.5" width="9.5" height="9.5" rx="1" /><rect x="12.5" y="12.5" width="9.5" height="9.5" rx="1" />
    </svg>
  );
}
