//! 프로퍼티 탭: 선택 노드의 속성 표.

use egui::Ui;

use crate::state::AppState;

/// 프로퍼티 탭 내용.
pub fn show(ui: &mut Ui, state: &mut AppState) {
    ui.heading("프로퍼티");
    ui.add_space(4.0);

    let Some(node) = state.selected_node() else {
        ui.label("선택된 노드가 없습니다.");
        return;
    };

    let path = state.selected.clone().unwrap_or_default();
    let type_name = node.value.type_name();

    egui::Grid::new("wcr-properties")
        .num_columns(2)
        .striped(true)
        .show(ui, |ui| {
            ui.label("경로");
            ui.label(path);
            ui.end_row();

            ui.label("이름");
            ui.label(node.name.clone());
            ui.end_row();

            ui.label("타입");
            ui.label(type_name);
            ui.end_row();

            ui.label("값");
            ui.label(wcr_core::compare::summary(&node.value));
            ui.end_row();

            ui.label("자식");
            ui.label(node.len().to_string());
            ui.end_row();
        });
}
