pub fn is_non_content_pos(pos_category: &str, pos_sub: &str) -> bool {
    let is_non_content_cat = matches!(
        pos_category,
        "記号" | "補助記号" | "感動詞" | "助詞" | "助動詞" | "数詞" | "空白"
    );
    let is_non_content_sub = matches!(pos_sub, "数詞" | "接尾");
    is_non_content_cat || is_non_content_sub
}

pub fn is_content_pos(pos_category: &str) -> bool {
    matches!(
        pos_category,
        "名詞" | "代名詞" | "接頭辞" | "動詞" | "形容詞" | "形状詞" | "副詞" | "連体詞" | "接続詞"
    )
}

pub fn is_predicate_suffix(is_content_word: bool, surface: &str) -> bool {
    if is_content_word {
        return false;
    }
    let is_case_or_conj = matches!(
        surface,
        "は" | "が"
            | "を"
            | "に"
            | "と"
            | "も"
            | "へ"
            | "から"
            | "まで"
            | "より"
            | "ので"
            | "のに"
            | "けど"
            | "けれど"
            | "ば"
            | "なら"
    );
    let is_sentence_final = matches!(
        surface,
        "よ" | "ね" | "わ" | "ぞ" | "ぜ" | "さ" | "か" | "な"
    );
    let is_punct = matches!(
        surface,
        "。" | "、"
            | "！"
            | "？"
            | "…"
            | "―"
            | "ー"
            | "「"
            | "」"
            | "（"
            | "）"
            | " "
            | "　"
            | "・"
    );

    !is_case_or_conj && !is_sentence_final && !is_punct
}

pub fn is_predicate_lemma(dict_form: &str) -> bool {
    let last = dict_form.chars().last();
    matches!(
        last,
        Some('る')
            | Some('う')
            | Some('く')
            | Some('ぐ')
            | Some('す')
            | Some('つ')
            | Some('ぬ')
            | Some('ぶ')
            | Some('む')
            | Some('い')
    )
}
