use crate::error::Result;
use crate::importers::{clip, hash_id};
use crate::model::{ParsedConversation, ParsedMessage};
use chrono::{DateTime, SecondsFormat, Utc};
use rusqlite::{Connection, OpenFlags};
use serde_json::Value;
use std::path::{Path, PathBuf};

pub fn read_cursor_db(path: &Path) -> Result<Vec<ParsedConversation>> {
    let copy = std::env::temp_dir().join(format!("chat-memory-cursor-{}.vscdb", uuid::Uuid::new_v4()));
    let copy_wal = sidecar_path(&copy, "-wal");
    let copy_shm = sidecar_path(&copy, "-shm");

    std::fs::copy(path, &copy)?;
    let src_wal = sidecar_path(path, "-wal");
    if src_wal.exists() {
        let _ = std::fs::copy(&src_wal, &copy_wal);
    }

    let result = read_copy(&copy);
    let _ = std::fs::remove_file(&copy);
    let _ = std::fs::remove_file(&copy_wal);
    let _ = std::fs::remove_file(&copy_shm);
    result
}

fn sidecar_path(path: &Path, suffix: &str) -> PathBuf {
    let mut os = path.as_os_str().to_os_string();
    os.push(suffix);
    PathBuf::from(os)
}

fn cell_bytes(row: &rusqlite::Row, index: usize) -> rusqlite::Result<Vec<u8>> {
    match row.get_ref(index)? {
        rusqlite::types::ValueRef::Blob(bytes) | rusqlite::types::ValueRef::Text(bytes) => Ok(bytes.to_vec()),
        other => Err(rusqlite::Error::InvalidColumnType(index, "value".into(), other.data_type())),
    }
}

fn cell_text(row: &rusqlite::Row, index: usize) -> rusqlite::Result<String> {
    Ok(String::from_utf8_lossy(&cell_bytes(row, index)?).into_owned())
}

fn read_copy(path: &Path) -> Result<Vec<ParsedConversation>> {
    // Open our private temp copy read-write when possible so SQLite can replay
    // copied -wal frames and rebuild -shm safely without touching Cursor's live DB.
    let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_WRITE)
        .or_else(|_| Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY))?;
    let mut found = Vec::new();
    for table in ["ItemTable", "cursorDiskKV"] {
        if !table_exists(&conn, table)? {
            continue;
        }
        let mut stmt = conn.prepare(&format!("SELECT key, value FROM {table}"))?;
        let rows = stmt.query_map([], |row| {
            let key = cell_text(row, 0)?;
            let value = cell_bytes(row, 1)?;
            Ok((key, value))
        })?;
        for row in rows {
            let (key, value) = row?;
            if value.len() > 20_000_000 {
                continue;
            }
            let Ok(text) = String::from_utf8(value) else {
                continue;
            };
            let Ok(json) = serde_json::from_str::<Value>(&text) else {
                continue;
            };
            extract(&json, &key, &mut found, 0);
        }
    }
    found.sort_by(|a, b| a.external_id.cmp(&b.external_id));
    found.dedup_by(|a, b| a.external_id == b.external_id);
    Ok(found)
}

fn table_exists(conn: &Connection, name: &str) -> Result<bool> {
    let found: Option<i64> = conn
        .query_row(
            "SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = ?1",
            [name],
            |row| row.get(0),
        )
        .ok();
    Ok(found.is_some())
}

fn extract(value: &Value, key_hint: &str, found: &mut Vec<ParsedConversation>, depth: usize) {
    if depth > 6 {
        return;
    }
    match value {
        Value::Object(map) => {
            if let Some(parsed) = conversation_from_object(value, key_hint) {
                found.push(parsed);
                return;
            }
            for (k, child) in map {
                extract(child, k, found, depth + 1);
            }
        }
        Value::Array(items) => {
            for item in items {
                extract(item, key_hint, found, depth + 1);
            }
        }
        _ => {}
    }
}

fn conversation_from_object(value: &Value, key_hint: &str) -> Option<ParsedConversation> {
    let messages_value = value
        .get("conversation")
        .or_else(|| value.get("messages"))
        .or_else(|| value.get("bubbles"))
        .and_then(|item| item.as_array())?;

    let mut messages = Vec::new();
    for (position, item) in messages_value.iter().enumerate() {
        if let Some((role, content)) = message_from(item) {
            messages.push(ParsedMessage {
                role,
                content,
                created_at: stamp(DateTime::UNIX_EPOCH + chrono::Duration::seconds(position as i64)),
            });
        }
    }
    if messages.is_empty() {
        return None;
    }

    let identified = value.get("composerId").is_some()
        || value.get("conversationId").is_some()
        || value.get("name").is_some()
        || value.get("title").is_some()
        || messages.len() >= 2;
    if !identified {
        return None;
    }

    let first_user = messages.iter().find(|m| m.role == "user");
    let title = value
        .get("name")
        .or_else(|| value.get("title"))
        .and_then(|item| item.as_str())
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .map(ToString::to_string)
        .or_else(|| first_user.map(|m| clip(&m.content, 48)))
        .unwrap_or_else(|| "Cursor Chat".into());

    let external_id = value
        .get("composerId")
        .or_else(|| value.get("conversationId"))
        .or_else(|| value.get("id"))
        .and_then(|item| item.as_str())
        .map(ToString::to_string)
        .unwrap_or_else(|| hash_id(&format!("{key_hint}:{title}:{}", first_user.map(|m| m.content.as_str()).unwrap_or(""))));

    let activity_at = value
        .get("lastUpdatedAt")
        .or_else(|| value.get("createdAt"))
        .and_then(|v| v.as_i64())
        .and_then(|ms| DateTime::from_timestamp(if ms > 10_000_000_000 { ms / 1000 } else { ms }, 0))
        .map(stamp)
        .unwrap_or_else(|| stamp(Utc::now()));

    Some(ParsedConversation {
        source: "cursor".into(),
        external_id,
        title,
        activity_at,
        project_hint: suggested_project(value),
        messages,
    })
}

fn message_from(value: &Value) -> Option<(String, String)> {
    let role = if let Some(role) = value.get("role").and_then(|item| item.as_str()) {
        match role {
            "user" | "human" => "user".to_string(),
            "assistant" | "ai" | "bot" => "assistant".to_string(),
            _ => return None,
        }
    } else if let Some(kind) = value.get("type").and_then(|item| item.as_i64()) {
        match kind {
            1 => "user".to_string(),
            2 => "assistant".to_string(),
            _ => return None,
        }
    } else if let Some(kind) = value.get("type").and_then(|item| item.as_str()) {
        match kind {
            "user" => "user".to_string(),
            "assistant" => "assistant".to_string(),
            _ => return None,
        }
    } else {
        return None;
    };

    let text = value
        .get("text")
        .or_else(|| value.get("content"))
        .or_else(|| value.get("rawText"));
    let text = match text {
        Some(Value::String(text)) => text.clone(),
        Some(Value::Object(map)) => map.get("text").and_then(|i| i.as_str()).unwrap_or("").to_string(),
        _ => return None,
    };
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    Some((role, text.to_string()))
}

fn suggested_project(value: &Value) -> Option<String> {
    for key in ["workspaceFolder", "workspacePath", "rootPath", "cwd", "folderUri"] {
        if let Some(path) = value.get(key).and_then(|item| item.as_str()) {
            let cleaned = path.trim_start_matches("file://");
            if let Some(name) = PathBuf::from(cleaned).file_name().map(|n| n.to_string_lossy().to_string()) {
                if !name.is_empty() && name != "/" {
                    return Some(name);
                }
            }
        }
    }
    None
}

fn stamp(time: DateTime<Utc>) -> String {
    time.to_rfc3339_opts(SecondsFormat::Secs, true)
}
