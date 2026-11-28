pub mod antigravity;
pub mod chatgpt;
pub mod codex;
pub mod cursor;

use crate::model::ParsedConversation;
use sha2::{Digest, Sha256};

pub fn hash_id(text: &str) -> String {
    let digest = Sha256::digest(text.as_bytes());
    digest.iter().map(|byte| format!("{byte:02x}")).collect()
}

pub fn clip(text: &str, max_chars: usize) -> String {
    text.chars().take(max_chars).collect()
}

#[derive(Debug, Default)]
pub struct SyncReport {
    pub sources_scanned: Vec<String>,
    pub conversations_seen: usize,
    pub inserted: usize,
    pub updated: usize,
}

pub fn discover_default_cursor_db() -> Option<std::path::PathBuf> {
    let mut candidates = Vec::new();
    if let Some(cfg) = dirs::config_dir() {
        candidates.push(cfg.join("Cursor/User/globalStorage/state.vscdb"));
    }
    if let Some(home) = dirs::home_dir() {
        candidates.push(home.join("Library/Application Support/Cursor/User/globalStorage/state.vscdb"));
        candidates.push(home.join(".config/Cursor/User/globalStorage/state.vscdb"));
    }
    candidates.into_iter().find(|p| p.is_file())
}

pub fn discover_default_antigravity_dir() -> Option<std::path::PathBuf> {
    dirs::home_dir()
        .map(|h| h.join(".gemini/antigravity/brain"))
        .filter(|p| p.is_dir())
}

pub fn discover_default_codex_dir() -> Option<std::path::PathBuf> {
    dirs::home_dir()
        .map(|h| h.join(".codex"))
        .filter(|p| p.is_dir())
}

pub fn sync_all_local(
    store: &mut crate::db::MemoryStore,
    chatgpt_zip: Option<&std::path::Path>,
) -> crate::error::Result<SyncReport> {
    let mut report = SyncReport::default();
    let mut batch: Vec<ParsedConversation> = Vec::new();

    if let Some(cursor_db) = discover_default_cursor_db() {
        if let Ok(items) = cursor::read_cursor_db(&cursor_db) {
            report.sources_scanned.push("cursor".into());
            batch.extend(items);
        }
    }
    if let Some(ag_dir) = discover_default_antigravity_dir() {
        if let Ok(items) = antigravity::read_antigravity_dir(&ag_dir) {
            report.sources_scanned.push("antigravity".into());
            batch.extend(items);
        }
    }
    if let Some(codex_dir) = discover_default_codex_dir() {
        if let Ok(items) = codex::read_codex_dir(&codex_dir) {
            report.sources_scanned.push("codex".into());
            batch.extend(items);
        }
    }
    if let Some(zip_path) = chatgpt_zip {
        let items = chatgpt::read_export(zip_path)?;
        report.sources_scanned.push("chatgpt".into());
        batch.extend(items);
    }

    report.conversations_seen = batch.len();
    for conv in &batch {
        if store.upsert_conversation(conv)? {
            report.inserted += 1;
        } else {
            report.updated += 1;
        }
    }
    Ok(report)
}
