import { ArrowUpRight, DownloadSimple } from "@phosphor-icons/react";
import alpineValley from "./assets/alpine-valley.webp";
import curvedFacade from "./assets/curved-facade.webp";
import deepNightSky from "./assets/deep-night-sky.webp";
import desktopWaves from "./assets/desktop-waves.webp";
import logo from "./assets/logo.png";
import widgetGallery from "./assets/widget-gallery.webp";
import { DOWNLOAD_URL, RELEASE_URL, REPO_URL, useLatestRelease } from "./hooks/useLatestRelease";

const PLATFORM = "Windows 10 & 11 (64-bit)";

const WALLPAPERS = [
  { title: "Alpine Valley", image: alpineValley, width: 1440, height: 810, alt: "A forested valley between mountain ranges" },
  { title: "Curved Facade", image: curvedFacade, width: 640, height: 360, alt: "Curved red brick walls against a blue sky" },
  { title: "Deep Night Sky (OLED)", image: deepNightSky, width: 640, height: 360, alt: "A field of stars on a deep black sky" },
];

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

        <section className="wallpapers wrap" id="wallpapers" aria-labelledby="wallpapers-title">
          <div className="wallpapers-copy">
            <h2 id="wallpapers-title">Wallpapers</h2>
            <p>
              Pick a photo from the collection, or import your own video as a live wallpaper.
            </p>
          </div>
          <div className="wallpaper-gallery">
            {WALLPAPERS.map(({ title, image, width, height, alt }) => (
              <figure className="wallpaper-shot" key={title}>
                <div className="wallpaper-frame">
                  <img src={image} width={width} height={height} loading="lazy" decoding="async" alt={alt} />
                </div>
                <figcaption className="image-note">{title}</figcaption>
              </figure>
            ))}
          </div>
        </section>
      </main>

      <footer className="site-footer wrap">
        <div className="footer-download">
          <DownloadLink />
          <div className="footer-meta meta">
            <span>{PLATFORM}</span>
            {release && <span>{release}</span>}
          </div>
        </div>
        <nav className="footer-links" aria-label="Project links">
          <a href={`${REPO_URL}/blob/main/LICENSE`}>MIT License</a>
          <a href={RELEASE_URL}>Releases <ArrowUpRight size={14} aria-hidden="true" /></a>
          <a href={REPO_URL}>Source code <ArrowUpRight size={14} aria-hidden="true" /></a>
        </nav>
      </footer>
    </>
  );
}
