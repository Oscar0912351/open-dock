//! Optional local profile. Only the browser signs in to Central.
//! The exchange returns display data, never a reusable credential.
use std::{fs, io, net::Ipv4Addr, path::PathBuf, sync::Arc, time::Duration};

use base64::{
    engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD},
    Engine as _,
};
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tauri::{AppHandle, State, Url};
use tauri_plugin_opener::OpenerExt;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    sync::Notify,
    time::timeout,
};

use crate::{error::AppError, paths, util};

const CENTRAL: &str = "https://ossidev.dk";
const CLIENT_ID: &str = "ossi-opendock";
const MAX_AVATAR_BYTES: usize = 512 * 1024;

#[derive(Deserialize, Serialize, specta::Type)]
pub struct CentralProfile {
    username: String,
    avatar: Option<String>,
}

#[derive(Default)]
pub struct ProfileLogin {
    pending: Mutex<Option<Arc<Notify>>>,
}

fn profile_path() -> PathBuf {
    paths::data_root().join("central-profile.json")
}

impl ProfileLogin {
    pub fn clear(&self) -> Result<(), AppError> {
        let mut pending = self.pending.lock();
        if let Some(cancel) = pending.take() {
            cancel.notify_one();
        }
        match fs::remove_file(profile_path()) {
            Ok(()) => Ok(()),
            Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(err) => {
                log::error!("central_sign_out: {err}");
                Err(err.into())
            }
        }
    }
}

fn valid_username(name: &str) -> bool {
    !name.trim().is_empty() && name.len() <= 128 && !name.chars().any(char::is_control)
}

#[tauri::command]
#[specta::specta]
pub fn central_profile(window: tauri::Window) -> Result<Option<CentralProfile>, AppError> {
    super::ensure_control_window(&window)?;
    let bytes = match fs::read(profile_path()) {
        Ok(bytes) => bytes,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(err) => return Err(err.into()),
    };
    let profile: CentralProfile = serde_json::from_slice(&bytes)?;
    if !valid_username(&profile.username) {
        return Err(AppError::InvalidInput("Profilen kunne ikke læses".into()));
    }
    Ok(Some(profile))
}

#[tauri::command]
#[specta::specta]
pub fn central_sign_out(
    window: tauri::Window,
    login: State<'_, ProfileLogin>,
) -> Result<(), AppError> {
    super::ensure_control_window(&window)?;
    login.clear()
}

#[tauri::command]
#[specta::specta]
pub async fn central_sign_in(
    window: tauri::Window,
    app: AppHandle,
    login: State<'_, ProfileLogin>,
) -> Result<Option<CentralProfile>, AppError> {
    super::ensure_control_window(&window)?;
    let cancel = Arc::new(Notify::new());
    if let Some(previous) = login.pending.lock().replace(cancel.clone()) {
        previous.notify_one();
    }
    let result = tokio::select! {
        _ = cancel.notified() => return Ok(None),
        result = authorize(&app) => result,
    };

    // Serialize the final save with sign-out/reset, including a late browser reply.
    let mut browser = None;
    let saved = {
        let mut pending = login.pending.lock();
        if !pending
            .as_ref()
            .is_some_and(|active| Arc::ptr_eq(active, &cancel))
        {
            return Ok(None);
        }
        pending.take();
        result.and_then(|(stream, profile)| {
            browser = Some(stream);
            let profile = profile?;
            if let Some(data) = &profile {
                util::write_atomic(&profile_path(), &serde_json::to_vec(data)?)?;
            }
            Ok(profile)
        })
    };
    if let Err(err) = &saved {
        log::warn!("central_sign_in: {err}");
    }
    if let Some(mut stream) = browser {
        let outcome = match &saved {
            Ok(Some(_)) => "ok",
            Ok(None) => "cancelled",
            Err(_) => "failed",
        };
        let response = format!(
            "HTTP/1.1 303 See Other\r\nLocation: {CENTRAL}/authorize?result={outcome}&client_id={CLIENT_ID}\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
        );
        if let Err(err) = stream.write_all(response.as_bytes()).await {
            log::warn!("central_sign_in: browseren lukkede før svar: {err}");
        }
    }
    saved
}

fn nonce() -> Result<String, AppError> {
    let mut bytes = [0; 32];
    getrandom::fill(&mut bytes).map_err(|_| AppError::Other("Login kunne ikke startes".into()))?;
    Ok(URL_SAFE_NO_PAD.encode(bytes))
}

enum BrowserReply {
    Code(String),
    Cancelled,
}

async fn authorize(
    app: &AppHandle,
) -> Result<(TcpStream, Result<Option<CentralProfile>, AppError>), AppError> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await?;
    let host = listener.local_addr()?.to_string();
    let redirect = format!("http://{host}/callback");
    let state = nonce()?;
    let verifier = nonce()?;
    let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
    let url = Url::parse_with_params(
        &format!("{CENTRAL}/authorize"),
        [
            ("client_id", CLIENT_ID),
            ("redirect_uri", &redirect),
            ("code_challenge", &challenge),
            ("code_challenge_method", "S256"),
            ("state", &state),
        ],
    )
    .map_err(|_| AppError::Other("Ugyldig loginadresse".into()))?;
    app.opener()
        .open_url(url.as_str(), None::<&str>)
        .map_err(|_| AppError::Other("Browseren kunne ikke åbnes".into()))?;

    let (stream, reply) = timeout(
        Duration::from_secs(300),
        wait_for_reply(listener, &host, &state),
    )
    .await
    .map_err(|_| AppError::Other("Tiden for login er udløbet".into()))??;
    let profile = match reply {
        BrowserReply::Code(code) => exchange(&code, &verifier, &redirect).await.map(Some),
        BrowserReply::Cancelled => Ok(None),
    };
    Ok((stream, profile))
}

async fn wait_for_reply(
    listener: TcpListener,
    host: &str,
    state: &str,
) -> io::Result<(TcpStream, BrowserReply)> {
    loop {
        let (mut stream, _) = listener.accept().await?;
        if let Ok(Ok(Some(reply))) =
            timeout(Duration::from_secs(3), read_reply(&mut stream, host, state)).await
        {
            return Ok((stream, reply));
        }
        // Ignore browser preconnects and unrelated requests on this temporary port.
        let _ = stream
            .write_all(
                b"HTTP/1.1 400 Bad Request\r\nConnection: close\r\nContent-Length: 0\r\n\r\n",
            )
            .await;
    }
}

async fn read_reply(
    stream: &mut TcpStream,
    host: &str,
    state: &str,
) -> io::Result<Option<BrowserReply>> {
    let mut bytes = [0; 8192];
    let mut used = 0;
    while used < bytes.len() {
        let n = stream.read(&mut bytes[used..]).await?;
        if n == 0 {
            break;
        }
        used += n;
        if bytes[..used].windows(4).any(|w| w == b"\r\n\r\n") {
            return Ok(parse_callback(&bytes[..used], host, state));
        }
    }
    Ok(None)
}

fn parse_callback(bytes: &[u8], host: &str, state: &str) -> Option<BrowserReply> {
    let headers = std::str::from_utf8(bytes).ok()?.split_once("\r\n\r\n")?.0;
    let mut lines = headers.lines();
    let query = lines
        .next()?
        .strip_prefix("GET /callback?")?
        .strip_suffix(" HTTP/1.1")?;
    let mut hosts = lines.filter_map(|line| {
        let (name, value) = line.split_once(':')?;
        name.eq_ignore_ascii_case("host").then_some(value.trim())
    });
    if hosts.next()? != host || hosts.next().is_some() {
        return None;
    }
    let url = Url::parse(&format!("http://{host}/callback?{query}")).ok()?;
    let mut reply = None;
    let mut matched = false;
    for (key, value) in url.query_pairs() {
        match key.as_ref() {
            "state" if !matched && value == state => matched = true,
            "code"
                if reply.is_none()
                    && value.len() == 64
                    && value.bytes().all(|b| b.is_ascii_hexdigit()) =>
            {
                reply = Some(BrowserReply::Code(value.into_owned()))
            }
            "error" if reply.is_none() && value == "access_denied" => {
                reply = Some(BrowserReply::Cancelled)
            }
            _ => return None,
        }
    }
    reply.filter(|_| matched)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ProfileResponse {
    username: String,
    avatar_url: Option<String>,
}

async fn exchange(code: &str, verifier: &str, redirect: &str) -> Result<CentralProfile, AppError> {
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(15))
        .user_agent(concat!("OpenDock/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(AppError::Network)?;
    let profile = client.post(format!("{CENTRAL}/api/auth/oauth/exchange"))
        .json(&serde_json::json!({
            "code": code, "client_id": CLIENT_ID, "code_verifier": verifier, "redirect_uri": redirect,
        }))
        .send().await.map_err(AppError::Network)?
        .error_for_status().map_err(AppError::Network)?
        .json::<ProfileResponse>().await.map_err(AppError::Network)?;
    if !valid_username(&profile.username) {
        return Err(AppError::InvalidInput(
            "Profilen mangler et brugernavn".into(),
        ));
    }
    let avatar = match profile.avatar_url.as_deref().filter(|url| !url.is_empty()) {
        Some(url) => {
            let image = download_avatar(&client, url).await;
            if image.is_none() {
                log::info!("central_sign_in: viser initial i stedet for profilbillede");
            }
            image
        }
        None => None,
    };
    Ok(CentralProfile {
        username: profile.username,
        avatar,
    })
}

// Fetch only known provider images. Cache image bytes, never a remote URL.
async fn download_avatar(client: &reqwest::Client, raw: &str) -> Option<String> {
    let url = Url::parse(raw).ok()?;
    if url.scheme() != "https"
        || url.port().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
        || !matches!(
            url.host_str()?,
            "avatars.githubusercontent.com" | "cdn.discordapp.com" | "lh3.googleusercontent.com"
        )
    {
        return None;
    }
    let mut response = client
        .get(url)
        .timeout(Duration::from_secs(5))
        .send()
        .await
        .ok()?;
    if !response.status().is_success() {
        return None;
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.ok()? {
        if bytes.len() + chunk.len() > MAX_AVATAR_BYTES {
            return None;
        }
        bytes.extend_from_slice(&chunk);
    }
    let mime = match image::guess_format(&bytes).ok()? {
        image::ImageFormat::Png => "image/png",
        image::ImageFormat::Jpeg => "image/jpeg",
        image::ImageFormat::WebP => "image/webp",
        _ => return None,
    };
    Some(format!("data:{mime};base64,{}", STANDARD.encode(bytes)))
}
