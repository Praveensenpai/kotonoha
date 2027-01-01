pub struct CodexDisabledInfo {
    pub remaining: f64,
    pub resets_at: Option<i64>,
}

pub fn format_codex_warning(info: &CodexDisabledInfo) -> String {
    let reset = info
        .resets_at
        .map(|t| format!("epoch {t}"))
        .unwrap_or_else(|| "later".to_string());
    format!(
        "Codex quota low ({:.0}% remaining, resets {reset}).",
        info.remaining
    )
}
