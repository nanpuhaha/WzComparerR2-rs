//! 일괄 내보내기 탭 — 문서(또는 폴더)의 툴팁 카드를 PNG로 모은다(EXP-04/EXP-05).
//!
//! 워커는 `AppState::start_batch`가 띄우고, 이 탭은 진행률·취소·오류만 보여 준다.
//! 모든 버튼은 글자를 갖고 있다(AccessKit 이름 = 글자).

use egui::{Color32, Ui};

use crate::batch::BatchFilter;
use crate::state::AppState;

/// 일괄 내보내기 탭 내용.
pub fn show(ui: &mut Ui, state: &mut AppState) {
    ui.heading("일괄 내보내기");
    ui.add_space(2.0);
    ui.label("지금 연 문서의 카드(장비·아이템·스킬·몹·NPC)를 PNG로 저장한다. UI는 멈추지 않는다.");
    // 카드는 시스템 한글 폰트로 글자를 그린다 — 없으면 PNG가 네모가 되므로 미리 알린다.
    state.charsim.ensure_font();
    if let Some(error) = state.charsim.font_error.clone() {
        ui.colored_label(
            Color32::from_rgb(220, 160, 60),
            format!("한글 폰트를 읽지 못했다 — PNG 글자가 네모가 된다: {error}"),
        );
    }

    let running = state.batch.running();
    ui.add_enabled_ui(!running, |ui| {
        ui.horizontal(|ui| {
            ui.label("종류");
            let combo = egui::ComboBox::from_id_salt("wcr-batch-filter")
                .selected_text(state.batch.filter.label())
                .show_ui(ui, |ui| {
                    for filter in [
                        BatchFilter::All,
                        BatchFilter::Gear,
                        BatchFilter::Item,
                        BatchFilter::Skill,
                        BatchFilter::Mob,
                        BatchFilter::Npc,
                    ] {
                        ui.selectable_value(&mut state.batch.filter, filter, filter.label());
                    }
                });
            let _ = crate::access::label_a11y(combo.response, egui::Role::ComboBox, "내보낼 종류");
            ui.label("폴더(접두)");
            let response = ui.add(
                egui::TextEdit::singleline(&mut state.batch.folder)
                    .hint_text("예: Cap (비우면 전체)")
                    .desired_width(160.0),
            );
            let _ = crate::access::label_a11y(response, egui::Role::TextInput, "내보낼 폴더 접두");
        });
        ui.horizontal(|ui| {
            ui.label("최대 카드 수");
            let response = ui.add(
                egui::DragValue::new(&mut state.batch.max_items)
                    .range(1..=1_000_000)
                    .speed(50.0),
            );
            let _ =
                crate::access::label_a11y(response, egui::Role::SpinButton, "최대 카드 수 입력");
        });
        ui.horizontal(|ui| {
            ui.label("저장 폴더");
            ui.weak(if state.batch.output.as_os_str().is_empty() {
                state.export_dir.join("tooltip-batch").display().to_string()
            } else {
                state.batch.output.display().to_string()
            });
        });
        if ui.button("내보내기 시작").clicked()
            && let Err(error) = state.start_batch()
        {
            state.batch.status = format!("시작하지 못했다: {error}");
        }
    });

    state.poll_batch();
    if state.batch.running() {
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(100));
        ui.add(egui::ProgressBar::new(state.batch.fraction()).show_percentage());
        let (processed, total, written, errors) = state.batch.progress;
        ui.label(format!(
            "처리 {processed}/{total} · 저장 {written} · 오류 {errors}"
        ));
        if ui.button("취소").clicked() {
            state.batch.cancel();
            state.batch.status = "취소를 요청했다 — 지금 이미지가 끝나면 멈춘다".to_owned();
        }
    } else {
        let (processed, total, written, errors) = state.batch.progress;
        if total > 0 {
            // 취소·`max_items` 상한으로 멈춰도 남은 이미지를 처리한 것으로 보이지 않게 실제 수를 쓴다.
            ui.label(format!(
                "마지막 작업: 처리 {processed}/{total} · 저장 {written} · 오류 {errors}"
            ));
        }
    }

    ui.add_space(2.0);
    if let Some(last) = state.batch.last.clone() {
        ui.label(last);
    }
    if state.batch.error_count > 0 {
        ui.colored_label(
            Color32::from_rgb(220, 160, 60),
            format!(
                "오류 {}건(최대 {}건 표시)",
                state.batch.error_count,
                state.batch.errors.len()
            ),
        );
        egui::ScrollArea::vertical()
            .id_salt("wcr-batch-errors")
            .max_height(160.0)
            .show(ui, |ui| {
                for error in &state.batch.errors {
                    ui.label(error);
                }
            });
    }
    ui.weak(&state.batch.status);
}
