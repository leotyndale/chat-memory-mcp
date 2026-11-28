use jieba_rs::Jieba;
use std::sync::OnceLock;

pub fn jieba() -> &'static Jieba {
    static JIEBA: OnceLock<Jieba> = OnceLock::new();
    JIEBA.get_or_init(Jieba::new)
}

fn is_cjk(ch: char) -> bool {
    ('\u{4E00}'..='\u{9FFF}').contains(&ch)
}

/// Tokenize mixed Chinese/English text using Jieba plus CJK bigrams for high recall in SQLite FTS5.
pub fn tokens(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for word in jieba().cut(text, false) {
        let word = word.trim().to_lowercase();
        if word.is_empty() {
            continue;
        }
        let chars: Vec<char> = word.chars().filter(|ch| !ch.is_whitespace()).collect();
        if chars.is_empty() {
            continue;
        }
        out.push(chars.iter().collect());
        if chars.iter().any(|ch| is_cjk(*ch)) && chars.len() >= 2 {
            for pair in chars.windows(2) {
                out.push(pair.iter().collect());
            }
        }
    }
    out.sort();
    out.dedup();
    out
}

pub fn index_text(text: &str) -> String {
    tokens(text).join(" ")
}

pub fn match_query(text: &str) -> Option<String> {
    let parts: Vec<String> = tokens(text)
        .into_iter()
        .filter(|token| !token.contains('"'))
        .map(|token| format!("\"{token}\""))
        .collect();
    if parts.is_empty() {
        None
    } else {
        Some(parts.join(" "))
    }
}

pub fn snippet(text: &str, max_chars: usize) -> String {
    let compact: String = text
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let mut out: String = compact.chars().take(max_chars).collect();
    if compact.chars().count() > max_chars {
        out.push_str("...");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chinese_tokenization_works() {
        let idx = tokens("移动端 H5 迁移到 Native 巡检");
        assert!(idx.iter().any(|t| t == "移动端" || t == "移动"));
        let q = match_query("巡检").unwrap();
        assert!(q.contains("巡检"));
    }
}
