//! Læsning af appens logfiler til fejlfinding i UI'et.
//!
//! Bevidst uden `ensure_control_window`: crash-skærmene i både kontrolcenter og
//! widgets skal kunne vise loggen, så DevTools ikke er nødvendig.

use std::{
    fs,
    io::{Read, Seek, SeekFrom},
    path::Path,
};

use serde::Serialize;
use specta::Type;

use crate::error::AppError;

/// Øvre grænse for hvor meget af en logfil der læses fra enden ad gangen.
const TAIL_BYTES: u64 = 512 * 1024;
const DEFAULT_LINES: u32 = 400;
const MIN_LINES: u32 = 50;
const MAX_LINES: u32 = 5000;

/// Panik-loggen først: den er lille og forklarer ofte et crash alene.
const LOG_FILES: [&str; 2] = ["panic.log", "open-dock.log"];

#[derive(Debug, Clone, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct LogFileTail {
    pub name: String,
    pub path: String,
    pub exists: bool,
    pub size_bytes: u64,
    pub lines: Vec<String>,
    /// Filen er større end det læste udsnit, eller linjegrænsen er nået.
    pub truncated: bool,
}

#[tauri::command]
#[specta::specta]
pub async fn app_log_tail(max_lines: Option<u32>) -> Result<Vec<LogFileTail>, AppError> {
    let limit = max_lines
        .unwrap_or(DEFAULT_LINES)
        .clamp(MIN_LINES, MAX_LINES) as usize;
    crate::commands::blocking("app_log_tail", move || {
        let dir = crate::paths::logs_dir();
        Ok(LOG_FILES
            .iter()
            .map(|name| read_tail(&dir.join(name), limit, TAIL_BYTES))
            .collect())
    })
    .await
}

fn read_tail(path: &Path, max_lines: usize, tail_bytes: u64) -> LogFileTail {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    let path_str = path.to_string_lossy().to_string();

    let Ok(mut file) = fs::File::open(path) else {
        return LogFileTail {
            name,
            path: path_str,
            exists: false,
            size_bytes: 0,
            lines: Vec::new(),
            truncated: false,
        };
    };
    let size = file.metadata().map(|m| m.len()).unwrap_or(0);
    let start = size.saturating_sub(tail_bytes);

    let mut buf = Vec::new();
    if file.seek(SeekFrom::Start(start)).is_err() || file.read_to_end(&mut buf).is_err() {
        log::warn!(target: "logs", "Kunne ikke læse logfilen {path_str}");
        return LogFileTail {
            name,
            path: path_str,
            exists: true,
            size_bytes: size,
            lines: Vec::new(),
            truncated: false,
        };
    }

    let text = String::from_utf8_lossy(&buf);
    let mut text: &str = &text;
    // Startede vi midt i filen, er første linje skåret over — kassér den.
    if start > 0 {
        text = match text.find('\n') {
            Some(pos) => &text[pos + 1..],
            None => "",
        };
    }

    let all: Vec<&str> = text.lines().collect();
    let skip = all.len().saturating_sub(max_lines);
    LogFileTail {
        name,
        path: path_str,
        exists: true,
        size_bytes: size,
        truncated: start > 0 || skip > 0,
        lines: all[skip..].iter().map(|line| line.to_string()).collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_log(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("od_logs_{}_{}", name, uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).expect("temp-mappe");
        dir.join("open-dock.log")
    }

    #[test]
    fn manglende_fil_rapporteres_som_ikke_eksisterende() {
        let tail = read_tail(&temp_log("mangler").join("nej.log"), 10, TAIL_BYTES);
        assert!(!tail.exists);
        assert_eq!(tail.size_bytes, 0);
        assert!(tail.lines.is_empty());
        assert!(!tail.truncated);
    }

    #[test]
    fn linjegrænsen_beholder_de_nyeste_linjer() {
        let path = temp_log("grænse");
        fs::write(&path, "a\nb\nc\nd\n").expect("skriv");
        let tail = read_tail(&path, 2, TAIL_BYTES);
        assert_eq!(tail.lines, vec!["c".to_string(), "d".to_string()]);
        assert!(tail.truncated);
        assert_eq!(tail.size_bytes, 8);
    }

    #[test]
    fn midt_i_filen_kasseres_den_overskårne_linje() {
        let path = temp_log("midt");
        fs::write(&path, "første linje\nanden linje\ntredje linje\n").expect("skriv");
        // Læs kun de sidste 20 bytes, så udsnittet starter midt i en linje — den
        // skal kasseres, ellers viser UI'et et halvt log-entry.
        let tail = read_tail(&path, 5000, 20);
        assert_eq!(tail.lines, vec!["tredje linje".to_string()]);
        assert!(tail.truncated);
    }

    #[test]
    fn tom_fil_giver_tomme_linjer_uden_trunkering() {
        let path = temp_log("tom");
        fs::write(&path, "").expect("skriv");
        let tail = read_tail(&path, 10, TAIL_BYTES);
        assert!(tail.exists);
        assert!(tail.lines.is_empty());
        assert!(!tail.truncated);
    }
}
