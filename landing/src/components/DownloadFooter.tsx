import { ArrowUpRight, DownloadSimple, ShieldCheck } from "@phosphor-icons/react";
import type { ReleaseInfo } from "../hooks/useLatestRelease";
import { REPO_URL } from "../hooks/useLatestRelease";
import logo from "../assets/logo.png";

export default function DownloadFooter({ release }: { release: ReleaseInfo }) {
  return (
    <>
      <section className="final-cta" aria-label="Download Open Dock">
        <div className="wrap">
          <h2 data-reveal>
            A quieter, sharper
            <br />
            Windows desktop.
          </h2>
          <p className="sub" data-reveal data-reveal-delay="80">
            Open source under MIT. Signed NSIS installer for Windows 10 &amp; 11 (x64).
          </p>
          <div className="ctas" data-reveal data-reveal-delay="160">
            <a className="btn btn-primary btn-lg" href={release.downloadUrl}>
              <DownloadSimple size={17} weight="bold" aria-hidden />
              Download Open Dock
              <span className="btn-size">v{release.version}</span>
            </a>
            <a
              className="btn btn-ghost btn-lg"
              href={release.releaseUrl}
              target="_blank"
              rel="noreferrer"
            >
              Browse on GitHub
              <ArrowUpRight size={15} weight="bold" aria-hidden />
            </a>
          </div>
          <div data-reveal data-reveal-delay="240">
            <span className="verify-note">
              <ShieldCheck size={14} weight="bold" aria-hidden />
              Ed25519-signed manifest verified against SHA-256 on every update.
            </span>
          </div>
        </div>
      </section>

      <footer>
        <div className="wrap footer-inner">
          <div className="footer-brand">
            <img src={logo} alt="" width={20} height={20} />
            Open Dock
            <span>MIT License</span>
          </div>
          <nav className="footer-links" aria-label="Footer">
            <a href={REPO_URL} target="_blank" rel="noreferrer">
              GitHub
            </a>
            <a href={`${REPO_URL}/releases`} target="_blank" rel="noreferrer">
              Releases
            </a>
            <a href={`${REPO_URL}/blob/main/ROADMAP.md`} target="_blank" rel="noreferrer">
              Roadmap
            </a>
            <a href="https://ossidev.dk" target="_blank" rel="noreferrer">
              OSSI Ecosystem
            </a>
          </nav>
        </div>
      </footer>
    </>
  );
}
