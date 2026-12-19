use std::path::Path;

use serde_json::Value;

use super::super::common::*;
use super::super::{openbot_db_candidates, AgentPaths, SourceCache};
use super::AgentAdapter;
use crate::providers::agents::{
    process::ProcessIndex, sqlite::open_readonly, AgentSession, AgentStatus, AgentTodoProgress,
};

pub(super) struct OpenBotAdapter;

impl AgentAdapter for OpenBotAdapter {
    fn scan(
        &self,
        paths: &AgentPaths,
        procs: &ProcessIndex,
        now: i64,
        cache: Option<&mut SourceCache>,
    ) -> Vec<AgentSession> {
        scan_openbot_cached(paths, procs, now, cache)
    }
}

// ---------------------------------------------------------------------------
// OpenBot (%APPDATA%\OpenBot\openbot.db eller local-servers\<id>\openbot.db)
//
// OpenBot gemmer tråde, ture og beskeder i projection_-tabellerne. En tråd er
// aktiv mens dens active_turn_id peger på en running-turn. prompt.requested /
// prompt.resolved i aktivitetsloggen viser om turen venter på brugeren.
// ---------------------------------------------------------------------------

const OPENBOT_EXES: &[&str] = &["openbot"];

#[allow(dead_code)]
pub fn scan_openbot(paths: &AgentPaths, procs: &ProcessIndex, now: i64) -> Vec<AgentSession> {
    scan_openbot_cached(paths, procs, now, None)
}

fn scan_openbot_cached(
    paths: &AgentPaths,
    procs: &ProcessIndex,
    now: i64,
    mut cache: Option<&mut SourceCache>,
) -> Vec<AgentSession> {
    if !procs.has_any(OPENBOT_EXES) {
        return Vec::new();
    }
    let mut out = Vec::new();
    for db_path in openbot_db_candidates(paths) {
        let fresh = SourceCache::scan_db_cached(
            &mut cache,
            &db_path,
            procs,
            |fp| fp,
            |_| scan_openbot_impl(&db_path, procs, now),
        );
        for session in fresh {
            if !out
                .iter()
                .any(|existing: &AgentSession| existing.id == session.id)
            {
                out.push(session);
            }
        }
    }
    out
}

struct OpenBotTurn {
    id: String,
    status: String,
    started_ms: i64,
    completed_ms: i64,
}

fn ms_from_timestamp(raw: &str) -> i64 {
    parse_timestamp_ms(raw).unwrap_or(0)
}

fn query_latest_turn(
    conn: &rusqlite::Connection,
    thread_id: &str,
    active_turn_id: Option<&str>,
) -> Option<OpenBotTurn> {
    let sql = if active_turn_id.is_some() {
        "SELECT turn_id, status, started_at, COALESCE(completed_at, '') \
         FROM projection_turns WHERE turn_id = ?1 LIMIT 1"
    } else {
        "SELECT turn_id, status, started_at, COALESCE(completed_at, '') \
         FROM projection_turns WHERE thread_id = ?1 ORDER BY started_at DESC LIMIT 1"
    };
    let key = active_turn_id.unwrap_or(thread_id);
    conn.query_row(sql, [key], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, String>(2)?,
            r.get::<_, String>(3)?,
        ))
    })
    .ok()
    .map(|(id, status, started, completed)| OpenBotTurn {
        id,
        status,
        started_ms: ms_from_timestamp(&started),
        completed_ms: ms_from_timestamp(&completed),
    })
}

fn max_timestamp_in_table(conn: &rusqlite::Connection, table: &str, thread_id: &str) -> i64 {
    // table er en compile-time-konstant fra kaldstedet, aldrig brugerinput.
    let sql = format!("SELECT COALESCE(MAX(created_at), '') FROM {table} WHERE thread_id = ?1");
    conn.query_row(&sql, [thread_id], |r| r.get::<_, String>(0))
        .ok()
        .map(|raw| ms_from_timestamp(&raw))
        .unwrap_or(0)
}

fn latest_streaming_item_type(
    conn: &rusqlite::Connection,
    thread_id: &str,
    turn_id: &str,
) -> Option<String> {
    conn.query_row(
        "SELECT COALESCE(item_type, '') FROM projection_thread_messages \
         WHERE thread_id = ?1 AND turn_id = ?2 AND author = 'assistant' AND status = 'streaming' \
         ORDER BY created_at DESC LIMIT 1",
        [thread_id, turn_id],
        |r| r.get::<_, String>(0),
    )
    .ok()
    .and_then(|item| non_empty_trimmed(&item))
}

fn openbot_detail_for_item_type(item_type: Option<&str>) -> String {
    match item_type {
        Some("final_answer") => "Skriver svar…",
        Some("agent-exchange") => "Sender besked til agent",
        Some("memory-changes") => "Gemmer hukommelse",
        Some("commentary") => "Tænker…",
        _ => "Arbejder…",
    }
    .to_string()
}

fn has_unresolved_prompt(conn: &rusqlite::Connection, thread_id: &str, turn_id: &str) -> bool {
    conn.query_row(
        "SELECT \
            COALESCE(SUM(CASE WHEN activity_type = 'prompt.requested' THEN 1 ELSE 0 END), 0), \
            COALESCE(SUM(CASE WHEN activity_type = 'prompt.resolved' THEN 1 ELSE 0 END), 0) \
         FROM projection_thread_activities \
         WHERE thread_id = ?1 AND turn_id = ?2 \
           AND activity_type IN ('prompt.requested', 'prompt.resolved')",
        [thread_id, turn_id],
        |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)),
    )
    .map(|(requested, resolved)| requested > resolved)
    .unwrap_or(false)
}

fn parse_openbot_plan(message_json: &str) -> Option<AgentTodoProgress> {
    let value = serde_json::from_str::<Value>(message_json).ok()?;
    let steps = value.pointer("/plan/steps")?.as_array()?;

    let mut total = 0u32;
    let mut done = 0u32;
    let mut current: Option<String> = None;
    for step in steps {
        let status = step
            .get("status")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_ascii_lowercase()
            .replace(['_', '-'], "");
        if status == "cancelled" || status == "canceled" {
            continue;
        }
        total += 1;
        if matches!(status.as_str(), "completed" | "done") {
            done += 1;
        } else if status == "inprogress" && current.is_none() {
            let text = step
                .get("text")
                .or_else(|| step.get("content"))
                .or_else(|| step.get("activeForm"))
                .and_then(Value::as_str)
                .unwrap_or("");
            current = short_title_len(text, 72);
        }
    }

    (total > 0).then_some(AgentTodoProgress {
        done,
        total,
        current,
    })
}

fn read_openbot_todo(
    conn: &rusqlite::Connection,
    thread_id: &str,
    turn_id: &str,
) -> Option<AgentTodoProgress> {
    conn.query_row(
        "SELECT message_json FROM projection_thread_messages \
         WHERE thread_id = ?1 AND turn_id = ?2 AND item_type = 'plan' \
         ORDER BY created_at DESC LIMIT 1",
        [thread_id, turn_id],
        |r| r.get::<_, String>(0),
    )
    .ok()
    .and_then(|json| parse_openbot_plan(&json))
}

fn without_openbot_attachments(raw: &str) -> String {
    const MARKER: &str = "](attachment:";
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    loop {
        let Some(start) = rest.find("@[") else {
            out.push_str(rest);
            break;
        };
        let Some(marker_rel) = rest[start..].find(MARKER) else {
            out.push_str(rest);
            break;
        };
        let content_start = start + marker_rel + MARKER.len();
        let Some(end_rel) = rest[content_start..].find(')') else {
            out.push_str(rest);
            break;
        };
        out.push_str(&rest[..start]);
        rest = &rest[content_start + end_rel + 1..];
    }
    out
}

fn clean_openbot_prompt(raw: &str) -> Option<String> {
    let without_attachments = without_openbot_attachments(raw);
    let first_line = without_attachments
        .lines()
        .find(|line| !line.trim().is_empty())?
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    if first_line.to_ascii_lowercase().starts_with("status:") {
        return None;
    }
    let mut text = first_line.as_str();
    for prefix in [
        "Opgave fra brugeren:",
        "Brugerens opgave:",
        "Opgave:",
        "Onboarding uden kodeændringer:",
    ] {
        if let Some(rest) = text.strip_prefix(prefix) {
            text = rest.trim_start();
            break;
        }
    }
    short_title_len(text, 64)
}

fn read_openbot_prompt(
    conn: &rusqlite::Connection,
    thread_id: &str,
    turn_id: &str,
) -> Option<String> {
    let mut stmt = conn
        .prepare(
            "SELECT COALESCE(json_extract(message_json, '$.text'), '') \
             FROM projection_thread_messages \
             WHERE thread_id = ?1 AND turn_id = ?2 AND author IN ('user', 'agent') \
             ORDER BY created_at ASC LIMIT 4",
        )
        .ok()?;
    let rows = stmt
        .query_map([thread_id, turn_id], |r| r.get::<_, String>(0))
        .ok()?;
    for raw in rows.flatten() {
        if let Some(prompt) = clean_openbot_prompt(&raw) {
            return Some(prompt);
        }
    }
    None
}

fn scan_openbot_impl(db_path: &Path, procs: &ProcessIndex, now: i64) -> Vec<AgentSession> {
    let running = procs.has_any(OPENBOT_EXES);
    if !running {
        return Vec::new();
    }
    let Some(conn) = open_readonly(db_path) else {
        return Vec::new();
    };
    let pid = procs.first_pid(OPENBOT_EXES);
    let recent_cutoff_seconds = (now - MAX_RECENT_MS) / 1000;
    let active_cutoff = now - WORKING_TIMEOUT_MS;

    let mut stmt = match conn.prepare(
        "SELECT t.thread_id, t.agent_id, COALESCE(t.title, ''), t.active_turn_id, \
                COALESCE(t.updated_at, ''), \
                COALESCE(json_extract(a.agent_json, '$.name'), '') \
         FROM projection_threads t \
         LEFT JOIN projection_agents a ON a.agent_id = t.agent_id \
         WHERE t.active_turn_id IS NOT NULL \
            OR CAST(strftime('%s', t.updated_at) AS INTEGER) >= ?1 \
         ORDER BY t.updated_at DESC \
         LIMIT 24",
    ) {
        Ok(s) => s,
        Err(err) => {
            log::warn!(target: "provider:agents", "OpenBot SQL-fejl (projection_threads): {err}");
            return Vec::new();
        }
    };

    type ThreadRow = (String, String, String, Option<String>, String, String);
    let rows: Vec<ThreadRow> = match stmt.query_map([recent_cutoff_seconds], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, String>(2).unwrap_or_default(),
            r.get::<_, Option<String>>(3).unwrap_or(None),
            r.get::<_, String>(4).unwrap_or_default(),
            r.get::<_, String>(5).unwrap_or_default(),
        ))
    }) {
        Ok(iter) => iter.flatten().collect(),
        Err(err) => {
            log::warn!(target: "provider:agents", "OpenBot query-fejl (projection_threads): {err}");
            return Vec::new();
        }
    };

    let mut out = Vec::new();
    for (thread_id, _agent_id, raw_title, active_turn_id, updated_at, agent_name) in rows {
        if thread_id.is_empty() {
            continue;
        }

        let turn = query_latest_turn(&conn, &thread_id, active_turn_id.as_deref());
        let active_turn_is_running = active_turn_id
            .as_deref()
            .zip(turn.as_ref().map(|t| t.id.as_str()))
            .map(|(active, latest)| active == latest)
            .unwrap_or(false)
            && turn
                .as_ref()
                .map(|t| t.status.eq_ignore_ascii_case("running"))
                .unwrap_or(false);

        let msg_max = max_timestamp_in_table(&conn, "projection_thread_messages", &thread_id);
        let updated_ms = ms_from_timestamp(&updated_at);
        let turn_started_ms = turn.as_ref().map(|t| t.started_ms).unwrap_or(0);
        let turn_completed_ms = turn.as_ref().map(|t| t.completed_ms).unwrap_or(0);

        let waiting = active_turn_is_running
            && turn
                .as_ref()
                .map(|t| has_unresolved_prompt(&conn, &thread_id, &t.id))
                .unwrap_or(false);

        let live_activity_ms = updated_ms.max(msg_max).max(turn_started_ms);
        let completed_activity_ms = msg_max.max(turn_completed_ms);
        let last_active_ms = if active_turn_is_running {
            live_activity_ms
        } else {
            completed_activity_ms.max(turn_started_ms)
        };

        let todo = turn
            .as_ref()
            .and_then(|t| read_openbot_todo(&conn, &thread_id, &t.id));

        let (status, detail) = if waiting {
            (
                AgentStatus::Waiting,
                Some("Stiller et spørgsmål".to_string()),
            )
        } else if active_turn_is_running && live_activity_ms >= active_cutoff {
            let item_type = turn
                .as_ref()
                .and_then(|t| latest_streaming_item_type(&conn, &thread_id, &t.id));
            (
                AgentStatus::Working,
                Some(openbot_detail_for_item_type(item_type.as_deref())),
            )
        } else if active_turn_is_running {
            // En running-turn uden friske livstegn er et crash eller en hængt kørsel.
            (AgentStatus::Idle, None)
        } else if turn
            .as_ref()
            .map(|t| t.status.eq_ignore_ascii_case("completed"))
            .unwrap_or(false)
        {
            (AgentStatus::Ready, Some("Klar til svar".to_string()))
        } else {
            (AgentStatus::Idle, None)
        };

        let is_active = matches!(status, AgentStatus::Working | AgentStatus::Waiting);
        if !is_active && (last_active_ms <= 0 || now - last_active_ms > MAX_RECENT_MS) {
            continue;
        }

        let prompt_title = turn
            .as_ref()
            .and_then(|t| read_openbot_prompt(&conn, &thread_id, &t.id));
        let clean_agent_name = non_empty_trimmed(&agent_name);
        let agent_label = clean_agent_name
            .clone()
            .unwrap_or_else(|| "OpenBot".to_string());
        let thread_title = non_empty_trimmed(&raw_title).filter(|title| {
            clean_agent_name
                .as_deref()
                .map(|name| !title.eq_ignore_ascii_case(name))
                .unwrap_or(true)
        });
        let title = prompt_title.or(thread_title);

        out.push(AgentSession {
            id: format!("openbot:{thread_id}"),
            agent: "openbot".to_string(),
            agent_label,
            title,
            project: None,
            status,
            last_active_ms,
            detail,
            subagent_count: 0,
            todo,
            pid,
            process_running: running,
        });
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use rusqlite::Connection;
    use std::fs;

    fn test_db(tag: &str) -> (std::path::PathBuf, Connection) {
        let root = std::env::temp_dir().join(format!(
            "open_dock_openbot_test_{tag}_{}",
            uuid::Uuid::new_v4()
        ));
        fs::create_dir_all(&root).unwrap();
        let path = root.join("openbot.db");
        let conn = Connection::open(&path).unwrap();
        conn.execute_batch(
            "CREATE TABLE projection_agents (
                agent_id TEXT PRIMARY KEY,
                agent_json TEXT NOT NULL
            );
            CREATE TABLE projection_threads (
                thread_id TEXT PRIMARY KEY,
                agent_id TEXT NOT NULL,
                title TEXT NOT NULL,
                active_turn_id TEXT,
                updated_at TEXT NOT NULL
            );
            CREATE TABLE projection_turns (
                turn_id TEXT PRIMARY KEY,
                thread_id TEXT NOT NULL,
                status TEXT NOT NULL,
                started_at TEXT NOT NULL,
                completed_at TEXT
            );
            CREATE TABLE projection_thread_messages (
                thread_id TEXT NOT NULL,
                message_id TEXT NOT NULL,
                turn_id TEXT,
                author TEXT NOT NULL,
                status TEXT NOT NULL,
                item_type TEXT,
                created_at TEXT NOT NULL,
                message_json TEXT NOT NULL
            );
            CREATE TABLE projection_thread_activities (
                activity_id TEXT PRIMARY KEY,
                thread_id TEXT NOT NULL,
                turn_id TEXT,
                activity_type TEXT NOT NULL,
                payload_json TEXT NOT NULL,
                created_at TEXT NOT NULL
            );",
        )
        .unwrap();
        (path, conn)
    }

    fn insert_agent(conn: &Connection, id: &str, name: &str) {
        conn.execute(
            "INSERT INTO projection_agents VALUES (?1, json_object('name', ?2))",
            (id, name),
        )
        .unwrap();
    }

    fn insert_thread(
        conn: &Connection,
        thread: &str,
        agent: &str,
        title: &str,
        active_turn: Option<&str>,
        updated: &str,
    ) {
        conn.execute(
            "INSERT INTO projection_threads VALUES (?1, ?2, ?3, ?4, ?5)",
            (thread, agent, title, active_turn, updated),
        )
        .unwrap();
    }

    fn insert_turn(
        conn: &Connection,
        turn: &str,
        thread: &str,
        status: &str,
        started: &str,
        completed: Option<&str>,
    ) {
        conn.execute(
            "INSERT INTO projection_turns VALUES (?1, ?2, ?3, ?4, ?5)",
            (turn, thread, status, started, completed),
        )
        .unwrap();
    }

    #[test]
    fn openbot_threads_bliver_til_sessioner_med_status_og_todo() {
        let (db, conn) = test_db("scan");
        insert_agent(&conn, "agent-1", "Dock Lead");
        insert_agent(&conn, "agent-2", "QA & Test");
        insert_agent(&conn, "agent-3", "Rust Core");

        insert_thread(
            &conn,
            "thread-working",
            "agent-1",
            "Dock Lead",
            Some("turn-working"),
            "2026-12-19T00:00:10.000Z",
        );
        insert_turn(
            &conn,
            "turn-working",
            "thread-working",
            "running",
            "2026-12-19T00:00:00.000Z",
            None,
        );
        conn.execute(
            "INSERT INTO projection_thread_messages VALUES (
                'thread-working', 'm-user', 'turn-working', 'user', 'completed', NULL,
                '2026-12-19T00:00:01.000Z',
                '{\"text\":\"Ret navnevisning og opgave\"}'
            )",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO projection_thread_messages VALUES (
                'thread-working', 'm-plan', 'turn-working', 'assistant', 'streaming', 'plan',
                '2026-12-19T00:00:05.000Z',
                '{\"plan\":{\"steps\":[{\"text\":\"Færdig\",\"status\":\"completed\"},{\"text\":\"Nu kører\",\"status\":\"inProgress\"},{\"text\":\"Senere\",\"status\":\"pending\"}]}}'
            )",
            [],
        )
        .unwrap();

        insert_thread(
            &conn,
            "thread-waiting",
            "agent-2",
            "Spørgsmål til brugeren",
            Some("turn-waiting"),
            "2026-12-19T00:00:09.000Z",
        );
        insert_turn(
            &conn,
            "turn-waiting",
            "thread-waiting",
            "running",
            "2026-12-19T00:00:01.000Z",
            None,
        );
        conn.execute(
            "INSERT INTO projection_thread_activities VALUES (
                'a-prompt', 'thread-waiting', 'turn-waiting', 'prompt.requested',
                '{\"requestId\":\"r1\"}', '2026-12-19T00:00:08.000Z'
            )",
            [],
        )
        .unwrap();

        insert_thread(
            &conn,
            "thread-ready",
            "agent-3",
            "Rust Core",
            None,
            "2026-12-19T00:00:07.000Z",
        );
        insert_turn(
            &conn,
            "turn-ready",
            "thread-ready",
            "completed",
            "2026-12-18T23:59:40.000Z",
            Some("2026-12-19T00:00:06.000Z"),
        );
        conn.execute(
            "INSERT INTO projection_thread_messages VALUES (
                'thread-ready', 'm-final', 'turn-ready', 'assistant', 'completed', 'final_answer',
                '2026-12-19T00:00:06.000Z', '{}'
            )",
            [],
        )
        .unwrap();
        drop(conn);

        let now = parse_timestamp_ms("2026-12-19T00:00:10.000Z").unwrap();
        let procs = ProcessIndex::from_exes(&["openbot"]);
        let sessions = scan_openbot_impl(&db, &procs, now);

        assert_eq!(sessions.len(), 3, "{sessions:?}");
        let working = sessions
            .iter()
            .find(|s| s.id == "openbot:thread-working")
            .unwrap();
        assert_eq!(working.status, AgentStatus::Working);
        assert_eq!(working.agent_label, "Dock Lead");
        assert_eq!(working.title.as_deref(), Some("Ret navnevisning og opgave"));
        let todo = working.todo.as_ref().unwrap();
        assert_eq!(todo.done, 1);
        assert_eq!(todo.total, 3);
        assert_eq!(todo.current.as_deref(), Some("Nu kører"));

        let waiting = sessions
            .iter()
            .find(|s| s.id == "openbot:thread-waiting")
            .unwrap();
        assert_eq!(waiting.status, AgentStatus::Waiting);
        assert_eq!(waiting.detail.as_deref(), Some("Stiller et spørgsmål"));
        assert_eq!(waiting.title.as_deref(), Some("Spørgsmål til brugeren"));

        let ready = sessions
            .iter()
            .find(|s| s.id == "openbot:thread-ready")
            .unwrap();
        assert_eq!(ready.status, AgentStatus::Ready);
        assert_eq!(ready.detail.as_deref(), Some("Klar til svar"));

        let _ = fs::remove_dir_all(db.parent().unwrap());
    }

    #[test]
    fn openbot_prompt_renses_til_kort_opgavetekst() {
        assert_eq!(
            clean_openbot_prompt("Opgave fra brugeren: lav dark mode\nMere kontekst").as_deref(),
            Some("lav dark mode")
        );
        assert_eq!(
            clean_openbot_prompt("Hej, kan du rette docken?").as_deref(),
            Some("Hej, kan du rette docken?")
        );
        assert_eq!(
            clean_openbot_prompt(
                "@[image.png](attachment:d7e5377b-f739-4125-8e27-2b8f058f7edc)  Ret agentvisningen"
            )
            .as_deref(),
            Some("Ret agentvisningen")
        );
        assert_eq!(clean_openbot_prompt("Status: done Result: færdig"), None);
    }

    #[test]
    fn openbot_running_turn_bliver_idle_uden_friske_livstegn() {
        let (db, conn) = test_db("stale");
        insert_agent(&conn, "agent-1", "Dock Lead");
        insert_thread(
            &conn,
            "thread-stale",
            "agent-1",
            "Dock Lead",
            Some("turn-stale"),
            "2026-12-18T23:50:00.000Z",
        );
        insert_turn(
            &conn,
            "turn-stale",
            "thread-stale",
            "running",
            "2026-12-18T23:50:00.000Z",
            None,
        );
        drop(conn);

        let now = parse_timestamp_ms("2026-12-19T00:00:00.000Z").unwrap();
        let procs = ProcessIndex::from_exes(&["openbot"]);
        let sessions = scan_openbot_impl(&db, &procs, now);

        assert_eq!(sessions.len(), 1, "{sessions:?}");
        assert_eq!(sessions[0].status, AgentStatus::Idle);
        assert_eq!(sessions[0].detail, None);
        let _ = fs::remove_dir_all(db.parent().unwrap());
    }
}
