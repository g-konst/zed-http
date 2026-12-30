use chrono::{DateTime, Local};
use crate::parser::HttpRequest;
use crate::executor::HttpResponse;

const MAX_HISTORY: usize = 100;
const PREVIEW_CHARS: usize = 200;

#[derive(Debug, Clone, serde::Serialize)]
pub struct HistoryEntry {
    pub timestamp: DateTime<Local>,
    pub method: String,
    pub url: String,
    pub status: u16,
    pub duration_ms: u64,
    /// Truncated response body for quick preview
    pub body_preview: String,
}

impl HistoryEntry {
    pub fn new(req: &HttpRequest, res: &HttpResponse) -> Self {
        // Cut by characters, not bytes: slicing inside a UTF-8 sequence panics
        let body_preview = match res.body.char_indices().nth(PREVIEW_CHARS) {
            Some((end, _)) => format!("{}…", &res.body[..end]),
            None => res.body.clone(),
        };

        Self {
            timestamp: Local::now(),
            method: req.method.clone(),
            url: req.url.clone(),
            status: res.status,
            duration_ms: res.duration_ms,
            body_preview,
        }
    }
}

pub struct HistoryStore {
    entries: Vec<HistoryEntry>,
}

impl HistoryStore {
    pub fn new() -> Self {
        Self { entries: Vec::new() }
    }

    pub fn push(&mut self, entry: HistoryEntry) {
        if self.entries.len() >= MAX_HISTORY {
            self.entries.remove(0);
        }
        self.entries.push(entry);
    }

    /// Return the N most recent entries, newest first.
    pub fn recent(&self, n: usize) -> Vec<&HistoryEntry> {
        self.entries.iter().rev().take(n).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn previews_non_ascii_body() {
        let req = crate::parser::parse_requests("GET https://a.com").remove(0);
        let res = HttpResponse {
            status: 200,
            status_text: "OK".into(),
            headers: vec![],
            body: format!("a{}", "я".repeat(300)),
            duration_ms: 1,
        };
        assert_eq!(HistoryEntry::new(&req, &res).body_preview.chars().count(), 201);
    }
}
