use serde_json::Value;

use super::super::common::*;
use super::super::{AgentPaths, SourceCache};
use super::AgentAdapter;
use crate::providers::agents::{
    process::ProcessIndex, sqlite::open_readonly, AgentSession, AgentStatus, AgentTodoProgress,
};

pub(super) struct KiloAdapter;

impl AgentAdapter for KiloAdapter {
    fn scan(
        &self,
        paths: &AgentPaths,
        procs: &ProcessIndex,
        now: i64,
        cache: Option<&mut SourceCache>,
    ) -> Vec<AgentSession> {
        scan_kilo_cached(paths, procs, now, cache)
    }
}

// ---------------------------------------------------------------------------
// Kilo (Kilo Desktop + kilo CLI, %USERPROFILE%\.local\share\kilo\kilo.db)
//
// Kilo er en opencode-fork, men skemaet er afveget: `session` har hverken
// time_busy/time_idle/idle_outcome, og beskeder ligger i `message`/`part`
// (session_message/session_part findes som tomme legacy-tabeller). En tur er
// aktiv når seneste assistant-besked mangler time.completed — verificeret mod
// rigtig data, hvor kun den reelt aktive session havde ufuldendt besked.
// ---------------------------------------------------------------------------

const KILO_EXES: &[&str] = &["kilo", "kilo-desktop"];

#[allow(dead_code)]
pub fn scan_kilo(paths: &AgentPaths, procs: &ProcessIndex, now: i64) -> Vec<AgentSession> {
    scan_kilo_impl(&paths.kilo_db, procs, now)
}

fn scan_kilo_cached(
    paths: &AgentPaths,
    procs: &ProcessIndex,
    now: i64,
    mut cache: Option<&mut SourceCache>,
) -> Vec<AgentSession> {
    if !procs.has_any(KILO_EXES) {
        return Vec::new();
    }
    SourceCache::scan_db_cached(
        &mut cache,
        &paths.kilo_db,
        procs,
        now,
        |fp| fp,
        |_| scan_kilo_impl(&paths.kilo_db, procs, now),
    )
}

fn map_kilo_tool_name(name: &str) -> String {
    match name {
        "shell" | "bash" | "background_process" => "Kører kommando",
        "edit" | "write" | "patch" | "multiedit" => "Redigerer filer",
        "read" | "grep" | "glob" | "list" => "Læser filer",
        "websearch" | "webfetch" => "Søger på nettet",
        "subagent" | "task" => "Kører underagent",
        "question" => "Stiller et spørgsmål",
        "todowrite" => "Opdaterer plan",
        "desktop_browser_open" => "Bruger browser",
        _ => "Bruger værktøj",
    }
    .to_string()
}

fn tool_in_progress(status: &str) -> bool {
    !matches!(status, "completed" | "error")
}

/// Klassificér ét part-element (fra part.data). Værktøjsnavnet ligger i
/// `tool` (ikke `name` som hos opencode) og tilstanden i `state.status`.
fn kilo_classify_part(item: &Value) -> (AgentStatus, String) {
    let default = || (AgentStatus::Working, "Arbejder…".to_string());
    match item.get("type").and_then(Value::as_str) {
        Some("tool") => {
            let name = item.get("tool").and_then(Value::as_str).unwrap_or("");
            let status = item
                .pointer("/state/status")
                .and_then(Value::as_str)
                .unwrap_or("");
            if !tool_in_progress(status) {
                return default();
            }
            if name == "question" {
                (AgentStatus::Waiting, "Stiller et spørgsmål".to_string())
            } else if name == "plan_exit" {
                (AgentStatus::Waiting, "Afventer godkendelse".to_string())
            } else {
                (AgentStatus::Working, map_kilo_tool_name(name))
            }
        }
        Some("reasoning") => (AgentStatus::Working, "Tænker…".to_string()),
        Some("text") => (AgentStatus::Working, "Skriver svar…".to_string()),
        _ => default(),
    }
}

struct KiloMessageState {
    /// Om seneste assistant-besked mangler time.completed (= tur i gang).
    assistant_incomplete: bool,
    /// Id på seneste assistant-besked (til part-opslag).
    assistant_id: Option<String>,
    /// Om der overhovedet findes en assistant-besked.
    has_assistant: bool,
}

fn latest_assistant_state(conn: &rusqlite::Connection, sid: &str) -> KiloMessageState {
    let row = conn
        .query_row(
            "SELECT id, json_extract(data, '$.time.completed') \
             FROM message \
             WHERE session_id = ?1 AND json_extract(data, '$.role') = 'assistant' \
             ORDER BY time_created DESC LIMIT 1",
            [sid],
            |r| Ok((r.get::<_, String>(0)?, r.get::<_, Option<i64>>(1)?)),
        )
        .ok();
    match row {
        Some((id, completed)) => KiloMessageState {
            assistant_incomplete: completed.is_none(),
            assistant_id: Some(id),
            has_assistant: true,
        },
        None => KiloMessageState {
            assistant_incomplete: false,
            assistant_id: None,
            has_assistant: false,
        },
    }
}

fn max_table_activity(conn: &rusqlite::Connection, table: &str, sid: &str) -> i64 {
    // table er en compile-time-konstant fra kaldstedet, aldrig brugerinput.
    let sql = format!("SELECT COALESCE(MAX(time_updated), 0) FROM {table} WHERE session_id = ?1");
    conn.query_row(&sql, [sid], |r| r.get::<_, i64>(0))
        .unwrap_or(0)
}

fn read_todos(conn: &rusqlite::Connection, sid: &str) -> Option<AgentTodoProgress> {
    let mut stmt = conn
        .prepare("SELECT content, status FROM todo WHERE session_id = ?1 ORDER BY position")
        .ok()?;
    let rows = stmt
        .query_map([sid], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
        })
        .ok()?;

    let mut total = 0u32;
    let mut done = 0u32;
    let mut current: Option<String> = None;
    for row in rows.flatten() {
        let (content, status) = row;
        let status = status.trim().to_ascii_lowercase();
        if status == "cancelled" {
            continue;
        }
        total += 1;
        if matches!(status.as_str(), "completed" | "done") {
            done += 1;
        } else if status == "in_progress" && current.is_none() {
            current = short_title_len(&content, 72);
        }
    }
    (total > 0).then_some(AgentTodoProgress {
        done,
        total,
        current,
    })
}

fn scan_kilo_impl(db_path: &std::path::Path, procs: &ProcessIndex, now: i64) -> Vec<AgentSession> {
    let running = procs.has_any(KILO_EXES);
    if !running {
        return Vec::new();
    }
    let Some(conn) = open_readonly(db_path) else {
        return Vec::new();
    };
    let pid = procs.first_pid(KILO_EXES);
    let recent_cutoff = now - MAX_RECENT_MS;
    let active_cutoff = now - WORKING_TIMEOUT_MS;

    // time_updated er kun et grovt for-filter: detaljeret aktivitet udledes af
    // part/message-rækker, fordi time_updated kan bumpes ved blot at se sessionen.
    let mut stmt = match conn.prepare(
        "SELECT id, COALESCE(title, ''), directory \
         FROM session \
         WHERE parent_id IS NULL AND time_archived IS NULL AND time_updated >= ?1 \
         ORDER BY time_updated DESC \
         LIMIT 16",
    ) {
        Ok(s) => s,
        Err(err) => {
            log::warn!(target: "provider:agents", "Kilo SQL-fejl (session): {err}");
            return Vec::new();
        }
    };

    type SessionRow = (String, String, String);
    let rows: Vec<SessionRow> = match stmt.query_map([recent_cutoff], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1).unwrap_or_default(),
            r.get::<_, String>(2).unwrap_or_default(),
        ))
    }) {
        Ok(iter) => iter.flatten().collect(),
        Err(err) => {
            log::warn!(target: "provider:agents", "Kilo query-fejl (session): {err}");
            return Vec::new();
        }
    };

    let mut out = Vec::new();
    for (sid, title, directory) in rows {
        if sid.is_empty() {
            continue;
        }

        let msg_state = latest_assistant_state(&conn, &sid);

        // Børn (underagent-sessioner): busy = ufuldendt assistant-besked med
        // frisk aktivitet, samme regel som for forældre.
        let mut busy_children = 0i64;
        let mut child_max_activity = 0i64;
        if let Ok(mut child_stmt) = conn.prepare("SELECT id FROM session WHERE parent_id = ?1") {
            let children: Vec<String> = child_stmt
                .query_map([&sid], |r| r.get::<_, String>(0))
                .map(|iter| iter.flatten().collect())
                .unwrap_or_default();
            for child_id in children {
                let child_msg = latest_assistant_state(&conn, &child_id);
                let child_activity = max_table_activity(&conn, "part", &child_id)
                    .max(max_table_activity(&conn, "message", &child_id));
                child_max_activity = child_max_activity.max(child_activity);
                if child_msg.assistant_incomplete && child_activity >= active_cutoff {
                    busy_children += 1;
                }
            }
        }

        let part_max = max_table_activity(&conn, "part", &sid);
        let msg_max = max_table_activity(&conn, "message", &sid);
        let last_active_ms = part_max.max(msg_max).max(child_max_activity);

        // Ufuldendt besked uden frisk aktivitet = crash/aflåst tur, ikke arbejde.
        let busy = msg_state.assistant_incomplete && last_active_ms >= active_cutoff;

        let status;
        let detail: Option<String>;
        let mut subagent_count = 0u32;

        if busy {
            subagent_count = busy_children.max(0) as u32;

            // Levende detalje: seneste part på den aktive assistant-besked.
            let classified: Option<(AgentStatus, String)> = msg_state
                .assistant_id
                .as_deref()
                .and_then(|mid| {
                    conn.query_row(
                        "SELECT data FROM part WHERE message_id = ?1 \
                         ORDER BY time_updated DESC LIMIT 1",
                        [mid],
                        |r| r.get::<_, String>(0),
                    )
                    .ok()
                })
                .and_then(|data| {
                    serde_json::from_str::<Value>(&data)
                        .ok()
                        .map(|v| kilo_classify_part(&v))
                });

            let (mut st, mut det) =
                classified.unwrap_or((AgentStatus::Working, "Arbejder…".to_string()));
            if subagent_count > 0 && st != AgentStatus::Waiting {
                st = AgentStatus::Working;
                det = "Kører underagent".to_string();
            }
            status = st;
            detail = Some(det);
        } else if msg_state.assistant_incomplete {
            // Ufuldendt men uden frisk aktivitet: turen døde (crash/lukning).
            status = AgentStatus::Idle;
            detail = None;
        } else if msg_state.has_assistant {
            status = AgentStatus::Ready;
            detail = Some("Klar til svar".to_string());
        } else {
            status = AgentStatus::Idle;
            detail = None;
        }

        let is_active = matches!(status, AgentStatus::Working | AgentStatus::Waiting);
        if !is_active && (last_active_ms <= 0 || now - last_active_ms > MAX_RECENT_MS) {
            continue;
        }

        out.push(AgentSession {
            id: format!("kilo:{sid}"),
            agent: "kilo".to_string(),
            agent_label: "Kilo".to_string(),
            title: non_empty_trimmed(&title),
            project: project_from_path_str(&directory),
            status,
            last_active_ms,
            detail,
            subagent_count,
            todo: read_todos(&conn, &sid),
            pid,
            process_running: running,
        });
    }

    out
}
