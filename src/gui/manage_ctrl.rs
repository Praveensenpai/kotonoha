use std::path::Path;
use std::sync::Arc;

use slint::{ComponentHandle, ModelRc, VecModel};

use crate::bundle::{
    create_bundle, delete_bundle_archive, delete_source_media_files, format_size,
    get_bundled_items_with_existing_sources, read_bundle_manifest, CreateBundleOptions,
};
use crate::commands;
use crate::db::Database;
use crate::format::format_timestamp;
use crate::gui::progress::push_bundle_status;
use crate::gui::state::{pick_media_dialog, SharedState};
use crate::reports;
use crate::ui_types::{BundleRow, MainWindow, ReportRow};

pub fn refresh_bundles(ui: &MainWindow, state: &SharedState) {
    let weak = ui.as_weak();
    let st = Arc::clone(state);
    let (rt, cfg) = {
        let Ok(g) = state.lock() else {
            return;
        };
        (g.runtime.clone(), g.cfg.clone())
    };
    rt.spawn(async move {
        let records = match Database::open(&cfg.db_path).await {
            Ok(db) => {
                let r = db.get_all_bundled_media().await.unwrap_or_default();
                let _ = db.close().await;
                r
            }
            Err(_) => Vec::new(),
        };
        let rows: Vec<BundleRow> = records.iter().map(bundle_to_row).collect();
        if let Ok(mut g) = st.lock() {
            g.bundles = records;
        }
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(win) = weak.upgrade() {
                win.set_bundle_count(rows.len() as i32);
                win.set_bundle_rows(ModelRc::new(VecModel::from(rows)));
            }
        });
    });
}

fn bundle_to_row(r: &crate::db::entities::bundled_media::Model) -> BundleRow {
    let p = Path::new(&r.bundle_path);
    let name = p
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(&r.bundle_path);
    let missing = !p.exists();
    let size_label = if missing {
        "MISSING".to_string()
    } else {
        std::fs::metadata(p)
            .map(|m| format_size(m.len()))
            .unwrap_or_else(|_| "?".to_string())
    };
    let dir = p.parent().unwrap_or_else(|| Path::new("."));
    let has_source = Path::new(&r.source_video).exists() || dir.join(&r.source_video).exists();
    let detail = read_bundle_manifest(p)
        .map(|m| format!("{} lines · {}", m.sentence_count, r.created_at))
        .unwrap_or_else(|_| r.created_at.clone());
    BundleRow {
        name: name.into(),
        size_label: size_label.into(),
        detail: detail.into(),
        missing,
        has_source,
    }
}

pub fn create_bundle_dialog(ui: &MainWindow, state: &SharedState) {
    let files = pick_media_dialog();
    if files.is_empty() {
        return;
    }
    let weak = ui.as_weak();
    let st = Arc::clone(state);
    let (rt, cfg) = {
        let Ok(g) = state.lock() else {
            return;
        };
        (g.runtime.clone(), g.cfg.clone())
    };
    let total = files.len();
    ui.set_bundle_busy(true);
    ui.set_bundle_status(format!("0/{total} · Preparing .koto bundle(s)...").into());
    rt.spawn(async move {
        let msg = run_bundle_creation(&files, &cfg, &weak).await;
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(win) = weak.upgrade() {
                win.set_bundle_busy(false);
                win.set_bundle_status(msg.into());
                refresh_bundles(&win, &st);
            }
        });
    });
}

async fn run_bundle_creation(
    files: &[std::path::PathBuf],
    cfg: &crate::config::AppConfig,
    weak: &slint::Weak<MainWindow>,
) -> String {
    let db = Database::open(&cfg.db_path).await.ok();
    let total = files.len();
    let (mut created, mut skipped, mut failed) = (0usize, 0usize, 0usize);
    let mut first_issue: Option<String> = None;
    for (idx, f) in files.iter().enumerate() {
        let name = f.file_name().and_then(|n| n.to_str()).unwrap_or("file");
        push_bundle_status(weak, format!("{}/{total} · {name}", idx + 1));
        let (sub, vid) = match commands::find_paired_media_for_bundling(f) {
            Ok(pair) => pair,
            Err(e) => {
                skipped += 1;
                first_issue.get_or_insert_with(|| format!("{name}: {e}"));
                continue;
            }
        };
        let opts = CreateBundleOptions {
            output_path: None,
            force: false,
            db: db.as_ref(),
            storage_strategy: cfg.bundle_storage,
            bundles_dir: &cfg.bundles_dir,
        };
        match create_bundle(&vid, &sub, opts).await {
            Ok(_) => created += 1,
            Err(e) => {
                failed += 1;
                first_issue.get_or_insert_with(|| format!("{name}: {e}"));
            }
        }
    }
    if let Some(db) = db {
        let _ = db.close().await;
    }
    let mut summary = format!("Created {created} bundle(s)");
    if skipped > 0 {
        summary.push_str(&format!(", skipped {skipped}"));
    }
    if failed > 0 {
        summary.push_str(&format!(", failed {failed}"));
    }
    if let Some(detail) = first_issue {
        summary.push_str(&format!(" ({detail})"));
    } else {
        summary.push('.');
    }
    summary
}

pub fn clean_bundle_source(ui: &MainWindow, state: &SharedState, idx: i32) {
    if idx < 0 {
        return;
    }
    let weak = ui.as_weak();
    let st = Arc::clone(state);
    let target_path = state
        .lock()
        .ok()
        .and_then(|g| g.bundles.get(idx as usize).map(|b| b.bundle_path.clone()));
    let (rt, cfg) = {
        let Ok(g) = state.lock() else {
            return;
        };
        (g.runtime.clone(), g.cfg.clone())
    };
    ui.set_bundle_busy(true);
    ui.set_bundle_status("Cleaning source media file(s)...".into());
    rt.spawn(async move {
        let mut msg = "Source file not found.".to_string();
        if let (Some(target), Ok(db)) = (target_path, Database::open(&cfg.db_path).await) {
            if let Ok(items) = get_bundled_items_with_existing_sources(&db).await {
                if let Some(item) = items
                    .into_iter()
                    .find(|it| it.bundle_path == Path::new(&target))
                {
                    match delete_source_media_files(&[item]) {
                        Ok(freed) => {
                            msg = format!("Moved source to trash (freed {}).", format_size(freed))
                        }
                        Err(e) => msg = format!("Failed to clean source: {e}"),
                    }
                }
            }
            let _ = db.close().await;
        }
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(win) = weak.upgrade() {
                win.set_bundle_busy(false);
                win.set_bundle_status(msg.into());
                refresh_bundles(&win, &st);
            }
        });
    });
}

pub fn delete_bundle(ui: &MainWindow, state: &SharedState, idx: i32) {
    if idx < 0 {
        return;
    }
    let Some(path) = state
        .lock()
        .ok()
        .and_then(|g| g.bundles.get(idx as usize).map(|b| b.bundle_path.clone()))
    else {
        return;
    };
    let weak = ui.as_weak();
    let st = Arc::clone(state);
    let (rt, cfg) = {
        let Ok(g) = state.lock() else {
            return;
        };
        (g.runtime.clone(), g.cfg.clone())
    };
    ui.set_bundle_busy(true);
    ui.set_bundle_status("Moving bundle to trash...".into());
    rt.spawn(async move {
        let msg = match Database::open(&cfg.db_path).await {
            Ok(db) => {
                let res = delete_bundle_archive(Path::new(&path), Some(&db)).await;
                let _ = db.close().await;
                match res {
                    Ok(_) => "Moved bundle to trash.".to_string(),
                    Err(e) => format!("Delete failed: {e}"),
                }
            }
            Err(e) => format!("Database error: {e}"),
        };
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(win) = weak.upgrade() {
                win.set_bundle_busy(false);
                win.set_bundle_status(msg.into());
                refresh_bundles(&win, &st);
            }
        });
    });
}

pub fn prune_bundles(ui: &MainWindow, state: &SharedState) {
    let weak = ui.as_weak();
    let st = Arc::clone(state);
    let (rt, cfg) = {
        let Ok(g) = state.lock() else {
            return;
        };
        (g.runtime.clone(), g.cfg.clone())
    };
    ui.set_bundle_busy(true);
    ui.set_bundle_status("Pruning missing bundle records...".into());
    rt.spawn(async move {
        let count = match Database::open(&cfg.db_path).await {
            Ok(db) => {
                let c = db.prune_missing_bundles().await.unwrap_or(0);
                let _ = db.close().await;
                c
            }
            Err(_) => 0,
        };
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(win) = weak.upgrade() {
                win.set_bundle_busy(false);
                win.set_bundle_status(format!("Pruned {count} missing record(s).").into());
                refresh_bundles(&win, &st);
            }
        });
    });
}

pub fn refresh_reports(ui: &MainWindow, state: &SharedState) {
    let entries = reports::read_reports(&reports::reports_file_path()).unwrap_or_default();
    if let Ok(mut g) = state.lock() {
        g.reports = entries;
        g.report_selected = 0;
    }
    filter_reports(ui, state, ui.get_report_query().to_string());
}

fn build_report_rows(g: &crate::gui::state::GuiState) -> Vec<ReportRow> {
    g.filtered_reports
        .iter()
        .enumerate()
        .filter_map(|(vis_i, &raw_i)| {
            let e = g.reports.get(raw_i)?;
            let src = e
                .series_title
                .clone()
                .unwrap_or_else(|| "Local".to_string());
            Some(ReportRow {
                word: e.target_word.clone().into(),
                reading: e.target_reading.clone().into(),
                timestamp: format_timestamp(e.start_ms).into(),
                sentence: e.sentence.clone().into(),
                source: src.into(),
                detail: e.dict_definition.clone().into(),
                selected: vis_i == g.report_selected,
            })
        })
        .collect()
}

pub fn filter_reports(ui: &MainWindow, state: &SharedState, query: String) {
    let q = query.trim().to_lowercase();
    let Ok(mut g) = state.lock() else {
        return;
    };
    g.filtered_reports = g
        .reports
        .iter()
        .enumerate()
        .rev()
        .filter_map(|(i, e)| {
            let hit = q.is_empty()
                || e.target_word.to_lowercase().contains(&q)
                || e.sentence.to_lowercase().contains(&q)
                || e.dict_definition.to_lowercase().contains(&q);
            hit.then_some(i)
        })
        .collect();
    g.report_selected = g
        .report_selected
        .min(g.filtered_reports.len().saturating_sub(1));
    let rows = build_report_rows(&g);
    ui.set_reports_count(g.reports.len() as i32);
    ui.set_report_rows(ModelRc::new(VecModel::from(rows)));
    apply_active_report(ui, &g);
}

fn apply_active_report(ui: &MainWindow, g: &crate::gui::state::GuiState) {
    let Some(e) = g
        .filtered_reports
        .get(g.report_selected)
        .and_then(|&i| g.reports.get(i))
    else {
        ui.set_report_active_word(String::new().into());
        ui.set_report_active_detail(String::new().into());
        return;
    };
    let review_line = e
        .review
        .as_ref()
        .map_or_else(|| "Sudachi only".to_string(), |r| r.summary());
    ui.set_report_active_word(format!("{}  {}", e.target_word, e.target_reading).into());
    ui.set_report_active_detail(
        format!(
            "{}\n\n{}\n\nDefinition:\n{}\n\nReview: {review_line}",
            e.video_path.display(),
            e.sentence,
            e.dict_definition
        )
        .into(),
    );
}

pub fn select_report(ui: &MainWindow, state: &SharedState, idx: i32) {
    if idx < 0 {
        return;
    }
    if let Ok(mut g) = state.lock() {
        g.report_selected = idx as usize;
    }
    filter_reports(ui, state, ui.get_report_query().to_string());
}

pub fn delete_selected_report(ui: &MainWindow, state: &SharedState) {
    let target = state.lock().ok().and_then(|g| {
        let &raw = g.filtered_reports.get(g.report_selected)?;
        g.reports.get(raw).cloned()
    });
    if let Some(entry) = target {
        let _ = reports::delete_report(&reports::reports_file_path(), &entry);
        ui.set_report_status("Report deleted.".into());
        refresh_reports(ui, state);
    }
}

pub fn clear_all_reports(ui: &MainWindow, state: &SharedState) {
    let count = reports::clear_reports(&reports::reports_file_path()).unwrap_or(0);
    ui.set_report_status(format!("Cleared {count} report(s).").into());
    refresh_reports(ui, state);
}
