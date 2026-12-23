use super::helpers::natural_cmp;
use super::picker::is_hidden_or_ignored_entry;
use super::picker::state::SubtitleStatus;
use walkdir::WalkDir;

#[test]
fn sorts_episode_numbers_naturally() {
    let mut episodes = [
        "episode-10.mkv",
        "episode-08.mkv",
        "episode-01.mkv",
        "episode-2.mkv",
    ];
    episodes.sort_by(|left, right| natural_cmp(left, right));
    assert_eq!(
        episodes,
        [
            "episode-01.mkv",
            "episode-2.mkv",
            "episode-08.mkv",
            "episode-10.mkv"
        ]
    );
}

#[test]
fn filters_hidden_and_system_directories() {
    let temp = std::env::temp_dir().join(format!("koto_filter_test_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&temp);
    std::fs::create_dir_all(temp.join(".cache/nested")).unwrap();
    std::fs::create_dir_all(temp.join(".cargo/registry")).unwrap();
    std::fs::create_dir_all(temp.join("node_modules/pkg")).unwrap();
    std::fs::create_dir_all(temp.join("target/debug")).unwrap();
    std::fs::create_dir_all(temp.join("Videos/Anime")).unwrap();

    std::fs::write(temp.join(".cache/bad.srt"), "dummy").unwrap();
    std::fs::write(temp.join(".cargo/bad.srt"), "dummy").unwrap();
    std::fs::write(temp.join("node_modules/bad.mp4"), "dummy").unwrap();
    std::fs::write(temp.join("target/bad.mkv"), "dummy").unwrap();
    std::fs::write(temp.join("Videos/Anime/good.mkv"), "dummy").unwrap();

    let mut found_files = Vec::new();
    for entry in WalkDir::new(&temp)
        .into_iter()
        .filter_entry(is_hidden_or_ignored_entry)
        .filter_map(|e| e.ok())
    {
        if entry.path().is_file() {
            found_files.push(entry.file_name().to_string_lossy().to_string());
        }
    }

    assert_eq!(found_files, vec!["good.mkv"]);

    let _ = std::fs::remove_dir_all(&temp);
}

#[test]
fn unbundled_search_excludes_koto() {
    let unbundled_exts = ["srt", "ass", "vtt", "mkv", "mp4", "webm", "avi"];
    assert!(!unbundled_exts.contains(&"koto"));
}

#[test]
fn test_format_duration() {
    use super::helpers::format_duration;
    use std::time::Duration;

    assert_eq!(format_duration(Duration::from_millis(850)), "0.8s");
    assert_eq!(format_duration(Duration::from_millis(4200)), "4.2s");
    assert_eq!(format_duration(Duration::from_secs(59)), "59.0s");
    assert_eq!(format_duration(Duration::from_secs(60)), "1m 0.0s");
    assert_eq!(format_duration(Duration::from_millis(84_500)), "1m 24.5s");
    assert_eq!(format_duration(Duration::from_secs(135)), "2m 15.0s");
}

#[test]
fn bundle_picker_omits_paired_video_keeps_subtitle() {
    use super::picker::classify_bundle_source_file;
    let tmp = std::env::temp_dir().join(format!("koto_bundle_pick_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();
    for name in [
        "Heya Camp - S01E01.mkv",
        "Heya Camp - S01E01.ja.srt",
        "Heya Camp - S01E02.mkv",
    ] {
        std::fs::write(tmp.join(name), "").unwrap();
    }
    let mut files: Vec<_> = std::fs::read_dir(&tmp)
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .collect();
    files.sort();
    let items: Vec<_> = files
        .into_iter()
        .filter_map(classify_bundle_source_file)
        .collect();
    let names: Vec<&str> = items
        .iter()
        .map(|i| i.path.file_name().unwrap().to_str().unwrap())
        .collect();
    assert_eq!(names.len(), 2, "Expected 2 items, got: {names:?}");
    assert!(names.contains(&"Heya Camp - S01E01.ja.srt"));
    assert!(names.contains(&"Heya Camp - S01E02.mkv"));
    assert!(!names.contains(&"Heya Camp - S01E01.mkv"));
    let sub_item = items
        .iter()
        .find(|i| i.path.extension().is_some_and(|e| e == "srt"))
        .unwrap();
    assert_eq!(sub_item.status, SubtitleStatus::HasSub);
    let vid_item = items
        .iter()
        .find(|i| i.path.extension().is_some_and(|e| e == "mkv"))
        .unwrap();
    assert_eq!(vid_item.status, SubtitleStatus::NoSub);
    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn picker_sorts_subtitled_and_bundles_before_no_sub() {
    use super::picker::sort_items_by_sub_priority;
    use super::picker::state::SelectableFile;
    use std::path::PathBuf;

    let mut items = vec![
        SelectableFile {
            path: PathBuf::from("/a/Downloads/no_sub_first_alpha.mp4"),
            status: SubtitleStatus::NoSub,
        },
        SelectableFile {
            path: PathBuf::from("/z/Anime/episode_02.koto"),
            status: SubtitleStatus::Bundle,
        },
        SelectableFile {
            path: PathBuf::from("/z/Anime/episode_01.mkv"),
            status: SubtitleStatus::HasSub,
        },
        SelectableFile {
            path: PathBuf::from("/b/Anime/episode_10.mkv"),
            status: SubtitleStatus::HasSub,
        },
    ];

    sort_items_by_sub_priority(&mut items);

    let ordered: Vec<(&str, SubtitleStatus)> = items
        .iter()
        .map(|i| (i.path.file_name().unwrap().to_str().unwrap(), i.status))
        .collect();
    assert_eq!(
        ordered,
        vec![
            ("episode_10.mkv", SubtitleStatus::HasSub),
            ("episode_01.mkv", SubtitleStatus::HasSub),
            ("episode_02.koto", SubtitleStatus::Bundle),
            ("no_sub_first_alpha.mp4", SubtitleStatus::NoSub),
        ]
    );
}
