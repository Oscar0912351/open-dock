use std::path::{Path, PathBuf};

use serde_json::Value;

use super::super::common::*;
use super::super::{AgentPaths, SourceCache};
use super::AgentAdapter;
use crate::providers::agents::{
    process::ProcessIndex,
    sqlite::{db_fingerprint, open_readonly},
    AgentSession, AgentStatus,
};

pub(super) struct FreebuffAdapter;

impl AgentAdapter for FreebuffAdapter {
    fn scan(
        &self,
        paths: &AgentPaths,
        procs: &ProcessIndex,
        now: i64,
        cache: Option<&mut SourceCache>,
    ) -> Vec<AgentSession> {
        scan_freebuff_cached(&paths.freebuff_projects, procs, now, cache)
    }
}

// ---------------------------------------------------------------------------
// 15. Freebuff (%USERPROFILE%\.config\freebuff-desktop\projects\<projekt>\desktop-v2.db)
//
// Hvert projekt har sin egen SQLite. En tur er i gang når `last_prompt_at` er
// nyere end `last_turn_finished_at` (eller den aldrig er sat); detaljen kommer
// fra `messages.parts_json` (kind = tool/reasoning/text/agent). `updated_at`
// bruges bevidst ikke som aktivitet: den bumpes også når tråden blot åbnes.
// ---------------------------------------------------------------------------

const FREEBUFF_EXES: &[&str] = &["freebuff"];
const FREEBUFF_DB_NAME: &str = "desktop-v2.db";
const MAX_THREADS_PER_PROJECT: usize = 12;
/// Der åbnes kun databaser hvis fingeraftryk er friskt nok til at kunne give
/// en session; resten ville blive filtreret væk alligevel. Dette loft er kun et
/// sikkerhedsnet mod unormalt mange projektmapper.
const MAX_PROJECT_DBS: usize = 24;

#[allow(dead_code)]
pub fn scan_freebuff(paths: &AgentPaths, procs: &ProcessIndex, now: i64) -> Vec<AgentSession> {
    scan_freebuff_cached(&paths.freebuff_projects, procs, now, None)
}

fn scan_freebuff_cached(
    root: &Path,
    procs: &ProcessIndex,
    now: i64,
    mut cache: Option<&mut SourceCache>,
) -> Vec<AgentSession> {
    if !procs.has_any(FREEBUFF_EXES) {
        return Vec::new();
    }
    let dir_ok = match cache.as_deref_mut() {
        Some(c) => c.dir_exists(root, now),
        None => root.is_dir(),
    };
    if !dir_ok {
        return Vec::new();
    }

    let recent_cutoff = now - MAX_RECENT_MS;
    let mut dbs: Vec<(PathBuf, i64)> = Vec::new();
    for file in walk_files(root, &["db"], 2, now, cache.map(|c| c.dirs())) {
        if file.path.file_name().and_then(|n| n.to_str()) != Some(FREEBUFF_DB_NAME) {
            continue;
        }
        let Some(fingerprint) = db_fingerprint(&file.path) else {
            continue;
        };
        if fingerprint.0 < recent_cutoff {
            continue;
        }
        dbs.push((file.path, fingerprint.0));
    }
    if dbs.len() > MAX_PROJECT_DBS {
        dbs.sort_by_key(|a| std::cmp::Reverse(a.1));
        dbs.truncate(MAX_PROJECT_DBS);
    }

    // Ingen DB-resultatcache her: `reconcile_cached_sessions` nedgraderer
    // "arbejder" efter tre minutters uro i `last_active_ms`, og Freebuff skriver
    // ikke nødvendigvis til `messages` så tit. Kadencen pr. adapter og
    // mtime-filteret ovenfor holder alligevel antallet af åbninger nede.
    let mut out = Vec::new();
    for (db_path, _) in dbs {
        out.extend(scan_freebuff_db(&db_path, procs, now));
    }
    out
}

struct FreebuffThread {
    id: String,
    title: String,
    project_path: String,
    prompt_at: i64,
    finished_at: i64,
    alive_at: i64,
    outcome: String,
    updated_at: i64,
}

struct FreebuffMessage {
    role: String,
    ts: i64,
    parts: Value,
}

impl FreebuffMessage {
    fn assistant_parts(&self) -> Option<&[Value]> {
        if self.role != "assistant" {
            return None;
        }
        self.parts.as_array().map(|parts| parts.as_slice())
    }
}

fn scan_freebuff_db(db_path: &Path, procs: &ProcessIndex, now: i64) -> Vec<AgentSession> {
    let Some(conn) = open_readonly(db_path) else {
        return Vec::new();
    };
    let pid = procs.first_pid(FREEBUFF_EXES);
    let recent_cutoff = now - MAX_RECENT_MS;

    let mut stmt = match conn.prepare(
        "SELECT id, COALESCE(title, ''), COALESCE(project_path, ''), \
                COALESCE(last_prompt_at, 0), COALESCE(last_turn_finished_at, 0), \
                COALESCE(turn_alive_at, 0), COALESCE(last_turn_outcome, ''), updated_at \
         FROM threads \
         WHERE sidebar_archived_at IS NULL \
           AND MAX(COALESCE(last_prompt_at, 0), COALESCE(last_turn_finished_at, 0), \
                   COALESCE(turn_alive_at, 0), updated_at) >= ?1 \
         ORDER BY MAX(COALESCE(last_prompt_at, 0), COALESCE(last_turn_finished_at, 0), \
                      COALESCE(turn_alive_at, 0), updated_at) DESC \
         LIMIT ?2",
    ) {
        Ok(stmt) => stmt,
        Err(err) => {
            log::warn!(target: "provider:agents", "Freebuff SQL-fejl (threads): {err}");
            return Vec::new();
        }
    };

    let rows: Vec<FreebuffThread> = match stmt.query_map(
        rusqlite::params![recent_cutoff, MAX_THREADS_PER_PROJECT as i64],
        |r| {
            Ok(FreebuffThread {
                id: r.get(0)?,
                title: r.get(1)?,
                project_path: r.get(2)?,
                prompt_at: r.get(3)?,
                finished_at: r.get(4)?,
                alive_at: r.get(5)?,
                outcome: r.get(6)?,
                updated_at: r.get(7)?,
            })
        },
    ) {
        Ok(iter) => iter.flatten().collect(),
        Err(err) => {
            log::warn!(target: "provider:agents", "Freebuff query-fejl (threads): {err}");
            return Vec::new();
        }
    };

    let mut out = Vec::new();
    for row in rows {
        if row.id.is_empty() {
            continue;
        }

        let last = last_message(&conn, &row.id);
        let message_ts = last.as_ref().map(|m| m.ts).unwrap_or(0);
        // Vist aktivitet holdes ude af `last_active_ms` (den bumpes også når
        // tråden blot åbnes), men et igangværende svar skriver til `updated_at`,
        // så den bruges til at afgøre om turen stadig lever.
        let last_active_ms = row
            .prompt_at
            .max(row.finished_at)
            .max(row.alive_at)
            .max(message_ts);
        let turn_open = row.prompt_at > 0 && row.prompt_at > row.finished_at;
        let heartbeat = last_active_ms.max(row.updated_at);
        let working = turn_open && now - heartbeat <= WORKING_TIMEOUT_MS;

        let (status, detail, subagent_count) = if working {
            match last.as_ref().and_then(|m| m.assistant_parts()) {
                Some(parts) => classify_parts(parts),
                None => (AgentStatus::Working, Some("Arbejder…".to_string()), 0u32),
            }
        } else if turn_open {
            // Turen startede, men er død uden at afslutte (lukket vindue/crash).
            (AgentStatus::Idle, None, 0)
        } else if row.finished_at > 0 {
            match row.outcome.as_str() {
                "" | "completed" => (AgentStatus::Ready, Some("Klar til svar".to_string()), 0),
                _ => (AgentStatus::Idle, None, 0),
            }
        } else if last.as_ref().is_some_and(|m| m.role == "assistant") {
            (AgentStatus::Ready, Some("Klar til svar".to_string()), 0)
        } else {
            (AgentStatus::Idle, None, 0)
        };

        let is_active = matches!(status, AgentStatus::Working | AgentStatus::Waiting);
        if !is_active && (last_active_ms <= 0 || now - last_active_ms > MAX_RECENT_MS) {
            continue;
        }

        out.push(AgentSession {
            id: format!("freebuff:{}", row.id),
            agent: "freebuff".to_string(),
            agent_label: "Freebuff".to_string(),
            title: non_empty_trimmed(&row.title),
            project: project_from_path_str(&row.project_path),
            status,
            last_active_ms,
            detail,
            subagent_count,
            todo: None,
            pid,
            process_running: true,
        });
    }

    out
}

fn last_message(conn: &rusqlite::Connection, thread_id: &str) -> Option<FreebuffMessage> {
    conn.query_row(
        "SELECT role, ts, parts_json FROM messages \
         WHERE thread_id = ?1 ORDER BY seq DESC LIMIT 1",
        [thread_id],
        |r| {
            let role: String = r.get(0)?;
            let ts: i64 = r.get(1)?;
            let raw: String = r.get(2).unwrap_or_default();
            Ok(FreebuffMessage {
                role,
                ts,
                parts: serde_json::from_str(&raw).unwrap_or(Value::Null),
            })
        },
    )
    .ok()
}

fn map_freebuff_tool(name: &str) -> &'static str {
    match name {
        "run_terminal_command" | "run_terminal" | "bash" => "Kører kommando",
        "str_replace" | "write_file" | "edit_file" | "apply_patch" => "Redigerer filer",
        "read_files" | "read_file" | "code_search" | "glob" | "list_directory" => "Læser filer",
        "read_url" => "Læser side",
        "write_todos" => "Opdaterer plan",
        "web_search" => "Søger på nettet",
        "preview_screenshot" | "preview_evaluate" | "preview_navigate" | "preview_click"
        | "preview_resize" | "preview_wait" | "preview_snapshot" => "Tester preview",
        "spawn_agents" | "freebuff_projects_subagent" | "create_subagent" => "Kører underagent",
        "call_mcp_tool" | "search_mcp_tools" => "Bruger MCP-værktøj",
        "generate_image" => "Laver billede",
        _ => "Bruger værktøj",
    }
}

/// Klassificér den seneste assistant-besked: seneste del der siger noget om
/// nuet bestemmer detaljen, og underagenter der ikke er færdige tælles med.
fn classify_parts(parts: &[Value]) -> (AgentStatus, Option<String>, u32) {
    let subagent_count = parts
        .iter()
        .filter(|part| part.get("kind").and_then(Value::as_str) == Some("agent"))
        .filter(|part| part.get("status").and_then(Value::as_str) != Some("done"))
        .count() as u32;

    let mut status = AgentStatus::Working;
    for part in parts.iter().rev() {
        match part.get("kind").and_then(Value::as_str).unwrap_or("") {
            "tool" => {
                let state = part
                    .get("status")
                    .and_then(Value::as_str)
                    .unwrap_or("running");
                if !matches!(state, "running" | "") {
                    continue; // færdige kald siger intet om hvad der sker nu
                }
                let name = part.get("toolName").and_then(Value::as_str).unwrap_or("");
                if matches!(name, "ask_questions" | "ask_user") {
                    status = AgentStatus::Waiting;
                    return (
                        status,
                        Some("Stiller et spørgsmål".to_string()),
                        subagent_count,
                    );
                }
                return (
                    status,
                    Some(map_freebuff_tool(name).to_string()),
                    subagent_count,
                );
            }
            "agent" => {
                if part.get("status").and_then(Value::as_str) != Some("done") {
                    return (status, Some("Kører underagent".to_string()), subagent_count);
                }
            }
            "reasoning" => return (status, Some("Tænker…".to_string()), subagent_count),
            "text" => return (status, Some("Skriver svar…".to_string()), subagent_count),
            _ => {}
        }
    }
    (status, None, subagent_count)
}
