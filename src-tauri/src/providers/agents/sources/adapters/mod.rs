use crate::providers::agents::{process::ProcessIndex, AgentSession};

use super::{AgentPaths, SourceCache};

pub(super) mod aider;
pub(super) mod antigravity;
pub(super) mod claude_code;
pub(super) mod codex;
pub(super) mod cursor;
pub(super) mod devin;
pub(super) mod editor_tasks;
pub(super) mod freebuff;
pub(super) mod gemini_cli;
pub(super) mod grok_bot;
pub(super) mod hermes;
pub(super) mod kilo;
pub(super) mod openbot;
pub(super) mod opencode;
pub(super) mod qoder;

pub(super) trait AgentAdapter: Sync {
    fn scan(
        &self,
        paths: &AgentPaths,
        procs: &ProcessIndex,
        now: i64,
        cache: Option<&mut SourceCache>,
    ) -> Vec<AgentSession>;
}

/// Én adapter med dens stabile id (kadence-nøgle) og de processer der ejer
/// kilden. Kører ingen af dem, kan adapteren skannes sjældnere.
pub(super) struct AdapterSpec {
    pub id: &'static str,
    pub exes: &'static [&'static str],
    pub adapter: &'static dyn AgentAdapter,
}

pub(super) const ALL_ADAPTERS: &[AdapterSpec] = &[
    AdapterSpec {
        id: "antigravity",
        exes: &["antigravity", "language_server"],
        adapter: &antigravity::AntigravityAdapter,
    },
    AdapterSpec {
        id: "devin",
        exes: &["devin"],
        adapter: &devin::DevinAdapter,
    },
    AdapterSpec {
        id: "codex",
        exes: &["codex", "codex-cli", "chatgpt"],
        adapter: &codex::CodexAdapter,
    },
    AdapterSpec {
        id: "claude-code",
        exes: &["claude", "claude-code"],
        adapter: &claude_code::ClaudeCodeAdapter,
    },
    AdapterSpec {
        id: "cursor",
        exes: &["cursor"],
        adapter: &cursor::CursorAdapter,
    },
    AdapterSpec {
        id: "editor-tasks",
        exes: &[
            "code",
            "code - insiders",
            "vscodium",
            "cursor",
            "antigravity",
        ],
        adapter: &editor_tasks::EditorTasksAdapter,
    },
    AdapterSpec {
        id: "gemini-cli",
        exes: &["gemini"],
        adapter: &gemini_cli::GeminiCliAdapter,
    },
    AdapterSpec {
        id: "opencode",
        exes: &["opencode"],
        adapter: &opencode::OpenCodeAdapter,
    },
    AdapterSpec {
        id: "openbot",
        exes: &["openbot"],
        adapter: &openbot::OpenBotAdapter,
    },
    AdapterSpec {
        id: "freebuff",
        exes: &["freebuff"],
        adapter: &freebuff::FreebuffAdapter,
    },
    AdapterSpec {
        id: "aider",
        exes: &["aider"],
        adapter: &aider::AiderAdapter,
    },
    AdapterSpec {
        id: "hermes",
        exes: &["hermes", "hermes-acp"],
        adapter: &hermes::HermesAdapter,
    },
    AdapterSpec {
        id: "grok-bot",
        exes: &["grok bot"],
        adapter: &grok_bot::GrokBotAdapter,
    },
    AdapterSpec {
        id: "qoder",
        exes: &["qoder"],
        adapter: &qoder::QoderAdapter,
    },
    AdapterSpec {
        id: "kilo",
        exes: &["kilo", "kilo-desktop"],
        adapter: &kilo::KiloAdapter,
    },
];
