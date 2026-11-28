use crate::db::MemoryStore;
use crate::error::Result;
use serde_json::{json, Value};
use std::io::{BufRead, Write};

pub fn handle_json_line(store: &MemoryStore, line: &str) -> Option<Value> {
    let req: Value = match serde_json::from_str(line) {
        Ok(v) => v,
        Err(err) => {
            return Some(json!({
                "jsonrpc": "2.0",
                "id": Value::Null,
                "error": { "code": -32700, "message": format!("Parse error: {err}") }
            }));
        }
    };

    let id = req.get("id").cloned();
    let method = req.get("method").and_then(|m| m.as_str()).unwrap_or("");
    let params = req.get("params").cloned().unwrap_or_else(|| json!({}));

    // Notifications (no id) do not receive a JSON-RPC response
    let id = id?;

    let result = match method {
        "initialize" => Ok(json!({
            "protocolVersion": "2024-11-05",
            "capabilities": { "tools": {} },
            "serverInfo": {
                "name": "chat-memory-mcp",
                "version": env!("CARGO_PKG_VERSION")
            }
        })),
        "ping" => Ok(json!({})),
        "tools/list" => Ok(json!({
            "tools": [
                {
                    "name": "search_chat_memory",
                    "description": "Full-text BM25 search (Chinese & English) across local Cursor, Antigravity, Codex, and ChatGPT conversations.",
                    "inputSchema": {
                        "type": "object",
                        "properties": {
                            "query": { "type": "string", "description": "Search keywords in English or Chinese" },
                            "source": { "type": "string", "description": "Optional source filter: cursor | antigravity | codex | chatgpt" },
                            "limit": { "type": "integer", "description": "Max hits (default 10, max 50)" }
                        },
                        "required": ["query"]
                    }
                },
                {
                    "name": "get_conversation",
                    "description": "Retrieve full conversation turns by numeric conversation ID returned from search_chat_memory or list_recent_chats.",
                    "inputSchema": {
                        "type": "object",
                        "properties": {
                            "conversation_id": { "type": "integer" },
                            "max_messages": { "type": "integer", "description": "Max turns to return (default 40)" }
                        },
                        "required": ["conversation_id"]
                    }
                },
                {
                    "name": "list_recent_chats",
                    "description": "List the most recently active conversations across all indexed AI tools.",
                    "inputSchema": {
                        "type": "object",
                        "properties": {
                            "source": { "type": "string", "description": "Optional source filter" },
                            "limit": { "type": "integer", "description": "Max conversations (default 20)" }
                        }
                    }
                },
                {
                    "name": "memory_stats",
                    "description": "Return indexed conversation and message counts grouped by AI platform source.",
                    "inputSchema": { "type": "object", "properties": {} }
                }
            ]
        })),
        "tools/call" => handle_tool_call(store, &params),
        other => Err((-32601, format!("Method not found: {other}"))),
    };

    Some(match result {
        Ok(res) => json!({ "jsonrpc": "2.0", "id": id, "result": res }),
        Err((code, msg)) => json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": msg } }),
    })
}

fn handle_tool_call(store: &MemoryStore, params: &Value) -> std::result::Result<Value, (i32, String)> {
    let name = params
        .get("name")
        .and_then(|n| n.as_str())
        .ok_or((-32602, "Missing tool name".to_string()))?;
    let args = params.get("arguments").cloned().unwrap_or_else(|| json!({}));

    let text_payload = match name {
        "search_chat_memory" => {
            let query = args
                .get("query")
                .and_then(|q| q.as_str())
                .ok_or((-32602, "Missing required argument: query".to_string()))?;
            let source = args.get("source").and_then(|s| s.as_str());
            let limit = args.get("limit").and_then(|l| l.as_u64()).unwrap_or(10) as usize;
            let hits = store.search(query, source, limit).map_err(|e| (-32000, e.to_string()))?;
            serde_json::to_string_pretty(&hits).map_err(|e| (-32000, e.to_string()))?
        }
        "get_conversation" => {
            let cid = args
                .get("conversation_id")
                .and_then(|v| v.as_i64())
                .ok_or((-32602, "Missing required argument: conversation_id".to_string()))?;
            let max_msg = args.get("max_messages").and_then(|m| m.as_u64()).unwrap_or(40) as usize;
            let detail = store
                .get_conversation(cid, max_msg)
                .map_err(|e| (-32000, e.to_string()))?;
            serde_json::to_string_pretty(&detail).map_err(|e| (-32000, e.to_string()))?
        }
        "list_recent_chats" => {
            let source = args.get("source").and_then(|s| s.as_str());
            let limit = args.get("limit").and_then(|l| l.as_u64()).unwrap_or(20) as usize;
            let items = store
                .list_recent(source, limit)
                .map_err(|e| (-32000, e.to_string()))?;
            serde_json::to_string_pretty(&items).map_err(|e| (-32000, e.to_string()))?
        }
        "memory_stats" => {
            let stats = store.stats().map_err(|e| (-32000, e.to_string()))?;
            serde_json::to_string_pretty(&stats).map_err(|e| (-32000, e.to_string()))?
        }
        unknown => return Err((-32602, format!("Unknown tool: {unknown}"))),
    };

    Ok(json!({
        "content": [{ "type": "text", "text": text_payload }]
    }))
}

pub fn serve_stdio<R: BufRead, W: Write>(store: &MemoryStore, reader: R, mut writer: W) -> Result<()> {
    for line in reader.lines() {
        let line = line?;
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Some(resp) = handle_json_line(store, trimmed) {
            let serialized = serde_json::to_string(&resp)?;
            writeln!(writer, "{serialized}")?;
            writer.flush()?;
        }
    }
    Ok(())
}
