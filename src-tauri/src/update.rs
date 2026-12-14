use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};
use tauri_specta::Event as _;

use base64::{engine::general_purpose::STANDARD as B64, Engine as _};
use ed25519_dalek::{Signature, VerifyingKey};
use parking_lot::Mutex;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use specta::Type;
use tauri::{AppHandle, Manager};

use crate::{
    config::schema::{ControlTheme, Language},
    error::AppError,
    state::AppState,
    util::unix_now_s,
};

const MANIFEST_URL: &str =
    "https://github.com/Oscar0912351/open-dock/releases/latest/download/latest.json";
const STARTUP_CHECK_DELAY: Duration = Duration::from_secs(15);
/// Appen kører typisk i dagevis. Ét lille manifest-kald i timen finder en ny
/// udgave uden genstart; mellem kaldene sover opgaven og koster ingenting.
const PERIODIC_CHECK_INTERVAL: Duration = Duration::from_secs(60 * 60);
/// Under en fuldskærmsapp (spil, film) udsættes tjekket og prøves igen senere.
const DEFERRED_CHECK_RETRY: Duration = Duration::from_secs(10 * 60);
/// Åbnes kontrolcentret, tjekkes der straks, hvis sidste forsøg er ældre end dette.
const OPEN_CHECK_MIN_AGE: Duration = Duration::from_secs(10 * 60);
/// Installeren er lille nok til at downloade på under et sekund — hold
/// download-staten synlig lidt, så indikatoren ikke blinker forbi uset.
const MIN_DOWNLOAD_DISPLAY: Duration = Duration::from_millis(1800);
/// Øvre grænse for en downloadet installer (beskytter mod ubegrænset RAM-forbrug).
const MAX_INSTALLER_BYTES: u64 = 200 * 1024 * 1024;

/// Offentlig ed25519-nøgle (hex) som opdateringssignaturer verificeres mod.
/// Indlejret ved compile-time — en angriber der kun kontrollerer GitHub-
/// releasen (manifest + installer) kan ikke fremstille en gyldig signatur
/// uden privatnøglen, som ligger på udviklerens maskine uden for repoet
/// (%USERPROFILE%/.open-dock/update-signing-key.pem). Nøglen genereres med
/// scripts/generate-update-key.mjs; mistes den, kan eksisterende installationer
/// ikke opdateres længere — behold en sikker backup af privatnøglen.
const UPDATE_PUBLIC_KEY_HEX: &str =
    "f8403449d1bc826bdd204d77cdf099e0a7a14069f1089b23f10cfa01266d33dc";

/// Cached result of the last update check, managed as Tauri state.
pub struct UpdateTracker {
    pub last: Mutex<Option<UpdateStatus>>,
    /// Verificeret, downloadet installer klar til silent install: (build_id, sti).
    pub staged: Mutex<Option<(i64, PathBuf)>>,
    /// Sandt mens et tjek eller en download er i gang — forhindrer dobbelt-arbejde.
    pub working: AtomicBool,
    /// Hvornår der sidst blev forsøgt et tjek (også et fejlet), så de
    /// automatiske tjek ikke falder oven i hinanden.
    pub last_attempt: Mutex<Option<Instant>>,
}

impl Default for UpdateTracker {
    fn default() -> Self {
        Self {
            last: Mutex::new(None),
            staged: Mutex::new(None),
            working: AtomicBool::new(false),
            last_attempt: Mutex::new(None),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ReleaseManifest {
    pub version: String,
    pub build_id: i64,
    pub url: String,
    pub sha256: String,
    /// Detached ed25519-signatur (base64) over installer-bytesene, lavet med
    /// privatnøglen ved release-tidspunktet. Manifestet er kun transport —
    /// tilliden kommer fra den indlejrede offentlige nøgle, ikke kanalen.
    #[serde(default)]
    pub signature: String,
    pub size: u64,
    #[serde(default)]
    pub notes: Option<String>,
    /// Ændringsnoter for dette og de seneste builds (nyeste først), samlet fra
    /// changes/*.md af scripts/build-release.mjs. Ikke dækket af signaturen —
    /// vises derfor kun som ren tekst og trimmes i sanitize_releases().
    #[serde(default, deserialize_with = "lenient_vec")]
    #[specta(type = Vec<ReleaseEntry>)]
    pub releases: Vec<ReleaseEntry>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum ChangeKind {
    New,
    Improved,
    Fixed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ReleaseChange {
    pub kind: ChangeKind,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ReleaseEntry {
    pub version: String,
    pub build_id: i64,
    #[serde(default, deserialize_with = "lenient_vec")]
    #[specta(type = Vec<ReleaseChange>)]
    pub changes: Vec<ReleaseChange>,
}

/// Hvad der er kommet til siden brugerens forrige build — vises én gang efter
/// en gennemført opdatering.
#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct WhatsNew {
    pub from_build_id: i64,
    pub to_build_id: i64,
    pub version: String,
    pub releases: Vec<ReleaseEntry>,
}

const MAX_RELEASES: usize = 10;
const MAX_CHANGES_PER_RELEASE: usize = 30;
const MAX_CHANGE_CHARS: usize = 400;

/// Et ukendt eller defekt element (fx en ny ChangeKind fra et senere build) må
/// aldrig vælte hele manifestet og dermed selve opdateringen — det springes over.
fn lenient_vec<'de, D, T>(deserializer: D) -> Result<Vec<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: serde::de::DeserializeOwned,
{
    let raw = serde_json::Value::deserialize(deserializer)?;
    let serde_json::Value::Array(items) = raw else {
        return Ok(Vec::new());
    };
    Ok(items
        .into_iter()
        .filter_map(|item| match serde_json::from_value(item) {
            Ok(value) => Some(value),
            Err(err) => {
                log::warn!(target: "update", "Springer ugyldigt element i ændringsnoter over: {err}");
                None
            }
        })
        .collect())
}

/// Trimmer og begrænser noterne fra et (usigneret) manifest: nyeste først, ét
/// entry pr. build, tomme linjer væk og hårde lofter på antal og længde.
fn sanitize_releases(releases: Vec<ReleaseEntry>) -> Vec<ReleaseEntry> {
    let mut out: Vec<ReleaseEntry> = Vec::new();
    for mut entry in releases {
        if entry.build_id <= 0 || out.iter().any(|e| e.build_id == entry.build_id) {
            continue;
        }
        entry.version = entry.version.trim().chars().take(32).collect();
        entry.changes = entry
            .changes
            .into_iter()
            .filter_map(|change| {
                let text: String = change
                    .text
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" ")
                    .chars()
                    .take(MAX_CHANGE_CHARS)
                    .collect();
                (!text.is_empty()).then_some(ReleaseChange {
                    kind: change.kind,
                    text,
                })
            })
            .take(MAX_CHANGES_PER_RELEASE)
            .collect();
        if !entry.changes.is_empty() {
            out.push(entry);
        }
    }
    out.sort_by_key(|entry| std::cmp::Reverse(entry.build_id));
    out.truncate(MAX_RELEASES);
    out
}

/// Builds nyere end `after` og højst `up_to` (inklusiv), nyeste først.
fn releases_between(releases: &[ReleaseEntry], after: i64, up_to: i64) -> Vec<ReleaseEntry> {
    releases
        .iter()
        .filter(|entry| entry.build_id > after && entry.build_id <= up_to)
        .cloned()
        .collect()
}

fn whats_new_path() -> PathBuf {
    crate::paths::data_root().join("whats-new.json")
}

/// Gemmer noterne for det build der er ved at blive installeret, så det nye
/// build kan vise dem efter genstart. Fejl her må ikke stoppe opdateringen.
fn persist_whats_new(manifest: &ReleaseManifest) {
    let Some(from) = local_build_id() else {
        return;
    };
    let releases = releases_between(&manifest.releases, from, manifest.build_id);
    if releases.is_empty() {
        let _ = fs::remove_file(whats_new_path());
        return;
    }
    let record = WhatsNew {
        from_build_id: from,
        to_build_id: manifest.build_id,
        version: manifest.version.clone(),
        releases,
    };
    let result = serde_json::to_vec_pretty(&record)
        .map_err(std::io::Error::other)
        .and_then(|bytes| crate::util::write_atomic(&whats_new_path(), &bytes));
    if let Err(err) = result {
        log::warn!(target: "update", "Kunne ikke gemme ændringsnoter til efter opdateringen: {err}");
    }
}

/// Noterne fra den seneste gennemførte opdatering, hvis de ikke er set endnu.
/// Kører appen stadig det gamle build (installationen slog fejl), vises intet.
pub fn whats_new() -> Option<WhatsNew> {
    let current = local_build_id()?;
    let path = whats_new_path();
    let bytes = match fs::read(&path) {
        Ok(bytes) => bytes,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return None,
        Err(err) => {
            log::warn!(target: "update", "Kunne ikke læse ændringsnoter {:?}: {err}", path);
            return None;
        }
    };
    let mut record: WhatsNew = match serde_json::from_slice(&bytes) {
        Ok(record) => record,
        Err(err) => {
            log::warn!(target: "update", "Ændringsnoter i {:?} er ugyldige og fjernes: {err}", path);
            let _ = fs::remove_file(&path);
            return None;
        }
    };
    if current < record.to_build_id {
        return None;
    }
    record.releases = sanitize_releases(releases_between(
        &record.releases,
        record.from_build_id,
        current,
    ));
    (!record.releases.is_empty()).then_some(record)
}

pub fn dismiss_whats_new() -> Result<(), AppError> {
    match fs::remove_file(whats_new_path()) {
        Ok(()) => Ok(()),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(err) => Err(AppError::Other(format!(
            "Kunne ikke gemme at noterne er set: {err}"
        ))),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum UpdateCheckState {
    /// Lokalt build uden build-id (dev/kilde-build) — opdateringstjek er slået fra.
    Dev,
    UpToDate,
    /// Et nyt build findes — download starter straks automatisk.
    Available,
    /// Installeren downloades i baggrunden (se update://progress for procent).
    Downloading,
    /// Installeren er hentet og verificeret — klar til genstart + silent install.
    Ready,
    /// Download eller verificering slog fejl — prøv igen via et nyt tjek.
    Failed,
}

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct UpdateStatus {
    pub state: UpdateCheckState,
    pub current_build_id: Option<i64>,
    pub version: String,
    pub latest: Option<ReleaseManifest>,
    /// Ændringsnoter for builds nyere end det installerede (tom uden opdatering).
    pub pending: Vec<ReleaseEntry>,
    pub checked_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct UpdateProgress {
    pub downloaded: u64,
    pub total: u64,
}

/// Build-ID indlejret af scripts/build-release.mjs. Mangler i dev-/lokale builds.
fn local_build_id() -> Option<i64> {
    option_env!("OPEN_DOCK_BUILD_ID")
        .and_then(|raw| raw.trim().parse::<i64>().ok())
        .filter(|id| *id > 0)
}

async fn fetch_manifest(client: &Client) -> Result<ReleaseManifest, AppError> {
    let response = client
        .get(MANIFEST_URL)
        .send()
        .await
        .map_err(AppError::Network)?;
    let status = response.status();
    if status == reqwest::StatusCode::NOT_FOUND {
        return Err(AppError::Other(
            "Der er ingen versioner at hente endnu".into(),
        ));
    }
    if !status.is_success() {
        return Err(AppError::Other(format!(
            "Manifestet svarede med HTTP {status}"
        )));
    }
    let mut manifest: ReleaseManifest = response.json().await.map_err(AppError::Network)?;
    manifest.releases = sanitize_releases(std::mem::take(&mut manifest.releases));
    Ok(manifest)
}

/// Henter manifestet og sammenligner remote build-id med det indlejrede.
pub async fn check() -> Result<UpdateStatus, AppError> {
    let current = local_build_id();
    let version = env!("CARGO_PKG_VERSION").to_string();
    let checked_at = unix_now_s();

    let Some(build_id) = current else {
        return Ok(UpdateStatus {
            state: UpdateCheckState::Dev,
            current_build_id: None,
            version,
            latest: None,
            pending: Vec::new(),
            checked_at,
        });
    };

    let manifest = fetch_manifest(crate::util::http_client()).await?;
    let state = if manifest.build_id > build_id {
        UpdateCheckState::Available
    } else {
        UpdateCheckState::UpToDate
    };
    log::info!(
        target: "update",
        "Opdateringstjek: lokal build {build_id}, remote {} -> {state:?}",
        manifest.build_id
    );
    let pending = if state == UpdateCheckState::Available {
        releases_between(&manifest.releases, build_id, manifest.build_id)
    } else {
        Vec::new()
    };
    Ok(UpdateStatus {
        state,
        current_build_id: Some(build_id),
        version,
        latest: Some(manifest),
        pending,
        checked_at,
    })
}

/// Den kanoniske besked der signeres ved release: domæne-separeret og med
/// build-id bundet til exe-hashen. Uden bindingen kunne en angriber på GitHub
/// servere en gammel, legitimt signeret build med et højere build-id i
/// manifestet og dermed nedgradere brugere (rollback-angreb).
fn signed_message(build_id: i64, sha256: &str) -> Vec<u8> {
    format!("open-dock-update-v1\n{build_id}\n{sha256}\n").into_bytes()
}

/// Verificerer en ed25519-signatur (base64, detached) over bytes mod den
/// compile-time indlejrede offentlige nøgle. Det er dét der reelt beskytter
/// opdateringen — SHA-256 i manifestet dækker kun transportfejl, fordi både
/// manifest og installer hostes samme sted.
fn verify_signature(bytes: &[u8], signature_b64: &str) -> bool {
    let Ok(key_bytes) = hex_decode_32(UPDATE_PUBLIC_KEY_HEX) else {
        log::error!(target: "update", "Indlejret opdateringsnøgle er ugyldig hex");
        return false;
    };
    let Ok(key) = VerifyingKey::from_bytes(&key_bytes) else {
        log::error!(target: "update", "Indlejret opdateringsnøgle er ikke en ed25519-nøgle");
        return false;
    };
    let Ok(sig_bytes) = B64.decode(signature_b64.trim()) else {
        return false;
    };
    let Ok(signature) = Signature::from_slice(&sig_bytes) else {
        return false;
    };
    key.verify_strict(bytes, &signature).is_ok()
}

fn hex_decode_32(hex: &str) -> Result<[u8; 32], ()> {
    if hex.len() != 64 {
        return Err(());
    }
    let mut out = [0u8; 32];
    for (i, byte) in out.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).map_err(|_| ())?;
    }
    Ok(out)
}

/// Fuld integritetsverificering af en downloadet installer: SHA-256 (transport-
/// fejl) OG ed25519-signatur (ægthed). Begge skal passere.
fn verify_installer_bytes(bytes: &[u8], manifest: &ReleaseManifest) -> Result<(), AppError> {
    let digest = format!("{:x}", Sha256::digest(bytes));
    if !digest.eq_ignore_ascii_case(&manifest.sha256) {
        log::warn!(target: "update", "SHA-256 mismatch: forventede {}, fik {digest}", manifest.sha256);
        return Err(AppError::Other(
            "Integritetstjek fejlede for den hentede fil".into(),
        ));
    }
    if manifest.signature.is_empty() {
        log::warn!(target: "update", "Manifestet har ingen signatur — afviser opdateringen");
        return Err(AppError::Other(
            "Opdateringen kunne ikke bekræftes som ægte, så den bliver ikke installeret".into(),
        ));
    }
    let message = signed_message(manifest.build_id, &digest);
    if !verify_signature(&message, &manifest.signature) {
        log::warn!(target: "update", "ed25519-signatur verificerede ikke for build {}", manifest.build_id);
        return Err(AppError::Other(
            "Opdateringen kunne ikke bekræftes som ægte, så den bliver ikke installeret".into(),
        ));
    }
    Ok(())
}

fn validate_download_url(raw: &str) -> Result<(), AppError> {
    let parsed = reqwest::Url::parse(raw.trim())
        .map_err(|_| AppError::Other("Manifestets download-URL er ugyldig".into()))?;
    if parsed.scheme() != "https" {
        return Err(AppError::Other(
            "Opdateringer må kun hentes over HTTPS".into(),
        ));
    }
    let host = parsed.host_str().unwrap_or_default().to_ascii_lowercase();
    let allowed = host == "github.com"
        || host.ends_with(".github.com")
        || host == "githubusercontent.com"
        || host.ends_with(".githubusercontent.com");
    if !allowed {
        return Err(AppError::Other(
            "Opdateringens download-adresse peger på en ukendt vært".into(),
        ));
    }
    Ok(())
}

fn staged_installer_dir() -> PathBuf {
    crate::paths::data_root().join("update")
}

fn powershell_exe_path() -> PathBuf {
    let system_root = std::env::var_os("SystemRoot")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
    system_root
        .join("System32")
        .join("WindowsPowerShell")
        .join("v1.0")
        .join("powershell.exe")
}

/// Downloader installeren fra manifestet, verificerer SHA-256 + ed25519-signatur
/// og returnerer stien. Bytesene holdes i memory under download og skrives FØRST
/// til disk efter fuld verificering — der eksisterer aldrig en uverificeret
/// installer på disken under det endelige filnavn.
async fn download_installer(
    app: &AppHandle,
    manifest: &ReleaseManifest,
) -> Result<PathBuf, AppError> {
    if manifest.url.is_empty() || manifest.sha256.is_empty() || manifest.signature.is_empty() {
        return Err(AppError::Other(
            "Manifestet mangler url, sha256 eller signatur".into(),
        ));
    }
    validate_download_url(&manifest.url)?;
    if manifest.size > MAX_INSTALLER_BYTES {
        return Err(AppError::Other(
            "Opdateringsfilen overstiger den tilladte størrelse".into(),
        ));
    }

    let update_dir = staged_installer_dir();
    fs::create_dir_all(&update_dir)
        .map_err(|err| AppError::Other(format!("Kunne ikke oprette opdateringsmappe: {err}")))?;
    let path = update_dir.join(format!("open-dock-update-{}.exe", manifest.build_id));
    // En tidligere session kan have hentet samme build — genbrug hvis den
    // stadig verificerer (hash + signatur) mod manifestet.
    if path.exists() {
        let cached = fs::read(&path).ok();
        if let Some(bytes) = cached {
            if verify_installer_bytes(&bytes, manifest).is_ok() {
                log::info!(target: "update", "Genbruger hentet installer {:?}", path);
                return Ok(path);
            }
        }
        let _ = fs::remove_file(&path);
    }
    // Ryd ældre builds op — filnavnet er per build-id og ellers hobles de op.
    if let Ok(entries) = fs::read_dir(&update_dir) {
        for entry in entries.flatten() {
            let name = entry.file_name();
            let s = name.to_string_lossy();
            if entry.path() != path
                && s.starts_with("open-dock-update-")
                && (s.ends_with(".exe") || s.ends_with(".download"))
            {
                let _ = fs::remove_file(entry.path());
            }
        }
    }

    let mut response = crate::util::http_download_client()
        .get(&manifest.url)
        .send()
        .await
        .map_err(AppError::Network)?;
    if !response.status().is_success() {
        return Err(AppError::Other(format!(
            "Download svarede med HTTP {}",
            response.status()
        )));
    }
    if response
        .content_length()
        .is_some_and(|len| len > MAX_INSTALLER_BYTES)
    {
        return Err(AppError::Other(
            "Opdateringsfilen overstiger den tilladte størrelse".into(),
        ));
    }

    let total = manifest.size.max(response.content_length().unwrap_or(0));
    let mut bytes: Vec<u8> = Vec::with_capacity(total.min(64 * 1024 * 1024) as usize);
    let mut downloaded: u64 = 0;
    let mut last_emit: u64 = 0;

    while let Some(chunk) = response.chunk().await.map_err(AppError::Network)? {
        downloaded = downloaded.saturating_add(chunk.len() as u64);
        if downloaded > MAX_INSTALLER_BYTES {
            return Err(AppError::Other(
                "Opdateringsfilen overstiger den tilladte størrelse".into(),
            ));
        }
        bytes.extend_from_slice(&chunk);
        if downloaded - last_emit > 256 * 1024 || downloaded == total {
            last_emit = downloaded;
            if let Err(err) =
                crate::events::UpdateProgressEvent(UpdateProgress { downloaded, total }).emit(app)
            {
                log::warn!("Kunne ikke sende update://progress: {err}");
            }
        }
    }

    verify_installer_bytes(&bytes, manifest)?;
    crate::util::write_atomic(&path, &bytes)
        .map_err(|err| AppError::Other(format!("Kunne ikke færdiggøre opdateringsfilen: {err}")))?;
    Ok(path)
}

/// Gemmer status i trackeren og broadcaster den til frontend.
fn set_status(app: &AppHandle, status: &UpdateStatus) {
    if let Some(tracker) = app.try_state::<UpdateTracker>() {
        *tracker.last.lock() = Some(status.clone());
    }
    if let Err(err) = crate::events::UpdateStatusEvent(status.clone()).emit(app) {
        log::warn!(target: "update", "Kunne ikke sende update://status: {err}");
    }
    // Trayens flugtvej skifter mellem "Søg efter opdatering" og
    // "Installer opdatering og genstart" ud fra netop denne status.
    crate::tray::sync(app);
}

/// Henter manifest, sammenligner build-id og downloader automatisk i baggrunden
/// hvis et nyt build findes. Bruges af både update_check-kommandoen og
/// opstartstjekket — resultatet ender i Ready (eller Failed) og spejles i
/// update://status-events hele vejen.
pub async fn check_and_stage(app: &AppHandle) -> Result<UpdateStatus, AppError> {
    let Some(tracker) = app.try_state::<UpdateTracker>() else {
        return check().await;
    };
    let Some(_guard) = crate::util::AtomicFlagGuard::try_acquire(&tracker.working) else {
        if let Some(last) = tracker.last.lock().clone() {
            return Ok(last);
        }
        return check().await;
    };
    *tracker.last_attempt.lock() = Some(Instant::now());
    run_cycle(app).await
}

async fn run_cycle(app: &AppHandle) -> Result<UpdateStatus, AppError> {
    let mut status = check().await?;
    let tracker = app.try_state::<UpdateTracker>();
    // Samme build allerede hentet og verificeret → gå direkte til Ready, så et
    // gentaget tjek ikke kortvarigt melder "henter" igen.
    if status.state == UpdateCheckState::Available {
        let staged = tracker.as_ref().and_then(|t| t.staged.lock().clone());
        let latest = status.latest.as_ref().map(|m| m.build_id);
        if staged.is_some_and(|(build_id, path)| Some(build_id) == latest && path.exists()) {
            status.state = UpdateCheckState::Ready;
        }
    }
    set_status(app, &status);
    if status.state != UpdateCheckState::Available {
        return Ok(status);
    }
    let Some(manifest) = status.latest.clone() else {
        return Ok(status);
    };
    let Some(tracker) = tracker else {
        return Ok(status);
    };

    status.state = UpdateCheckState::Downloading;
    set_status(app, &status);
    let download_started = Instant::now();
    let mut downloaded = download_installer(app, &manifest).await;
    if downloaded.is_err() {
        // Transient netfejl dræbte auto-downloaden her (body-timeout midt i
        // streamen) — ét automatisk genforsøg før vi overhovedet melder fejl.
        log::info!(target: "update", "Download fejlede — genforsøger om 3s");
        tokio::time::sleep(Duration::from_secs(3)).await;
        downloaded = download_installer(app, &manifest).await;
    }
    match downloaded {
        Ok(path) => {
            let elapsed = download_started.elapsed();
            if elapsed < MIN_DOWNLOAD_DISPLAY {
                tokio::time::sleep(MIN_DOWNLOAD_DISPLAY - elapsed).await;
            }
            log::info!(target: "update", "Opdatering b{} hentet til {:?}", manifest.build_id, path);
            *tracker.staged.lock() = Some((manifest.build_id, path));
            status.state = UpdateCheckState::Ready;
            status.checked_at = unix_now_s();
            set_status(app, &status);
            notify_ready(app, &manifest.version);
            Ok(status)
        }
        Err(err) => {
            log::warn!(target: "update", "Download af opdatering fejlede: {err:?}");
            status.state = UpdateCheckState::Failed;
            set_status(app, &status);
            Err(err)
        }
    }
}

/// Metadata givet videre til det frakoblede opdaterings-splash, så det
/// matcher brugerens aktive tema, sprog og faktiske målversion.
struct SplashMeta {
    theme: ControlTheme,
    language: Language,
    version_badge: String,
}

fn format_version_badge(target: Option<&ReleaseManifest>) -> String {
    let current_ver = env!("CARGO_PKG_VERSION").trim();
    match target {
        Some(m) => {
            let target_ver = m.version.trim();
            if !target_ver.is_empty() && target_ver != current_ver {
                format!("v{current_ver} → v{target_ver}")
            } else if !target_ver.is_empty() {
                format!("v{target_ver}")
            } else {
                format!("v{current_ver}")
            }
        }
        None => format!("v{current_ver}"),
    }
}

fn collect_splash_meta(app: &AppHandle, target: Option<&ReleaseManifest>) -> SplashMeta {
    let (theme, language) = app
        .try_state::<AppState>()
        .map(|s| {
            let cfg = s.config.get();
            (cfg.general.control_theme, cfg.general.language)
        })
        .unwrap_or((ControlTheme::Dark, Language::Da));
    SplashMeta {
        theme,
        language,
        version_badge: format_version_badge(target),
    }
}

/// Genstarter appen ind i den nye version: kører den verificerede installer
/// silent (/S — ingen "allerede installeret"-dialog ved samme versionsnummer)
/// via et frakoblet script der viser en statusboks undervejs og starter appen
/// igen bagefter.
pub async fn install(app: &AppHandle) -> Result<(), AppError> {
    if local_build_id().is_none() {
        return Err(AppError::Other(
            "Opdateringer virker kun i den installerede app".into(),
        ));
    }
    let tracker = app.try_state::<UpdateTracker>();
    let _working_guard = match &tracker {
        Some(t) => match crate::util::AtomicFlagGuard::try_acquire(&t.working) {
            Some(guard) => Some(guard),
            None => return Err(AppError::Other("Vent, til opdateringen er hentet".into())),
        },
        None => None,
    };
    let staged = tracker.as_ref().and_then(|t| t.staged.lock().clone());
    let cached_manifest = tracker
        .as_ref()
        .and_then(|t| t.last.lock().clone())
        .and_then(|s| s.latest);

    let (installer, manifest) = match (staged, cached_manifest) {
        (Some((staged_build_id, path)), Some(manifest))
            if staged_build_id == manifest.build_id && path.exists() =>
        {
            // Re-verificér altid SHA-256 + Ed25519 lige før eksekvering (TOCTOU-beskyttelse).
            let verified = fs::read(&path)
                .ok()
                .is_some_and(|bytes| verify_installer_bytes(&bytes, &manifest).is_ok());
            if verified {
                (path, Some(manifest))
            } else {
                log::warn!(target: "update", "Staged installer fejlede re-verificering — henter på ny");
                let _ = fs::remove_file(&path);
                if let Some(t) = &tracker {
                    *t.staged.lock() = None;
                }
                let fresh_manifest = fetch_manifest(crate::util::http_client()).await?;
                let fresh_path = download_installer(app, &fresh_manifest).await?;
                (fresh_path, Some(fresh_manifest))
            }
        }
        _ => {
            let manifest = fetch_manifest(crate::util::http_client()).await?;
            let path = download_installer(app, &manifest).await?;
            (path, Some(manifest))
        }
    };
    if let Some(manifest) = manifest.as_ref() {
        persist_whats_new(manifest);
    }
    let meta = collect_splash_meta(app, manifest.as_ref());
    spawn_silent_install(&installer, &meta)?;
    crate::commands::app::quit_app(app);
    Ok(())
}

/// Starter den frakoblede opdateringskæde: status-splashen startes direkte
/// herfra (så den er synlig mens appen lukker — ingen blank pause), og et
/// midlertidigt PowerShell-script venter på at appen lukker, kører NSIS
/// silent (/S — ingen "allerede installeret"-dialog ved samme versionsnummer)
/// og genstarter det installerede build. Splashen læser sin tilstand fra en
/// stage-fil og lukker selv; fejler den, kører installationen stadig som før.
fn spawn_silent_install(installer: &Path, meta: &SplashMeta) -> Result<(), AppError> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    let app_exe = std::env::current_exe()
        .map_err(|err| AppError::Other(format!("Kunne ikke finde appens exe-sti: {err}")))?;
    let install_dir = crate::paths::data_root()
        .parent()
        .map(|local| local.join("Open Dock"));
    let relaunch = match &install_dir {
        Some(dir) => {
            let candidate = dir.join(app_exe.file_name().unwrap_or_default());
            if app_exe.starts_with(dir) {
                app_exe.clone()
            } else if candidate.exists() {
                candidate
            } else {
                app_exe.clone()
            }
        }
        None => app_exe.clone(),
    };

    let update_root = crate::paths::data_root().join("update");
    cleanup_stale_update_runs(&update_root);
    let run_dir = update_root.join(uuid::Uuid::new_v4().to_string());
    fs::create_dir_all(&run_dir)
        .map_err(|err| AppError::Other(format!("Kunne ikke oprette opdateringsmappe: {err}")))?;
    let splash_path = run_dir.join("splash.ps1");
    let stage_path = run_dir.join("stage.txt");
    let script_path = run_dir.join("run.ps1");
    // Stage-filen skal findes før splashen starter, så dens første poll
    // læser "closing" frem for at falde tilbage på default.
    if let Err(err) = write_new_file(&stage_path, "closing") {
        let _ = fs::remove_dir_all(&run_dir);
        return Err(err);
    }
    let splash = build_splash_script(&stage_path, meta);
    if let Err(err) = write_new_file(&splash_path, &splash) {
        let _ = fs::remove_dir_all(&run_dir);
        return Err(err);
    }
    let script = update_script(
        installer,
        &relaunch,
        std::process::id(),
        &stage_path,
        &splash_path,
        &run_dir,
    );
    if let Err(err) = write_new_file(&script_path, &script) {
        let _ = fs::remove_dir_all(&run_dir);
        return Err(err);
    }

    log::info!(
        target: "update",
        "Silent install {:?} og genstart af {:?}",
        installer,
        relaunch
    );

    let ps_exe = powershell_exe_path();
    let ps_args = |script: &Path| -> Command {
        let mut cmd = Command::new(&ps_exe);
        cmd.args([
            "-NoProfile",
            "-ExecutionPolicy",
            "Bypass",
            "-WindowStyle",
            "Hidden",
            "-File",
        ])
        .arg(script)
        .creation_flags(CREATE_NO_WINDOW);
        cmd
    };

    // Splashen startes FØR appen lukker, så den når at boote (PS + WPF ≈ 1s)
    // imens vinduerne forsvinder — den viser "Lukker…" næsten med det samme.
    // Kan den ikke starte, fortsætter installationen bare uden statusboks.
    let mut splash_child = match ps_args(&splash_path).spawn() {
        Ok(child) => Some(child),
        Err(err) => {
            log::warn!(target: "update", "Kunne ikke starte status-splash: {err}");
            None
        }
    };

    if let Err(err) = ps_args(&script_path).spawn() {
        if let Some(child) = splash_child.as_mut() {
            let _ = child.kill();
        }
        let _ = fs::remove_dir_all(&run_dir);
        return Err(AppError::Other(format!(
            "Kunne ikke starte installationsprogrammet: {err}"
        )));
    }
    Ok(())
}

/// Fjerner installere fra tidligere sessioner ved opstart. En fil der stadig
/// bruges (fx en igangværende installation) er låst, og sletningen fejler
/// stille — så vi kan aldrig fjerne noget der er i brug.
pub fn cleanup_orphaned_installers() {
    let dir = staged_installer_dir();
    let Ok(entries) = fs::read_dir(&dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if !name.starts_with("open-dock-update-") {
            continue;
        }
        if !(name.ends_with(".exe") || name.ends_with(".download")) {
            continue;
        }
        if let Err(error) = fs::remove_file(&path) {
            log::debug!(target: "update", "Beholdt opdateringsfil {:?}: {error}", path);
        }
    }
}

fn cleanup_stale_update_runs(update_root: &Path) {
    let Ok(entries) = fs::read_dir(update_root) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let stale = entry
            .metadata()
            .and_then(|metadata| metadata.modified())
            .ok()
            .and_then(|modified| modified.elapsed().ok())
            .is_some_and(|age| age > Duration::from_secs(24 * 60 * 60));
        if stale {
            if let Err(error) = fs::remove_dir_all(&path) {
                log::warn!(target: "update", "Kunne ikke rydde gammel opdateringsmappe {:?}: {error}", path);
            }
        }
    }
}

fn write_new_file(path: &Path, content: &str) -> Result<(), AppError> {
    use std::io::Write;

    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|err| AppError::Other(format!("Kunne ikke skrive opdateringsscript: {err}")))?;
    file.write_all(content.as_bytes())
        .map_err(|err| AppError::Other(format!("Kunne ikke skrive opdateringsscript: {err}")))
}

fn ps_escape(value: &str) -> String {
    value.replace('\'', "''")
}

/// Bygger PowerShell-scriptet til splash-vinduet med UTF-8 BOM, så Windows
/// PowerShell 5.1 læser danske tegn og pilsymboler korrekt.
fn build_splash_script(stage_file: &Path, meta: &SplashMeta) -> String {
    let theme = match meta.theme {
        ControlTheme::Light => "light",
        ControlTheme::Dark => "dark",
    };
    let lang = match meta.language {
        Language::En => "en",
        Language::Da => "da",
    };
    let stage_str = stage_file.display().to_string();
    let body = SPLASH_SCRIPT
        .replace("__STAGE_FILE__", &ps_escape(&stage_str))
        .replace("__THEME__", theme)
        .replace("__LANG__", lang)
        .replace("__VERSION_BADGE__", &ps_escape(&meta.version_badge));
    format!("\u{feff}{body}")
}

/// Bygger PowerShell-scriptet til opdateringskæden. UTF-8 BOM præfikses så
/// Windows PowerShell 5.1 parser danske tegn korrekt.
fn update_script(
    installer: &Path,
    relaunch: &Path,
    app_pid: u32,
    stage: &Path,
    splash: &Path,
    run_dir: &Path,
) -> String {
    let esc = |p: &Path| ps_escape(&p.display().to_string());
    let body = UPDATE_SCRIPT
        .replace("__APP_PID__", &app_pid.to_string())
        .replace("__INSTALLER__", &esc(installer))
        .replace("__RELAUNCH__", &esc(relaunch))
        .replace("__STAGE_FILE__", &esc(stage))
        .replace("__SPLASH_SCRIPT__", &esc(splash))
        .replace("__RUN_DIR__", &esc(run_dir));
    format!("\u{feff}{body}")
}

/// Skulpturelt opdateringsvindue i Open Dock's eget designsprog: selve
/// app-ikonets form med Studio dot-grid, tre svævende bento-brikker og én
/// hårfin fremgangslinje. Kører som sin egen powershell-proces med 3-min
/// sikkerhedsnet.
const SPLASH_SCRIPT: &str = include_str!("update_splash.ps1");

const UPDATE_SCRIPT: &str = include_str!("update_runner.ps1");

fn auto_check_enabled() -> bool {
    local_build_id().is_some() && !cfg!(debug_assertions)
}

/// Tjekker for opdateringer kort efter opstart og derefter én gang i timen, så
/// en udgave der udkommer mens appen kører, også bliver fundet (kun
/// release-builds med build-id). Nye builds downloades automatisk;
/// notifikationen kommer først når filen er verificeret og klar — så er
/// genstart-knappen i toppen allerede synlig. Et fejlet tjek (fx uden net)
/// ændrer ikke status og prøves bare igen ved næste runde.
pub fn install_background_check(app: &AppHandle) {
    if !auto_check_enabled() {
        return;
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let mut wait = STARTUP_CHECK_DELAY;
        loop {
            tokio::time::sleep(wait).await;
            let fullscreen = app
                .try_state::<AppState>()
                .is_some_and(|state| state.fullscreen_active.load(Ordering::Acquire));
            wait = next_check_wait(fullscreen, last_attempt_age(&app));
            if wait != PERIODIC_CHECK_INTERVAL {
                continue;
            }
            if let Err(err) = check_and_stage(&app).await {
                log::info!(target: "update", "Baggrundstjek for opdatering fejlede: {err:?}");
            }
        }
    });
}

fn last_attempt_age(app: &AppHandle) -> Option<Duration> {
    app.try_state::<UpdateTracker>()
        .and_then(|tracker| *tracker.last_attempt.lock())
        .map(|at| at.elapsed())
}

/// Hvor længe baggrundsopgaven skal sove før næste runde. Svaret er hele
/// intervallet netop når der skal tjekkes nu; ellers ventes der kortere, og
/// der spørges igen. Under fuldskærm udsættes tjekket, og et nyligt forsøg
/// (manuelt, eller da kontrolcentret blev åbnet) tæller som denne rundes tjek.
fn next_check_wait(fullscreen: bool, last_attempt_age: Option<Duration>) -> Duration {
    if fullscreen {
        return DEFERRED_CHECK_RETRY;
    }
    match last_attempt_age {
        Some(age) if age < PERIODIC_CHECK_INTERVAL => {
            (PERIODIC_CHECK_INTERVAL - age).max(Duration::from_secs(1))
        }
        _ => PERIODIC_CHECK_INTERVAL,
    }
}

/// Kaldes når kontrolcentret åbnes: er sidste forsøg gammelt, tjekkes der med
/// det samme, så statussen er frisk dér hvor brugeren kigger. Før det første
/// forsøg venter opstartstjekket allerede på sin tur.
pub fn check_when_opened(app: &AppHandle) {
    if !auto_check_enabled() || last_attempt_age(app).is_none_or(|age| age < OPEN_CHECK_MIN_AGE) {
        return;
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        if let Err(err) = check_and_stage(&app).await {
            log::info!(target: "update", "Opdateringstjek ved åbning fejlede: {err:?}");
        }
    });
}

fn notify_ready(app: &AppHandle, remote_version: &str) {
    use tauri_plugin_notification::NotificationExt;
    // Samme versionsnummer udgives i mange udgaver; nævn det kun, når det er nyt.
    let body = if remote_version.is_empty() || remote_version == env!("CARGO_PKG_VERSION") {
        "En ny udgave af Open Dock er hentet. Genstart for at installere den.".to_string()
    } else {
        format!("Open Dock {remote_version} er hentet. Genstart for at installere den.")
    };
    let result = app
        .notification()
        .builder()
        .title("Open Dock")
        .body(body)
        .show();
    if let Err(err) = result {
        log::warn!(target: "update", "Kunne ikke vise opdateringsnotifikation: {err}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Cross-kompatibilitetsvektor genereret med node:crypto (throwaway-nøgle)
    // over præcis den kanoniske besked signed_message() bygger — samme kodevej
    // som scripts/build-release.mjs bruger ved rigtige releases. Hvis Node-
    // signeringen og Rust-verificeringen nogensinde uenige om formatet
    // (eller RFC 8032), fanger denne test det FØR en release.
    const VECTOR_PUB_HEX: &str = "5e4ba36135b4464aec5a92a805d1b990aec3eb3b0f0ba06360399a5b8db2c0bd";
    const VECTOR_SIG_B64: &str =
        "zffcu5K4dZE4GA+KWCDAKJ7t9jekAR+gxcUSsG1suBjhpB8PVtiqgePtPJQpbRFeNUrSrfuryNYaIqO/aI84CA==";
    const VECTOR_BUILD_ID: i64 = 1732483200;

    fn vector_sha256() -> String {
        "a".repeat(64)
    }

    fn vector_message() -> Vec<u8> {
        signed_message(VECTOR_BUILD_ID, &vector_sha256())
    }

    fn verify_with_key(bytes: &[u8], sig_b64: &str, pub_hex: &str) -> bool {
        let key_bytes = hex_decode_32(pub_hex).expect("testvektor-nøgle skal være gyldig hex");
        let key = VerifyingKey::from_bytes(&key_bytes).expect("testvektor skal være ed25519-nøgle");
        let sig_bytes = B64
            .decode(sig_b64)
            .expect("testvektor-signatur skal være base64");
        let sig = Signature::from_slice(&sig_bytes).expect("testvektor skal være 64 bytes");
        key.verify_strict(bytes, &sig).is_ok()
    }

    #[test]
    fn node_signatur_verificerer_i_rust() {
        assert!(
            verify_with_key(&vector_message(), VECTOR_SIG_B64, VECTOR_PUB_HEX),
            "Node-ed25519-signatur skal verificere i Rust"
        );
    }

    #[test]
    fn beskadigede_bytes_fejler() {
        let mut bytes = vector_message();
        bytes[0] ^= 0xff;
        assert!(!verify_with_key(&bytes, VECTOR_SIG_B64, VECTOR_PUB_HEX));
    }

    #[test]
    fn forkert_noegle_fejler() {
        // Den reelle indlejrede nøgle er en ANDEN end testvektorens — verificering
        // mod den skal fejle, ellers binder nøglen ikke til signaturen.
        assert!(!verify_with_key(
            &vector_message(),
            VECTOR_SIG_B64,
            UPDATE_PUBLIC_KEY_HEX
        ));
    }

    #[test]
    fn ugyldig_signatur_afvises() {
        assert!(!verify_signature(&vector_message(), "ikke-base64!!!"));
        assert!(!verify_signature(&vector_message(), ""));
        // Gyldig base64 men forkert længde til en ed25519-signatur.
        assert!(!verify_signature(&vector_message(), "aGVsbG8="));
    }

    #[test]
    fn hex_decode_validerer_laengde_og_indhold() {
        assert!(hex_decode_32(UPDATE_PUBLIC_KEY_HEX).is_ok());
        assert!(hex_decode_32("abcd").is_err());
        assert!(hex_decode_32(&"zz".repeat(32)).is_err());
    }

    #[test]
    fn manifest_uden_signatur_afvises() {
        let manifest = ReleaseManifest {
            version: "0.1.0".into(),
            build_id: 1,
            url: "https://example.invalid/x.exe".into(),
            sha256: format!("{:x}", Sha256::digest(b"test")),
            signature: String::new(),
            size: 4,
            notes: None,
            releases: Vec::new(),
        };
        let err = verify_installer_bytes(b"test", &manifest);
        assert!(err.is_err(), "usigneret manifest skal afvises");
    }

    #[test]
    fn manifest_med_forkert_hash_afvises() {
        let manifest = ReleaseManifest {
            version: "0.1.0".into(),
            build_id: 1,
            url: "https://example.invalid/x.exe".into(),
            sha256: "0".repeat(64),
            signature: VECTOR_SIG_B64.into(),
            size: 4,
            notes: None,
            releases: Vec::new(),
        };
        assert!(verify_installer_bytes(b"test", &manifest).is_err());
    }

    // Fuld-flow-vektor signet med den RIGTIGE privatnøgle over harmløse
    // fake-bytes. Kan ikke misbruges: signaturen binder sig til sha256 af
    // netop disse bytes, og ingen kan fremstille en exe med samme hash.
    const REAL_VEC_BYTES: &[u8] = b"open-dock fake installer bytes for test";
    const REAL_VEC_SHA256: &str =
        "329b7d42821cee5fdf98afb85d63998f3c2b6221dfc58045e7b9102254fa01b3";
    const REAL_VEC_BUILD_ID: i64 = 9999999999;
    const REAL_VEC_SIG: &str =
        "S+1wyF5PlKAvv1EXban41V6TjbpGMtzvapVUnvAyeUYJ8AImqw3vlKLRH6UDITi5t+ALeNZqWPmO7towQPfMCQ==";

    fn real_vec_manifest() -> ReleaseManifest {
        ReleaseManifest {
            version: "0.1.0".into(),
            build_id: REAL_VEC_BUILD_ID,
            url: "https://example.invalid/x.exe".into(),
            sha256: REAL_VEC_SHA256.into(),
            signature: REAL_VEC_SIG.into(),
            size: REAL_VEC_BYTES.len() as u64,
            notes: None,
            releases: Vec::new(),
        }
    }

    #[test]
    fn fuld_flow_accepterer_korrekt_signeret_manifest() {
        assert!(
            verify_installer_bytes(REAL_VEC_BYTES, &real_vec_manifest()).is_ok(),
            "korrekt signet manifest skal passere fuld verificering"
        );
    }

    #[test]
    fn rollback_med_hoejere_build_id_afvises() {
        // Rollback-angrebet: manifestet lyver om build-id men genbruger en
        // legitim signatur. Da build-id indgår i den signede besked, bryder
        // verificeringen — ellers kunne gamle builds serveres som "nye".
        let mut manifest = real_vec_manifest();
        manifest.build_id = REAL_VEC_BUILD_ID + 1;
        assert!(verify_installer_bytes(REAL_VEC_BYTES, &manifest).is_err());
    }

    #[test]
    fn fuld_flow_afviser_beskadigede_bytes() {
        let mut bytes = REAL_VEC_BYTES.to_vec();
        bytes[0] ^= 0xff;
        assert!(verify_installer_bytes(&bytes, &real_vec_manifest()).is_err());
    }

    fn entry(build_id: i64, texts: &[&str]) -> ReleaseEntry {
        ReleaseEntry {
            version: "0.1.0".into(),
            build_id,
            changes: texts
                .iter()
                .map(|text| ReleaseChange {
                    kind: ChangeKind::Fixed,
                    text: (*text).into(),
                })
                .collect(),
        }
    }

    #[test]
    fn sanitize_sorterer_deduplikerer_og_trimmer() {
        let long = "x".repeat(MAX_CHANGE_CHARS + 50);
        let out = sanitize_releases(vec![
            entry(10, &["  ældre \n  linje "]),
            entry(30, &["", long.as_str()]),
            entry(30, &["dublet"]),
            entry(20, &["   "]),
            entry(0, &["ugyldigt build"]),
        ]);
        assert_eq!(
            out.iter().map(|e| e.build_id).collect::<Vec<_>>(),
            vec![30, 10]
        );
        assert_eq!(out[0].changes.len(), 1);
        assert_eq!(out[0].changes[0].text.chars().count(), MAX_CHANGE_CHARS);
        assert_eq!(out[1].changes[0].text, "ældre linje");
    }

    #[test]
    fn releases_between_tager_kun_sprungne_builds() {
        let all = vec![
            entry(40, &["a"]),
            entry(30, &["b"]),
            entry(20, &["c"]),
            entry(10, &["d"]),
        ];
        let ids: Vec<i64> = releases_between(&all, 15, 30)
            .iter()
            .map(|e| e.build_id)
            .collect();
        assert_eq!(ids, vec![30, 20]);
        assert!(releases_between(&all, 40, 50).is_empty());
    }

    #[test]
    fn manifest_med_ukendt_type_mister_kun_den_linje() {
        let json = r#"{"version":"0.2.0","buildId":5,"url":"https://github.com/x","sha256":"",
            "size":1,"releases":[{"version":"0.2.0","buildId":5,"changes":[
            {"kind":"new","text":"ok"},{"kind":"fremtidig","text":"skippes"}]}, 42]}"#;
        let manifest: ReleaseManifest = serde_json::from_str(json).expect("manifest skal parse");
        assert_eq!(manifest.releases.len(), 1);
        assert_eq!(
            manifest.releases[0].changes,
            vec![ReleaseChange {
                kind: ChangeKind::New,
                text: "ok".into()
            }]
        );
        let old: ReleaseManifest = serde_json::from_str(
            r#"{"version":"0.1.0","buildId":1,"url":"","sha256":"","size":0}"#,
        )
        .expect("gammelt manifest uden releases skal parse");
        assert!(old.releases.is_empty());
    }

    #[test]
    fn baggrundstjek_udsaettes_og_springer_nylige_forsoeg_over() {
        let minutes = |m: u64| Duration::from_secs(m * 60);
        // Aldrig forsøgt, eller forsøgt for længe siden → tjek nu.
        assert_eq!(next_check_wait(false, None), PERIODIC_CHECK_INTERVAL);
        assert_eq!(
            next_check_wait(false, Some(minutes(61))),
            PERIODIC_CHECK_INTERVAL
        );
        // Fuldskærm udsætter, uanset hvor gammelt sidste forsøg er.
        assert_eq!(next_check_wait(true, None), DEFERRED_CHECK_RETRY);
        // Et forsøg for 45 min siden → vent de sidste 15 min, tjek ikke nu.
        assert_eq!(next_check_wait(false, Some(minutes(45))), minutes(15));
        let just_before = PERIODIC_CHECK_INTERVAL - Duration::from_millis(1);
        assert_ne!(
            next_check_wait(false, Some(just_before)),
            PERIODIC_CHECK_INTERVAL
        );
    }

    #[test]
    fn validate_download_url_kraever_https_og_github() {
        assert!(validate_download_url(
            "https://github.com/Oscar0912351/open-dock/releases/download/v0.1.0/setup.exe"
        )
        .is_ok());
        assert!(validate_download_url(
            "https://objects.githubusercontent.com/github-production-release-asset/foo.exe"
        )
        .is_ok());
        assert!(validate_download_url("http://github.com/Oscar0912351/open-dock/x.exe").is_err());
        assert!(validate_download_url("https://evil.example.com/setup.exe").is_err());
        assert!(validate_download_url("https://notgithub.com/setup.exe").is_err());
        assert!(validate_download_url("file:///C:/Windows/calc.exe").is_err());
    }
}
