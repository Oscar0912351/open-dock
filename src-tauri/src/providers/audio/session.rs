//! Matching mellem GSMTC-app-id (AUMID) og WASAPI-sessioners identifier,
//! samt scanning af aktive audio-sessioner på alle endpoints.

/// Er `exe` (fx "spotify.exe") på en sti-segment-grænse i session-id'et:
/// foran går `\`, og efter kommer `%`, `|` eller strengens slutning. Det
/// forhindrer at `chrome.exe` matcher `notchrome.exe`.
pub(crate) fn id_contains_exe(id_lower: &str, exe: &str) -> bool {
    let needle = format!("\\{exe}");
    let mut start = 0usize;
    while let Some(pos) = id_lower[start..].find(&needle) {
        let abs = start + pos;
        let end = abs + needle.len();
        match id_lower.as_bytes().get(end) {
            None | Some(b'%') | Some(b'|') => return true,
            _ => start = abs + 1,
        }
    }
    false
}

/// Matcher en GSMTC kilde-AUMID mod en WASAPI `GetSessionIdentifier`-streng.
/// Begge lowercase internt. Regler i prioriteret rækkefølge:
/// packaged apps (`!` i AUMID) først — deres kendte exe-navn er ikke entydigt —
/// derefter kendte apps, så generelle exe-regler.
pub fn aumid_matches_session(aumid: &str, session_identifier: &str) -> bool {
    let aumid = aumid.trim().to_ascii_lowercase();
    let id = session_identifier.to_ascii_lowercase();
    if aumid.is_empty() || id.is_empty() {
        return false;
    }

    if aumid.contains('!') {
        // Packaged app: familie-navnet før '!'. Package full name i session-id'et
        // er `Name_Version_Arch_ResId_PublisherId` — match navne-delen (før
        // første '_') og publisher-id'et (efter sidste '_').
        let family = aumid.split('!').next().unwrap_or("");
        let name_part = family.split('_').next().unwrap_or("");
        let publisher = family.rsplit('_').next().unwrap_or("");
        if !name_part.is_empty() && !publisher.is_empty() && publisher != name_part {
            return id.contains(name_part) && id.contains(publisher);
        }
        if !name_part.is_empty() {
            return id.contains(name_part);
        }
        return false;
    }

    let known: Option<&str> = if aumid.contains("spotify") {
        Some("spotify.exe")
    } else if aumid.contains("msedge") || aumid.contains("microsoftedge") {
        Some("msedge.exe")
    } else if aumid.contains("chrome") {
        Some("chrome.exe")
    } else if aumid.contains("firefox")
        || aumid.contains("308046b0af4a39cb")
        || aumid.contains("e7cf176e110c211b")
        || aumid.contains("f0dc299d809b9700")
        || aumid.contains("6f193ccc56814779")
    {
        Some("firefox.exe")
    } else if aumid.contains("vlc") {
        Some("vlc.exe")
    } else {
        None
    };
    if let Some(exe) = known {
        return id_contains_exe(&id, exe);
    }

    if aumid.ends_with(".exe") {
        let filename = aumid.rsplit(['\\', '/']).next().unwrap_or(&aumid);
        return id_contains_exe(&id, filename);
    }
    id_contains_exe(&id, &format!("{aumid}.exe"))
}

#[cfg(windows)]
mod imp {
    use windows::core::Interface;
    use windows::Win32::Media::Audio::Endpoints::IAudioMeterInformation;
    use windows::Win32::Media::Audio::{
        EDataFlow, IAudioSessionControl2, IAudioSessionManager2, IMMDeviceEnumerator,
        MMDeviceEnumerator, DEVICE_STATE_ACTIVE,
    };
    use windows::Win32::System::Com::{CoCreateInstance, CoTaskMemFree, CLSCTX_ALL};

    /// Én aktiv audio-session på et endpoint. `meter` ejes af sessionens
    /// kontrol-interface og lever så længe entry'et gør.
    pub struct SessionEntry {
        pub pid: u32,
        pub identifier: String,
        pub active: bool,
        pub meter: IAudioMeterInformation,
    }

    impl SessionEntry {
        pub fn peak(&self) -> f32 {
            unsafe { self.meter.GetPeakValue() }.unwrap_or(0.0)
        }
    }

    /// Genbrugelig COM-wrapper omkring `IMMDeviceEnumerator` — undgår
    /// `CoCreateInstance` ved hvert scan. Skal leve på en COM-initialiseret tråd.
    #[derive(Default)]
    pub struct AudioSessions {
        enumerator: Option<IMMDeviceEnumerator>,
    }

    impl AudioSessions {
        fn enumerator(&mut self) -> Option<&IMMDeviceEnumerator> {
            if self.enumerator.is_none() {
                match unsafe {
                    CoCreateInstance::<_, IMMDeviceEnumerator>(
                        &MMDeviceEnumerator,
                        None,
                        CLSCTX_ALL,
                    )
                } {
                    Ok(e) => self.enumerator = Some(e),
                    Err(err) => {
                        log::warn!(target: "provider:audio", "MMDeviceEnumerator fejlede: {err}");
                        return None;
                    }
                }
            }
            self.enumerator.as_ref()
        }

        /// Scanner alle aktive endpoints for `flow` og samler aktive sessioner.
        /// Fejl i enkelte sessioner springes over — de logges ved første
        /// forekomst pr. slags, ikke ved hvert tick.
        pub fn scan(&mut self, flow: EDataFlow) -> Vec<SessionEntry> {
            use windows::Win32::Media::Audio::AudioSessionStateActive;

            let mut out = Vec::new();
            let Some(enumerator) = self.enumerator().cloned() else {
                return out;
            };
            let collection =
                match unsafe { enumerator.EnumAudioEndpoints(flow, DEVICE_STATE_ACTIVE) } {
                    Ok(c) => c,
                    Err(err) => {
                        log::debug!(target: "provider:audio", "EnumAudioEndpoints fejlede: {err}");
                        return out;
                    }
                };
            let count = unsafe { collection.GetCount() }.unwrap_or(0);
            for d in 0..count {
                let Ok(device) = (unsafe { collection.Item(d) }) else {
                    continue;
                };
                let Ok(manager) =
                    (unsafe { device.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) })
                else {
                    continue;
                };
                let Ok(sessions) = (unsafe { manager.GetSessionEnumerator() }) else {
                    continue;
                };
                let scount = unsafe { sessions.GetCount() }.unwrap_or(0);
                for i in 0..scount {
                    let Ok(control) = (unsafe { sessions.GetSession(i) }) else {
                        continue;
                    };
                    let Ok(control2) = control.cast::<IAudioSessionControl2>() else {
                        continue;
                    };
                    let Ok(pid) = (unsafe { control2.GetProcessId() }) else {
                        continue;
                    };
                    if pid == 0 {
                        // System-lyde og uden-proces-sessioner er ikke interessante.
                        continue;
                    }
                    let identifier = unsafe { control2.GetSessionIdentifier() }
                        .ok()
                        .map(|pw| {
                            let s = unsafe { pw.to_string() }.unwrap_or_default();
                            unsafe { CoTaskMemFree(Some(pw.as_ptr().cast())) };
                            s
                        })
                        .unwrap_or_default();
                    let active = unsafe { control2.GetState() }
                        .map(|state| state == AudioSessionStateActive)
                        .unwrap_or(false);
                    let Ok(meter) = control.cast::<IAudioMeterInformation>() else {
                        continue;
                    };
                    out.push(SessionEntry {
                        pid,
                        identifier,
                        active,
                        meter,
                    });
                }
            }
            out
        }
    }
}

#[cfg(windows)]
pub use imp::{AudioSessions, SessionEntry};

#[cfg(not(windows))]
mod stub {
    /// Stub på ikke-Windows.
    pub struct SessionEntry {
        pub pid: u32,
        pub identifier: String,
        pub active: bool,
    }

    impl SessionEntry {
        pub fn peak(&self) -> f32 {
            0.0
        }
    }

    #[derive(Default)]
    pub struct AudioSessions;

    impl AudioSessions {
        pub fn scan(&mut self, _flow: i32) -> Vec<SessionEntry> {
            Vec::new()
        }
    }
}

#[cfg(not(windows))]
pub use stub::{AudioSessions, SessionEntry};

#[cfg(test)]
mod tests {
    use super::aumid_matches_session;

    const SPOTIFY_ID: &str = "{0.0.0.00000000}.{guid}|\\Device\\HarddiskVolume3\\Program Files\\WindowsApps\\x\\Spotify.exe%b{AAAA}";

    #[test]
    fn matches_desktop_spotify() {
        assert!(aumid_matches_session("Spotify.exe", SPOTIFY_ID));
        assert!(aumid_matches_session("spotify", SPOTIFY_ID));
    }

    #[test]
    fn matches_msedge_and_chrome() {
        let edge_id = "{0.0.0.00000000}.{g}|\\Device\\HarddiskVolume3\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe%b{X}";
        assert!(aumid_matches_session("MSEdge", edge_id));
        assert!(aumid_matches_session("MicrosoftEdge", edge_id));
        let chrome_id = "{0.0.0.00000000}.{g}|\\Device\\HarddiskVolume3\\Program Files\\Google\\Chrome\\Application\\chrome.exe%b{X}";
        assert!(aumid_matches_session("chrome", chrome_id));
        assert!(aumid_matches_session("Chrome", chrome_id));
    }

    #[test]
    fn matches_firefox_hash_aumids() {
        let ff_id = "{0.0.0.00000000}.{g}|\\Device\\HarddiskVolume3\\Program Files\\Mozilla Firefox\\firefox.exe%b{X}";
        assert!(aumid_matches_session("308046B0AF4A39CB", ff_id));
        assert!(aumid_matches_session("E7CF176E110C211B", ff_id));
        assert!(aumid_matches_session("F0DC299D809B9700", ff_id));
        assert!(aumid_matches_session("6F193CCC56814779", ff_id));
        assert!(aumid_matches_session("firefox", ff_id));
    }

    #[test]
    fn matches_uwp_spotify() {
        let uwp_aumid = "SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify";
        let uwp_id = "{0.0.0.00000000}.{g}|\\Device\\HarddiskVolume3\\Program Files\\WindowsApps\\SpotifyAB.SpotifyMusic_1.2.3.0_x64__zpdnekdrzrea0\\Spotify.exe%b{AAAA}";
        assert!(aumid_matches_session(uwp_aumid, uwp_id));
    }

    #[test]
    fn rejects_wrong_apps() {
        // chrome.exe må ikke matche notchrome.exe — sti-segment-grænse.
        let notchrome = "{0.0.0.00000000}.{g}|\\Device\\HarddiskVolume3\\Apps\\notchrome.exe%b{X}";
        assert!(!aumid_matches_session("chrome", notchrome));
        assert!(!aumid_matches_session("Spotify.exe", notchrome));
        // UWP spotify må ikke matche en anden pakke.
        let uwp_aumid = "SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify";
        let other_pkg = "{0.0.0.00000000}.{g}|\\Device\\HarddiskVolume3\\Program Files\\WindowsApps\\SpotifyAB.Other_1.0.0.0_x64__aaaaaaaaaaaaa\\Other.exe%b{X}";
        assert!(!aumid_matches_session(uwp_aumid, other_pkg));
        // Tomme input matcher aldrig.
        assert!(!aumid_matches_session("", SPOTIFY_ID));
        assert!(!aumid_matches_session("spotify", ""));
    }

    #[test]
    fn matches_generic_exe() {
        let vlc_id = "{0.0.0.00000000}.{g}|\\Device\\HarddiskVolume3\\Program Files\\VideoLAN\\VLC\\vlc.exe%b{X}";
        assert!(aumid_matches_session("vlc", vlc_id));
        assert!(aumid_matches_session(
            "C:\\Program Files\\VideoLAN\\VLC\\vlc.exe",
            vlc_id
        ));
        let foobar_id = "{0.0.0.00000000}.{g}|\\Device\\HarddiskVolume3\\Apps\\foobar2000.exe%b{X}";
        assert!(aumid_matches_session("foobar2000", foobar_id));
    }
}
