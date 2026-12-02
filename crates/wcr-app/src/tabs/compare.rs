//! 비교 탭: 구/신 트리를 비교해 차이 목록을 보여 준다(CMP-01 연결 지점).

use egui::Ui;

use crate::state::AppState;

/// 비교 탭 내용.
pub fn show(ui: &mut Ui, state: &mut AppState) {
    ui.heading("비교");
    ui.add_space(4.0);

    ui.horizontal(|ui| {
        if ui.button("차이 계산").clicked() {
            state.recompute_diff();
        }
        ui.checkbox(&mut state.only_changes, "바뀐 항목만");
    });

    ui.separator();

    if state.differences.is_empty() {
        ui.label("차이가 없습니다. '차이 계산'을 눌러 비교하세요.");
        return;
    }

    egui::ScrollArea::vertical()
        .id_salt("wcr-diff-scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            for difference in &state.differences {
                let old = difference.old.as_deref().unwrap_or("-");
                let new = difference.new.as_deref().unwrap_or("-");
                ui.label(format!(
                    "[{}] {}  {old} → {new}",
                    difference.kind.label(),
                    difference.path
                ));
            }
        });
}
