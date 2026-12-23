use anyhow::{Context, Result};
use std::fs::File;
use std::path::Path;
use sudachi::dic::build::DictBuilder;
use sudachi::dic::dictionary::JapaneseDictionary;

use super::anilist::NameEntry;

const FALLBACK_NAME_ID: i16 = 4786;
const MULTI_CHAR_COST: i16 = 3000;
const SINGLE_KANJI_COST: i16 = 5000;

fn lookup_name_conn_ids(sys_dict: &JapaneseDictionary, probe: &str) -> (i16, i16) {
    let lexicon = sys_dict.lexicon();
    let best = lexicon
        .lookup(probe.as_bytes(), 0)
        .find(|entry| entry.end == probe.len());
    let Some(entry) = best else {
        return (FALLBACK_NAME_ID, FALLBACK_NAME_ID);
    };
    let (left_id, right_id, _cost) = lexicon.get_word_param(entry.word_id);
    (left_id, right_id)
}

fn csv_escape(value: &str) -> String {
    if value.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", value.replace('"', "\"\""))
    } else {
        value.to_string()
    }
}

pub fn format_user_dict_csv(
    entries: &[NameEntry],
    given_ids: (i16, i16),
    surname_ids: (i16, i16),
) -> String {
    let mut csv = String::new();
    for entry in entries {
        let (left_id, right_id) = if entry.sub_pos == "姓" {
            surname_ids
        } else {
            given_ids
        };
        let cost = if entry.surface.chars().count() == 1 {
            SINGLE_KANJI_COST
        } else {
            MULTI_CHAR_COST
        };
        let surf = csv_escape(&entry.surface);
        let read = csv_escape(&entry.reading_kata);
        let line = format!(
            "{surf},{left_id},{right_id},{cost},{surf},名詞,固有名詞,人名,{},*,*,{read},{surf},*,A,*,*,*\n",
            entry.sub_pos
        );
        csv.push_str(&line);
    }
    csv
}

pub fn compile_user_dict(
    sys_dict: JapaneseDictionary,
    entries: &[NameEntry],
    out_path: &Path,
) -> Result<()> {
    let given_ids = lookup_name_conn_ids(&sys_dict, "太郎");
    let surname_ids = lookup_name_conn_ids(&sys_dict, "佐藤");
    let csv = format_user_dict_csv(entries, given_ids, surname_ids);

    if let Some(parent) = out_path.parent() {
        std::fs::create_dir_all(parent)?;
    }

    let tmp_path = out_path.with_extension(format!("tmp.{}", std::process::id()));
    let mut builder = DictBuilder::new_user(sys_dict);
    builder
        .read_lexicon(csv.as_bytes())
        .context("Failed to parse generated Sudachi user dictionary CSV")?;
    builder
        .resolve()
        .context("Failed to resolve Sudachi user dictionary references")?;

    let mut file = File::create(&tmp_path).context("Failed to create temp user dict file")?;
    if let Err(err) = builder.compile(&mut file) {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(err).context("Failed to compile Sudachi user dictionary");
    }
    drop(file);
    if let Err(err) = std::fs::rename(&tmp_path, out_path) {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(err.into());
    }
    Ok(())
}
