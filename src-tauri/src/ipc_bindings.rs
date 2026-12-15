//! tauri-specta builder: samler alle commands og events ét sted, så
//! `src/shared/bindings.ts` genereres ud fra Rust-kilden. Ingen runtime-eksport —
//! filen skrives kun af testen `export_bindings`.

use tauri_specta::{collect_commands, collect_events, Builder};

#[cfg(test)]
use specta::datatype::{DataType, Fields, Primitive};
#[cfg(test)]
use std::path::Path;
#[cfg(test)]
use tauri_specta::{BuilderConfiguration, LanguageExt};

// specta-typescript renderer f32/f64 som `number | null`, fordi NaN/Infinity ikke
// er JSON-numbers. Vores floats er altid endelige (positioner, skala, procenter),
// så de omskrives til i32 i typeindsamlingen før eksport — udelukkende et
// renderingstrick: begge renderes som TS `number`, wire-formatet er uændret.
#[cfg(test)]
fn rewrite_floats(dt: &mut DataType) {
    match dt {
        DataType::Primitive(p) => {
            if matches!(p, Primitive::f16 | Primitive::f32 | Primitive::f64) {
                *p = Primitive::i32;
            }
        }
        DataType::List(list) => rewrite_floats(&mut list.ty),
        DataType::Map(map) => {
            rewrite_floats(map.key_ty_mut());
            rewrite_floats(map.value_ty_mut());
        }
        DataType::Struct(s) => rewrite_fields(&mut s.fields),
        DataType::Enum(e) => {
            for (_, variant) in e.variants.iter_mut() {
                rewrite_fields(&mut variant.fields);
            }
        }
        DataType::Tuple(t) => {
            for el in t.elements.iter_mut() {
                rewrite_floats(el);
            }
        }
        DataType::Nullable(inner) => rewrite_floats(inner),
        DataType::Intersection(items) => {
            for item in items.iter_mut() {
                rewrite_floats(item);
            }
        }
        _ => {}
    }
}

#[cfg(test)]
fn rewrite_fields(fields: &mut Fields) {
    match fields {
        Fields::Named(named) => {
            for (_, field) in named.fields.iter_mut() {
                if let Some(ty) = field.ty.as_mut() {
                    rewrite_floats(ty);
                }
            }
        }
        Fields::Unnamed(unnamed) => {
            for field in unnamed.fields.iter_mut() {
                if let Some(ty) = field.ty.as_mut() {
                    rewrite_floats(ty);
                }
            }
        }
        _ => {}
    }
}

/// Typescript-eksportør der wrapper specta_typescript::Typescript og først
/// omskriver endelige floats, så de ikke renderes som `number | null`.
#[cfg(test)]
struct FiniteFloatTypescript(specta_typescript::Typescript);

#[cfg(test)]
impl LanguageExt for FiniteFloatTypescript {
    type Error = specta_typescript::Error;

    fn export(self, cfg: &BuilderConfiguration, path: &Path) -> Result<(), Self::Error> {
        let mut cfg = cfg.clone();
        cfg.types.iter_mut(|ndt| {
            if let Some(ty) = ndt.ty.as_mut() {
                rewrite_floats(ty);
            }
        });
        for command in cfg.commands.iter_mut() {
            for (_, ty) in command.args.iter_mut() {
                rewrite_floats(ty);
            }
            if let Some(result) = command.result.as_mut() {
                rewrite_floats(result);
            }
        }
        // widget-settings er et frit JSON-objekt; den rekursive serde_json::Value-
        // type passer ikke til frontendens Record-form, så den genererede Value-
        // definition erstattes med samme form som den gamle ts-rs-override.
        let tmp = path.with_extension("tmp");
        self.0.export(&cfg, &tmp)?;
        let generated = std::fs::read_to_string(&tmp)?;
        let _ = std::fs::remove_file(&tmp);
        let mut out = String::with_capacity(generated.len());
        let mut replaced = false;
        for line in generated.split_inclusive('\n') {
            if !replaced && line.starts_with("export type Value = ") {
                out.push_str("export type Value = Record<string, unknown>;\n");
                replaced = true;
                continue;
            }
            // specta rc opdeler typer i _Serialize/_Deserialize-varianter og laver et
            // union-alias uden suffix. Unionen degraderer læsning (valgfrie felter
            // fra Deserialize-siden smitter), så aliaset peges i stedet entydigt:
            // patch/input-typer mod Deserialize-siden (det frontend konstruerer),
            // alle andre mod Serialize-siden (det frontend modtager).
            if let Some(rest) = line.strip_prefix("export type ") {
                if let Some((name, def)) = rest.split_once(" = ") {
                    let serialize_form = format!("{name}_Serialize | {name}_Deserialize;\n");
                    if def == serialize_form {
                        let side = if name.ends_with("Patch") {
                            "Deserialize"
                        } else {
                            "Serialize"
                        };
                        out.push_str(&format!("export type {name} = {name}_{side};\n"));
                        continue;
                    }
                }
            }
            out.push_str(line);
        }
        if !replaced {
            panic!("Value-type ikke fundet i genererede bindings");
        }
        std::fs::write(path, out)?;
        Ok(())
    }
}

pub fn builder() -> Builder<tauri::Wry> {
    Builder::new()
        // i64/u64 serialiseres som JSON-numbers af serde_json (epoch-ms og byte-
        // værdier < 2^53) — bindings skal afspejle runtime, ikke Rust-typen.
        .dangerously_cast_bigints_to_number()
        .commands(collect_commands![
            crate::commands::app::provider_subscribe,
            crate::commands::app::provider_unsubscribe,
            crate::commands::app::app_open_control,
            crate::commands::app::app_toggle_devtools,
            crate::commands::app::app_quit,
            crate::commands::app::app_set_visible,
            crate::commands::app::app_set_paused,
            crate::commands::app::app_status,
            crate::commands::app::app_stats,
            crate::commands::app::app_open_folder,
            crate::commands::app::app_reset,
            crate::commands::central::central_profile,
            crate::commands::central::central_sign_in,
            crate::commands::central::central_sign_out,
            crate::commands::logs::app_log_tail,
            crate::commands::config::config_get,
            crate::commands::config::config_take_restore_notice,
            crate::commands::config::appearance_get,
            crate::commands::config::appearance_patch,
            crate::commands::config::general_patch,
            crate::commands::config::onboarding_complete,
            crate::commands::widgets::widget_add,
            crate::commands::widgets::widget_update,
            crate::commands::widgets::widget_remove,
            crate::commands::widgets::widget_duplicate,
            crate::commands::widgets::widget_restore,
            crate::commands::widgets::widget_move,
            crate::commands::widgets::widget_ready,
            crate::commands::widgets::widget_scene_regions,
            crate::commands::widgets::widget_dock_shown,
            crate::commands::widgets::widget_minimize,
            crate::commands::widgets::widget_set_focusable,
            crate::commands::widgets::widget_context_menu,
            crate::commands::widgets::widget_live_luma,
            crate::commands::widgets::widget_set_backdrop_visible,
            crate::commands::widgets::widget_set_idle_hidden,
            crate::commands::widgets::widget_animate_backdrop_box,
            crate::commands::widgets::cluster_add_preset,
            crate::commands::widgets::cluster_add,
            crate::commands::widgets::cluster_set_window_size,
            crate::commands::widgets::monitors_list,
            crate::commands::edit::edit_set,
            crate::commands::edit::edit_begin_drag,
            crate::commands::edit::edit_long_press_drag,
            crate::commands::edit::edit_nudge,
            crate::commands::edit::edit_cycle_size,
            crate::commands::media::media_control,
            crate::commands::media::media_select_source,
            crate::commands::system::system_history,
            crate::commands::system::system_caps,
            crate::commands::update::update_check,
            crate::commands::update::update_status,
            crate::commands::update::update_install,
            crate::commands::update::update_whats_new,
            crate::commands::update::update_whats_new_dismiss,
            crate::commands::system::cpu_sensor_status,
            crate::commands::system::cpu_sensor_install,
            crate::commands::system::cpu_sensor_uninstall,
            crate::commands::weather::weather_search,
            crate::commands::weather::weather_location_add,
            crate::commands::weather::weather_location_remove,
            crate::commands::weather::weather_refresh,
            crate::commands::note::note_load,
            crate::commands::note::note_save,
            crate::commands::timer::timer_get,
            crate::commands::timer::timer_add,
            crate::commands::timer::timer_pause,
            crate::commands::timer::timer_resume,
            crate::commands::timer::timer_adjust,
            crate::commands::timer::timer_remove,
            crate::commands::timer::timer_preview_sound,
            crate::commands::wallpaper::wallpaper_catalog,
            crate::commands::wallpaper::wallpaper_apply,
            crate::commands::wallpaper::wallpaper_update_assignment,
            crate::commands::wallpaper::wallpaper_engine_patch,
            crate::commands::wallpaper::wallpaper_stop_live,
            crate::commands::wallpaper::wallpaper_import,
            crate::commands::wallpaper::wallpaper_delete_custom,
            crate::commands::wallpaper::wallpaper_engine_status,
            crate::commands::wallpaper::wallpaper_windows_quality_get,
            crate::commands::wallpaper::wallpaper_windows_quality_set,
            crate::commands::agents::agent_focus,
            crate::commands::agents::agents_sources,
            crate::commands::discord::discord_rpc_status,
            crate::commands::discord::discord_rpc_connect,
            crate::commands::discord::discord_rpc_connect_central,
            crate::commands::discord::discord_rpc_disconnect,
            crate::commands::discord::discord_voice_action,
        ])
        .events(collect_events![
            crate::events::ConfigChanged,
            crate::events::WidgetConfigEvent,
            crate::events::ConfigRestored,
            crate::events::AppVisibleEvent,
            crate::events::AppPausedEvent,
            crate::events::AppNavigate,
            crate::events::GameOverlayEvent,
            crate::events::DesktopMonitors,
            crate::events::EditSelectedEvent,
            crate::events::EditDraggingEvent,
            crate::events::EditModeChanged,
            crate::events::EditGuidesEvent,
            crate::events::UpdateProgressEvent,
            crate::events::UpdateStatusEvent,
            crate::events::WallpaperStatusEvent,
            crate::events::WallpaperThumbsReady,
            crate::events::WidgetRemoved,
            crate::events::WidgetGlass,
            crate::events::WidgetHoverEvent,
            crate::events::WidgetLiveLumaEvent,
            crate::events::WidgetPlacementEvent,
            crate::events::TimerStateChanged,
            crate::events::DiscordRpcStatusEvent,
            crate::events::ProviderSystem,
            crate::events::ProviderMedia,
            crate::events::ProviderWeather,
            crate::events::ProviderAgents,
            crate::events::ProviderDiscord,
            crate::events::ProviderMediaLevels,
            crate::events::ProviderDiscordLevels,
        ])
}

#[cfg(test)]
mod tests {
    /// Genererer `src/shared/bindings.ts` — køres via `npm run bindings`.
    /// Output skal være deterministisk: to kørsler giver ingen diff.
    #[test]
    fn export_bindings() {
        super::builder()
            .export(
                super::FiniteFloatTypescript(specta_typescript::Typescript::default().header(
                    "// GENERERET FIL — rediger ikke i hånden.
// Opdater med `npm run bindings` (cargo test export_bindings).
",
                )),
                "../src/shared/bindings.ts",
            )
            .expect("bindings-export til src/shared/bindings.ts fejlede");
    }
}
