import { useState } from "react";
import { Story, Tour, Icon } from "./components/Story";
import { Setups } from "./components/Setups";
import { DOWNLOAD, REPO, useRelease } from "./lib/hooks";
import { SPRITE } from "./lib/sprite";
import { copy } from "./shared/i18n/da";
import logo from "./assets/logo.png";

export function Download() {
  return (
    <a className="button primary" href={DOWNLOAD}>
      <svg width="17" height="17" viewBox="0 0 20 20" fill="currentColor" aria-hidden="true">
        <path d="M0 0h9v9H0zM11 0h9v9h-9zM0 11h9v9H0zM11 11h9v9h-9z" />
      </svg>
      {copy.windows}
    </a>
  );
}

export default function App() {
  const { data } = useRelease();
  const [tour, setTour] = useState(false);

  return (
    <>
      <svg width="0" height="0" style={{ position: "absolute" }} aria-hidden="true" dangerouslySetInnerHTML={{ __html: SPRITE }} />
      <a className="skip" href="#content">{copy.skip}</a>
      <header className="top">
        <a className="brand" href="#top">
          <svg width="28" height="28" viewBox="0 0 28 28" fill="currentColor" aria-hidden="true">
            <rect width="12.5" height="12.5" rx="3"/><rect x="15.5" width="12.5" height="12.5" rx="3"/>
            <rect y="15.5" width="28" height="12.5" rx="3"/>
          </svg>
          Open Dock
        </a>
        <nav aria-label={copy.nav}>
          <a href="#widgets">{copy.widgets}</a>
          <a href="#faq">{copy.questions}</a>
          <a href={REPO}>GitHub <Icon name="external" size={16} /></a>
          <a className="button glass-button" href={DOWNLOAD}><Icon name="download" size={16} />{copy.download}</a>
        </nav>
      </header>
      <main id="content">
        <Story>
          <h1>{copy.title[0]}<br />{copy.title[1]}</h1>
          <p className="intro">{copy.intro}</p>
          <div className="actions">
            <Download />
            <button type="button" className="button glass-button" onClick={() => setTour(true)} aria-haspopup="dialog">
              <Icon name="play" size={18}/>{copy.show}
            </button>
          </div>
          <p className="meta-line">{copy.meta}</p>
        </Story>
        <Setups />
        <section className="faq wrap" id="faq" aria-labelledby="questions">
          <h2 id="questions">{copy.questions}</h2>
          <div>
            {copy.faq.map(([q, a]) => (
              <details key={q}>
                <summary>{q}<Icon name="plus" /></summary>
                <p>{a}</p>
              </details>
            ))}
          </div>
        </section>
        <section className="final" aria-label="Open Dock">
          <img src={logo} width={72} height={72} alt="" loading="lazy" />
          <h2>Open Dock</h2>
          <Download />
          <p className="meta-line">
            {data ? [`v${data.version}`, data.sizeMb && `${data.sizeMb} MB`, data.published].filter(Boolean).join(" · ") : copy.meta}
          </p>
        </section>
      </main>
      <footer className="foot wrap">
        <a href="#top">Open Dock ↑</a>
        <a href={`${REPO}/releases`}>{copy.versions}</a>
        <a href={`${REPO}/blob/main/LICENSE`}>{copy.license}</a>
        <a href={`${REPO}#readme`}>{copy.guide}</a>
      </footer>
      {tour && <Tour onClose={() => setTour(false)} />}
    </>
  );
}
