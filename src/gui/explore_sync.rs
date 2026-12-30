use slint::{ModelRc, SharedString, VecModel};

use crate::format::format_timestamp;
use crate::gui::state::SharedState;
use crate::ui_types::{ExploreRow, MainWindow};

pub fn sync_ui(ui: &MainWindow, state: &SharedState) {
    let Ok(g) = state.lock() else {
        return;
    };
    let Some(exp) = g.explore.as_ref() else {
        return;
    };
    let (i0, i1, i2, i3) = count_tiers(&exp.sentences);
    let rows = build_rows(exp);
    ui.set_exp_filter(exp.filter);
    ui.set_exp_sort_timeline(exp.sort_timeline);
    ui.set_exp_selected(exp.selected_row as i32);
    ui.set_exp_queued(exp.queued_cards.len() as i32);
    ui.set_exp_stats(
        format!(
            "{} total · i+0 {i0} · i+1 {i1} · i+2 {i2} · i+3+ {i3}",
            exp.sentences.len()
        )
        .into(),
    );
    ui.set_exp_rows(ModelRc::new(VecModel::from(rows)));
    apply_active_line(ui, exp);
}

fn count_tiers(lines: &[crate::gui::explore_item::ExploreLine]) -> (usize, usize, usize, usize) {
    let (mut i0, mut i1, mut i2, mut i3) = (0, 0, 0, 0);
    for l in lines {
        match l.unknown_count {
            0 => i0 += 1,
            1 => i1 += 1,
            2 => i2 += 1,
            _ => i3 += 1,
        }
    }
    (i0, i1, i2, i3)
}

fn build_rows(exp: &crate::gui::state::ExploreState) -> Vec<ExploreRow> {
    exp.visible_indices
        .iter()
        .enumerate()
        .filter_map(|(vis_i, &line_i)| {
            let line = exp.sentences.get(line_i)?;
            let u_label = line
                .unknowns
                .iter()
                .map(|u| u.dictionary_form.as_str())
                .collect::<Vec<_>>()
                .join(", ");
            let queued = line.unknowns.iter().any(|u| {
                exp.queued_cards
                    .contains_key(&(line.uid, u.dictionary_form.clone()))
            });
            Some(ExploreRow {
                tier_label: line.tier_label().into(),
                tier_rank: line.tier_rank(),
                timestamp: format_timestamp(line.sentence.start_ms).into(),
                text: line.sentence.text.clone().into(),
                unknowns_label: u_label.into(),
                selected: vis_i == exp.selected_row,
                queued,
            })
        })
        .collect()
}

fn apply_active_line(ui: &MainWindow, exp: &crate::gui::state::ExploreState) {
    let Some(line) = exp
        .visible_indices
        .get(exp.selected_row)
        .and_then(|&i| exp.sentences.get(i))
    else {
        ui.set_exp_word("".into());
        ui.set_exp_sentence("".into());
        ui.set_exp_reading("".into());
        ui.set_exp_unknowns(ModelRc::default());
        ui.set_exp_dict("Try another search or difficulty.".into());
        return;
    };
    ui.set_exp_sentence(line.sentence.text.clone().into());
    let chips: Vec<SharedString> = line
        .unknowns
        .iter()
        .map(|u| u.dictionary_form.clone().into())
        .collect();
    ui.set_exp_unknowns(ModelRc::new(VecModel::from(chips)));
    ui.set_exp_unknown_idx(line.selected_unknown as i32);
    let Some(u) = line.unknowns.get(line.selected_unknown) else {
        ui.set_exp_word(String::new().into());
        ui.set_exp_reading(String::new().into());
        ui.set_exp_dict("Every word on this line is known.".into());
        return;
    };
    ui.set_exp_word(u.dictionary_form.clone().into());
    ui.set_exp_reading(u.reading.clone().into());
    ui.set_exp_dict(
        exp.dict_cache
            .get(&u.dictionary_form)
            .map(String::as_str)
            .unwrap_or("Loading definition...")
            .into(),
    );
}
