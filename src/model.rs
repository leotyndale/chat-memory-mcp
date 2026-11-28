use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ParsedMessage {
    pub role: String,
    pub content: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ParsedConversation {
    pub source: String,
    pub external_id: String,
    pub title: String,
    pub activity_at: String,
    pub project_hint: Option<String>,
    pub messages: Vec<ParsedMessage>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchHit {
    pub id: i64,
    pub source: String,
    pub title: String,
    pub activity_at: String,
    pub project_hint: Option<String>,
    pub snippet: String,
    pub score: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConversationDetail {
    pub id: i64,
    pub source: String,
    pub external_id: String,
    pub title: String,
    pub activity_at: String,
    pub project_hint: Option<String>,
    pub messages: Vec<ParsedMessage>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SourceStats {
    pub source: String,
    pub conversations: i64,
    pub messages: i64,
}
