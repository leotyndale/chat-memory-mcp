use crate::error::Result;
use crate::model::{ConversationDetail, ParsedConversation, ParsedMessage, SearchHit, SourceStats};
use crate::tokenize::{index_text, match_query, snippet};
use rusqlite::{params, Connection, OptionalExtension};
use std::path::Path;

const SCHEMA: &str = r#"
PRAGMA foreign_keys = ON;
PRAGMA journal_mode = WAL;

CREATE TABLE IF NOT EXISTS conversation (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    source TEXT NOT NULL,
    external_id TEXT NOT NULL,
    title TEXT NOT NULL,
    activity_at TEXT NOT NULL,
    project_hint TEXT,
    raw_preview TEXT NOT NULL DEFAULT '',
    UNIQUE(source, external_id)
);

CREATE TABLE IF NOT EXISTS message (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    conversation_id INTEGER NOT NULL REFERENCES conversation(id) ON DELETE CASCADE,
    position INTEGER NOT NULL,
    role TEXT NOT NULL,
    content TEXT NOT NULL,
    created_at TEXT NOT NULL
);

CREATE VIRTUAL TABLE IF NOT EXISTS conversation_fts USING fts5(
    conversation_id UNINDEXED,
    title_tokens,
    body_tokens,
    tokenize = 'unicode61 remove_diacritics 0'
);

CREATE INDEX IF NOT EXISTS idx_conv_source_activity ON conversation(source, activity_at DESC);
CREATE INDEX IF NOT EXISTS idx_msg_conv ON message(conversation_id, position);
"#;

pub struct MemoryStore {
    conn: Connection,
}

impl MemoryStore {
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let conn = Connection::open(path)?;
        conn.execute_batch(SCHEMA)?;
        Ok(Self { conn })
    }

    pub fn open_in_memory() -> Result<Self> {
        let conn = Connection::open_in_memory()?;
        conn.execute_batch(SCHEMA)?;
        Ok(Self { conn })
    }

    /// Upsert a conversation and refresh its messages and FTS5 tokens atomically.
    pub fn upsert_conversation(&mut self, conv: &ParsedConversation) -> Result<bool> {
        if conv.messages.is_empty() {
            return Ok(false);
        }
        let tx = self.conn.transaction()?;
        let existing_id: Option<i64> = tx
            .query_row(
                "SELECT id FROM conversation WHERE source = ?1 AND external_id = ?2",
                params![conv.source, conv.external_id],
                |row| row.get(0),
            )
            .optional()?;

        let preview = conv
            .messages
            .iter()
            .find(|m| m.role == "user")
            .or_else(|| conv.messages.first())
            .map(|m| snippet(&m.content, 180))
            .unwrap_or_default();

        let conv_id = match existing_id {
            Some(id) => {
                tx.execute(
                    "UPDATE conversation SET title = ?1, activity_at = ?2, project_hint = ?3, raw_preview = ?4 WHERE id = ?5",
                    params![conv.title, conv.activity_at, conv.project_hint, preview, id],
                )?;
                tx.execute("DELETE FROM message WHERE conversation_id = ?1", params![id])?;
                tx.execute("DELETE FROM conversation_fts WHERE conversation_id = ?1", params![id])?;
                id
            }
            None => {
                tx.execute(
                    "INSERT INTO conversation (source, external_id, title, activity_at, project_hint, raw_preview)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                    params![
                        conv.source,
                        conv.external_id,
                        conv.title,
                        conv.activity_at,
                        conv.project_hint,
                        preview
                    ],
                )?;
                tx.last_insert_rowid()
            }
        };

        let mut full_body = String::new();
        {
            let mut msg_stmt = tx.prepare(
                "INSERT INTO message (conversation_id, position, role, content, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
            )?;
            for (pos, msg) in conv.messages.iter().enumerate() {
                msg_stmt.execute(params![
                    conv_id,
                    pos as i64,
                    msg.role,
                    msg.content,
                    msg.created_at
                ])?;
                full_body.push_str(&msg.content);
                full_body.push('\n');
            }
        }

        let title_tok = index_text(&conv.title);
        let body_tok = index_text(&full_body);
        tx.execute(
            "INSERT INTO conversation_fts (conversation_id, title_tokens, body_tokens) VALUES (?1, ?2, ?3)",
            params![conv_id, title_tok, body_tok],
        )?;

        tx.commit()?;
        Ok(existing_id.is_none())
    }

    pub fn search(&self, query: &str, source_filter: Option<&str>, limit: usize) -> Result<Vec<SearchHit>> {
        let Some(fts_query) = match_query(query) else {
            return Ok(Vec::new());
        };
        let limit = limit.clamp(1, 50) as i64;
        // Column 0 (conversation_id) is UNINDEXED, so FTS5 bm25() weights align as
        // (conversation_id=0.0, title_tokens=3.0, body_tokens=1.0).
        let sql = if source_filter.is_some() {
            "SELECT c.id, c.source, c.title, c.activity_at, c.project_hint, c.raw_preview, bm25(conversation_fts, 0.0, 3.0, 1.0) AS rank
             FROM conversation_fts
             JOIN conversation c ON c.id = conversation_fts.conversation_id
             WHERE conversation_fts MATCH ?1 AND c.source = ?2
             ORDER BY rank ASC
             LIMIT ?3"
        } else {
            "SELECT c.id, c.source, c.title, c.activity_at, c.project_hint, c.raw_preview, bm25(conversation_fts, 0.0, 3.0, 1.0) AS rank
             FROM conversation_fts
             JOIN conversation c ON c.id = conversation_fts.conversation_id
             WHERE conversation_fts MATCH ?1
             ORDER BY rank ASC
             LIMIT ?2"
        };

        let mut stmt = self.conn.prepare(sql)?;
        let mut hits = Vec::new();
        if let Some(src) = source_filter {
            let rows = stmt.query_map(params![fts_query, src, limit], map_hit)?;
            for row in rows {
                hits.push(row?);
            }
        } else {
            let rows = stmt.query_map(params![fts_query, limit], map_hit)?;
            for row in rows {
                hits.push(row?);
            }
        }
        Ok(hits)
    }

    pub fn get_conversation(&self, id: i64, max_messages: usize) -> Result<Option<ConversationDetail>> {
        let conv = self
            .conn
            .query_row(
                "SELECT id, source, external_id, title, activity_at, project_hint FROM conversation WHERE id = ?1",
                params![id],
                |row| {
                    Ok((
                        row.get::<_, i64>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, String>(2)?,
                        row.get::<_, String>(3)?,
                        row.get::<_, String>(4)?,
                        row.get::<_, Option<String>>(5)?,
                    ))
                },
            )
            .optional()?;

        let Some((id, source, external_id, title, activity_at, project_hint)) = conv else {
            return Ok(None);
        };

        let mut stmt = self.conn.prepare(
            "SELECT role, content, created_at FROM message WHERE conversation_id = ?1 ORDER BY position ASC LIMIT ?2",
        )?;
        let rows = stmt.query_map(params![id, max_messages.clamp(1, 200) as i64], |row| {
            Ok(ParsedMessage {
                role: row.get(0)?,
                content: row.get(1)?,
                created_at: row.get(2)?,
            })
        })?;
        let mut messages = Vec::new();
        for row in rows {
            messages.push(row?);
        }

        Ok(Some(ConversationDetail {
            id,
            source,
            external_id,
            title,
            activity_at,
            project_hint,
            messages,
        }))
    }

    pub fn list_recent(&self, source_filter: Option<&str>, limit: usize) -> Result<Vec<SearchHit>> {
        let limit = limit.clamp(1, 100) as i64;
        let mut hits = Vec::new();
        if let Some(src) = source_filter {
            let mut stmt = self.conn.prepare(
                "SELECT id, source, title, activity_at, project_hint, raw_preview, 0.0
                 FROM conversation WHERE source = ?1 ORDER BY activity_at DESC LIMIT ?2",
            )?;
            for row in stmt.query_map(params![src, limit], map_hit)? {
                hits.push(row?);
            }
        } else {
            let mut stmt = self.conn.prepare(
                "SELECT id, source, title, activity_at, project_hint, raw_preview, 0.0
                 FROM conversation ORDER BY activity_at DESC LIMIT ?1",
            )?;
            for row in stmt.query_map(params![limit], map_hit)? {
                hits.push(row?);
            }
        }
        Ok(hits)
    }

    pub fn stats(&self) -> Result<Vec<SourceStats>> {
        let mut stmt = self.conn.prepare(
            "SELECT c.source, COUNT(DISTINCT c.id) AS conv_cnt, COUNT(m.id) AS msg_cnt
             FROM conversation c
             LEFT JOIN message m ON m.conversation_id = c.id
             GROUP BY c.source
             ORDER BY conv_cnt DESC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(SourceStats {
                source: row.get(0)?,
                conversations: row.get(1)?,
                messages: row.get(2)?,
            })
        })?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }
}

fn map_hit(row: &rusqlite::Row) -> rusqlite::Result<SearchHit> {
    Ok(SearchHit {
        id: row.get(0)?,
        source: row.get(1)?,
        title: row.get(2)?,
        activity_at: row.get(3)?,
        project_hint: row.get(4)?,
        snippet: row.get(5)?,
        score: row.get(6)?,
    })
}
