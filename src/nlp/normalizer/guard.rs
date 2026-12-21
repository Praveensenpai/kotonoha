use std::collections::HashSet;

fn is_kanji(ch: char) -> bool {
    ('\u{4E00}'..='\u{9FFF}').contains(&ch)
}

fn to_ascii_digit(ch: char) -> Option<char> {
    if ch.is_ascii_digit() {
        return Some(ch);
    }
    if ('\u{FF10}'..='\u{FF19}').contains(&ch) {
        let offset = (ch as u32) - ('\u{FF10}' as u32);
        return char::from_u32(('0' as u32) + offset);
    }
    None
}

fn kanji_set(text: &str) -> HashSet<char> {
    text.chars().filter(|&c| is_kanji(c)).collect()
}

fn digit_set(text: &str) -> HashSet<char> {
    text.chars().filter_map(to_ascii_digit).collect()
}

fn normalized_len(text: &str) -> usize {
    text.chars().map(|c| if c == '…' { 3 } else { 1 }).sum()
}

fn content_len(text: &str) -> usize {
    text.chars()
        .filter(|c| {
            !matches!(
                c,
                '…' | '.' | ' ' | '　' | '!' | '！' | '?' | '？' | '、' | '。' | '～' | '〜' | 'ー'
            )
        })
        .count()
}

pub fn is_safe_rewrite(raw: &str, candidate: &str) -> bool {
    let candidate = candidate.trim();
    if candidate.is_empty() {
        return true;
    }

    let raw_kanji = kanji_set(raw);
    if candidate
        .chars()
        .any(|c| is_kanji(c) && !raw_kanji.contains(&c))
    {
        return false;
    }

    let raw_digits = digit_set(raw);
    if !raw_digits.is_empty() {
        let out_digits = digit_set(candidate);
        if raw_digits.iter().any(|d| !out_digits.contains(d)) {
            return false;
        }
    }

    let in_len = normalized_len(raw);
    let out_len = normalized_len(candidate);
    if out_len > in_len + 3 {
        return false;
    }
    let in_content = content_len(raw);
    let out_content = content_len(candidate);
    if in_content >= 12 && out_content < in_content / 2 {
        return false;
    }

    true
}

pub fn sanitize_rewrite(raw: &str, candidate: String) -> String {
    let trimmed = candidate.trim();
    if is_safe_rewrite(raw, trimmed) {
        trimmed.to_string()
    } else {
        raw.trim().to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::{is_safe_rewrite, sanitize_rewrite};

    #[test]
    fn allows_clean_and_noise_blanking() {
        assert!(is_safe_rewrite("あっ！", ""));
        assert!(is_safe_rewrite("うぅっ… そ… そうだ！", "そうだ!"));
        assert!(is_safe_rewrite(
            "あーあ 分っかりやすいやつだな",
            "分かりやすいやつだな"
        ));
    }

    #[test]
    fn rejects_new_kanji_and_opposite_swap() {
        assert!(!is_safe_rewrite(
            "今はデイビッドのほうが心配",
            "今はデイビッドの方が心配"
        ));
        assert!(!is_safe_rewrite(
            "家の鍵 持ってきてて",
            "家の鍵 持って来てて"
        ));
        assert!(!is_safe_rewrite(
            "終始 司会者の後ろの 窓の外で―",
            "終始 司会者の前の 窓外で"
        ));
    }

    #[test]
    fn allows_fullwidth_digits_but_rejects_dropped_digits() {
        assert!(is_safe_rewrite("これで今日９回", "これで今日9回"));
        assert!(!is_safe_rewrite("１年分もらう", "年分もらう"));
    }

    #[test]
    fn rejects_wild_expansion_and_abrupt_truncation() {
        assert!(is_safe_rewrite("うん これは…。", "うん これは...。"));
        assert!(!is_safe_rewrite(
            "牛いたって タヌキいたって 別に不便じゃないじゃん",
            "牛いたって タヌキいたって 別に不便じゃないじゃないですか"
        ));
        assert!(!is_safe_rewrite(
            "不便じゃないじゃん",
            "不便じゃないじゃないですかですね"
        ));
        assert!(!is_safe_rewrite(
            "山の中を歩いてキャンプ場に向かっているんだ",
            "歩いてる"
        ));
        assert_eq!(
            sanitize_rewrite("家の鍵 持ってきてて", "家の鍵 持って来てて".to_string()),
            "家の鍵 持ってきてて"
        );
    }
}
