import { DownloadSimple, GithubLogo } from "@phosphor-icons/react";
import type { ReleaseInfo } from "../hooks/useLatestRelease";
import { REPO_URL } from "../hooks/useLatestRelease";
import logo from "../assets/logo.png";

const LINKS = [
  { href: "#glass", label: "Glass" },
  { href: "#control-center", label: "Control Center" },
  { href: "#architecture", label: "Architecture" },
  { href: "#widgets", label: "Widgets" },
];

export default function Navbar({ release }: { release: ReleaseInfo }) {
  return (
    <nav className="navbar" aria-label="Primary">
      <a className="navbar-brand" href="#top" aria-label="Open Dock home">
        <img src={logo} alt="" width={22} height={22} />
        Open Dock
      </a>
      <div className="navbar-links">
        {LINKS.map((l) => (
          <a key={l.href} href={l.href}>
            {l.label}
          </a>
        ))}
      </div>
      <div className="navbar-actions">
        <a className="btn btn-ghost" href={REPO_URL} target="_blank" rel="noreferrer">
          <GithubLogo size={15} weight="bold" aria-hidden />
          GitHub
        </a>
        <a className="btn btn-primary" href={release.downloadUrl}>
          <DownloadSimple size={15} weight="bold" aria-hidden />
          Download
        </a>
      </div>
    </nav>
  );
}
