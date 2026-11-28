use crate::error::Result;
use crate::importers::clip;
use crate::model::{ParsedConversation, ParsedMessage};
use serde_json::Value;
use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::Path;

pub fn read_antigravity_dir(brain_dir: &Path) -> Result<Vec<ParsedConversation>> {
    let mut found = Vec::new();
    if !brain_dir.is_dir() {
        return Ok(found);
    }
    for entry in std::fs::read_dir(brain_dir)? {
        let entry = entry?;
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let cid = entry.file_name().to_string_lossy().to_string();
        let transcript = path.join(".system_generated/logs/transcript.jsonl");
        if !transcript.is_file() {
            continue;
        }
        if let Some(conv) = parse_transcript(&cid, &transcript) {
            found.push(conv);
        }
    }
    Ok(found)
}

fn strip_user_request_tags(raw: &str) -> String {
    if let Some(start) = raw.find("<USER_REQUEST>") {
        let rest = &raw[start + "<USER_REQUEST>".len()..];
        if let Some(end) = rest.find("</USER_REQUEST>") {
            return rest[..end].trim().to_string();
        }
        return rest.trim().to_string();
    }
    raw.trim().to_string()
}

fn parse_transcript(cid: &str, path: &Path) -> Option<ParsedConversation> {
    let file = File::open(path).ok()?;
    let reader = BufReader::new(file);
    let mut messages = Vec::new();
    let mut last_ts = String::new();

    for line in reader.lines().map_while(|l| l.ok()) {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Ok(val) = serde_json::from_str::<Value>(trimmed) else {
            continue;
        };
        let kind = val.get("type").and_then(|v| v.as_str()).unwrap_or("");
        let ts = val
            .get("created_at")
            .and_then(|v| v.as_str())
            .unwrap_or("1970-01-01T00:00:00Z")
            .to_string();

        let (role, text) = match kind {
            "USER_INPUT" => {
                let raw = val.get("content").and_then(|v| v.as_str()).unwrap_or("");
                ("user", strip_user_request_tags(raw))
            }
            "PLANNER_RESPONSE" | "ASSISTANT_RESPONSE" | "MODEL_OUTPUT" => {
                let raw = val.get("content").and_then(|v| v.as_str()).unwrap_or("");
                ("assistant", raw.trim().to_string())
            }
            _ => continue,
        };

        if text.is_empty() {
            continue;
        }
        last_ts = ts.clone();
        messages.push(ParsedMessage {
            role: role.to_string(),
            content: text,
            created_at: ts,
        });
    }

    if messages.is_empty() {
        return None;
    }

    let first_user = messages.iter().find(|m| m.role == "user");
    let title = first_user
        .map(|m| clip(&m.content.replace('\n', " "), 48))
        .unwrap_or_else(|| format!("Antigravity {cid}"));

    Some(ParsedConversation {
        source: "antigravity".into(),
        external_id: cid.to_string(),
        title,
        activity_at: if last_ts.is_empty() {
            "1970-01-01T00:00:00Z".into()
        } else {
            last_ts
        },
        project_hint: None,
        messages,
    })
}
