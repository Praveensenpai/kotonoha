use anyhow::Result;
use serde::Deserialize;
use std::collections::HashSet;

use super::romaji::{hira_to_kata, is_all_kana, romaji_to_kata};

const ANILIST_ENDPOINT: &str = "https://graphql.anilist.co";
const ANILIST_QUERY: &str = r#"
query ($search: String) {
  Media(search: $search, type: ANIME) {
    title { romaji native }
    characters(sort: ROLE, perPage: 50) {
      edges {
        node {
          name { native first last alternative }
        }
      }
    }
  }
}
"#;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct NameEntry {
    pub surface: String,
    pub reading_kata: String,
    pub sub_pos: &'static str,
}

#[derive(Debug, Deserialize)]
struct GraphQlResponse {
    data: Option<GraphQlData>,
}

#[derive(Debug, Deserialize)]
struct GraphQlData {
    #[serde(rename = "Media")]
    media: Option<MediaNode>,
}

#[derive(Debug, Deserialize)]
pub struct MediaNode {
    pub title: MediaTitle,
    pub characters: CharacterConnection,
}

#[derive(Debug, Deserialize)]
pub struct MediaTitle {
    pub romaji: Option<String>,
    pub native: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct CharacterConnection {
    pub edges: Vec<CharacterEdge>,
}

#[derive(Debug, Deserialize)]
pub struct CharacterEdge {
    pub node: CharacterNode,
}

#[derive(Debug, Deserialize)]
pub struct CharacterNode {
    pub name: CharacterName,
}

#[derive(Debug, Deserialize)]
pub struct CharacterName {
    pub native: Option<String>,
    pub first: Option<String>,
    pub last: Option<String>,
    #[serde(default)]
    pub alternative: Vec<String>,
}

struct EntryCollector {
    entries: Vec<NameEntry>,
    seen: HashSet<(String, String)>,
}

impl EntryCollector {
    fn new() -> Self {
        Self {
            entries: Vec::new(),
            seen: HashSet::new(),
        }
    }

    fn push(&mut self, surface: &str, reading_kata: &str, sub_pos: &'static str) {
        let surf = surface.trim();
        let read = reading_kata.trim();
        if !is_pure_japanese_name(surf) || read.is_empty() || is_single_kana(surf) {
            return;
        }
        if self.seen.insert((surf.to_string(), read.to_string())) {
            self.entries.push(NameEntry {
                surface: surf.to_string(),
                reading_kata: read.to_string(),
                sub_pos,
            });
        }
    }

    fn push_aliases(&mut self, aliases: &[String]) {
        for alt in aliases {
            self.push_single_alias(alt.trim());
        }
    }

    fn push_single_alias(&mut self, alt: &str) {
        if let Some((kana, kata)) = try_parse_paren_alias(alt) {
            self.push(&kata, &kata, "名");
            self.push(&kana, &kata, "名");
            return;
        }
        if (2..=8).contains(&alt.chars().count()) && is_all_kana(alt) {
            let kata = hira_to_kata(alt);
            self.push(alt, &kata, "名");
            return;
        }
        if !is_romaji_nickname(alt) {
            return;
        }
        if let Some(kata) = romaji_to_kata(alt) {
            let hira = crate::nlp::kata_to_hira(&kata);
            self.push(&hira, &kata, "名");
        }
    }

    fn push_character(&mut self, name: &CharacterName) {
        let native: String = name
            .native
            .as_deref()
            .unwrap_or("")
            .chars()
            .filter(|c| !c.is_whitespace())
            .collect();
        if !is_pure_japanese_name(&native) {
            return;
        }
        let f_kata = name.first.as_deref().and_then(romaji_to_kata);
        let l_kata = name.last.as_deref().and_then(romaji_to_kata);
        self.push_split_name(&native, l_kata.as_deref(), f_kata.as_deref());
        self.push_aliases(&name.alternative);
    }

    fn push_split_name(&mut self, native: &str, l_kata: Option<&str>, f_kata: Option<&str>) {
        match (l_kata, f_kata) {
            (Some(l), Some(f)) => {
                self.push(native, &format!("{l}{f}"), "一般");
                if let Some((last_jp, first_jp)) = split_native_name(native, l, f) {
                    self.push(&last_jp, l, "姓");
                    self.push(&first_jp, f, "名");
                }
            }
            (None, Some(f)) => self.push(native, f, "名"),
            _ => {}
        }
    }
}

fn is_pure_japanese_name(s: &str) -> bool {
    !s.is_empty()
        && !s.contains('・')
        && !s.ends_with("さん")
        && !s.ends_with("先生")
        && !s.ends_with("の母")
        && !s.ends_with("の父")
        && s.chars().all(|c| {
            matches!(
                c,
                '\u{3040}'..='\u{309F}' | '\u{30A0}'..='\u{30FF}' | '\u{4E00}'..='\u{9FFF}'
            )
        })
}

fn is_single_kana(s: &str) -> bool {
    s.chars().count() == 1 && is_all_kana(s)
}

fn split_native_name(native: &str, l_kata: &str, f_kata: &str) -> Option<(String, String)> {
    let chars: Vec<char> = native.chars().collect();
    if chars.len() == 2 {
        return Some((chars[0].to_string(), chars[1].to_string()));
    }
    if chars.len() == 3 {
        return Some((chars[..2].iter().collect(), chars[2..].iter().collect()));
    }
    if chars.len() == 4 {
        let split_at = if l_kata.chars().count() >= f_kata.chars().count() + 2 {
            3
        } else {
            2
        };
        return Some((
            chars[..split_at].iter().collect(),
            chars[split_at..].iter().collect(),
        ));
    }
    if chars.len() >= 5 {
        let hira_pos = chars
            .iter()
            .enumerate()
            .skip(2)
            .find(|(_, c)| matches!(**c, '\u{3040}'..='\u{309F}'))
            .map(|(i, _)| i)?;
        return Some((
            chars[..hira_pos].iter().collect(),
            chars[hira_pos..].iter().collect(),
        ));
    }
    None
}

fn try_parse_paren_alias(alt: &str) -> Option<(String, String)> {
    let (open, close) = alt.find('(').zip(alt.rfind(')'))?;
    if close <= open + 1 {
        return None;
    }
    let inner = alt[open + 1..close].trim();
    if !is_all_kana(inner) {
        return None;
    }
    Some((inner.to_string(), hira_to_kata(inner)))
}

fn is_romaji_nickname(alt: &str) -> bool {
    let lower = alt.to_ascii_lowercase();
    let has_suffix = lower.ends_with("-chan")
        || lower.ends_with("-nyan")
        || lower.ends_with("-kun")
        || lower.ends_with("cchan")
        || lower.ends_with("tchan");
    has_suffix && !alt.contains(' ') && alt.len() <= 14
}

pub fn extract_name_entries(media: &MediaNode) -> Vec<NameEntry> {
    let mut collector = EntryCollector::new();
    for edge in &media.characters.edges {
        collector.push_character(&edge.node.name);
    }
    collector.entries
}

pub async fn fetch_anime_characters(
    client: &reqwest::Client,
    show_query: &str,
) -> Result<Option<MediaNode>> {
    let body = serde_json::json!({
        "query": ANILIST_QUERY,
        "variables": { "search": show_query }
    });
    let response = client
        .post(ANILIST_ENDPOINT)
        .header("Content-Type", "application/json")
        .header("User-Agent", "kotonoha-anilist/1.0")
        .timeout(std::time::Duration::from_secs(6))
        .json(&body)
        .send()
        .await?
        .error_for_status()?;
    let parsed: GraphQlResponse = response.json().await?;
    Ok(parsed.data.and_then(|d| d.media))
}
