use std::{
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        Arc,
    },
    time::Duration,
};
use tauri_specta::Event as _;

use parking_lot::{Mutex, RwLock};
use tauri::AppHandle;

use crate::{desktop::monitors::MonitorInfo, error::AppError};

use super::{
    defaults, migrate,
    schema::{Config, WidgetConfigChanged, WIDGET_LABEL_PREFIX},
};

const CONFIG_FILE: &str = "config.json";
const BACKUP_FILE: &str = "config.bak.json";
const SAVE_DEBOUNCE_MS: u64 = 300;
pub const RESTORED_BACKUP_MESSAGE: &str =
    "Dine widgets kunne ikke indlæses, så vi har hentet den seneste gemte version frem.";
pub const RESTORED_DEFAULTS_MESSAGE: &str =
    "Dine widgets kunne ikke indlæses, så vi er startet forfra med standardopsætningen.";

pub struct ConfigStore {
    dir: PathBuf,
    config: RwLock<Arc<Config>>,
    app: Option<AppHandle>,
    save_seq: AtomicU64,
    revision: AtomicU64,
    emitted: Mutex<(u64, Option<Arc<Config>>)>,
    write_lock: Mutex<()>,
    backed_up_session: AtomicBool,
    had_valid_file_on_load: AtomicBool,
    restore_notice: Mutex<Option<String>>,
}

impl ConfigStore {
    pub fn load(app: &AppHandle, primary_monitor: Option<&MonitorInfo>) -> Arc<Self> {
        let dir = crate::paths::data_root();
        let store = Arc::new(Self::load_from_dir(dir, Some(app.clone()), primary_monitor));
        if let Some(message) = store.peek_restore_notice() {
            if let Err(err) = crate::events::ConfigRestored(message.clone()).emit(app) {
                log::warn!("Kunne ikke sende config://restored: {err}");
            }
        }
        store
    }

    pub fn load_from_dir(
        dir: PathBuf,
        app: Option<AppHandle>,
        primary_monitor: Option<&MonitorInfo>,
    ) -> Self {
        let _ = fs::create_dir_all(&dir);
        let config_path = dir.join(CONFIG_FILE);
        let backup_path = dir.join(BACKUP_FILE);

        let mut had_valid = false;
        let mut restored_from_backup = false;
        let mut restore_notice: Option<String> = None;

        let config = match read_config_file(&config_path) {
            Ok(Some((cfg, migrated))) => {
                had_valid = true;
                if migrated {
                    if let Err(error) = write_atomic(&dir, &cfg) {
                        log::warn!("Kunne ikke gemme migreret config: {error:?}");
                    }
                }
                cfg
            }
            Ok(None) => {
                let cfg = defaults::default_config(primary_monitor);
                if let Err(error) = write_atomic(&dir, &cfg) {
                    log::warn!("Kunne ikke skrive standardconfig ved opstart: {error:?}");
                } else {
                    had_valid = true;
                    let _ = fs::copy(&config_path, &backup_path);
                }
                cfg
            }
            Err(primary_err) => {
                log::warn!(
                    "config.json kunne ikke indlæses ({primary_err}); prøver sikkerhedskopi"
                );
                match read_config_file(&backup_path) {
                    Ok(Some((bak, _))) => {
                        restored_from_backup = true;
                        restore_notice = Some(RESTORED_BACKUP_MESSAGE.into());
                        if let Err(error) = write_atomic(&dir, &bak) {
                            log::warn!(
                                "Kunne ikke genskabe config.json fra sikkerhedskopi: {error:?}"
                            );
                        }
                        bak
                    }
                    Ok(None) | Err(_) => {
                        restore_notice = Some(RESTORED_DEFAULTS_MESSAGE.into());
                        let cfg = defaults::default_config(primary_monitor);
                        if let Err(error) = write_atomic(&dir, &cfg) {
                            log::warn!("Kunne ikke skrive standardconfig efter fejl: {error:?}");
                        }
                        cfg
                    }
                }
            }
        };

        Self {
            dir,
            config: RwLock::new(Arc::new(config)),
            app,
            save_seq: AtomicU64::new(0),
            revision: AtomicU64::new(0),
            emitted: Mutex::new((0, None)),
            write_lock: Mutex::new(()),
            backed_up_session: AtomicBool::new(restored_from_backup),
            had_valid_file_on_load: AtomicBool::new(had_valid),
            restore_notice: Mutex::new(restore_notice),
        }
    }

    pub fn get(&self) -> Arc<Config> {
        Arc::clone(&self.config.read())
    }

    pub fn read_with<R>(&self, f: impl FnOnce(&Config) -> R) -> R {
        f(&self.config.read())
    }

    pub fn notes_dir(&self) -> PathBuf {
        self.dir.join("notes")
    }

    pub fn peek_restore_notice(&self) -> Option<String> {
        self.restore_notice.lock().clone()
    }

    pub fn take_restore_notice(&self) -> Option<String> {
        self.restore_notice.lock().take()
    }

    pub fn mutate<F, R>(self: &Arc<Self>, f: F) -> Result<R, AppError>
    where
        F: FnOnce(&mut Config) -> Result<R, AppError>,
    {
        let result = self.apply_mutation(f)?;
        self.schedule_save();
        self.notify_changed();
        Ok(result)
    }

    pub fn mutate_and_flush<F, R>(self: &Arc<Self>, f: F) -> Result<R, AppError>
    where
        F: FnOnce(&mut Config) -> Result<R, AppError>,
    {
        let result = self.apply_mutation(f)?;
        self.save_seq.fetch_add(1, Ordering::AcqRel);
        self.flush()?;
        self.notify_changed();
        Ok(result)
    }

    fn apply_mutation<F, R>(&self, f: F) -> Result<R, AppError>
    where
        F: FnOnce(&mut Config) -> Result<R, AppError>,
    {
        let mut guard = self.config.write();
        let mut candidate = Config::clone(&guard);
        let result = f(&mut candidate)?;
        migrate::sanitize(&mut candidate);
        *guard = Arc::new(candidate);
        self.revision.fetch_add(1, Ordering::AcqRel);
        Ok(result)
    }

    fn notify_changed(&self) {
        crate::desktop::hover::poke();
        let Some(app) = &self.app else { return };
        self.emit_latest(app);
        crate::tray::sync(app);
    }

    fn emit_latest(&self, app: &AppHandle) {
        loop {
            let Some(mut emitted) = self.emitted.try_lock() else {
                return;
            };
            let (revision, snapshot) = {
                let guard = self.config.read();
                (self.revision.load(Ordering::Acquire), Arc::clone(&*guard))
            };
            if revision > emitted.0 {
                // Kontrolcenter og overlay får hele configen; widget-vinduer
                // får kun deres egne dele via widget://config (se under).
                if let Err(error) =
                    crate::events::ConfigChanged((*snapshot).clone()).emit_filter(app, |target| {
                        crate::util::event_target_label(target)
                            .is_some_and(|label| !label.starts_with(WIDGET_LABEL_PREFIX))
                    })
                {
                    log::warn!("Kunne ikke sende config://changed: {error}");
                }
                for (label, payload) in widget_config_changes(emitted.1.as_deref(), &snapshot) {
                    if let Err(error) =
                        crate::events::WidgetConfigEvent(payload).emit_to(app, label.clone())
                    {
                        log::debug!("Kunne ikke sende widget://config til {label}: {error}");
                    }
                }
                *emitted = (revision, Some(Arc::clone(&snapshot)));
            }
            drop(emitted);
            if self.revision.load(Ordering::Acquire) == revision {
                return;
            }
        }
    }

    pub fn update_placement_quiet(self: &Arc<Self>, id: uuid::Uuid, x: f64, y: f64) {
        let mut changed = false;
        {
            let mut guard = self.config.write();
            let needs_update = guard.widgets.iter().any(|w| {
                w.id == id && ((w.placement.x - x).abs() > 0.25 || (w.placement.y - y).abs() > 0.25)
            });
            if needs_update {
                if let Some(target) = Arc::make_mut(&mut *guard)
                    .widgets
                    .iter_mut()
                    .find(|w| w.id == id)
                {
                    target.placement.x = x;
                    target.placement.y = y;
                    changed = true;
                }
            }
        }
        if changed {
            self.schedule_save();
        }
    }

    pub fn flush(&self) -> Result<(), AppError> {
        let _write_guard = self.write_lock.lock();
        let config_path = self.dir.join(CONFIG_FILE);
        let backup_path = self.dir.join(BACKUP_FILE);

        if !self.backed_up_session.swap(true, Ordering::AcqRel)
            && self.had_valid_file_on_load.load(Ordering::Acquire)
            && config_path.exists()
        {
            if let Err(error) = fs::copy(&config_path, &backup_path) {
                log::warn!("Kunne ikke opdatere config.bak.json: {error}");
            }
        }

        let snapshot = self.get();
        write_atomic(&self.dir, snapshot.as_ref())?;

        if !backup_path.exists() {
            let _ = fs::copy(&config_path, &backup_path);
        }
        self.had_valid_file_on_load.store(true, Ordering::Release);
        Ok(())
    }

    fn schedule_save(self: &Arc<Self>) {
        let seq = self.save_seq.fetch_add(1, Ordering::AcqRel) + 1;
        if self.app.is_none() {
            if let Err(error) = self.flush() {
                log::error!("Kunne ikke gemme konfiguration synkront: {error:?}");
            }
            return;
        }
        let store = Arc::clone(self);
        std::mem::drop(tauri::async_runtime::spawn(async move {
            tokio::time::sleep(Duration::from_millis(SAVE_DEBOUNCE_MS)).await;
            if store.save_seq.load(Ordering::Acquire) != seq {
                return;
            }
            tokio::task::spawn_blocking(move || {
                if store.save_seq.load(Ordering::Acquire) == seq {
                    if let Err(error) = store.flush() {
                        log::error!("Kunne ikke gemme konfiguration: {error:?}");
                    }
                }
            });
        }));
    }
}

/// Beregner hvilke widget-vinduer der skal have et målrettet config-event:
/// alle når der ingen tidligere emission er (`prev` None), ellers kun widgets
/// hvis instans ændrede sig, som er nye — eller alle, hvis delt appearance,
/// vejr-lokationer eller sprog ændrede sig.
pub fn widget_config_changes(
    prev: Option<&Config>,
    next: &Config,
) -> Vec<(String, WidgetConfigChanged)> {
    let shared_changed = prev.is_none_or(|p| {
        p.appearance != next.appearance
            || p.weather.locations != next.weather.locations
            || p.general.language != next.general.language
    });
    let mut out = Vec::new();
    for widget in &next.widgets {
        let include = shared_changed
            || prev.is_none_or(|p| match p.widgets.iter().find(|w| w.id == widget.id) {
                None => true,
                Some(old) => old != widget,
            });
        if include {
            out.push((
                widget.window_label(),
                WidgetConfigChanged {
                    instance: widget.clone(),
                    appearance: next.appearance.clone(),
                    locations: next.weather.locations.clone(),
                    language: next.general.language,
                },
            ));
        }
    }
    out
}

fn read_config_file(path: &Path) -> Result<Option<(Config, bool)>, String> {
    match fs::read_to_string(path) {
        Ok(raw) => {
            let value: serde_json::Value =
                serde_json::from_str(&raw).map_err(|error| error.to_string())?;
            migrate::migrate(value).map(Some)
        }
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.to_string()),
    }
}

fn write_atomic(dir: &Path, config: &Config) -> Result<(), AppError> {
    let final_path = dir.join(CONFIG_FILE);
    let json = serde_json::to_string_pretty(config)
        .map_err(|error| AppError::Other(format!("JSON-serialisering fejlede: {error}")))?;

    // Config er kritisk — én genprøvelse efter 15 ms hvis en antivirus eller
    // indexerer midlertidigt låser filen.
    if let Err(error) = crate::util::write_atomic(&final_path, json.as_bytes()) {
        log::warn!("Første skrivning af config.json fejlede ({error}) — prøver igen om 15 ms");
        std::thread::sleep(Duration::from_millis(15));
        crate::util::write_atomic(&final_path, json.as_bytes()).map_err(AppError::ConfigWrite)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::schema::{WidgetKind, WidgetPatch, WidgetSize};

    fn temp_config_dir(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("open_dock_cfg_{}_{}", name, uuid::Uuid::new_v4()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn assert_no_tmp_files(dir: &Path) {
        let leftovers: Vec<PathBuf> = fs::read_dir(dir)
            .unwrap()
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| path.extension().and_then(|ext| ext.to_str()) == Some("tmp"))
            .collect();
        assert!(leftovers.is_empty(), "tmp-filer efterladt: {leftovers:?}");
    }

    #[test]
    fn clamps_scale_and_validates_allowed_size() {
        let dir = temp_config_dir("clamp");
        let store = Arc::new(ConfigStore::load_from_dir(dir.clone(), None, None));
        let widget_id = store
            .mutate(|cfg| {
                let w = defaults::default_widget(WidgetKind::Clock, None);
                let id = w.id;
                cfg.widgets.push(w);
                Ok(id)
            })
            .unwrap();

        store
            .mutate(|cfg| {
                cfg.widgets[0].apply_patch(WidgetPatch {
                    scale: Some(2.4),
                    ..Default::default()
                })
            })
            .unwrap();
        assert!((store.get().widgets[0].scale - 1.35).abs() < 1e-6);

        let err = store
            .mutate(|cfg| {
                cfg.widgets[0].kind = WidgetKind::Clock;
                cfg.widgets[0].apply_patch(WidgetPatch {
                    size: Some(WidgetSize::L),
                    ..Default::default()
                })
            })
            .unwrap_err();
        assert!(matches!(err, AppError::SizeNotAllowed));
        assert_eq!(store.get().widgets[0].id, widget_id);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn atomic_save_creates_backup_and_recovers_corrupt_config() {
        let dir = temp_config_dir("backup");
        {
            let store = Arc::new(ConfigStore::load_from_dir(dir.clone(), None, None));
            store
                .mutate(|cfg| {
                    cfg.widgets
                        .push(defaults::default_widget(WidgetKind::Clock, None));
                    cfg.widgets
                        .push(defaults::default_widget(WidgetKind::Clock, None));
                    Ok(())
                })
                .unwrap();
            assert_eq!(store.get().widgets.len(), 2);
            assert!(dir.join(CONFIG_FILE).exists());
            assert!(dir.join(BACKUP_FILE).exists());
            assert_no_tmp_files(&dir);
        }

        // Corrupt primary config.json by hand while keeping valid backup from prior session save
        {
            let store = Arc::new(ConfigStore::load_from_dir(dir.clone(), None, None));
            assert_eq!(store.get().widgets.len(), 2);
            // Force a save so config.bak.json receives the 2-widget snapshot
            store.mutate(|_| Ok(())).unwrap();
        }
        fs::write(dir.join(CONFIG_FILE), "{ dette er ikke gyldig json !!!").unwrap();

        let recovered = ConfigStore::load_from_dir(dir.clone(), None, None);
        assert_eq!(recovered.get().widgets.len(), 2);
        assert_eq!(
            recovered.peek_restore_notice().as_deref(),
            Some(RESTORED_BACKUP_MESSAGE)
        );
        assert_no_tmp_files(&dir);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn arc_snapshots_are_stable_and_quiet_placement_is_copy_on_write() {
        let dir = temp_config_dir("arc_config");
        let store = Arc::new(ConfigStore::load_from_dir(dir.clone(), None, None));
        let before = store.get();
        store
            .mutate(|cfg| {
                cfg.widgets
                    .push(defaults::default_widget(WidgetKind::Clock, None));
                Ok(())
            })
            .unwrap();
        assert_eq!(before.widgets.len(), 0);
        assert_eq!(store.get().widgets.len(), 1);

        let snapshot = store.get();
        let widget = &snapshot.widgets[0];
        store.update_placement_quiet(
            widget.id,
            widget.placement.x + 0.1,
            widget.placement.y + 0.1,
        );
        assert!(Arc::ptr_eq(&store.get(), &snapshot));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn read_with_reads_without_cloning_config() {
        let dir = temp_config_dir("read_with");
        let store = Arc::new(ConfigStore::load_from_dir(dir.clone(), None, None));
        let widget_id = store
            .mutate(|cfg| {
                let widget = defaults::default_widget(WidgetKind::Clock, None);
                let id = widget.id;
                cfg.widgets.push(widget);
                Ok(id)
            })
            .unwrap();

        let count = store.read_with(|cfg| cfg.widgets.len());
        let first_id = store.read_with(|cfg| cfg.widgets.first().map(|w| w.id));
        assert_eq!(count, 1);
        assert_eq!(first_id, Some(widget_id));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn mutate_and_flush_writes_valid_config_immediately() {
        let dir = temp_config_dir("mutate_flush");
        let store = Arc::new(ConfigStore::load_from_dir(dir.clone(), None, None));
        store
            .mutate_and_flush(|cfg| {
                cfg.widgets
                    .push(defaults::default_widget(WidgetKind::Clock, None));
                Ok(())
            })
            .unwrap();

        let raw = fs::read_to_string(dir.join(CONFIG_FILE)).unwrap();
        let json: serde_json::Value = serde_json::from_str(&raw).unwrap();
        assert_eq!(json["widgets"].as_array().map(Vec::len), Some(1));
        assert_eq!(store.get().widgets.len(), 1);
        assert_no_tmp_files(&dir);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn parallel_flush_is_serialized_and_leaves_valid_config() {
        let dir = temp_config_dir("parallel_flush");
        let store = Arc::new(ConfigStore::load_from_dir(dir.clone(), None, None));
        store
            .mutate(|cfg| {
                cfg.widgets
                    .push(defaults::default_widget(WidgetKind::Clock, None));
                Ok(())
            })
            .unwrap();

        std::thread::scope(|scope| {
            let mut handles = Vec::new();
            for _ in 0..8 {
                let store = Arc::clone(&store);
                handles.push(scope.spawn(move || store.flush()));
            }
            for handle in handles {
                handle.join().unwrap().unwrap();
            }
        });

        let raw = fs::read_to_string(dir.join(CONFIG_FILE)).unwrap();
        let json: serde_json::Value = serde_json::from_str(&raw).unwrap();
        assert_eq!(json["widgets"].as_array().map(Vec::len), Some(1));
        assert_no_tmp_files(&dir);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn loads_config_without_agents_enabled_as_on() {
        let dir = temp_config_dir("legacy_agents");
        let json = r#"{
          "version": 1,
          "general": {
            "language": "da",
            "autostart": true,
            "systemIntervalMs": 1000
          },
          "appearance": {},
          "weather": { "locations": [] },
          "widgets": [],
          "onboarded": true
        }"#;
        fs::write(dir.join(CONFIG_FILE), json).unwrap();

        let loaded = ConfigStore::load_from_dir(dir.clone(), None, None);
        assert!(loaded.get().general.agents_enabled);
        assert!(!loaded.get().general.include_in_capture);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn loads_legacy_config_without_control_theme_as_dark() {
        let dir = temp_config_dir("legacy_theme");
        let legacy_json = r#"{
          "version": 1,
          "general": {
            "language": "da",
            "autostart": true,
            "pauseOnFullscreen": true,
            "pauseOnBattery": false,
            "systemIntervalMs": 1000,
            "gridSnap": true,
            "hotkeys": { "editMode": "Ctrl+Alt+E", "toggleVisible": "Ctrl+Alt+H" }
          },
          "appearance": {
            "themeId": "aurora",
            "accent": null,
            "glassEngine": "wallpaper",
            "glassStrength": 1.0,
            "radius": "round",
            "motion": "full",
            "autoContrast": true
          },
          "weather": { "locations": [] },
          "widgets": [],
          "onboarded": true,
          "focusStats": { "date": "2026-11-19", "count": 0 }
        }"#;
        fs::write(dir.join(CONFIG_FILE), legacy_json).unwrap();

        let loaded = ConfigStore::load_from_dir(dir.clone(), None, None);
        assert_eq!(
            loaded.get().general.control_theme,
            crate::config::schema::ControlTheme::Dark
        );
        assert_eq!(loaded.get().wallpaper.engine.fps_cap, 30);
        assert_eq!(
            loaded.get().wallpaper.engine.resolution,
            crate::config::schema::WallpaperResolution::Native
        );
        assert!(loaded.get().wallpaper.assignments.is_empty());
        assert!(loaded.peek_restore_notice().is_none());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn migrates_v1_discord_to_hidden_expand_when_in_call_and_preserves_v2_explicit() {
        use crate::config::schema::{AutoRule, ModuleMode};

        let dir = temp_config_dir("v1_discord_mig");
        let make_cluster_json = |version: u32| {
            format!(
                r#"{{
                  "version": {version},
                  "general": {{
                    "language": "da",
                    "autostart": true,
                    "pauseOnFullscreen": true,
                    "pauseOnBattery": false,
                    "systemIntervalMs": 1000,
                    "gridSnap": true,
                    "hotkeys": {{ "editMode": "Ctrl+Alt+E", "toggleVisible": "Ctrl+Alt+H" }}
                  }},
                  "appearance": {{
                    "themeId": "aurora",
                    "accent": null,
                    "glassEngine": "wallpaper",
                    "glassStrength": 1.0,
                    "radius": "round",
                    "motion": "full",
                    "autoContrast": true
                  }},
                  "weather": {{ "locations": [] }},
                  "widgets": [
                    {{
                      "id": "ba70eb6d-bf00-43dd-8cc4-69db8d6f0cba",
                      "kind": "cluster",
                      "size": "m",
                      "scale": 1.0,
                      "placement": {{
                        "monitor": {{
                          "name": "DISPLAY1",
                          "rect": {{ "x": 0, "y": 0, "width": 1920, "height": 1080 }}
                        }},
                        "x": 100.0,
                        "y": 20.0
                      }},
                      "layer": "desktop",
                      "clickThrough": false,
                      "settings": {{}},
                      "cluster": {{
                        "presetId": "allInOne",
                        "width": 264,
                        "maxHeight": 320,
                        "resizeBehavior": "adaptive",
                        "anchor": "top",
                        "modules": [
                          {{
                            "id": "15868400-67d2-4568-a045-dac1b57fac7e",
                            "kind": "clock",
                            "defaultMode": "compact",
                            "autoRule": "none",
                            "settings": {{}}
                          }},
                          {{
                            "id": "1cc5ad6c-a13d-4bc7-b150-c7cd7d1668aa",
                            "kind": "discord",
                            "defaultMode": "compact",
                            "autoRule": "none",
                            "settings": {{}}
                          }}
                        ]
                      }},
                      "createdAt": 1700000000
                    }}
                  ],
                  "onboarded": true
                }}"#
            )
        };

        fs::write(dir.join(CONFIG_FILE), make_cluster_json(1)).unwrap();
        let migrated = ConfigStore::load_from_dir(dir.clone(), None, None);
        let cfg = migrated.get();
        assert_eq!(cfg.version, 4);
        let disc = &cfg.widgets[0].cluster.as_ref().unwrap().modules[1];
        assert_eq!(disc.default_mode, ModuleMode::Hidden);
        assert_eq!(disc.auto_rule, AutoRule::ExpandWhenInCall);

        // Bekræft at den migrerede version blev skrevet til disken.
        let disk_raw = fs::read_to_string(dir.join(CONFIG_FILE)).unwrap();
        let disk_val: serde_json::Value = serde_json::from_str(&disk_raw).unwrap();
        assert_eq!(disk_val.get("version").and_then(|v| v.as_u64()), Some(4));

        // En eksplicit v2-konfiguration må bevare brugerens valg (`compact` + `none`).
        fs::write(dir.join(CONFIG_FILE), make_cluster_json(2)).unwrap();
        let explicit_v2 = ConfigStore::load_from_dir(dir.clone(), None, None);
        let cfg_v2 = explicit_v2.get();
        let disc_v2 = &cfg_v2.widgets[0].cluster.as_ref().unwrap().modules[1];
        assert_eq!(disc_v2.default_mode, ModuleMode::Compact);
        assert_eq!(disc_v2.auto_rule, AutoRule::None);

        let _ = fs::remove_dir_all(&dir);
    }

    fn config_with_widgets(count: usize) -> Config {
        let mut cfg = defaults::default_config(None);
        for _ in 0..count {
            cfg.widgets
                .push(defaults::default_widget(WidgetKind::Clock, None));
        }
        cfg
    }

    #[test]
    fn widget_config_changes_prev_none_includes_all_widgets() {
        let cfg = config_with_widgets(2);
        let changes = widget_config_changes(None, &cfg);
        assert_eq!(changes.len(), 2);
        assert_eq!(changes[0].0, cfg.widgets[0].window_label());
        assert_eq!(changes[1].0, cfg.widgets[1].window_label());
    }

    #[test]
    fn widget_config_changes_identical_configs_is_empty() {
        let cfg = config_with_widgets(2);
        assert!(widget_config_changes(Some(&cfg), &cfg).is_empty());
    }

    #[test]
    fn widget_config_changes_single_placement_only_that_widget() {
        let prev = config_with_widgets(2);
        let mut next = prev.clone();
        next.widgets[1].placement.x += 10.0;
        let changes = widget_config_changes(Some(&prev), &next);
        assert_eq!(changes.len(), 1);
        assert_eq!(changes[0].0, next.widgets[1].window_label());
    }

    #[test]
    fn widget_config_changes_appearance_includes_all() {
        let prev = config_with_widgets(2);
        let mut next = prev.clone();
        next.appearance.glass_strength = 1.2;
        let changes = widget_config_changes(Some(&prev), &next);
        assert_eq!(changes.len(), 2);
    }

    #[test]
    fn widget_config_changes_locations_includes_all() {
        let prev = config_with_widgets(2);
        let mut next = prev.clone();
        next.weather
            .locations
            .push(crate::config::schema::Location {
                id: uuid::Uuid::new_v4(),
                name: "Aarhus".into(),
                admin: None,
                country: "Danmark".into(),
                lat: 56.16,
                lon: 10.20,
                tz: "Europe/Copenhagen".into(),
            });
        let changes = widget_config_changes(Some(&prev), &next);
        assert_eq!(changes.len(), 2);
    }

    #[test]
    fn widget_config_changes_new_widget_only_the_new_one() {
        let prev = config_with_widgets(1);
        let mut next = prev.clone();
        next.widgets
            .push(defaults::default_widget(WidgetKind::Clock, None));
        let changes = widget_config_changes(Some(&prev), &next);
        assert_eq!(changes.len(), 1);
        assert_eq!(changes[0].0, next.widgets[1].window_label());
    }
}
