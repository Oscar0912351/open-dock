//! Typed IPC-events: ét sted for alle event-navne og payloads.
//! Wire-navnene (fx `config://changed`) er uændrede — frontend og Rust
//! genereres fra samme kilde via tauri-specta.

use serde::{Deserialize, Serialize};
use specta::Type;
use tauri_specta::Event;

use crate::{
    config::schema::{Config, WidgetConfigChanged, WidgetInstance},
    desktop::{
        backdrop::WidgetLiveLuma,
        hover::WidgetHover,
        monitors::{MonitorInfo, WidgetPlacement},
        snap::EditGuides,
    },
    providers::{
        agents::AgentsSnapshot,
        discord::{DiscordLevels, DiscordRpcStatus, DiscordSnapshot},
        media::{MediaLevels, MediaSnapshot},
        system::SystemSample,
        timer::TimerListSnapshot,
        weather::WeatherSnapshot,
    },
    state::{
        AppPaused, AppVisible, EditDragging, EditModeState, EditSelected, GameOverlayState,
        WidgetGlassState,
    },
    update::{UpdateProgress, UpdateStatus},
    wallpaper::engine::WallpaperEngineStatus,
};

macro_rules! typed_event {
    ($name:ident, $wire:literal, $payload:ty) => {
        #[derive(Debug, Clone, Serialize, Deserialize, Type, Event)]
        #[serde(transparent)]
        #[tauri_specta(event_name = $wire)]
        pub struct $name(pub $payload);
    };
}

typed_event!(ConfigChanged, "config://changed", Config);
typed_event!(WidgetConfigEvent, "widget://config", WidgetConfigChanged);
typed_event!(ConfigRestored, "config://restored", String);
typed_event!(AppVisibleEvent, "app://visible", AppVisible);
typed_event!(AppPausedEvent, "app://paused", AppPaused);
typed_event!(AppNavigate, "app://navigate", String);
typed_event!(GameOverlayEvent, "app://game-overlay", GameOverlayState);
typed_event!(DesktopMonitors, "desktop://monitors", Vec<MonitorInfo>);
typed_event!(EditSelectedEvent, "edit://selected", EditSelected);
typed_event!(EditDraggingEvent, "edit://dragging", EditDragging);
typed_event!(EditModeChanged, "edit://mode", EditModeState);
typed_event!(EditGuidesEvent, "edit://guides", EditGuides);
typed_event!(UpdateProgressEvent, "update://progress", UpdateProgress);
typed_event!(UpdateStatusEvent, "update://status", UpdateStatus);
typed_event!(
    WallpaperStatusEvent,
    "wallpaper://status",
    WallpaperEngineStatus
);
typed_event!(WidgetRemoved, "widget://removed", WidgetInstance);
typed_event!(WidgetGlass, "widget://glass", WidgetGlassState);
typed_event!(WidgetHoverEvent, "widget://hover", WidgetHover);
typed_event!(WidgetLiveLumaEvent, "widget://live-luma", WidgetLiveLuma);
typed_event!(WidgetPlacementEvent, "widget://placement", WidgetPlacement);
typed_event!(TimerStateChanged, "timer://state", TimerListSnapshot);
typed_event!(
    DiscordRpcStatusEvent,
    "discord://rpc-status",
    DiscordRpcStatus
);
typed_event!(ProviderSystem, "provider://system", SystemSample);
typed_event!(ProviderMedia, "provider://media", MediaSnapshot);
typed_event!(ProviderWeather, "provider://weather", WeatherSnapshot);
typed_event!(ProviderAgents, "provider://agents", AgentsSnapshot);
typed_event!(ProviderDiscord, "provider://discord", DiscordSnapshot);
typed_event!(ProviderMediaLevels, "provider://media-levels", MediaLevels);
typed_event!(
    ProviderDiscordLevels,
    "provider://discord-levels",
    DiscordLevels
);

/// wallpaper://thumbs-ready har ingen payload (null på wiren).
#[derive(Debug, Clone, Serialize, Deserialize, Type, Event)]
#[tauri_specta(event_name = "wallpaper://thumbs-ready")]
pub struct WallpaperThumbsReady;
