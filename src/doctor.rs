mod services;
mod storage;

use crate::config::{self, AppConfig};
use anyhow::Result;
use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Ok,
    Warning,
    Error,
    Skipped,
}

impl Status {
    pub fn label(self) -> &'static str {
        match self {
            Self::Ok => "OK",
            Self::Warning => "WARN",
            Self::Error => "ERROR",
            Self::Skipped => "SKIP",
        }
    }
}

#[derive(Debug, Serialize)]
pub struct Check {
    pub id: &'static str,
    pub status: Status,
    pub message: &'static str,
    pub fix: Option<&'static str>,
}

#[derive(Debug, Serialize)]
pub struct Report {
    pub version: &'static str,
    pub ready: bool,
    pub checks: Vec<Check>,
}

impl Report {
    fn add(
        &mut self,
        id: &'static str,
        status: Status,
        message: &'static str,
        fix: Option<&'static str>,
    ) {
        self.ready &= status != Status::Error;
        self.checks.push(Check {
            id,
            status,
            message,
            fix,
        });
    }
    fn ok(&mut self, id: &'static str, message: &'static str) {
        self.add(id, Status::Ok, message, None);
    }
    fn skip(&mut self, id: &'static str, message: &'static str) {
        self.add(id, Status::Skipped, message, None);
    }
    fn warn(&mut self, id: &'static str, message: &'static str, fix: &'static str) {
        self.add(id, Status::Warning, message, Some(fix));
    }
    fn error(&mut self, id: &'static str, message: &'static str, fix: &'static str) {
        self.add(id, Status::Error, message, Some(fix));
    }

    pub fn summary(&self) -> String {
        let warnings = self
            .checks
            .iter()
            .filter(|c| c.status == Status::Warning)
            .count();
        let errors = self
            .checks
            .iter()
            .filter(|c| c.status == Status::Error)
            .count();
        let state = if self.ready {
            "Ready for mining"
        } else {
            "Mining blocked"
        };
        let plural = |n| if n == 1 { "" } else { "s" };
        format!(
            "{state} · {errors} error{} · {warnings} warning{}",
            plural(errors),
            plural(warnings)
        )
    }
}

pub async fn inspect() -> Report {
    let mut report = Report {
        version: env!("CARGO_PKG_VERSION"),
        ready: true,
        checks: vec![],
    };
    let cfg = AppConfig::inspect();
    match &cfg {
        Ok(_) if config::default_config_dir().join("config.toml").exists() => {
            report.ok("config", "Configuration loaded")
        }
        Ok(_) => report.skip("config", "First run. Using default settings."),
        Err(_) => report.error(
            "config",
            "Configuration unreadable or invalid",
            "Check access and TOML syntax in kotonoha/config.toml.",
        ),
    }
    services::tools(&mut report);
    storage::inspect(&mut report, cfg.as_ref().ok()).await;
    if let Ok(cfg) = cfg {
        services::ai(&mut report, &cfg.ai);
        services::nadeshiko(&mut report, &cfg.nadeshiko, &cfg.db_path).await;
        services::grammar(&mut report, &cfg.grammar, &cfg.ai);
        services::anki(&mut report, &cfg.anki).await;
    } else {
        report.skip("services", "AI and Anki checks require valid settings.");
    }
    report
}

pub async fn run(args: &[String]) -> Result<i32> {
    const USAGE: &str = "Usage: kotonoha --doctor [--json]  (alias: kotonoha doctor)";
    let json = match args {
        [] => false,
        [flag] if flag == "--json" => true,
        [flag] if matches!(flag.as_str(), "--help" | "-h") => {
            println!("{USAGE}");
            return Ok(0);
        }
        _ => {
            eprintln!("{USAGE}");
            return Ok(2);
        }
    };
    let report = inspect().await;
    if json {
        println!("{}", serde_json::to_string(&report)?);
    } else {
        println!("Kotonoha Doctor  v{}\n", report.version);
        for check in &report.checks {
            println!("  {:<6} {}", check.status.label(), check.message);
            if let Some(fix) = check.fix {
                println!("         {fix}");
            }
        }
        println!("\n{}", report.summary());
    }
    Ok(i32::from(!report.ready))
}
