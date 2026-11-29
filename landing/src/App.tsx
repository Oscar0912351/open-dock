import { ArrowUpRight, DownloadSimple } from "@phosphor-icons/react";
import amberDunes from "./assets/amber-dunes.webp";
import desktopWaves from "./assets/desktop-waves.webp";
import logo from "./assets/logo.png";
import widgetGallery from "./assets/widget-gallery.webp";
import { DOWNLOAD_URL, RELEASE_URL, REPO_URL, useLatestRelease } from "./hooks/useLatestRelease";

const PLATFORM = "Windows 10 & 11 (64-bit)";

function DownloadLink() {
  return (
    <a className="download-link" href={DOWNLOAD_URL}>
      <DownloadSimple size={18} aria-hidden="true" />
      Download for Windows
    </a>
  );
}

export default function App() {
  const release = useLatestRelease();

  return (
    <>
      <a className="skip-link" href="#main">Skip to content</a>
      <header className="masthead wrap" id="top">
        <a className="brand" href="#top">
          <img src={logo} width={32} height={32} alt="" />
          Open Dock
        </a>
        <nav aria-label="Main navigation">
          <a href="#widgets">Widgets</a>
          <a href="#wallpapers">Wallpapers</a>
          <a href={REPO_URL}>GitHub <ArrowUpRight size={14} aria-hidden="true" /></a>
        </nav>
      </header>

      <main id="main" tabIndex={-1}>
        <section className="hero wrap" aria-labelledby="hero-title">
          <div className="hero-copy">
            <h1 id="hero-title">
              <span>Make Windows</span>{" "}
              <span>feel like yours.</span>
            </h1>
            <p>Glass widgets and live wallpapers for your Windows desktop.</p>
            <div className="hero-download">
              <DownloadLink />
              <span className="meta">{PLATFORM}</span>
            </div>
          </div>

          <figure className="desktop-shot">
            <img
              src={desktopWaves}
              width={980}
              height={760}
              fetchPriority="high"
              alt="Open Dock's system, media and clock widgets over an ocean wallpaper"
            />
            <figcaption className="image-note">
              <span>Open Dock on Windows</span>
              <span>Calm Ocean Swell</span>
            </figcaption>
          </figure>
        </section>

        <section className="widgets wrap" id="widgets" aria-labelledby="widgets-title">
          <div className="widgets-copy">
            <h2 id="widgets-title">Widgets that stay out of the way.</h2>
            <p>
              Keep your clock, music, weather and system stats on the desktop,
              behind your open windows. Use them on their own or group them into a dock.
            </p>
            <p className="shortcut">
              <kbd>Ctrl</kbd> + <kbd>Alt</kbd> + <kbd>E</kbd> to rearrange your layout.
            </p>
          </div>
          <figure className="gallery-shot">
            <img
              src={widgetGallery}
              width={1120}
              height={720}
              loading="lazy"
              decoding="async"
              alt="Open Dock Control Center showing the All-in-One Box and Mini Trio widget layouts"
            />
            <figcaption className="image-note">The widget gallery in Open Dock</figcaption>
          </figure>
        </section>

        <section className="wallpapers" id="wallpapers" aria-labelledby="wallpapers-title">
          <div className="wallpapers-copy wrap">
            <h2 id="wallpapers-title">A wallpaper<br />that moves.</h2>
            <p>
              Pick a built-in scene or use your own video.
              Open Dock pauses the wallpaper when a fullscreen app covers it.
            </p>
          </div>
          <figure className="wallpaper-shot">
            <img
              src={amberDunes}
              width={1280}
              height={720}
              loading="lazy"
              decoding="async"
              alt="Soft layers of golden sand with a pale sky above"
            />
            <figcaption className="image-note wrap">Amber Dunes &middot; still from a built-in scene</figcaption>
          </figure>
        </section>
      </main>

      <footer className="site-footer">
        <div className="wrap">
          <div className="footer-main">
            <div>
              <h2>Get Open Dock.</h2>
              <p>Free and open source. No account or analytics.</p>
            </div>
            <div className="footer-download">
              <DownloadLink />
              <span className="meta">{release ?? PLATFORM}</span>
            </div>
          </div>
          <div className="footer-links">
            <a href={`${REPO_URL}/blob/main/LICENSE`}>MIT License</a>
            <a href={RELEASE_URL}>Release notes <ArrowUpRight size={14} aria-hidden="true" /></a>
            <a href={REPO_URL}>Source code <ArrowUpRight size={14} aria-hidden="true" /></a>
          </div>
        </div>
      </footer>
    </>
  );
}
