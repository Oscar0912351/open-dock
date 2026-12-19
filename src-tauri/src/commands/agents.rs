use std::path::PathBuf;

use serde::Serialize;
use specta::Type;

use crate::{
    error::AppError,
    providers::agents::{openbot_db_candidates, AgentPaths},
};

#[tauri::command]
#[specta::specta]
pub async fn agent_focus(
    agent: String,
    pid: Option<u32>,
    project: Option<String>,
) -> Result<bool, AppError> {
    let focused = tokio::task::spawn_blocking(move || {
        crate::providers::agents::focus_agent_window(&agent, pid, project.as_deref())
    })
    .await
    .map_err(|err| AppError::Other(format!("Kunne ikke fokusere agent-vindue: {err}")))?;
    Ok(focused)
}

/// Én lokal sti som agents-provideren læser, så brugeren kan se præcis hvad der
/// scannes — og at intet sendes videre.
#[derive(Debug, Clone, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct AgentSource {
    pub id: String,
    pub label: String,
    pub path: String,
    pub exists: bool,
    pub is_dir: bool,
}

#[tauri::command]
#[specta::specta]
pub fn agents_sources(window: tauri::Window) -> Result<Vec<AgentSource>, AppError> {
    crate::commands::ensure_control_window(&window)?;
    let paths = AgentPaths::from_env();
    let mut openbot_dbs = openbot_db_candidates(&paths);
    if openbot_dbs.is_empty() {
        openbot_dbs.push(paths.openbot_db.clone());
    }

    let mut entries: Vec<(&str, &str, PathBuf)> = vec![
        (
            "antigravity-db",
            "Antigravity — samtaledatabase",
            paths.agy_db,
        ),
        (
            "antigravity-brain",
            "Antigravity — arbejdsfiler",
            paths.agy_brain,
        ),
        ("codex-db", "Codex — database", paths.codex_db),
        (
            "codex-sessions",
            "Codex — sessionsfiler",
            paths.codex_sessions,
        ),
        (
            "claude-projects",
            "Claude Code — projektfiler",
            paths.claude_projects,
        ),
        (
            "claude-todos",
            "Claude Code — todo-filer",
            paths.claude_todos,
        ),
        (
            "gemini-tmp",
            "Gemini CLI — midlertidige filer",
            paths.gemini_tmp,
        ),
        ("opencode-db", "OpenCode — database", paths.opencode_db),
        (
            "freebuff-projects",
            "Freebuff — projektdatabaser",
            paths.freebuff_projects,
        ),
        (
            "grokbot-daemon",
            "Grok Bot — daemon-status",
            paths.grokbot_daemon,
        ),
        ("kilo-db", "Kilo — sessionsdatabase", paths.kilo_db),
    ];
    // Option-stier afhænger af om APPDATA/LOCALAPPDATA findes i miljøet.
    if let Some(path) = paths.devin_db {
        entries.push(("devin-db", "Devin — sessionsdatabase", path));
    }
    if let Some(path) = paths.cursor_db {
        entries.push(("cursor-db", "Cursor — globalStorage", path));
    }
    if let Some(path) = paths.hermes_root {
        entries.push(("hermes", "Hermes — profil-databaser", path));
    }
    if let Some(path) = paths.grokbot_persistence {
        entries.push(("grokbot-persistence", "Grok Bot — persistens", path));
    }
    if let Some(path) = paths.qoder_db {
        entries.push(("qoder-db", "Qoder — sessionsdatabase", path));
    }
    if let Some(path) = paths.qoder_turn_db {
        entries.push(("qoder-turn-db", "Qoder — turn-buffer", path));
    }
    if let Some(path) = paths.appdata {
        entries.push((
            "editor-tasks",
            "VS Code-udvidelser (Cline, Roo Code, Kilo Code) — opgavefiler",
            path,
        ));
    }

    let mut sources: Vec<AgentSource> = entries
        .into_iter()
        .map(|(id, label, path)| AgentSource {
            id: id.to_string(),
            label: label.to_string(),
            exists: path.exists(),
            is_dir: path.is_dir(),
            path: path.to_string_lossy().to_string(),
        })
        .collect();
    for (index, path) in openbot_dbs.into_iter().enumerate() {
        sources.push(AgentSource {
            id: if index == 0 {
                "openbot-db".to_string()
            } else {
                format!("openbot-db-{}", index + 1)
            },
            label: "OpenBot — database".to_string(),
            exists: path.exists(),
            is_dir: path.is_dir(),
            path: path.to_string_lossy().to_string(),
        });
    }
    Ok(sources)
}
