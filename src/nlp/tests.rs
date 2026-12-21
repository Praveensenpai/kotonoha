use super::JapaneseTokenizer;

#[test]
fn keeps_unknown_katakana_words_intact_with_default_plugins() {
    let tokenizer = JapaneseTokenizer::new().expect("tokenizer init");

    let tokens = tokenizer
        .tokenize("ムギー 私も ちょっと 弾かせてほし…")
        .expect("tokenize");
    assert!(
        tokens.iter().any(|t| t.surface == "ムギー"),
        "expected ムギー intact, got: {tokens:?}"
    );
    assert!(!tokens.iter().any(|t| t.surface == "ギー"));

    let sfx = tokenizer
        .tokenize("-ジャカジャン！ -わっ")
        .expect("tokenize");
    assert!(
        sfx.iter().any(|t| t.surface == "ジャカジャン"),
        "expected ジャカジャン intact, got: {sfx:?}"
    );

    let mascot = tokenizer
        .tokenize("ケローをもう１つ買うのは どうでしょう？")
        .expect("tokenize");
    assert!(
        mascot.iter().any(|t| t.surface == "ケロー"),
        "expected ケロー intact, got: {mascot:?}"
    );
}

#[test]
fn does_not_mark_general_katakana_noun_as_proper_noun() {
    let tokenizer = JapaneseTokenizer::new().expect("tokenizer init");
    let tokens = tokenizer
        .tokenize("温かいコーヒーを飲む")
        .expect("tokenize");
    let coffee = tokens
        .iter()
        .find(|t| t.dictionary_form == "コーヒー")
        .expect("コーヒー token");
    assert!(coffee.is_content_word);
    assert!(!coffee.is_proper_noun);
}

#[test]
fn marks_actual_person_or_place_as_proper_noun() {
    let tokenizer = JapaneseTokenizer::new().expect("tokenizer init");
    let tokens = tokenizer.tokenize("東京へ行く").expect("tokenize");
    let tokyo = tokens
        .iter()
        .find(|t| t.dictionary_form == "東京")
        .expect("東京 token");
    assert!(tokyo.is_content_word);
    assert!(tokyo.is_proper_noun);
}

#[test]
fn extracts_verbs_and_proper_nouns_as_content_words() {
    let tokenizer = JapaneseTokenizer::new().expect("tokenizer init");
    let tokens = tokenizer
        .tokenize("なでしこ 私が間違ってたぞ！")
        .expect("tokenize");
    let machigau = tokens
        .iter()
        .find(|t| t.dictionary_form == "間違う")
        .expect("間違う token");
    assert!(machigau.is_content_word);

    let watashi = tokens
        .iter()
        .find(|t| t.dictionary_form == "私")
        .expect("私 token");
    assert!(watashi.is_content_word);

    let nadeshiko = tokens
        .iter()
        .find(|t| t.dictionary_form == "なでしこ")
        .expect("なでしこ token");
    assert!(nadeshiko.is_content_word);
}

#[test]
fn derives_lemma_dictionary_reading() {
    let tokenizer = JapaneseTokenizer::new().expect("tokenizer init");
    let tokens = tokenizer
        .tokenize("よく聞こう、戻って知っている")
        .expect("tokenize");
    let kiku = tokens
        .iter()
        .find(|t| t.surface == "聞こう")
        .expect("聞こう token");
    assert_eq!(kiku.dictionary_form, "聞く");
    assert_eq!(kiku.reading, "きく");

    let modoru = tokens
        .iter()
        .find(|t| t.surface == "戻っ")
        .expect("戻っ token");
    assert_eq!(modoru.dictionary_form, "戻る");
    assert_eq!(modoru.reading, "もどる");
}

#[test]
fn raw_tokenizer_works_without_normalizer() {
    let tokenizer = JapaneseTokenizer::new_without_normalizer().expect("tokenizer init");
    let tokens = tokenizer.tokenize("東京へ行く").expect("tokenize");
    let tokyo = tokens
        .iter()
        .find(|t| t.dictionary_form == "東京")
        .expect("東京 token");
    assert!(tokyo.is_content_word);
}

#[test]
fn excludes_non_content_particles_and_punctuation() {
    let tokenizer = JapaneseTokenizer::new().expect("tokenizer init");
    let tokens = tokenizer.tokenize("東京へ行く！").expect("tokenize");
    assert!(!tokens
        .iter()
        .any(|t| t.is_content_word && matches!(t.surface.as_str(), "へ" | "！")));
}
