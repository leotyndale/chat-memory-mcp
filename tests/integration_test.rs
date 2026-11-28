use chat_memory_mcp::importers::{antigravity, chatgpt, codex};
use chat_memory_mcp::mcp::handle_json_line;
use chat_memory_mcp::MemoryStore;
use serde_json::{json, Value};
use std::io::Write;
use tempfile::TempDir;

#[test]
fn indexes_synthetic_chatgpt_antigravity_codex_and_serves_mcp() {
    let dir = TempDir::new().unwrap();
    let mut store = MemoryStore::open_in_memory().unwrap();

    // 1. Synthetic ChatGPT export ZIP
    let zip_path = dir.path().join("chatgpt_export.zip");
    {
        let file = std::fs::File::create(&zip_path).unwrap();
        let mut zip = zip::ZipWriter::new(file);
        let options = zip::write::SimpleFileOptions::default();
        zip.start_file("conversations.json", options).unwrap();
        let payload = json!([{
            "id": "conv-cg-1",
            "title": "Rust SQLite 中文分词优化",
            "create_time": 1730000000.0,
            "update_time": 1730000100.0,
            "current_node": "n2",
            "mapping": {
                "n1": {
                    "id": "n1",
                    "parent": null,
                    "message": {
                        "id": "m1",
                        "author": {"role": "user"},
                        "create_time": 1730000000.0,
                        "content": {"content_type": "text", "parts": ["如何在 SQLite FTS5 里做中文检索？"]}
                    }
                },
                "n2": {
                    "id": "n2",
                    "parent": "n1",
                    "message": {
                        "id": "m2",
                        "author": {"role": "assistant"},
                        "create_time": 1730000100.0,
                        "content": {"content_type": "text", "parts": ["可以使用 jieba-rs 预分词并补充二元切片。"]}
                    }
                }
            }
        }]);
        zip.write_all(payload.to_string().as_bytes()).unwrap();
        zip.finish().unwrap();
    }
    let cg_convs = chatgpt::read_export(&zip_path).unwrap();
    assert_eq!(cg_convs.len(), 1);
    assert!(store.upsert_conversation(&cg_convs[0]).unwrap());
    // Upserting same conversation again updates instead of duplicating
    assert!(!store.upsert_conversation(&cg_convs[0]).unwrap());

    // 2. Synthetic Antigravity brain transcript
    let ag_root = dir.path().join("ag_brain");
    let ag_log_dir = ag_root.join("session-001/.system_generated/logs");
    std::fs::create_dir_all(&ag_log_dir).unwrap();
    let ag_jsonl = [
        json!({"type": "USER_INPUT", "created_at": "2026-11-28T01:00:00Z", "content": "<USER_REQUEST>如何实现低成本跨端视觉巡检？</USER_REQUEST>"}).to_string(),
        json!({"type": "PLANNER_RESPONSE", "created_at": "2026-11-28T01:00:05Z", "content": "先用 dHash 做零成本初筛，再把差异页送给多模态模型。"}).to_string(),
    ]
    .join("\n");
    std::fs::write(ag_log_dir.join("transcript.jsonl"), ag_jsonl).unwrap();
    let ag_convs = antigravity::read_antigravity_dir(&ag_root).unwrap();
    assert_eq!(ag_convs.len(), 1);
    assert!(store.upsert_conversation(&ag_convs[0]).unwrap());

    // 3. Synthetic Codex session JSONL
    let codex_root = dir.path().join("codex");
    let codex_sess = codex_root.join("sessions/2026/11");
    std::fs::create_dir_all(&codex_sess).unwrap();
    let codex_jsonl = [
        json!({"type": "session_meta", "timestamp": "2026-11-28T02:00:00Z", "payload": {"cwd": "/workspace/mobile-toolkit"}}).to_string(),
        json!({"type": "event_msg", "timestamp": "2026-11-28T02:00:01Z", "payload": {"type": "user_message", "message": "Design a clean Rust MCP server"}}).to_string(),
        json!({"type": "response_item", "timestamp": "2026-11-28T02:00:05Z", "payload": {"role": "assistant", "content": [{"text": "Use stdio JSON-RPC 2.0 with tools/list and tools/call."}]}}).to_string(),
    ]
    .join("\n");
    std::fs::write(codex_sess.join("rollout-demo.jsonl"), codex_jsonl).unwrap();
    let codex_convs = codex::read_codex_dir(&codex_root).unwrap();
    assert_eq!(codex_convs.len(), 1);
    assert_eq!(codex_convs[0].project_hint.as_deref(), Some("mobile-toolkit"));
    assert!(store.upsert_conversation(&codex_convs[0]).unwrap());

    // 4. Verify Chinese & English FTS5 search
    let cn_hits = store.search("中文检索", None, 10).unwrap();
    assert_eq!(cn_hits.len(), 1);
    assert_eq!(cn_hits[0].source, "chatgpt");

    let patrol_hits = store.search("视觉巡检", Some("antigravity"), 10).unwrap();
    assert_eq!(patrol_hits.len(), 1);

    // 5. Verify MCP JSON-RPC 2.0 handlers
    let init_resp = handle_json_line(&store, r#"{"jsonrpc":"2.0","id":1,"method":"initialize"}"#).unwrap();
    assert_eq!(init_resp["result"]["serverInfo"]["name"], "chat-memory-mcp");

    let list_resp = handle_json_line(&store, r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#).unwrap();
    let tools = list_resp["result"]["tools"].as_array().unwrap();
    assert_eq!(tools.len(), 4);

    let call_resp = handle_json_line(
        &store,
        r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"search_chat_memory","arguments":{"query":"JSON-RPC"}}}"#,
    )
    .unwrap();
    let text = call_resp["result"]["content"][0]["text"].as_str().unwrap();
    let parsed: Value = serde_json::from_str(text).unwrap();
    assert_eq!(parsed.as_array().unwrap().len(), 1);
    assert_eq!(parsed[0]["source"], "codex");

    let stats_resp = handle_json_line(
        &store,
        r#"{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"memory_stats","arguments":{}}}"#,
    )
    .unwrap();
    let stats_text = stats_resp["result"]["content"][0]["text"].as_str().unwrap();
    assert!(stats_text.contains("chatgpt"));
    assert!(stats_text.contains("antigravity"));
    assert!(stats_text.contains("codex"));
}
