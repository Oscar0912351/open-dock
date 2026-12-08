# Security Policy

## Reporting a Vulnerability

If you discover a security issue in **Open Dock** (for example, an IPC/CSP bypass, path traversal in wallpaper/asset loading, privilege-escalation hazard, or Win32 handle issue), please **do not open a public GitHub issue**.

Instead, report it privately via **GitHub Security Advisories** (`Security` → `Advisories` → `Report a vulnerability` on this repository). Please include reproduction steps, affected Windows version, and impact assessment.

## Security Architecture Notes

- **No accounts of ours & zero telemetry:** Open Dock never collects analytics, crash dumps, or user identifiers, and there is no Open Dock account system. The only account in play is the user's *own* optional Discord OAuth connection (used to show call participants and control mic/speakers from the widget) — it is entirely opt-in, and without it the Discord widget falls back to passive, local microphone-activity detection.
- **Strict Rust-only network boundary:** Frontend WebViews enforce a restrictive Tauri CSP (`script-src 'self'`, no external `fetch`/`connect-src`). All outbound HTTP calls execute exclusively in Rust (`reqwest` with Windows native SChannel TLS) and only where a feature requires it:
  - Weather geocoding & forecasts via [Open-Meteo](https://open-meteo.com/) / [MET Norway](https://www.met.no/).
  - On-demand caching of user-selected curated 4K wallpapers (`images.unsplash.com`) into `$APPCACHE/wallpapers/`.
  - Update checks and installer downloads via GitHub Releases (`github.com` / `objects.githubusercontent.com`), restricted to GitHub hosts and verified with SHA-256 plus a detached ed25519 signature before install.
  - The optional Discord RPC connection (`discord.com`, `cdn.discordapp.com`) — either with the user's own Discord application credentials (stored DPAPI-encrypted) or proxied via `ossidev.dk` so no client secret lives in the app.
  - Song-duration lookup for browser media that does not report a duration via GSMTC (`youtube.com`): the track title and artist are sent as a search query. This fallback is documented in `DECISIONS.md`.
- **Local-only agent sources:** The `Agents` widget reads local databases and log files of installed coding agents (read-only SQLite connections) and scans running process names. Nothing is uploaded. The exact paths are listed in Settings, where the reading can also be turned off entirely.
- **Update integrity:** Updates are plain NSIS installers hosted on GitHub Releases. They are only installed after passing both a SHA-256 digest match and a compile-time-pinned ed25519 detached-signature verification; downloads are restricted to `https` URLs on GitHub hosts.
- **Optional UAC elevation for hardware sensors:** `src-tauri/src/elevation.rs` supports auto-elevating at startup to enable ring-0 CPU package temperature reading via `OpenDock.CpuSensors.exe` (when the separately installed PawnIO driver is present). If UAC is declined, Open Dock runs unprivileged and cleanly omits CPU temperature.
- **Pinned upstream sensor binaries:** Every third-party DLL in `src-tauri/resources/cpu-sensor/` is verified against its pinned SHA-256 checksum inside `src-tauri/build.rs` against `libraries.json` at compile time.
- **Dependency hygiene:** `cargo deny check` is run before every push against the RustSec advisory database, a license allow-list, and a crates.io-only source policy (`src-tauri/deny.toml`).
