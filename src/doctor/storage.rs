use super::Report;
use crate::{
    config::{self, AppConfig},
    nlp::JapaneseTokenizer,
};
use anyhow::{ensure, Result};
use rustix::fs::{access, Access};
use sea_orm::sqlx::{self, sqlite::SqliteConnectOptions, ConnectOptions};
use std::{fs::File, io::Read, path::Path};
use sudachi::dic::header::{Header, HeaderVersion};

fn writable_dir(path: &Path) -> bool {
    for parent in path.ancestors() {
        let dir = if parent.as_os_str().is_empty() {
            Path::new(".")
        } else {
            parent
        };
        match dir.try_exists() {
            Ok(true) => {
                return dir.is_dir() && access(dir, Access::WRITE_OK | Access::EXEC_OK).is_ok()
            }
            Err(_) => return false,
            Ok(false) => {}
        }
    }
    false
}

pub(super) async fn inspect(r: &mut Report, cfg: Option<&AppConfig>) {
    sudachi(r);
    let Some(cfg) = cfg else {
        r.skip("database", "Storage paths require valid settings.");
        return;
    };
    if [
        &config::default_config_dir(),
        &config::default_data_dir(),
        &cfg.media_dir,
    ]
    .into_iter()
    .all(|p| writable_dir(p))
    {
        r.ok(
            "storage",
            "Configuration, data and media locations accessible",
        );
    } else {
        r.error(
            "storage",
            "Storage unavailable",
            "Check write and directory permissions for config, data and media paths.",
        );
    }
    check_database(r, &cfg.db_path).await;
}
async fn check_database(r: &mut Report, path: &Path) {
    let parent = path.parent().unwrap_or(Path::new("."));
    if !writable_dir(parent)
        || (path.exists()
            && (!path.is_file() || access(path, Access::WRITE_OK | Access::READ_OK).is_err()))
    {
        r.error(
            "database",
            "Database location inaccessible",
            "Check db_path and permissions for the file and parent directory.",
        );
        return;
    }
    let indexed = if path.exists() {
        match database(path).await {
            Ok(indexed) => {
                r.ok("database", "SQLite integrity check passed");
                indexed
            }
            Err(_) => {
                r.error(
                    "database",
                    "SQLite inspection failed",
                    "Close other writers, check the database path and verify your backup.",
                );
                return;
            }
        }
    } else {
        r.skip("database", "Database will be created on first use.");
        (false, false)
    };
    for (id, present, label) in [
        ("jmdict", indexed.0, "JMdict index"),
        ("pitch", indexed.1, "Pitch accent index"),
    ] {
        if present {
            r.ok(id, label);
        } else {
            r.warn(id, label, "Open an episode online to initialize dictionaries. Check the downloaded files if still missing.");
        }
    }
}

async fn database(path: &Path) -> Result<(bool, bool)> {
    // A read-only SQLite connection can create WAL sidecars. Use immutable
    // mode for checkpointed files and require existing sidecars for live WALs.
    let sidecar = |suffix: &str| {
        let mut name = path.as_os_str().to_owned();
        name.push(suffix);
        std::path::PathBuf::from(name)
    };
    let wal = sidecar("-wal");
    let pending = std::fs::metadata(wal).is_ok_and(|m| m.len() > 0);
    if pending {
        ensure!(sidecar("-shm").exists(), "WAL needs recovery");
    }
    let mut db = SqliteConnectOptions::new()
        .filename(path)
        .read_only(true)
        .immutable(!pending)
        .connect()
        .await?;
    let result: String = sqlx::query_scalar("PRAGMA quick_check(1)")
        .fetch_one(&mut db)
        .await?;
    ensure!(result == "ok", "Database damaged");
    let version: i64 = sqlx::query_scalar("PRAGMA user_version")
        .fetch_one(&mut db)
        .await?;
    if version > 0 {
        sqlx::query("SELECT word,source FROM known_words LIMIT 0")
            .execute(&mut db)
            .await?;
        sqlx::query("SELECT anki_note_id,anki_sync_pending FROM mined_cards LIMIT 0")
            .execute(&mut db)
            .await?;
    }
    let table: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='offline_terms')",
    )
    .fetch_one(&mut db)
    .await?;
    if !table {
        return Ok((false, false));
    }
    let found = sqlx::query_as(
        "SELECT EXISTS(SELECT 1 FROM offline_terms),
                EXISTS(SELECT 1 FROM offline_terms WHERE pitch_accent <> '')",
    )
    .fetch_one(&mut db)
    .await?;
    Ok(found)
}

fn sudachi(r: &mut Report) {
    let dir = config::default_data_dir().join("sudachi");
    let path = dir.join("system.dic");
    let path = if path.exists() {
        path
    } else {
        config::default_config_dir().join("system.dic")
    };
    if !path.exists() {
        r.warn(
            "sudachi",
            "Sudachi dictionary pending",
            "Open an episode online to download the dictionary.",
        );
        return;
    }
    let mut bytes = [0; Header::STORAGE_SIZE];
    let valid = File::open(&path)
        .and_then(|mut f| f.read_exact(&mut bytes))
        .is_ok()
        && Header::parse(&bytes).is_ok_and(|h| matches!(h.version, HeaderVersion::SystemDict(_)));
    let defs = ["char.def", "rewrite.def", "unk.def"]
        .iter()
        .all(|f| dir.join(f).is_file());
    if !valid || (defs && JapaneseTokenizer::open_dictionary(&dir, &path, None).is_err()) {
        r.error(
            "sudachi",
            "Sudachi dictionary unreadable",
            "Verify or replace system.dic and its definition files.",
        );
    } else if !defs {
        r.warn(
            "sudachi",
            "Sudachi definitions pending",
            "Start mining once to install bundled definitions.",
        );
    } else {
        r.ok("sudachi", "Sudachi dictionary loaded");
    }
}
