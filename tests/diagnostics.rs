use anyhow::Result;
use serde_json::Value;
use std::{fs, path::Path, process::Command};

fn app(home: &Path) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_kotonoha"));
    cmd.env_clear()
        .env("HOME", home)
        .env("PATH", home.join("bin"))
        .env("KOTONOHA_NO_UPDATE_CHECK", "1");
    cmd
}

fn prepare(home: &Path) -> Result<()> {
    fs::create_dir_all(home.join("bin"))?;
    std::os::unix::fs::symlink("/bin/true", home.join("bin/ffmpeg"))?;
    Ok(())
}

fn config(home: &Path, extra: &str) -> Result<()> {
    let dir = home.join(".config/kotonoha");
    fs::create_dir_all(&dir)?;
    fs::write(
        dir.join("config.toml"),
        format!("media_dir='~/media'\ndb_path='~/database'\n{extra}"),
    )?;
    Ok(())
}

fn doctor(home: &Path, code: i32) -> Result<Value> {
    let output = app(home).args(["--doctor", "--json"]).output()?;
    assert_eq!(output.status.code(), Some(code), "{output:?}");
    assert!(output.stderr.is_empty());
    let report: Value = serde_json::from_slice(&output.stdout)?;
    assert_eq!(report["ready"], code == 0);
    assert!(!report.to_string().contains("hidden-secret"));
    for item in report["checks"].as_array().unwrap() {
        if matches!(item["status"].as_str(), Some("warning" | "error")) {
            assert!(item["fix"].is_string());
        }
    }
    Ok(report)
}

fn status(report: &Value, id: &str) -> Value {
    report["checks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == id)
        .unwrap()["status"]
        .clone()
}

#[test]
fn fresh_profile_stays_empty_and_bad_arguments_exit_two() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let home = temp.path();
    let result = doctor(home, 1)?;
    assert_eq!(status(&result, "ffmpeg"), "error");
    assert_eq!(fs::read_dir(home)?.count(), 0);
    let invalid = app(home).args(["doctor", "--repair"]).output()?;
    assert_eq!(invalid.status.code(), Some(2));
    assert!(invalid.stdout.is_empty());
    prepare(home)?;
    let report = doctor(home, 0)?;
    assert_eq!(status(&report, "sudachi"), "warning");
    assert!(!home.join(".config").exists() && !home.join(".local").exists());
    Ok(())
}

#[test]
fn configuration_and_storage_failures_do_not_trigger_repairs() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let home = temp.path();
    prepare(home)?;
    config(home, "invalid = hidden-secret")?;
    assert_eq!(status(&doctor(home, 1)?, "config"), "error");
    config(
        home,
        "[ai]\nenable_ai=false\ngemini_api_key='hidden-secret'\n[anki]\nenable_sync=false",
    )?;
    let result = doctor(home, 0)?;
    assert_eq!(status(&result, "ai"), "skipped");
    assert_eq!(status(&result, "anki"), "skipped");
    fs::write(home.join("database"), "broken database")?;
    assert_eq!(status(&doctor(home, 1)?, "database"), "error");
    assert_eq!(
        fs::read_to_string(home.join("database"))?,
        "broken database"
    );
    assert!(!home.join("database-wal").exists());
    assert!(!home.join("database-shm").exists());
    Ok(())
}

#[test]
fn empty_queue_skips_downloads_and_recognizes_installed_script() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let result = app(temp.path()).arg("--queue").output()?;
    assert!(result.status.success());
    let text = String::from_utf8(result.stdout)?;
    assert!(text.contains("Queue is empty") && text.contains("Shift+Q"));
    assert!(!text.contains("Downloading"));
    assert!(!temp.path().join(".local/share/kotonoha/dicts").exists());
    Ok(())
}

async fn mock_anki(listener: tokio::net::TcpListener, fields: Value) -> Result<()> {
    use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
    for (action, result) in [
        ("version", serde_json::json!(6)),
        ("modelFieldNames", fields),
    ] {
        let (mut connection, _) = listener.accept().await?;
        let mut reader = BufReader::new(&mut connection);
        let mut len = 0;
        loop {
            let mut line = String::new();
            if reader.read_line(&mut line).await? == 0 || line == "\r\n" {
                break;
            }
            if let Some(n) = line.to_lowercase().strip_prefix("content-length:") {
                len = n.trim().parse()?;
            }
        }
        let mut body = vec![0; len];
        reader.read_exact(&mut body).await?;
        let request: Value = serde_json::from_slice(&body)?;
        assert_eq!(request["action"], action);
        let reply = serde_json::json!({"result":result,"error":null}).to_string();
        let response = format!(
            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{reply}",
            reply.len()
        );
        connection.write_all(response.as_bytes()).await?;
    }
    Ok(())
}

#[tokio::test]
async fn anki_compatibility_only_uses_read_requests() -> Result<()> {
    let valid = serde_json::json!([
        "SentKanji",
        "SentFurigana",
        "SentEng",
        "SentAudio",
        "VocabKanji",
        "VocabFurigana",
        "VocabPitchPattern",
        "VocabPitchNum",
        "VocabDef",
        "VocabAudio",
        "Image",
        "Notes",
        "MakeProductionCard",
        "Focus"
    ]);
    for (fields, expected) in [(valid, "ok"), (serde_json::json!(["SentKanji"]), "warning")] {
        let temp = tempfile::tempdir()?;
        let home = temp.path();
        prepare(home)?;
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
        let url = listener.local_addr()?;
        config(home, &format!("[anki]\nconnect_url='http://{url}'"))?;
        let server = tokio::spawn(mock_anki(listener, fields));
        let path = home.to_owned();
        let report = tokio::task::spawn_blocking(move || doctor(&path, 0)).await??;
        assert_eq!(status(&report, "anki"), "ok");
        assert_eq!(status(&report, "anki_model"), expected);
        server.await??;
        let offline = doctor(home, 0)?;
        assert_eq!(status(&offline, "anki"), "warning");
    }
    Ok(())
}
