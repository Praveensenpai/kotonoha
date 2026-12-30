use super::installer::{extract_release_archive, install_binary_atomically};
use super::*;
use flate2::write::GzEncoder;
use flate2::Compression;
use std::os::unix::fs::PermissionsExt;
use tar::Builder;

#[test]
fn parse_semver_handles_prefixes_and_suffixes() {
    assert_eq!(
        parse_semver("v0.0.97").expect("valid v-prefixed semver"),
        SemVer {
            major: 0,
            minor: 0,
            patch: 97
        }
    );
    assert_eq!(
        parse_semver("1.2.3-rc.1+build42").expect("valid prerelease semver"),
        SemVer {
            major: 1,
            minor: 2,
            patch: 3
        }
    );
    assert!(parse_semver("0.0").is_err());
    assert!(parse_semver("invalid").is_err());
}

#[test]
fn is_outdated_compares_versions_accurately() {
    assert!(is_outdated("0.0.97", "v0.0.98").expect("compare patch"));
    assert!(is_outdated("0.9.9", "v1.0.0").expect("compare major"));
    assert!(!is_outdated("0.0.97", "v0.0.97").expect("equal versions"));
    assert!(!is_outdated("0.0.98", "v0.0.97").expect("newer local build"));
}

#[test]
fn parse_update_args_validates_flags() {
    let opts = parse_update_args(&[
        "--check".to_string(),
        "--json".to_string(),
        "--force".to_string(),
    ])
    .expect("valid flags");
    assert_eq!(
        opts,
        UpdateOptions {
            check_only: true,
            force: true,
            json: true,
            show_help: false,
        }
    );
    assert!(
        parse_update_args(&["--dry-run".to_string()])
            .expect("dry-run")
            .check_only
    );
    assert!(parse_update_args(&["--bogus".to_string()]).is_err());
}

#[test]
fn select_release_asset_finds_linux_tarball() {
    let release = GitHubRelease {
        tag_name: "v0.0.98".to_string(),
        name: Some("kotonoha v0.0.98".to_string()),
        html_url: None,
        assets: vec![
            GitHubAsset {
                name: "checksums.txt".to_string(),
                browser_download_url: "https://example.com/checksums.txt".to_string(),
                size: 128,
            },
            GitHubAsset {
                name: TARGET_ASSET_NAME.to_string(),
                browser_download_url: "https://example.com/kotonoha.tar.gz".to_string(),
                size: 5_000_000,
            },
        ],
    };

    let asset = select_release_asset(&release).expect("find tarball asset");
    assert_eq!(
        asset.browser_download_url,
        "https://example.com/kotonoha.tar.gz"
    );
}

#[test]
fn extract_and_install_binary_atomically_works() {
    let mut gz = GzEncoder::new(Vec::new(), Compression::default());
    {
        let mut builder = Builder::new(&mut gz);

        let bin_data = b"#!/bin/sh\necho kotonoha-new\n";
        let mut header = tar::Header::new_gnu();
        header.set_size(bin_data.len() as u64);
        header.set_mode(0o755);
        header.set_cksum();
        builder
            .append_data(&mut header, "./kotonoha", &bin_data[..])
            .expect("append bin");

        let comp_data = b"# bash completion\n";
        let mut comp_header = tar::Header::new_gnu();
        comp_header.set_size(comp_data.len() as u64);
        comp_header.set_mode(0o644);
        comp_header.set_cksum();
        builder
            .append_data(
                &mut comp_header,
                "./completions/kotonoha.bash",
                &comp_data[..],
            )
            .expect("append completion");

        builder.finish().expect("finish tarball");
    }
    let archive_bytes = gz.finish().expect("finish gzip");

    let extracted = extract_release_archive(&archive_bytes).expect("extract archive");
    assert_eq!(extracted.binary, b"#!/bin/sh\necho kotonoha-new\n");
    assert_eq!(
        extracted.bash_completion.as_deref(),
        Some(&b"# bash completion\n"[..])
    );

    let temp_dir =
        std::env::temp_dir().join(format!("kotonoha_update_test_{}", std::process::id()));
    std::fs::create_dir_all(&temp_dir).expect("create temp dir");
    let target = temp_dir.join("kotonoha");
    std::fs::write(&target, b"old-binary").expect("write old binary");

    install_binary_atomically(&target, &extracted.binary).expect("atomic install");
    assert_eq!(
        std::fs::read(&target).expect("read replaced binary"),
        extracted.binary
    );
    let mode = std::fs::metadata(&target)
        .expect("read metadata")
        .permissions()
        .mode();
    assert_eq!(mode & 0o111, 0o111);

    let _ = std::fs::remove_dir_all(&temp_dir);
}

#[test]
fn auto_check_respects_24_hour_throttle_and_skip_flags() {
    use super::auto_check::{
        is_check_due, save_check_cache, should_skip_auto_update_check, UPDATE_CHECK_INTERVAL_SECS,
    };

    assert!(should_skip_auto_update_check(Some("update")));
    assert!(should_skip_auto_update_check(Some("--version")));
    assert!(should_skip_auto_update_check(Some("--help")));
    assert!(should_skip_auto_update_check(Some("--completions")));
    assert!(!should_skip_auto_update_check(None));
    assert!(!should_skip_auto_update_check(Some("--sync")));
    assert!(!should_skip_auto_update_check(Some("episode.mkv")));

    let temp_dir =
        std::env::temp_dir().join(format!("kotonoha_autocheck_test_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&temp_dir);
    let cache_path = temp_dir.join("update_check.json");

    let base_time = 1_797_000_000;
    assert!(is_check_due(&cache_path, base_time));

    save_check_cache(&cache_path, base_time, "0.0.99");
    assert!(!is_check_due(&cache_path, base_time));
    assert!(!is_check_due(&cache_path, base_time + 3600));
    assert!(!is_check_due(
        &cache_path,
        base_time + UPDATE_CHECK_INTERVAL_SECS - 1
    ));
    assert!(is_check_due(
        &cache_path,
        base_time + UPDATE_CHECK_INTERVAL_SECS
    ));

    let _ = std::fs::remove_dir_all(&temp_dir);
}

#[test]
fn patch_desktop_exec_strips_deleted_suffix() {
    use super::installer::patch_desktop_exec;
    use std::path::Path;

    let template = b"[Desktop Entry]\nExec=kotonoha %F\nTerminal=false\n";
    let normal = patch_desktop_exec(template, Path::new("/home/user/.local/bin/kotonoha"));
    assert!(normal.contains("Exec=\"/home/user/.local/bin/kotonoha\" %F"));

    let deleted = patch_desktop_exec(
        template,
        Path::new("/home/user/.local/bin/kotonoha (deleted)"),
    );
    assert!(deleted.contains("Exec=\"/home/user/.local/bin/kotonoha\" %F"));
    assert!(!deleted.contains("(deleted)"));
}
