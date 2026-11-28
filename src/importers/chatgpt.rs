use crate::error::{Error, Result};
use crate::importers::{clip, hash_id};
use crate::model::{ParsedConversation, ParsedMessage};
use chrono::{DateTime, SecondsFormat, Utc};
use serde_json::Value;
use std::fs::File;
use std::io::Read;
use std::path::Path;

pub fn read_export(path: &Path) -> Result<Vec<ParsedConversation>> {
    if path.is_dir() {
        let mut found = Vec::new();
        for entry in std::fs::read_dir(path)? {
            let entry = entry?;
            let name = entry.file_name().to_string_lossy().to_string();
            if is_conversation_file(&name) {
                found.extend(parse_bytes(&std::fs::read(entry.path())?)?);
            }
        }
        return Ok(found);
    }
    let file = File::open(path)?;
    let mut archive = match zip::ZipArchive::new(file) {
        Ok(archive) => archive,
        Err(_) => return parse_bytes(&std::fs::read(path)?),
    };
    let mut found = Vec::new();
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index)?;
        if !entry.is_file() || !is_conversation_file(entry.name()) {
            continue;
        }
        let mut bytes = Vec::new();
        entry.read_to_end(&mut bytes)?;
        found.extend(parse_bytes(&bytes)?);
    }
    if found.is_empty() {
        return Err(Error::Message("No conversations*.json found in export".into()));
    }
    Ok(found)
}

fn is_conversation_file(name: &str) -> bool {
    let name = name.rsplit(['/', '\\']).next().unwrap_or(name);
    name.starts_with("conversations") && name.ends_with(".json")
}

fn parse_bytes(bytes: &[u8]) -> Result<Vec<ParsedConversation>> {
    let value: Value = serde_json::from_slice(bytes)?;
    let list = match &value {
        Value::Array(items) => items.clone(),
        Value::Object(map) => {
            if map.contains_key("mapping") {
                vec![value]
            } else if let Some(Value::Array(items)) = map.get("conversations") {
                items.clone()
            } else {
                Vec::new()
            }
        }
        _ => Vec::new(),
    };
    Ok(list.iter().filter_map(parse_conversation).collect())
}

fn parse_conversation(value: &Value) -> Option<ParsedConversation> {
    let mapping = value.get("mapping")?.as_object()?;
    let current = value
        .get("current_node")
        .and_then(|item| item.as_str())
        .map(|item| item.to_string())
        .or_else(|| {
            mapping
                .iter()
                .find(|(_, node)| {
                    node.get("children")
                        .and_then(|item| item.as_array())
                        .map(|children| children.is_empty())
                        .unwrap_or(false)
                })
                .map(|(id, _)| id.clone())
        })?;

    let mut chain = Vec::new();
    let mut cursor = Some(current);
    let mut guard = 0;
    while let Some(id) = cursor {
        guard += 1;
        if guard > 20_000 {
            break;
        }
        let node = mapping.get(&id)?;
        if let Some(message) = node.get("message") {
            if let Some(parsed) = parse_message(message) {
                chain.push(parsed);
            }
        }
        cursor = node
            .get("parent")
            .and_then(|item| item.as_str())
            .map(|item| item.to_string());
    }
    chain.reverse();
    if chain.is_empty() {
        return None;
    }

    let first_user = chain.iter().find(|m| m.role == "user");
    let title = value
        .get("title")
        .and_then(|item| item.as_str())
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .map(ToString::to_string)
        .or_else(|| first_user.map(|m| clip(&m.content, 48)))
        .unwrap_or_else(|| "Untitled ChatGPT".into());

    let external_id = value
        .get("conversation_id")
        .or_else(|| value.get("id"))
        .and_then(|item| item.as_str())
        .map(ToString::to_string)
        .unwrap_or_else(|| hash_id(&format!("{title}:{}", first_user.map(|m| m.content.as_str()).unwrap_or(""))));

    let activity_at = unix_stamp(value.get("update_time"))
        .or_else(|| unix_stamp(value.get("create_time")))
        .or_else(|| chain.last().map(|m| m.created_at.clone()))
        .unwrap_or_else(|| stamp(DateTime::UNIX_EPOCH));

    Some(ParsedConversation {
        source: "chatgpt".into(),
        external_id,
        title,
        activity_at,
        project_hint: None,
        messages: chain,
    })
}

fn parse_message(message: &Value) -> Option<ParsedMessage> {
    let role = message
        .pointer("/author/role")
        .and_then(|item| item.as_str())
        .unwrap_or("assistant");
    if !matches!(role, "user" | "assistant") {
        return None;
    }
    let content = message.get("content")?;
    let text = content_text(content);
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    let created_at = unix_stamp(message.get("create_time")).unwrap_or_else(|| stamp(DateTime::UNIX_EPOCH));
    Some(ParsedMessage {
        role: role.to_string(),
        content: text.to_string(),
        created_at,
    })
}

fn content_text(content: &Value) -> String {
    if let Some(text) = content.as_str() {
        return text.to_string();
    }
    let mut parts = Vec::new();
    if let Some(list) = content.get("parts").and_then(|item| item.as_array()) {
        for part in list {
            match part {
                Value::String(text) => parts.push(text.clone()),
                Value::Object(_) => parts.push("[attachment]".into()),
                _ => {}
            }
        }
    }
    if parts.is_empty() {
        if let Some(text) = content.get("text").and_then(|item| item.as_str()) {
            parts.push(text.to_string());
        }
    }
    parts.join("\n")
}

fn unix_stamp(value: Option<&Value>) -> Option<String> {
    let seconds = value?.as_f64()? as i64;
    DateTime::from_timestamp(seconds, 0).map(stamp)
}

fn stamp(time: DateTime<Utc>) -> String {
    time.to_rfc3339_opts(SecondsFormat::Secs, true)
}
