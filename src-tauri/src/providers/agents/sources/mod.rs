//! Lokale adaptere for rigtige agent-datakilder (SQLite + begrænsede fil-haler).

use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
};

use super::{
    process::ProcessIndex,
    sqlite::{db_fingerprint, open_readonly},
    AgentSession, AgentStatus,
};

mod adapters;
mod common;

use common::DirCache;

#[derive(Debug, Clone)]
pub struct AgentPaths {
    pub agy_db: PathBuf,
    pub agy_brain: PathBuf,
    pub devin_db: Option<PathBuf>,
    pub codex_db: PathBuf,
    pub codex_sessions: PathBuf,
    pub codex_dir: PathBuf,
    pub claude_projects: PathBuf,
    pub claude_todos: PathBuf,
    pub cursor_db: Option<PathBuf>,
    pub gemini_tmp: PathBuf,
    pub opencode_db: PathBuf,
    pub openbot_db: PathBuf,
    pub freebuff_projects: PathBuf,
    pub appdata: Option<PathBuf>,
    pub hermes_root: Option<PathBuf>,
    pub grokbot_persistence: Option<PathBuf>,
    pub grokbot_daemon: PathBuf,
    pub qoder_db: Option<PathBuf>,
    pub qoder_turn_db: Option<PathBuf>,
    pub kilo_db: PathBuf,
}

impl AgentPaths {
    pub fn from_env() -> Self {
        let home = std::env::var_os("USERPROFILE")
            .or_else(|| std::env::var_os("HOME"))
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("C:/"));
        let appdata = std::env::var_os("APPDATA").map(PathBuf::from);
        let local_appdata = std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .or_else(|| {
                appdata
                    .as_ref()
                    .and_then(|p| p.parent().map(|base| base.join("Local")))
            });
        Self::from_roots(&home, appdata.as_deref(), local_appdata.as_deref())
    }

    pub fn from_roots(home: &Path, appdata: Option<&Path>, local_appdata: Option<&Path>) -> Self {
        let appdata_buf = appdata.map(Path::to_path_buf);
        Self {
            agy_db: home.join(".gemini/antigravity/conversation_summaries.db"),
            agy_brain: home.join(".gemini/antigravity/brain"),
            devin_db: appdata_buf
                .as_ref()
                .map(|p| p.join("devin/cli/sessions.db")),
            codex_db: home.join(".codex/sqlite/codex.db"),
            codex_sessions: home.join(".codex/sessions"),
            codex_dir: home.join(".codex"),
            claude_projects: home.join(".claude/projects"),
            claude_todos: home.join(".claude/todos"),
            cursor_db: appdata_buf
                .as_ref()
                .map(|p| p.join("Cursor/User/globalStorage/state.vscdb")),
            gemini_tmp: home.join(".gemini/tmp"),
            opencode_db: home.join(".local/share/opencode/opencode.db"),
            openbot_db: appdata_buf
                .as_ref()
                .map(|p| p.join("OpenBot/openbot.db"))
                .unwrap_or_else(|| home.join("AppData/Roaming/OpenBot/openbot.db")),
            freebuff_projects: home.join(".config/freebuff-desktop/projects"),
            hermes_root: local_appdata.map(|p| p.join("hermes")),
            grokbot_persistence: appdata_buf
                .as_ref()
                .map(|p| p.join("Grok Bot/sand-client-persistence")),
            grokbot_daemon: home.join(".grokbot/local-exec-daemon.json"),
            qoder_db: appdata_buf
                .as_ref()
                .map(|p| p.join("com.qoder.app.stable/main.sqlite")),
            qoder_turn_db: appdata_buf
                .as_ref()
                .map(|p| p.join("com.qoder.app.stable/chat-session-turn-payload-buffer.sqlite")),
            kilo_db: home.join(".local/share/kilo/kilo.db"),
            appdata: appdata_buf,
        }
    }
}

fn push_unique_path(paths: &mut Vec<PathBuf>, path: PathBuf) {
    if !paths.iter().any(|existing| existing == &path) {
        paths.push(path);
    }
}

/// Alle kendte lokale OpenBot-databaser. Nyere OpenBot-versioner gemmer hver
/// lokal server under `local-servers/<id>/openbot.db`; ældre versioner brugte
/// én database direkte i `OpenBot/openbot.db`.
pub fn openbot_db_candidates(paths: &AgentPaths) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if paths.openbot_db.is_file() {
        push_unique_path(&mut out, paths.openbot_db.clone());
    }
    let Some(root) = paths.openbot_db.parent() else {
        return out;
    };
    let local_servers = root.join("local-servers");
    if let Ok(entries) = std::fs::read_dir(local_servers) {
        for entry in entries.flatten() {
            let candidate = entry.path().join("openbot.db");
            if candidate.is_file() {
                push_unique_path(&mut out, candidate);
            }
        }
    }
    out.sort();
    out
}

/// Cache af DB-resultater, parsed fil-haler og manglende mapper så uændrede kilder aldrig genlæses fra disk.
const MISSING_DIR_TTL_MS: i64 = 60_000;
const MAX_CACHED_FILES: usize = 256;

#[derive(Default)]
pub struct SourceCache {
    db_entries: HashMap<PathBuf, CachedSource>,
    missing_dirs: HashMap<PathBuf, i64>,
    file_entries: HashMap<PathBuf, CachedFileSession>,
    devin_sessions: HashMap<String, CachedDevinMsg>,
    dirs: DirCache,
    adapters: HashMap<&'static str, AdapterSlot>,
    /// Arkiverede Codex/ChatGPT-tråde fra nyeste `~/.codex/state_*.sqlite`,
    /// cachet pr. (sti, DB-fingeraftryk).
    codex_archived: Option<(PathBuf, (i64, u64), HashSet<String>)>,
    /// Cachet OpenBot-provider→tråd-map nøglet på kandidat-databasernes
    /// (sti, fingeraftryk), så uændrede DB'er ikke åbnes og forespørges på
    /// hver scan (agent-scannet kan køre så ofte som hvert 0,5 sekund).
    openbot_provider_threads: Option<(Vec<(PathBuf, Option<(i64, u64)>)>, OpenBotProviderThreads)>,
}

/// Seneste resultat og næste frist for én adapter. Adaptere der ikke er
/// relevante lige nu (ingen proces, ingen frisk session) skannes sjældnere.
struct AdapterSlot {
    sessions: Vec<AgentSession>,
    next_due_ms: i64,
}

struct CachedSource {
    fingerprint: (i64, u64),
    sessions: Vec<AgentSession>,
}

/// Rå message_nodes-række for en Devin-session, nøglet på
/// (max row_id, last_activity_at) — genbruges når nøglen er uændret.
struct CachedDevinMsg {
    key: (i64, i64, Option<i64>),
    msg_row: Option<DevinMsgRow>,
}

type DevinMsgRow = (i64, String, i64, Option<String>, i64, i64);

#[derive(Clone)]
struct CachedFileSession {
    fingerprint: (i64, u64),
    session: AgentSession,
    /// For Codex .jsonl: den udtrukne thread_id som nøgle i `by_thread`.
    merge_key: Option<String>,
    /// Rå tail-status fra seneste læsning (så `allow_working` kan gen-evalueres i RAM).
    raw_working_status: Option<AgentStatus>,
    raw_working_detail: Option<String>,
}

impl SourceCache {
    pub(super) fn dirs(&mut self) -> &mut DirCache {
        &mut self.dirs
    }

    fn dir_exists(&mut self, dir: &Path, now: i64) -> bool {
        if let Some(&checked_at) = self.missing_dirs.get(dir) {
            if now - checked_at < MISSING_DIR_TTL_MS {
                return false;
            }
        }
        if dir.is_dir() {
            self.missing_dirs.remove(dir);
            true
        } else {
            self.missing_dirs.insert(dir.to_path_buf(), now);
            false
        }
    }

    fn get_db_if_unchanged(
        &self,
        path: &Path,
        fp: (i64, u64),
        procs: &ProcessIndex,
    ) -> Option<Vec<AgentSession>> {
        let entry = self.db_entries.get(path)?;
        if entry.fingerprint != fp {
            return None;
        }
        Some(reconcile_cached_sessions(&entry.sessions, procs))
    }

    fn store_db(&mut self, path: &Path, fp: Option<(i64, u64)>, sessions: &[AgentSession]) {
        if let Some(fingerprint) = fp {
            self.db_entries.insert(
                path.to_path_buf(),
                CachedSource {
                    fingerprint,
                    sessions: sessions.to_vec(),
                },
            );
        }
    }

    fn get_file(&self, path: &Path, fp: (i64, u64)) -> Option<&CachedFileSession> {
        self.file_entries.get(path).filter(|e| e.fingerprint == fp)
    }

    fn store_file(&mut self, path: PathBuf, entry: CachedFileSession) {
        if self.file_entries.len() >= MAX_CACHED_FILES && !self.file_entries.contains_key(&path) {
            self.file_entries.clear();
        }
        self.file_entries.insert(path, entry);
    }
}

fn exes_for_cached_agent(agent: &str) -> &'static [&'static str] {
    match agent {
        "antigravity" => &["antigravity", "language_server"],
        "devin" => &["devin"],
        "codex" => &["codex", "codex-cli", "chatgpt"],
        "claude-code" => &["claude", "claude-code"],
        "cursor" => &["cursor"],
        "gemini" => &["gemini"],
        "opencode" => &["opencode"],
        "openbot" => &["openbot"],
        "freebuff" => &["freebuff"],
        "grok-bot" => &["grok bot"],
        "hermes" => &["hermes", "hermes-acp"],
        "qoder" => &["qoder"],
        "kilo" => &["kilo", "kilo-desktop"],
        _ => &[],
    }
}

/// Genbrug af en adapters seneste resultat i de loops hvor adapteren ikke er
/// "due".
///
/// Adapteren er den eneste der kender sin egen kilde til livstegn: Freebuff
/// bruger fx `updated_at` som hjertebliv, mens `last_active_ms` er tidspunktet
/// for den seneste prompt og derfor kan være flere timer gammel midt i en tur.
/// Her opdaterer vi derfor kun proces-info, og nedgraderer "arbejder" når
/// processen ikke kører. Vi rører hverken `status`-tidsgrænser eller fjerner
/// sessioner: en session der forsvandt her ville dukke op igen ved næste scan
/// og give synlig vinglen i widgetten.
fn reconcile_cached_sessions(cached: &[AgentSession], procs: &ProcessIndex) -> Vec<AgentSession> {
    let mut out = Vec::with_capacity(cached.len());
    for s in cached {
        let mut item = s.clone();
        let exes = exes_for_cached_agent(&item.agent);
        if !exes.is_empty() {
            item.process_running = procs.has_any(exes);
            item.pid = procs.first_pid(exes);
            if !item.process_running
                && matches!(item.status, AgentStatus::Working | AgentStatus::Waiting)
            {
                item.status = AgentStatus::Idle;
                item.detail = None;
                item.subagent_count = 0;
            }
        }
        out.push(item);
    }
    out
}

impl SourceCache {
    pub(super) fn scan_db_cached(
        cache: &mut Option<&mut SourceCache>,
        path: &Path,
        procs: &ProcessIndex,
        key: impl FnOnce((i64, u64)) -> (i64, u64),
        scan: impl FnOnce(Option<&mut SourceCache>) -> Vec<AgentSession>,
    ) -> Vec<AgentSession> {
        let Some(base_fp) = db_fingerprint(path) else {
            return Vec::new();
        };
        let fp = key(base_fp);
        if let Some(cached) = cache
            .as_deref()
            .and_then(|c| c.get_db_if_unchanged(path, fp, procs))
        {
            return cached;
        }
        let fresh = scan(cache.as_deref_mut());
        if let Some(c) = cache.as_deref_mut() {
            c.store_db(path, Some(fp), &fresh);
        }
        fresh
    }
}

/// Hvor tit en adapter skannes: mens den arbejder, mens dens proces kører
/// eller den lige har haft aktivitet, og ellers kun en kold gennemgang.
pub const ACTIVE_ADAPTER_INTERVAL_MS: i64 = 2_000;
const IDLE_ADAPTER_INTERVAL_MS: i64 = 10_000;
const COLD_ADAPTER_INTERVAL_MS: i64 = 30_000;

pub struct ScanOutcome {
    pub sessions: Vec<AgentSession>,
    /// Hvornår `scan_all_sessions` næste gang har noget at lave.
    pub next_due_ms: i64,
}

type ProviderSessionKey = (String, String);
type OpenBotProviderThreads = HashMap<ProviderSessionKey, String>;

fn load_openbot_provider_threads(paths: &AgentPaths) -> OpenBotProviderThreads {
    let mut out = HashMap::new();
    for db_path in openbot_db_candidates(paths) {
        let Some(conn) = open_readonly(&db_path) else {
            continue;
        };
        let mut stmt = match conn.prepare(
            "SELECT provider, external_session_id, thread_id \
             FROM projection_provider_sessions",
        ) {
            Ok(stmt) => stmt,
            Err(err) => {
                log::debug!(target: "provider:agents", "OpenBot provider-map SQL-fejl i {}: {err}", db_path.display());
                continue;
            }
        };
        let rows = match stmt.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
            ))
        }) {
            Ok(rows) => rows,
            Err(err) => {
                log::debug!(target: "provider:agents", "OpenBot provider-map query-fejl i {}: {err}", db_path.display());
                continue;
            }
        };
        for (provider, external, thread) in rows.flatten() {
            out.insert((provider, external), thread);
        }
    }
    out
}

/// Indlæs OpenBot-provider-mappet, men genbrug det cachede map når ingen af
/// kandidat-databaserne har ændret fingeraftryk (mtime + størrelse på DB og
/// `-wal`). Kun fil-metadata læses i det uændrede tilfælde.
fn load_openbot_provider_threads_cached(
    paths: &AgentPaths,
    cache: Option<&mut SourceCache>,
) -> OpenBotProviderThreads {
    let fingerprints: Vec<(PathBuf, Option<(i64, u64)>)> = openbot_db_candidates(paths)
        .into_iter()
        .map(|path| {
            let fp = db_fingerprint(&path);
            (path, fp)
        })
        .collect();
    let mut cache = cache;
    if let Some(c) = cache.as_deref() {
        if let Some((cached_fp, cached_map)) = &c.openbot_provider_threads {
            if *cached_fp == fingerprints {
                return cached_map.clone();
            }
        }
    }
    let map = load_openbot_provider_threads(paths);
    if let Some(c) = cache.as_deref_mut() {
        c.openbot_provider_threads = Some((fingerprints, map.clone()));
    }
    map
}

fn provider_ids_for_adapter(agent: &str) -> Vec<&str> {
    match agent {
        // OpenBot kalder Claude Code-provideren blot "claude".
        "claude-code" => vec!["claude", "claude-code"],
        _ => vec![agent],
    }
}

fn external_session_variants(agent: &str, external: &str) -> Vec<String> {
    let mut variants = vec![external.to_string()];
    if agent == "hermes" {
        if let Some((_, id)) = external.rsplit_once(':') {
            if !id.is_empty() && id != external {
                variants.push(id.to_string());
            }
        }
    }
    if matches!(agent, "claude-code" | "gemini") {
        if let Some(stem) = Path::new(external)
            .file_stem()
            .and_then(|name| name.to_str())
        {
            if !stem.is_empty() && stem != external {
                variants.push(stem.to_string());
            }
        }
    }
    variants
}

fn external_provider_keys(session: &AgentSession) -> Vec<ProviderSessionKey> {
    let Some((source, external)) = session.id.split_once(':') else {
        return Vec::new();
    };
    if source != session.agent || external.is_empty() {
        return Vec::new();
    }
    let mut keys = Vec::new();
    for provider in provider_ids_for_adapter(&session.agent) {
        for external in external_session_variants(&session.agent, external) {
            let key = (provider.to_string(), external);
            if !keys.contains(&key) {
                keys.push(key);
            }
        }
    }
    keys
}

fn weak_openbot_title(title: Option<&str>) -> bool {
    let Some(title) = title else {
        return true;
    };
    let lower = title.trim_start().to_ascii_lowercase();
    lower.starts_with("continuation,")
        || lower.starts_with("status:")
        || lower.starts_with("onboarding uden kodeændringer")
}

fn merged_status_priority(status: AgentStatus) -> u8 {
    match status {
        AgentStatus::Waiting => 4,
        AgentStatus::Working => 3,
        AgentStatus::Ready => 2,
        AgentStatus::Idle => 1,
    }
}

fn merge_provider_into_openbot(target: &mut AgentSession, provider: &AgentSession) {
    if provider.title.is_some() && weak_openbot_title(target.title.as_deref()) {
        target.title = provider.title.clone();
    }
    if merged_status_priority(provider.status) > merged_status_priority(target.status) {
        target.status = provider.status;
        target.detail = provider.detail.clone();
    } else if target.detail.is_none() {
        target.detail = provider.detail.clone();
    }
    if target.todo.is_none() {
        target.todo = provider.todo.clone();
    }
    target.subagent_count = target.subagent_count.max(provider.subagent_count);
    target.last_active_ms = target.last_active_ms.max(provider.last_active_ms);
}

fn collapse_openbot_provider_sessions_with_map(
    sessions: &mut Vec<AgentSession>,
    provider_threads: &OpenBotProviderThreads,
) {
    if provider_threads.is_empty() {
        return;
    }

    let openbot_index_by_thread: HashMap<String, usize> = sessions
        .iter()
        .enumerate()
        .filter(|(_, s)| s.agent == "openbot")
        .filter_map(|(index, s)| {
            s.id.strip_prefix("openbot:")
                .map(|thread| (thread.to_string(), index))
        })
        .collect();

    // Den eksterne sessionsnøgle er i sig selv næsten altid globalt unik.
    // Derfor kan en OpenBot-session også genkendes når provideren er "acp"
    // eller en brugerdefineret ACP-agent, hvis kun én OpenBot-tråd bruger
    // nøglen. Tvetydige nøgler kræver stadig et provider-match.
    let mut threads_by_external: HashMap<String, HashSet<String>> = HashMap::new();
    for ((_, external), thread_id) in provider_threads {
        threads_by_external
            .entry(external.clone())
            .or_default()
            .insert(thread_id.clone());
    }

    let mut best_provider_by_thread: HashMap<String, (usize, u8, i64)> = HashMap::new();
    let mut owned_indices = HashSet::new();
    for (index, session) in sessions.iter().enumerate() {
        if session.agent == "openbot" {
            continue;
        }
        let keys = external_provider_keys(session);
        let thread_id = keys
            .iter()
            .find_map(|key| provider_threads.get(key))
            .or_else(|| {
                keys.iter().find_map(|(_, external)| {
                    threads_by_external.get(external).and_then(|threads| {
                        if threads.len() == 1 {
                            threads.iter().next()
                        } else {
                            None
                        }
                    })
                })
            });
        let Some(thread_id) = thread_id else {
            continue;
        };
        owned_indices.insert(index);
        let score = (
            merged_status_priority(session.status),
            session.last_active_ms,
        );
        match best_provider_by_thread.get_mut(thread_id) {
            Some((best_index, best_priority, best_activity))
                if score.0 > *best_priority
                    || (score.0 == *best_priority && score.1 > *best_activity) =>
            {
                *best_index = index;
                *best_priority = score.0;
                *best_activity = score.1;
            }
            Some(_) => {}
            None => {
                best_provider_by_thread.insert(thread_id.clone(), (index, score.0, score.1));
            }
        }
    }

    for (thread_id, (provider_index, _, _)) in best_provider_by_thread {
        let Some(&target_index) = openbot_index_by_thread.get(&thread_id) else {
            continue;
        };
        if provider_index == target_index {
            continue;
        }
        let provider = sessions[provider_index].clone();
        merge_provider_into_openbot(&mut sessions[target_index], &provider);
    }

    let mut owned: Vec<usize> = owned_indices.into_iter().collect();
    owned.sort_unstable_by(|a, b| b.cmp(a));
    for index in owned {
        sessions.remove(index);
    }
}

/// OpenBot-agenter kører selv gennem Devin/OpenCode/Codex. De underliggende
/// providersessioner er implementation details, ikke separate brugeropgaver,
/// så de foldes ind i den OpenBot-agenttråd de tilhører.
fn collapse_openbot_provider_sessions(
    sessions: &mut Vec<AgentSession>,
    paths: &AgentPaths,
    cache: Option<&mut SourceCache>,
) {
    let provider_threads = load_openbot_provider_threads_cached(paths, cache);
    collapse_openbot_provider_sessions_with_map(sessions, &provider_threads);
}

pub fn scan_all_sessions(
    paths: &AgentPaths,
    procs: &ProcessIndex,
    now: i64,
    mut cache: Option<&mut SourceCache>,
) -> ScanOutcome {
    let mut sessions = Vec::new();
    let mut next_due_ms = now + COLD_ADAPTER_INTERVAL_MS;

    for spec in adapters::ALL_ADAPTERS {
        let cached = cache
            .as_deref()
            .and_then(|c| c.adapters.get(spec.id))
            .map(|slot| (slot.sessions.clone(), slot.next_due_ms));

        if let Some((cached_sessions, due)) = cached {
            if now < due {
                // Ikke tid endnu: genbrug seneste resultat, men nedgradér
                // "arbejder" der ikke længere kan være sandt.
                sessions.extend(reconcile_cached_sessions(&cached_sessions, procs));
                next_due_ms = next_due_ms.min(due);
                continue;
            }
        }

        let fresh = spec.adapter.scan(paths, procs, now, cache.as_deref_mut());
        let working = fresh
            .iter()
            .any(|s| matches!(s.status, AgentStatus::Working | AgentStatus::Waiting));
        let process_running = !spec.exes.is_empty() && procs.has_any(spec.exes);
        let recently_active = fresh
            .iter()
            .any(|s| now.saturating_sub(s.last_active_ms) <= WORKING_TIMEOUT_MS);
        let interval = if working {
            ACTIVE_ADAPTER_INTERVAL_MS
        } else if process_running || recently_active {
            IDLE_ADAPTER_INTERVAL_MS
        } else {
            COLD_ADAPTER_INTERVAL_MS
        };
        let due = now + interval;
        next_due_ms = next_due_ms.min(due);
        if let Some(c) = cache.as_deref_mut() {
            c.adapters.insert(
                spec.id,
                AdapterSlot {
                    sessions: fresh.clone(),
                    next_due_ms: due,
                },
            );
        }
        sessions.extend(fresh);
    }

    collapse_openbot_provider_sessions(&mut sessions, paths, cache);

    sessions.sort_by(|a, b| {
        b.status_rank()
            .cmp(&a.status_rank())
            .then_with(|| b.last_active_ms.cmp(&a.last_active_ms))
            .then_with(|| a.id.cmp(&b.id))
    });
    ScanOutcome {
        sessions,
        next_due_ms,
    }
}

#[allow(unused_imports)]
pub use adapters::{
    aider::scan_aider,
    antigravity::scan_antigravity,
    claude_code::scan_claude_code,
    codex::scan_codex,
    cursor::scan_cursor,
    devin::{scan_devin, scan_devin_cached},
    editor_tasks::scan_editor_tasks,
    freebuff::scan_freebuff,
    gemini_cli::scan_gemini_cli,
    grok_bot::scan_grok_bot,
    hermes::scan_hermes,
    kilo::scan_kilo,
    openbot::scan_openbot,
    opencode::scan_opencode,
    qoder::scan_qoder,
};
pub use common::WORKING_TIMEOUT_MS;
#[allow(unused_imports)]
pub use common::{
    parse_markdown_todos, parse_timestamp_ms, project_from_path_str, project_from_uri,
};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::providers::agents::AgentTodoProgress;

    fn now_ms() -> i64 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0)
    }

    fn session(id: &str, agent: &str, status: AgentStatus, last_active_ms: i64) -> AgentSession {
        AgentSession {
            id: id.to_string(),
            agent: agent.to_string(),
            agent_label: agent.to_string(),
            title: None,
            project: None,
            status,
            last_active_ms,
            detail: None,
            subagent_count: 0,
            todo: None,
            pid: None,
            process_running: true,
        }
    }

    /// Freebuff kan arbejde i timer efter den seneste prompt. En cachet
    /// "arbejder"-session må derfor hverken nedgraderes eller fjernes, når
    /// `last_active_ms` er gammel.
    #[test]
    fn cachet_arbejder_bevares_selv_om_last_active_er_gammel() {
        let old = now_ms() - 2 * common::MAX_RECENT_MS;
        let cached = vec![session(
            "freebuff:t1",
            "freebuff",
            AgentStatus::Working,
            old,
        )];
        let procs = ProcessIndex::from_exes(&["freebuff"]);

        let out = reconcile_cached_sessions(&cached, &procs);

        assert_eq!(out.len(), 1, "sessionen må ikke forsvinde: {out:?}");
        assert_eq!(out[0].status, AgentStatus::Working);
        assert!(out[0].process_running);
    }

    /// Når processen er væk, skal et cachet "arbejder" blive ærligt til pause,
    /// men sessionen bliver stadig i listen indtil næste scan hos adapteren.
    #[test]
    fn cachet_arbejder_bliver_pause_uden_proces() {
        let cached = vec![session(
            "freebuff:t2",
            "freebuff",
            AgentStatus::Working,
            now_ms(),
        )];
        let procs = ProcessIndex::empty();

        let out = reconcile_cached_sessions(&cached, &procs);

        assert_eq!(out.len(), 1);
        assert_eq!(out[0].status, AgentStatus::Idle);
        assert!(!out[0].process_running);
    }

    #[test]
    fn openbot_provider_map_caches_and_invalidates_on_db_change() {
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let base = std::env::temp_dir().join(format!(
            "open-dock-openbot-cache-{}-{unique}",
            std::process::id()
        ));
        let appdata = base.join("appdata");
        let server = appdata.join("OpenBot/local-servers/server-a");
        std::fs::create_dir_all(&server).unwrap();
        let db_path = server.join("openbot.db");
        let conn = rusqlite::Connection::open(&db_path).unwrap();
        conn.execute_batch(
            "CREATE TABLE projection_provider_sessions (provider TEXT, external_session_id TEXT, thread_id TEXT);\
             INSERT INTO projection_provider_sessions VALUES ('devin', 's1', 't1');",
        )
        .unwrap();
        drop(conn);

        let paths = AgentPaths::from_roots(&base.join("home"), Some(&appdata), None);
        let mut cache = SourceCache::default();
        let first = load_openbot_provider_threads_cached(&paths, Some(&mut cache));
        assert_eq!(
            first
                .get(&("devin".to_string(), "s1".to_string()))
                .map(String::as_str),
            Some("t1")
        );
        assert!(cache.openbot_provider_threads.is_some());

        // Uændret DB: det cachede map genbruges uden at åbne SQLite igen.
        let second = load_openbot_provider_threads_cached(&paths, Some(&mut cache));
        assert_eq!(first, second);

        // Ny række ændrer filstørrelse/fingeraftryk → cachen skal invalideres.
        let conn = rusqlite::Connection::open(&db_path).unwrap();
        conn.execute_batch(
            "INSERT INTO projection_provider_sessions VALUES ('devin', 's2', 't2');",
        )
        .unwrap();
        drop(conn);
        let third = load_openbot_provider_threads_cached(&paths, Some(&mut cache));
        assert_eq!(
            third
                .get(&("devin".to_string(), "s2".to_string()))
                .map(String::as_str),
            Some("t2")
        );

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn openbot_db_candidates_finder_roddatabase_og_lokale_servere() {
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let base = std::env::temp_dir().join(format!(
            "open-dock-openbot-dbs-{}-{unique}",
            std::process::id()
        ));
        let home = base.join("home");
        let appdata = base.join("appdata");
        let openbot_root = appdata.join("OpenBot");
        let server_a = openbot_root.join("local-servers/server-a");
        let server_b = openbot_root.join("local-servers/server-b");
        let server_without_db = openbot_root.join("local-servers/server-uden-db");
        std::fs::create_dir_all(&server_a).unwrap();
        std::fs::create_dir_all(&server_b).unwrap();
        std::fs::create_dir_all(&server_without_db).unwrap();
        let root_db = openbot_root.join("openbot.db");
        let server_a_db = server_a.join("openbot.db");
        let server_b_db = server_b.join("openbot.db");
        std::fs::write(&root_db, b"").unwrap();
        std::fs::write(&server_a_db, b"").unwrap();
        std::fs::write(&server_b_db, b"").unwrap();

        let paths = AgentPaths::from_roots(&home, Some(&appdata), None);
        let found = openbot_db_candidates(&paths);

        assert_eq!(found.len(), 3, "{found:?}");
        assert!(found.contains(&root_db));
        assert!(found.contains(&server_a_db));
        assert!(found.contains(&server_b_db));
        assert!(!found
            .iter()
            .any(|path| path.starts_with(&server_without_db)));

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn openbot_providersession_foldes_ind_i_openbot_traad() {
        let now = now_ms();
        let mut openbot = session("openbot:thread-1", "openbot", AgentStatus::Ready, now);
        openbot.agent_label = "AI & Hostages".to_string();
        openbot.title = Some("Continuation, not a blind repeat".to_string());
        openbot.pid = Some(123);
        let mut provider = session(
            "devin:wary-sandal",
            "devin",
            AgentStatus::Working,
            now + 1000,
        );
        provider.title = Some("Implement suspect movement in Spil".to_string());
        provider.detail = Some("Redigerer filer".to_string());
        provider.todo = Some(AgentTodoProgress {
            done: 2,
            total: 5,
            current: Some("Implementér NavMesh".to_string()),
        });
        provider.pid = Some(456);
        let mut stale_provider = session(
            "devin:stale-provider",
            "devin",
            AgentStatus::Ready,
            now + 2000,
        );
        stale_provider.title = Some("Gammel afsluttet providersession".to_string());
        let mut independent = session("devin:independent", "devin", AgentStatus::Ready, now);
        independent.title = Some("Brugerens egen Devin-session".to_string());
        let orphan = session("devin:orphaned", "devin", AgentStatus::Ready, now);

        let mut sessions = vec![openbot, stale_provider, provider, independent, orphan];
        let map: OpenBotProviderThreads = [
            (
                ("devin".to_string(), "stale-provider".to_string()),
                "thread-1".to_string(),
            ),
            (
                ("devin".to_string(), "wary-sandal".to_string()),
                "thread-1".to_string(),
            ),
            (
                ("devin".to_string(), "orphaned".to_string()),
                "thread-som-er-vaek".to_string(),
            ),
        ]
        .into_iter()
        .collect();

        collapse_openbot_provider_sessions_with_map(&mut sessions, &map);

        assert_eq!(sessions.len(), 2, "{sessions:?}");
        let merged = sessions
            .iter()
            .find(|s| s.id == "openbot:thread-1")
            .unwrap();
        assert_eq!(merged.agent_label, "AI & Hostages");
        assert_eq!(merged.status, AgentStatus::Working);
        assert_eq!(
            merged.title.as_deref(),
            Some("Implement suspect movement in Spil")
        );
        assert_eq!(merged.detail.as_deref(), Some("Redigerer filer"));
        assert_eq!(merged.todo.as_ref().map(|t| t.total), Some(5));
        assert_eq!(merged.pid, Some(123));
        assert!(sessions.iter().any(|s| s.id == "devin:independent"));
        assert!(!sessions.iter().any(|s| s.id == "devin:wary-sandal"));
        assert!(!sessions.iter().any(|s| s.id == "devin:stale-provider"));
        assert!(!sessions.iter().any(|s| s.id == "devin:orphaned"));
    }

    #[test]
    fn opencode_providersession_foldes_ind_i_openbot_traad() {
        let now = now_ms();
        let mut openbot = session(
            "openbot:thread-opencode",
            "openbot",
            AgentStatus::Ready,
            now,
        );
        openbot.title = Some("Continuation, not a blind repeat".to_string());
        let mut provider = session(
            "opencode:ses_abc123",
            "opencode",
            AgentStatus::Working,
            now + 1000,
        );
        provider.title = Some("Fiks agentoversigten".to_string());
        provider.detail = Some("Redigerer Rust-kode".to_string());
        let independent = session("opencode:ses_manual", "opencode", AgentStatus::Ready, now);

        let mut sessions = vec![openbot, provider, independent];
        let map: OpenBotProviderThreads = [(
            ("opencode".to_string(), "ses_abc123".to_string()),
            "thread-opencode".to_string(),
        )]
        .into_iter()
        .collect();

        collapse_openbot_provider_sessions_with_map(&mut sessions, &map);

        assert_eq!(sessions.len(), 2, "{sessions:?}");
        let merged = sessions
            .iter()
            .find(|s| s.id == "openbot:thread-opencode")
            .unwrap();
        assert_eq!(merged.status, AgentStatus::Working);
        assert_eq!(merged.title.as_deref(), Some("Fiks agentoversigten"));
        assert_eq!(merged.detail.as_deref(), Some("Redigerer Rust-kode"));
        assert!(!sessions.iter().any(|s| s.id == "opencode:ses_abc123"));
        assert!(sessions.iter().any(|s| s.id == "opencode:ses_manual"));
    }

    #[test]
    fn openbot_providersession_genkendes_uden_providernavn_men_ikke_ved_tvetydighed() {
        let now = now_ms();
        let openbot = session("openbot:thread-acp", "openbot", AgentStatus::Ready, now);
        let provider = session(
            "opencode:ses_custom",
            "opencode",
            AgentStatus::Working,
            now + 1000,
        );
        let mut sessions = vec![openbot, provider];
        let map: OpenBotProviderThreads = [(
            ("acp".to_string(), "ses_custom".to_string()),
            "thread-acp".to_string(),
        )]
        .into_iter()
        .collect();

        collapse_openbot_provider_sessions_with_map(&mut sessions, &map);

        assert_eq!(sessions.len(), 1, "{sessions:?}");
        assert_eq!(sessions[0].id, "openbot:thread-acp");

        let openbot = session("openbot:thread-ambig", "openbot", AgentStatus::Ready, now);
        let provider = session(
            "opencode:ses_delte",
            "opencode",
            AgentStatus::Working,
            now + 1000,
        );
        let mut sessions = vec![openbot, provider];
        let map: OpenBotProviderThreads = [
            (
                ("acp".to_string(), "ses_delte".to_string()),
                "thread-ambig".to_string(),
            ),
            (
                ("anden-provider".to_string(), "ses_delte".to_string()),
                "en-anden-traad".to_string(),
            ),
        ]
        .into_iter()
        .collect();

        collapse_openbot_provider_sessions_with_map(&mut sessions, &map);

        assert_eq!(sessions.len(), 2, "{sessions:?}");
        assert!(sessions.iter().any(|s| s.id == "opencode:ses_delte"));
    }

    #[test]
    fn providernoegler_daekker_alias_og_id_formater() {
        let claude = session(
            "claude-code:sessions/abc123.jsonl",
            "claude-code",
            AgentStatus::Ready,
            now_ms(),
        );
        let keys = external_provider_keys(&claude);
        assert!(
            keys.iter()
                .any(|(provider, external)| provider == "claude" && external == "abc123"),
            "{keys:?}"
        );
        assert!(
            keys.iter()
                .any(|(provider, external)| provider == "claude-code" && external == "abc123"),
            "{keys:?}"
        );

        let hermes = session(
            "hermes:arbejde:chat-42",
            "hermes",
            AgentStatus::Ready,
            now_ms(),
        );
        let keys = external_provider_keys(&hermes);
        assert!(
            keys.iter()
                .any(|(provider, external)| provider == "hermes" && external == "arbejde:chat-42"),
            "{keys:?}"
        );
        assert!(
            keys.iter()
                .any(|(provider, external)| provider == "hermes" && external == "chat-42"),
            "{keys:?}"
        );

        let opencode = session(
            "opencode:ses_abc123",
            "opencode",
            AgentStatus::Ready,
            now_ms(),
        );
        let keys = external_provider_keys(&opencode);
        assert_eq!(
            keys,
            vec![("opencode".to_string(), "ses_abc123".to_string())]
        );
    }
}
