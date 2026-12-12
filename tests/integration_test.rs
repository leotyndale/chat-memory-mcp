use chat_memory_mcp::importers::{antigravity, chatgpt, codex, cursor};
use chat_memory_mcp::mcp::handle_json_line;
use chat_memory_mcp::model::{ParsedConversation, ParsedMessage};
use chat_memory_mcp::MemoryStore;
use rusqlite::Connection;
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

#[test]
fn bm25_ranks_title_match_above_equal_body_match() {
    let mut store = MemoryStore::open_in_memory().unwrap();

    let body_match = ParsedConversation {
        source: "codex".into(),
        external_id: "body-hit".into(),
        title: "alpha beta gamma".into(),
        activity_at: "2026-12-12T00:00:00Z".into(),
        project_hint: None,
        messages: vec![ParsedMessage {
            role: "user".into(),
            content: "quasar delta epsilon".into(),
            created_at: "2026-12-12T00:00:00Z".into(),
        }],
    };
    let title_match = ParsedConversation {
        source: "codex".into(),
        external_id: "title-hit".into(),
        title: "quasar beta gamma".into(),
        activity_at: "2026-12-12T00:00:01Z".into(),
        project_hint: None,
        messages: vec![ParsedMessage {
            role: "user".into(),
            content: "alpha delta epsilon".into(),
            created_at: "2026-12-12T00:00:01Z".into(),
        }],
    };
    // Insert a few background docs so IDF stays negative and well-conditioned.
    for i in 0..4 {
        store
            .upsert_conversation(&ParsedConversation {
                source: "codex".into(),
                external_id: format!("bg-{i}"),
                title: "unrelated topic notes".into(),
                activity_at: "2026-12-12T00:00:02Z".into(),
                project_hint: None,
                messages: vec![ParsedMessage {
                    role: "user".into(),
                    content: "filler content words".into(),
                    created_at: "2026-12-12T00:00:02Z".into(),
                }],
            })
            .unwrap();
    }
    store.upsert_conversation(&body_match).unwrap();
    store.upsert_conversation(&title_match).unwrap();

    for filter in [None, Some("codex")] {
        let hits = store.search("quasar", filter, 10).unwrap();
        assert_eq!(hits.len(), 2);
        assert_eq!(hits[0].title, "quasar beta gamma");
        assert_eq!(hits[1].title, "alpha beta gamma");
        // FTS5 bm25() returns negative scores (more negative = better match).
        // With Okapi BM25 (k1=1.2) and weights (0.0, 3.0, 1.0), a single title hit (f=3)
        // scores (3*2.2)/(3+1.2) ≈ 1.571x of a single body hit (f=1), vs 1.0x under the old bug.
        assert!(
            hits[0].score < hits[1].score * 1.5,
            "expected title match ({}) to strongly outrank body match ({})",
            hits[0].score,
            hits[1].score
        );
    }
}

#[test]
fn cursor_importer_reads_uncheckpointed_wal_frames() {
    let dir = TempDir::new().unwrap();
    let db_path = dir.path().join("state.vscdb");

    let writer = Connection::open(&db_path).unwrap();
    writer
        .execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA wal_autocheckpoint = 0;
             CREATE TABLE ItemTable (key TEXT PRIMARY KEY, value BLOB);",
        )
        .unwrap();
    let payload = json!({
        "composerId": "wal-conv-1",
        "name": "WAL Sidecar Test",
        "conversation": [
            {"type": 1, "text": "Does Cursor WAL recovery work?"},
            {"type": 2, "text": "Yes, copying the -wal sidecar preserves uncheckpointed turns."}
        ]
    })
    .to_string();
    writer
        .execute(
            "INSERT INTO ItemTable (key, value) VALUES (?1, ?2)",
            ["composerData:wal-conv-1", payload.as_str()],
        )
        .unwrap();

    // Ensure the committed row currently lives in the -wal file while writer stays open.
    let wal_path = dir.path().join("state.vscdb-wal");
    assert!(
        wal_path.exists() && std::fs::metadata(&wal_path).unwrap().len() > 0,
        "expected non-empty -wal sidecar"
    );

    let convs = cursor::read_cursor_db(&db_path).unwrap();
    assert_eq!(convs.len(), 1);
    assert_eq!(convs[0].external_id, "wal-conv-1");
    assert_eq!(convs[0].title, "WAL Sidecar Test");
    assert_eq!(convs[0].messages.len(), 2);

    drop(writer);
}
