use std::{
    io::Write,
    path::Path,
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        LazyLock,
    },
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use windows::{
    core::PWSTR,
    Win32::{
        Foundation::{CloseHandle, HANDLE},
        System::Com::{CoInitializeEx, CoTaskMemFree, CoUninitialize, COINIT},
    },
};

pub fn event_target_label(target: &tauri::EventTarget) -> Option<&str> {
    match target {
        tauri::EventTarget::Window { label }
        | tauri::EventTarget::Webview { label }
        | tauri::EventTarget::WebviewWindow { label }
        | tauri::EventTarget::AnyLabel { label } => Some(label),
        _ => None,
    }
}

pub fn unix_now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

pub fn unix_now_s() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// RAII-guard for COM-lejlighedsinitialisering — varianten (MTA/APT) gives
/// ved kaldet, og CoUninitialize kaldes kun hvis init lykkedes.
pub struct ComGuard(bool);

impl ComGuard {
    pub fn init(model: COINIT) -> Self {
        let hr = unsafe { CoInitializeEx(None, model) };
        Self(hr.is_ok())
    }

    pub fn is_ok(&self) -> bool {
        self.0
    }
}

impl Drop for ComGuard {
    fn drop(&mut self) {
        if self.0 {
            unsafe {
                CoUninitialize();
            }
        }
    }
}

/// RAII-guard for en PWSTR allokeret af COM (fx IDesktopWallpaper) — frigives
/// med CoTaskMemFree.
pub struct CoTaskStr(pub PWSTR);

impl Drop for CoTaskStr {
    fn drop(&mut self) {
        if !self.0 .0.is_null() {
            unsafe {
                CoTaskMemFree(Some(self.0 .0 as *const _));
            }
        }
    }
}

/// RAII-guard for et `AtomicBool`-flag der forhindrer samtidig kørsel.
/// Nulstiller altid flaget til `false` ved drop (også ved panic eller
/// annulleret async-opgave), så en feature aldrig kan låses permanent.
pub struct AtomicFlagGuard<'a>(&'a AtomicBool);

impl<'a> AtomicFlagGuard<'a> {
    pub fn try_acquire(flag: &'a AtomicBool) -> Option<Self> {
        if flag.swap(true, Ordering::AcqRel) {
            None
        } else {
            Some(Self(flag))
        }
    }
}

impl Drop for AtomicFlagGuard<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

/// RAII-guard for et Win32 HANDLE — lukkes med CloseHandle ved drop.
/// Erstatning for manuelle CloseHandle-kald, så et handle aldrig kan lække
/// ved tidlig return eller panic.
pub struct WinHandle(pub HANDLE);

// HANDLE er en process-lokal værdi uden delt tilstand — fint at sende.
unsafe impl Send for WinHandle {}

impl Drop for WinHandle {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }
}

static TEMP_SEQ: AtomicU64 = AtomicU64::new(0);

/// Skriver en fil atomisk: samme mappe, tmp-navn, sync, rename. En halvt skrevet
/// fil kan aldrig nås af læsere, og tmp-filen ryddes op ved fejl.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let file_name = path.file_name().ok_or_else(|| {
        std::io::Error::new(std::io::ErrorKind::InvalidInput, "stien har intet filnavn")
    })?;
    // Unikt tmp-navn pr. skrivning: samtidige skrivere til samme mål (fx debounce-
    // tråd mod flush) må aldrig dele tmp-fil — indholdet ville kunne mikses.
    let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp = path.with_file_name(format!(
        "{}.{}.{}.tmp",
        file_name.to_string_lossy(),
        std::process::id(),
        seq
    ));
    let result = (|| {
        let mut file = std::fs::File::create(&tmp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        std::fs::rename(&tmp, path)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result
}

pub fn http_client() -> &'static reqwest::Client {
    static CLIENT: LazyLock<reqwest::Client> = LazyLock::new(|| {
        reqwest::Client::builder()
            .timeout(Duration::from_secs(15))
            .user_agent(concat!(
                "OpenDock/",
                env!("CARGO_PKG_VERSION"),
                " (+https://github.com/Oscar0912351/open-dock)"
            ))
            .build()
            .unwrap_or_else(|error| {
                log::error!(
                    "HTTP-klienten kunne ikke bygges med timeouts — bruger standardklient: {error}"
                );
                reqwest::Client::new()
            })
    });
    &CLIENT
}

pub fn http_download_client() -> &'static reqwest::Client {
    static CLIENT: LazyLock<reqwest::Client> = LazyLock::new(|| {
        reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(15))
            .read_timeout(Duration::from_secs(30))
            .user_agent(concat!(
                "OpenDock/",
                env!("CARGO_PKG_VERSION"),
                " (+https://github.com/Oscar0912351/open-dock)"
            ))
            .build()
            .unwrap_or_else(|error| {
                log::error!("HTTP-downloadklienten kunne ikke bygges med timeouts — bruger standardklient: {error}");
                reqwest::Client::new()
            })
    });
    &CLIENT
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_dir(name: &str) -> std::path::PathBuf {
        let dir =
            std::env::temp_dir().join(format!("opendock-util-test-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn write_atomic_creates_new_file() {
        let dir = test_dir("create");
        let target = dir.join("data.json");
        write_atomic(&target, b"hej").unwrap();
        assert_eq!(std::fs::read(&target).unwrap(), b"hej");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn write_atomic_overwrites_existing() {
        let dir = test_dir("overwrite");
        let target = dir.join("data.json");
        std::fs::write(&target, b"gammel").unwrap();
        write_atomic(&target, b"ny").unwrap();
        assert_eq!(std::fs::read(&target).unwrap(), b"ny");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn write_atomic_leaves_no_tmp_behind() {
        let dir = test_dir("tmp");
        let target = dir.join("data.json");
        write_atomic(&target, b"x").unwrap();
        let entries: Vec<_> = std::fs::read_dir(&dir).unwrap().collect();
        assert_eq!(entries.len(), 1);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn write_atomic_survives_concurrent_writers() {
        let dir = test_dir("concurrent");
        let target = dir.join("data.json");
        let payloads: Vec<Vec<u8>> = (0..8)
            .map(|i| format!("payload-{i}-{}", "x".repeat(256)).into_bytes())
            .collect();
        std::thread::scope(|scope| {
            for chunk in payloads.chunks(2) {
                for payload in chunk {
                    let target = target.clone();
                    scope.spawn(move || {
                        for _ in 0..25 {
                            write_atomic(&target, payload).unwrap();
                        }
                    });
                }
            }
        });
        let final_bytes = std::fs::read(&target).unwrap();
        assert!(
            payloads.contains(&final_bytes),
            "slutindholdet skal være én hel payload, aldrig en blanding"
        );
        let leftovers: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name().to_string_lossy().ends_with(".tmp"))
            .collect();
        assert!(leftovers.is_empty(), "tmp-filer tilbage: {leftovers:?}");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn atomic_flag_guard_resets_on_drop_and_blocks_reentry() {
        let flag = AtomicBool::new(false);
        {
            let _guard = AtomicFlagGuard::try_acquire(&flag).expect("første acquire skal lykkes");
            assert!(flag.load(Ordering::Acquire));
            assert!(AtomicFlagGuard::try_acquire(&flag).is_none());
        }
        assert!(!flag.load(Ordering::Acquire));
        assert!(AtomicFlagGuard::try_acquire(&flag).is_some());
    }
}
