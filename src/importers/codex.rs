use crate::error::Result;
use crate::importers::clip;
use crate::model::{ParsedConversation, ParsedMessage};
use serde_json::Value;
use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};

pub fn read_codex_dir(codex_dir: &Path) -> Result<Vec<ParsedConversation>> {
    let mut files = Vec::new();
    for sub in ["sessions", "archived_sessions"] {
        let dir = codex_dir.join(sub);
        if dir.is_dir() {
            collect_jsonl(&dir, &mut files)?;
        }
    }
    let mut found = Vec::new();
    for fp in files {
        if let Some(conv) = parse_codex_jsonl(&fp) {
            found.push(conv);
        }
    }
    Ok(found)
}

fn collect_jsonl(dir: &Path, out: &mut Vec<PathBuf>) -> Result<()> {
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        if path.is_dir() {
            collect_jsonl(&path, out)?;
        } else if path.extension().and_then(|e| e.to_str()) == Some("jsonl") {
            out.push(path);
        }
    }
    Ok(())
}

fn is_boilerplate_user_text(t: &str) -> bool {
    t.starts_with("# AGENTS")
        || t.starts_with("<environment_context>")
        || t.starts_with("<permissions")
        || t.starts_with("<INSTRUCTIONS>")
}

fn parse_codex_jsonl(path: &Path) -> Option<ParsedConversation> {
    let file = File::open(path).ok()?;
    let reader = BufReader::new(file);
    let mut messages = Vec::new();
    let mut last_ts = String::new();
    let mut cwd_hint: Option<String> = None;

    for line in reader.lines().map_while(|l| l.ok()) {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Ok(val) = serde_json::from_str::<Value>(trimmed) else {
            continue;
        };
        let ts = val
            .get("timestamp")
            .and_then(|v| v.as_str())
            .unwrap_or("1970-01-01T00:00:00Z")
            .to_string();
        let kind = val.get("type").and_then(|v| v.as_str()).unwrap_or("");
        let payload = val.get("payload");

        if kind == "session_meta" {
            if let Some(cwd) = payload.and_then(|p| p.get("cwd")).and_then(|c| c.as_str()) {
                cwd_hint = Path::new(cwd).file_name().map(|n| n.to_string_lossy().to_string());
            }
            continue;
        }

        if kind == "event_msg" {
            if let Some(p) = payload {
                if p.get("type").and_then(|t| t.as_str()) == Some("user_message") {
                    if let Some(msg) = p.get("message").and_then(|m| m.as_str()) {
                        let clean = msg.trim();
                        if !clean.is_empty() && !is_boilerplate_user_text(clean) {
                            last_ts = ts.clone();
                            messages.push(ParsedMessage {
                                role: "user".into(),
                                content: clean.to_string(),
                                created_at: ts,
                            });
                        }
                    }
                }
            }
            continue;
        }

        if kind == "response_item" {
            if let Some(p) = payload {
                let role = p.get("role").and_then(|r| r.as_str()).unwrap_or("");
                if !matches!(role, "user" | "assistant") {
                    continue;
                }
                if let Some(arr) = p.get("content").and_then(|c| c.as_array()) {
                    let mut parts = Vec::new();
                    for item in arr {
                        if let Some(t) = item.get("text").and_then(|t| t.as_str()) {
                            let clean = t.trim();
                            if !clean.is_empty() && !(role == "user" && is_boilerplate_user_text(clean)) {
                                parts.push(clean.to_string());
                            }
                        }
                    }
                    let joined = parts.join("\n");
                    if !joined.is_empty() {
                        // Avoid duplicating an immediate identical user_message event
                        let is_dup = role == "user"
                            && messages
                                .last()
                                .map(|m| m.role == "user" && m.content == joined)
                                .unwrap_or(false);
                        if !is_dup {
                            last_ts = ts.clone();
                            messages.push(ParsedMessage {
                                role: role.to_string(),
                                content: joined,
                                created_at: ts,
                            });
                        }
                    }
                }
            }
        }
    }

    if messages.is_empty() {
        return None;
    }

    let ext_id = path
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "codex-session".into());
    let first_user = messages.iter().find(|m| m.role == "user");
    let title = first_user
        .map(|m| clip(&m.content.replace('\n', " "), 48))
        .unwrap_or_else(|| ext_id.clone());

    Some(ParsedConversation {
        source: "codex".into(),
        external_id: ext_id,
        title,
        activity_at: if last_ts.is_empty() {
            "1970-01-01T00:00:00Z".into()
        } else {
            last_ts
        },
        project_hint: cwd_hint,
        messages,
    })
}
