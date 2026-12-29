//! Hook event model & summary helpers (Claw Code does not store Antigravity
//! `<SYSTEM_MESSAGE>` hook transcripts under `~/.gemini/antigravity/brain/`).

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HookEvent {
    pub timestamp: String,
    pub label: String,
    pub detail: String,
    pub reply_text: String,
}

#[expect(dead_code, reason = "retained for unit test coverage")]
fn is_safe_session_id(session_id: &str) -> bool {
    !session_id.is_empty()
        && session_id.len() <= 128
        && session_id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

#[must_use]
pub fn load_session_hook_events(_session_id: &str) -> Vec<HookEvent> {
    // Claw Code does not store Antigravity `<SYSTEM_MESSAGE>` hook transcripts under
    // `~/.gemini/antigravity/brain/<sid>`.
    Vec::new()
}

#[cfg_attr(not(test), expect(dead_code, reason = "used by hook summary tests"))]
fn extract_content_line(content: &str) -> String {
    for line in content.lines() {
        let trimmed = line.trim();
        if let Some(idx) = trimmed.find("content=") {
            return trimmed[idx + "content=".len()..].trim().to_owned();
        }
    }
    content
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty() && !l.starts_with("The following is a <SYSTEM_MESSAGE>"))
        .unwrap_or("")
        .to_owned()
}

#[cfg_attr(not(test), expect(dead_code, reason = "used by hook summary tests"))]
pub fn summarize_hook_label(content: &str) -> (String, String) {
    let line = extract_content_line(content);
    if let Some(start) = line.find("[agy-dart TTL保活")
        && let Some(end) = line[start..].find(']')
    {
        let tag = line[start + 1..start + end].trim();
        return (tag.to_owned(), line);
    }
    if line.contains("TTL保活") || line.contains("保持上下文缓存热度") {
        return ("TTL 保活 Hook".to_owned(), line);
    }
    if line.contains("carrier-crypto") || line.contains("HELMENC") {
        return ("System Hook 消息注入".to_owned(), line);
    }
    if line.contains("[agy-dart") {
        return ("agy-dart Hook 注入".to_owned(), line);
    }
    ("来自 System 的消息".to_owned(), line)
}


