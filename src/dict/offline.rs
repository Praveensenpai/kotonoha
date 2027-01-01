use anyhow::Result;
use indicatif::{ProgressBar, ProgressStyle};
use std::io::{Read, Write};

fn locate_or_migrate_dict_dir() -> std::path::PathBuf {
    let home = dirs::home_dir().unwrap_or_else(|| std::path::PathBuf::from("."));
    let data_dir = dirs::data_dir()
        .map(|p| p.join("kotonoha"))
        .unwrap_or_else(|| home.join(".local/share/kotonoha"));
    let dict_dir = data_dir.join("dicts");

    let legacy_config_dir = dirs::config_dir()
        .map(|p| p.join("kotonoha"))
        .unwrap_or_else(|| home.join(".config/kotonoha"));
    let legacy_dict_dir = legacy_config_dir.join("dicts");

    if legacy_dict_dir.exists() && !dict_dir.exists() {
        let _ = std::fs::create_dir_all(&data_dir);
        let _ = std::fs::rename(&legacy_dict_dir, &dict_dir);
    } else if legacy_dict_dir.exists() && dict_dir.exists() {
        for name in ["JMdict_english.zip", "kanjium_pitch_accents.zip"] {
            let old_file = legacy_dict_dir.join(name);
            let new_file = dict_dir.join(name);
            if old_file.exists() && !new_file.exists() {
                let _ = std::fs::rename(&old_file, &new_file);
            } else if old_file.exists() {
                let _ = std::fs::remove_file(&old_file);
            }
        }
        let _ = std::fs::remove_dir(&legacy_dict_dir);
    }

    dict_dir
}

type PitchMap = std::collections::HashMap<(String, String), String>;
type TermRow = (String, String, String, String, String, i64);

const JMDICT_URL: &str =
    "https://github.com/yomidevs/jmdict-yomitan/releases/latest/download/JMdict_english.zip";
const PITCH_URL: &str =
    "https://github.com/Ajatt-Tools/rikaitan/raw/dictionaries/kanjium_pitch_accents.zip";

async fn download_if_missing(
    client: &reqwest::Client,
    url: &str,
    path: &std::path::Path,
    label: &str,
    on_status: &mut (dyn FnMut(&str) + Send + Sync),
) {
    if path.exists() {
        return;
    }
    on_status(&format!("Downloading {label}..."));
    println!(" 📥 Downloading {label}...");
    if let Err(e) = download_file_with_progress(client, url, path).await {
        on_status(&format!("Warning downloading {label}: {e}"));
        eprintln!(" ⚠️ Download warning ({label}): {e}");
    }
}

fn read_zip_json_entries(zip_path: &std::path::Path, prefix: &str) -> Vec<serde_json::Value> {
    let Ok(file) = std::fs::File::open(zip_path) else {
        return Vec::new();
    };
    let Ok(mut archive) = zip::ZipArchive::new(file) else {
        return Vec::new();
    };
    let mut entries = Vec::new();
    for i in 0..archive.len() {
        let Ok(mut zip_file) = archive.by_index(i) else {
            continue;
        };
        let name = zip_file.name();
        if !name.starts_with(prefix) || !name.ends_with(".json") {
            continue;
        }
        let mut contents = String::new();
        if zip_file.read_to_string(&mut contents).is_err() {
            continue;
        }
        if let Ok(arr) = serde_json::from_str::<Vec<serde_json::Value>>(&contents) {
            entries.extend(arr);
        }
    }
    entries
}

fn parse_pitch_entry(entry: serde_json::Value, pitch_map: &mut PitchMap) {
    let Some(item_arr) = entry.as_array().filter(|arr| arr.len() >= 3) else {
        return;
    };
    if item_arr[1].as_str() != Some("pitch") {
        return;
    }
    let expr = item_arr[0].as_str().unwrap_or("").to_string();
    let pitch_data = &item_arr[2];
    let reading = pitch_data["reading"].as_str().unwrap_or(&expr).to_string();
    let pos = pitch_data["pitches"]
        .as_array()
        .and_then(|a| a.first())
        .and_then(|p| p["position"].as_u64())
        .unwrap_or(0) as usize;
    let label = match pos {
        0 => "Heiban [0]".to_string(),
        1 => "Atamadaka [1]".to_string(),
        n => format!("Nakadaka [{n}]"),
    };
    pitch_map.insert((expr, reading), label);
}

fn parse_jmdict_entry(entry: serde_json::Value, pitch_map: &PitchMap) -> Option<TermRow> {
    let item_arr = entry.as_array().filter(|arr| arr.len() >= 6)?;
    let pos_tag = item_arr[2].as_str().unwrap_or("Vocab");
    if pos_tag.contains("forms") {
        return None;
    }
    let mut glosses = Vec::new();
    extract_text_from_yomitan_json(&item_arr[5], &mut glosses);
    if glosses.is_empty() {
        return None;
    }
    let expr = item_arr[0].as_str().unwrap_or("").to_string();
    let reading = item_arr[1].as_str().unwrap_or("").to_string();
    let score = item_arr[4].as_i64().unwrap_or(0);
    let def = format!("1. [{pos_tag}] {}", glosses.join(", "));
    let pitch = pitch_map
        .get(&(expr.clone(), reading.clone()))
        .or_else(|| pitch_map.get(&(expr.clone(), expr.clone())))
        .cloned()
        .unwrap_or_else(|| "LH".to_string());
    Some((expr, reading, def, pitch, "JMdict".to_string(), score))
}

async fn index_jmdict_zip(
    zip_path: &std::path::Path,
    pitch_map: &PitchMap,
    db: &mut crate::db::Database,
) -> Result<usize> {
    let Ok(file) = std::fs::File::open(zip_path) else {
        return Ok(0);
    };
    let Ok(mut archive) = zip::ZipArchive::new(file) else {
        return Ok(0);
    };
    let mut total_inserted = 0usize;
    for i in 0..archive.len() {
        let terms = {
            let Ok(mut zip_file) = archive.by_index(i) else {
                continue;
            };
            let name = zip_file.name();
            if !name.starts_with("term_bank_") || !name.ends_with(".json") {
                continue;
            }
            let mut contents = String::new();
            if zip_file.read_to_string(&mut contents).is_err() {
                continue;
            }
            let Ok(arr) = serde_json::from_str::<Vec<serde_json::Value>>(&contents) else {
                continue;
            };
            arr.into_iter()
                .filter_map(|entry| parse_jmdict_entry(entry, pitch_map))
                .collect::<Vec<TermRow>>()
        };
        if !terms.is_empty() {
            total_inserted += db.insert_offline_terms_batch(&terms).await?;
        }
    }
    Ok(total_inserted)
}

pub async fn ensure_offline_dictionaries_ready_with_progress(
    client: &reqwest::Client,
    db: &mut crate::db::Database,
    mut on_status: impl FnMut(&str) + Send + Sync,
) -> Result<()> {
    if db.is_offline_dict_indexed().await.unwrap_or(false) {
        on_status("offline index ready");
        return Ok(());
    }

    let dict_dir = locate_or_migrate_dict_dir();
    std::fs::create_dir_all(&dict_dir)?;
    let jmdict_path = dict_dir.join("JMdict_english.zip");
    let pitch_path = dict_dir.join("kanjium_pitch_accents.zip");

    download_if_missing(
        client,
        JMDICT_URL,
        &jmdict_path,
        "offline bilingual dictionary (JMdict ~15 MB)",
        &mut on_status,
    )
    .await;
    download_if_missing(
        client,
        PITCH_URL,
        &pitch_path,
        "pitch accent dictionary (Kanjium ~1 MB)",
        &mut on_status,
    )
    .await;

    on_status("Indexing Yomitan dictionaries into SQLite...");
    println!(" Indexing offline Yomitan dictionaries into local SQLite database...");
    let mut pitch_map = PitchMap::new();
    for entry in read_zip_json_entries(&pitch_path, "term_meta_bank_") {
        parse_pitch_entry(entry, &mut pitch_map);
    }
    let inserted = index_jmdict_zip(&jmdict_path, &pitch_map, db).await?;
    if inserted > 0 {
        on_status(&format!("Indexed {inserted} offline terms"));
        println!(
            " Successfully indexed {inserted} offline vocabulary terms into local SQLite (< 1ms queries)!"
        );
    }
    Ok(())
}

pub async fn download_file_with_progress(
    client: &reqwest::Client,
    url: &str,
    target_path: &std::path::Path,
) -> Result<()> {
    let mut resp = client.get(url).send().await?;
    if !resp.status().is_success() {
        anyhow::bail!("Failed to download file from {}: {}", url, resp.status());
    }

    let total_size = resp.content_length().unwrap_or(0);
    let pb = ProgressBar::new(total_size);
    pb.set_style(
        ProgressStyle::default_bar()
            .template("{spinner:.green} [{elapsed_precise}] [{bar:40.cyan/blue}] {bytes}/{total_bytes} ({eta})")?
            .progress_chars("#>-"),
    );

    let parent = target_path
        .parent()
        .unwrap_or_else(|| std::path::Path::new("."));
    let mut tmp = tempfile::NamedTempFile::new_in(parent)?;
    while let Some(chunk) = resp.chunk().await? {
        tmp.write_all(&chunk)?;
        pb.inc(chunk.len() as u64);
    }
    tmp.as_file().sync_all()?;
    tmp.persist(target_path)?;
    pb.finish_with_message("Download complete");
    Ok(())
}

fn is_skipped_yomitan_object(obj: &serde_json::Map<String, serde_json::Value>) -> bool {
    let data_content = obj
        .get("data")
        .and_then(|d| d.get("content"))
        .and_then(|c| c.as_str());
    let obj_type = obj.get("type").and_then(|t| t.as_str());
    matches!(data_content, Some("forms" | "notes")) || obj_type == Some("forms")
}

pub fn extract_text_from_yomitan_json(v: &serde_json::Value, out: &mut Vec<String>) {
    match v {
        serde_json::Value::String(s) => {
            let s_trim = s.trim();
            if !s_trim.is_empty()
                && !s_trim.starts_with("forms ")
                && !s_trim.starts_with("see ")
                && s_trim != "⟶"
            {
                out.push(s_trim.to_string());
            }
        }
        serde_json::Value::Array(arr) => {
            for item in arr {
                extract_text_from_yomitan_json(item, out);
            }
        }
        serde_json::Value::Object(obj) if !is_skipped_yomitan_object(obj) => {
            if let Some(content) = obj.get("content") {
                extract_text_from_yomitan_json(content, out);
            }
        }
        _ => {}
    }
}
