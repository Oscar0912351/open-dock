import { Fragment } from "react";
import { Download } from "../components";
import { REPO, useRelease } from "../lib/hooks";
import { da } from "../shared/i18n/da";

export function Faq() {
  return (
    <section className="faq" id="spoergsmaal" aria-labelledby="faq-title">
      <h2 id="faq-title">{da.faq.title}</h2>
      <div>
        {da.faq.items.map(([question, answer]) => (
          <details key={question}>
            <summary>{question}</summary>
            <p>{answer}</p>
          </details>
        ))}
      </div>
    </section>
  );
}

export function Ending() {
  const release = useRelease();
  return (
    <footer className="ending">
      <h2>{da.ending.title.map((part) => <Fragment key={part}><span>{part}</span> </Fragment>)}</h2>
      <Download />
      <p>{release ? da.ending.release(release.version, release.sizeMb, release.published) : da.ending.fallback}</p>
      <ul>
        <li><a href={`${REPO}/releases`}>{da.ending.versions}</a></li>
        <li><a href={`${REPO}/blob/main/LICENSE`}>{da.ending.license}</a></li>
        <li><a href={`${REPO}#readme`}>{da.ending.docs}</a></li>
      </ul>
    </footer>
  );
}
