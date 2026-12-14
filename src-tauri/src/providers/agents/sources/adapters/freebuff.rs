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
// nyere end `last_turn_finished_at` (eller den aldrig er sat).
//
// Nyere Freebuff-versioner kører turen i skyen og skriver hverken
// `last_turn_finished_at`, `turn_state` eller `messages` lokalt. Det eneste
// livstegn er `updated_at`, som skrives med 1-2 minutters mellemrum. Derfor:
// "arbejder" kræver enten et kørende tool i `messages.parts_json`, eller at
// `updated_at` er skrevet inden for `REMOTE_ACTIVE_MS`. Uden det vises tråden
// som `Idle` i stedet for at påstå arbejde i flere minutter efter turen.
// ---------------------------------------------------------------------------

const FREEBUFF_EXES: &[&str] = &["freebuff"];
const FREEBUFF_DB_NAME: &str = "desktop-v2.db";
const MAX_THREADS_PER_PROJECT: usize = 12;
/// Der åbnes kun databaser hvis fingeraftryk er friskt nok til at kunne give
/// en session; resten ville blive filtreret væk alligevel. Dette loft er kun et
/// sikkerhedsnet mod unormalt mange projektmapper.
const MAX_PROJECT_DBS: usize = 24;
/// Hvor længe en tråd uden lokale spor (sky-tur) må bære en "arbejder".
/// Freebuff skriver kun `updated_at` under sådan en tur, og skrivningen er det
/// eneste livstegn. Længere vindue gav falsk "arbejder" efter turen var slut.
const REMOTE_ACTIVE_MS: i64 = 90 * 1000;

#[allow(dead_code)]
pub fn scan_freebuff(paths: &AgentPaths, procs: &ProcessIndex, now: i64) -> Vec<AgentSession> {
    scan_freebuff_cached(&paths.freebuff_projects, procs, now, None)
}

/// En scannet tråd plus det der skal til for at holde antallet af påstande
/// nede: `silent` betyder at "arbejder" kun hviler på `updated_at`, ikke på et
/// kørende tool.
struct ScannedThread {
    session: AgentSession,
    silent: bool,
    written_at: i64,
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

    // Ingen DB-resultatcache her: både `updated_at` og `parts_json` ændres
    // løbende mens en tur kører, så et cachet svar ville være forældet med det
    // samme. Kadencen pr. adapter og mtime-filteret ovenfor holder antallet af
    // åbninger nede.
    let mut out: Vec<ScannedThread> = Vec::new();
    for (db_path, _) in dbs {
        out.extend(scan_freebuff_db(&db_path, procs, now));
    }
    keep_single_silent_claim(&mut out);

    out.into_iter().map(|item| item.session).collect()
}

/// Kun den nyest skrevne tråd uden lokale spor må stå som "arbejder". Ellers
/// ville to tråde i samme projekt vise to samtidige arbejdere, selv om kun den
/// ene (eller ingen) faktisk kører.
fn keep_single_silent_claim(items: &mut [ScannedThread]) {
    let mut best: Option<(i64, usize)> = None;
    for (idx, item) in items.iter().enumerate() {
        if !item.silent {
            continue;
        }
        match best {
            Some((at, _)) if at >= item.written_at => {}
            _ => best = Some((item.written_at, idx)),
        }
    }
    let keep = best.map(|(_, idx)| idx);
    for (idx, item) in items.iter_mut().enumerate() {
        if item.silent && Some(idx) != keep {
            item.session.status = AgentStatus::Idle;
            item.session.detail = None;
            item.session.subagent_count = 0;
        }
    }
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

fn scan_freebuff_db(db_path: &Path, procs: &ProcessIndex, now: i64) -> Vec<ScannedThread> {
    let Some(conn) = open_readonly(db_path) else {
        return Vec::new();
    };
    let pid = procs.first_pid(FREEBUFF_EXES);
    let process_running = procs.has_any(FREEBUFF_EXES);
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
        // så den bruges som livstegn for ture uden lokale spor.
        let last_active_ms = row
            .prompt_at
            .max(row.finished_at)
            .max(row.alive_at)
            .max(message_ts);
        let turn_open = row.prompt_at > 0 && row.prompt_at > row.finished_at;
        let heartbeat = last_active_ms.max(row.updated_at);
        let remote_fresh =
            row.updated_at > 0 && now.saturating_sub(row.updated_at) <= REMOTE_ACTIVE_MS;

        let mut silent = false;
        let (status, detail, subagent_count) = if turn_open {
            match last.as_ref().and_then(FreebuffMessage::assistant_parts) {
                Some(parts) => match classify_parts(parts) {
                    // Kørende tool/agent er ægte bevis. Tidsgrænsen er kun et
                    // sikkerhedsnet mod en tur der døde uden at afslutte.
                    Some((state, detail, subs))
                        if now.saturating_sub(heartbeat) <= WORKING_TIMEOUT_MS =>
                    {
                        (state, detail, subs)
                    }
                    // Alle trin er færdige: så er svaret skrevet. Ingen grund
                    // til at hænge på "arbejder" i flere minutter.
                    _ => (AgentStatus::Ready, Some("Klar til svar".to_string()), 0),
                },
                None => {
                    // Ingen assistant-række endnu: enten er turen lige startet,
                    // eller den kører i skyen uden lokale spor. Kun en frisk
                    // skrivning kan bære en "arbejder".
                    if remote_fresh {
                        silent = true;
                        (AgentStatus::Working, Some("Arbejder…".to_string()), 0)
                    } else {
                        (AgentStatus::Idle, None, 0)
                    }
                }
            }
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
        if !is_active && (last_active_ms <= 0 || now.saturating_sub(last_active_ms) > MAX_RECENT_MS)
        {
            continue;
        }

        let session = AgentSession {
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
            process_running,
        };
        out.push(ScannedThread {
            session,
            silent: silent && status == AgentStatus::Working,
            written_at: row.updated_at,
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

/// Klassificér den seneste assistant-besked. `None` betyder at intet trin
/// kører længere: alle tools er færdige, og svaret er skrevet. `text` og
/// `reasoning` tælles ikke som bevis, fordi de også står i færdige svar.
fn classify_parts(parts: &[Value]) -> Option<(AgentStatus, Option<String>, u32)> {
    let subagent_count = parts
        .iter()
        .filter(|part| part.get("kind").and_then(Value::as_str) == Some("agent"))
        .filter(|part| part.get("status").and_then(Value::as_str) != Some("done"))
        .count() as u32;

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
                    return Some((
                        AgentStatus::Waiting,
                        Some("Stiller et spørgsmål".to_string()),
                        subagent_count,
                    ));
                }
                return Some((
                    AgentStatus::Working,
                    Some(map_freebuff_tool(name).to_string()),
                    subagent_count,
                ));
            }
            "agent" => {
                if part.get("status").and_then(Value::as_str) != Some("done") {
                    return Some((
                        AgentStatus::Working,
                        Some("Kører underagent".to_string()),
                        subagent_count,
                    ));
                }
            }
            _ => {}
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use std::fs;

    use rusqlite::Connection;

    use super::*;

    const SCHEMA: &str = "
        CREATE TABLE threads (
            id TEXT PRIMARY KEY,
            title TEXT NOT NULL DEFAULT '',
            project_path TEXT NOT NULL DEFAULT '',
            last_prompt_at INTEGER,
            last_turn_finished_at INTEGER,
            turn_alive_at INTEGER,
            last_turn_outcome TEXT,
            updated_at INTEGER NOT NULL DEFAULT 0,
            sidebar_archived_at INTEGER
        );
        CREATE TABLE messages (
            seq INTEGER PRIMARY KEY AUTOINCREMENT,
            thread_id TEXT NOT NULL,
            role TEXT NOT NULL,
            parts_json TEXT NOT NULL DEFAULT '[]',
            ts INTEGER NOT NULL
        );";

    struct Fixture {
        root: PathBuf,
    }

    impl Fixture {
        fn new(tag: &str) -> Self {
            let root = std::env::temp_dir().join(format!(
                "od_freebuff_{tag}_{}_{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_nanos())
                    .unwrap_or(0)
            ));
            fs::create_dir_all(root.join("projects/proj")).unwrap();
            Self { root }
        }

        fn paths(&self) -> AgentPaths {
            let mut paths = AgentPaths::from_roots(
                self.root.as_path(),
                Some(self.root.as_path()),
                Some(self.root.as_path()),
            );
            paths.freebuff_projects = self.root.join("projects");
            paths
        }

        fn db_path(&self) -> PathBuf {
            self.root.join("projects/proj").join(FREEBUFF_DB_NAME)
        }

        fn conn(&self) -> Connection {
            let conn = Connection::open(self.db_path()).unwrap();
            conn.execute_batch(SCHEMA).unwrap();
            conn
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.root);
        }
    }

    fn now_ms() -> i64 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0)
    }

    fn insert_thread(
        conn: &Connection,
        id: &str,
        prompt_at: i64,
        finished_at: i64,
        updated_at: i64,
        outcome: &str,
    ) {
        conn.execute(
            "INSERT INTO threads (id, title, project_path, last_prompt_at, \
             last_turn_finished_at, last_turn_outcome, updated_at) \
             VALUES (?1, ?1, 'C:\\proj\\Open_Dock', NULLIF(?2, 0), NULLIF(?3, 0), ?4, ?5)",
            rusqlite::params![id, prompt_at, finished_at, outcome, updated_at],
        )
        .unwrap();
    }

    fn insert_message(conn: &Connection, thread: &str, role: &str, ts: i64, parts: &str) {
        conn.execute(
            "INSERT INTO messages (thread_id, role, parts_json, ts) VALUES (?1, ?2, ?3, ?4)",
            rusqlite::params![thread, role, parts, ts],
        )
        .unwrap();
    }

    fn procs() -> ProcessIndex {
        ProcessIndex::from_exes(&["Freebuff.exe"])
    }

    #[test]
    fn finished_turn_is_ready_and_never_working() {
        let fx = Fixture::new("finished");
        let now = now_ms();
        let conn = fx.conn();
        insert_thread(
            &conn,
            "done",
            now - 120_000,
            now - 60_000,
            now - 60_000,
            "completed",
        );
        drop(conn);

        let sessions = scan_freebuff(&fx.paths(), &procs(), now);
        assert_eq!(sessions.len(), 1);
        assert_eq!(sessions[0].status, AgentStatus::Ready);
        assert_eq!(sessions[0].detail.as_deref(), Some("Klar til svar"));
        assert!(sessions[0].process_running);
        assert!(sessions[0].pid.is_some());
    }

    #[test]
    fn cloud_turn_is_working_only_while_it_writes() {
        let fx = Fixture::new("cloud");
        let now = now_ms();
        let conn = fx.conn();
        insert_thread(&conn, "cloud", now - 300_000, 0, now - 30_000, "");
        drop(conn);

        let working = scan_freebuff(&fx.paths(), &procs(), now);
        assert_eq!(working.len(), 1);
        assert_eq!(working[0].status, AgentStatus::Working);
        assert_eq!(working[0].detail.as_deref(), Some("Arbejder…"));

        // Samme tråd, men Freebuff har ikke skrevet i 5 minutter: ingen påstand.
        let conn = Connection::open(fx.db_path()).unwrap();
        conn.execute(
            "UPDATE threads SET updated_at = ?1 WHERE id = 'cloud'",
            [now - 300_000],
        )
        .unwrap();
        drop(conn);

        let quiet = scan_freebuff(&fx.paths(), &procs(), now);
        assert_eq!(quiet.len(), 1);
        assert_eq!(quiet[0].status, AgentStatus::Idle);
        assert!(quiet[0].detail.is_none());
    }

    #[test]
    fn only_the_newest_silent_turn_claims_work() {
        let fx = Fixture::new("two");
        let now = now_ms();
        let conn = fx.conn();
        insert_thread(&conn, "older", now - 240_000, 0, now - 50_000, "");
        insert_thread(&conn, "newer", now - 200_000, 0, now - 5_000, "");
        drop(conn);

        let sessions = scan_freebuff(&fx.paths(), &procs(), now);
        assert_eq!(sessions.len(), 2);
        let working: Vec<&AgentSession> = sessions
            .iter()
            .filter(|s| s.status == AgentStatus::Working)
            .collect();
        assert_eq!(working.len(), 1, "{sessions:?}");
        assert_eq!(working[0].id, "freebuff:newer");
        let older = sessions.iter().find(|s| s.id == "freebuff:older").unwrap();
        assert_eq!(older.status, AgentStatus::Idle);
    }

    #[test]
    fn local_turn_with_running_tool_is_working() {
        let fx = Fixture::new("local");
        let now = now_ms();
        let conn = fx.conn();
        insert_thread(&conn, "local", now - 60_000, 0, now - 4_000, "");
        insert_message(
            &conn,
            "local",
            "user",
            now - 60_000,
            r#"[{"kind":"text","text":"Ret temaet"}]"#,
        );
        insert_message(
            &conn,
            "local",
            "assistant",
            now - 4_000,
            r#"[{"kind":"reasoning","text":"Tjekker filer"},{"kind":"tool","id":"t1","toolName":"str_replace"}]"#,
        );
        drop(conn);

        let sessions = scan_freebuff(&fx.paths(), &procs(), now);
        assert_eq!(sessions.len(), 1);
        assert_eq!(sessions[0].status, AgentStatus::Working);
        assert_eq!(sessions[0].detail.as_deref(), Some("Redigerer filer"));
    }

    #[test]
    fn finished_parts_are_ready_immediately_even_with_fresh_writes() {
        let fx = Fixture::new("ready");
        let now = now_ms();
        let conn = fx.conn();
        insert_thread(&conn, "answered", now - 60_000, 0, now - 2_000, "");
        insert_message(
            &conn,
            "answered",
            "user",
            now - 60_000,
            r#"[{"kind":"text","text":"Start"}]"#,
        );
        insert_message(
            &conn,
            "answered",
            "assistant",
            now - 2_000,
            r#"[{"kind":"reasoning","text":"Færdig"},{"kind":"tool","id":"t1","toolName":"read_files","status":"success"},{"kind":"text","text":"Her er svaret."}]"#,
        );
        drop(conn);

        let sessions = scan_freebuff(&fx.paths(), &procs(), now);
        assert_eq!(sessions.len(), 1);
        assert_eq!(sessions[0].status, AgentStatus::Ready);
        assert_eq!(sessions[0].detail.as_deref(), Some("Klar til svar"));
    }

    #[test]
    fn question_tool_puts_the_turn_in_waiting() {
        let fx = Fixture::new("waiting");
        let now = now_ms();
        let conn = fx.conn();
        insert_thread(&conn, "ask", now - 30_000, 0, now - 3_000, "");
        insert_message(
            &conn,
            "ask",
            "assistant",
            now - 3_000,
            r#"[{"kind":"tool","id":"q1","toolName":"ask_questions"}]"#,
        );
        drop(conn);

        let sessions = scan_freebuff(&fx.paths(), &procs(), now);
        assert_eq!(sessions.len(), 1);
        assert_eq!(sessions[0].status, AgentStatus::Waiting);
        assert_eq!(sessions[0].detail.as_deref(), Some("Stiller et spørgsmål"));
    }
}
