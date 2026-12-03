//! 프로퍼티 탭: 선택 노드의 속성 표와 항목별 동작(이미지 열기).
//!
//! 표의 내용은 [`AppState::selection_info`]가 만든다(상태 로직이 UI 밖에 있어야 테스트할 수 있다).
//! UOL은 이 탭에서 해석 결과까지 보여 준다(뷰어에도 같은 내용이 있다).

use egui::Ui;

use crate::state::AppState;

/// 프로퍼티 탭 내용.
pub fn show(ui: &mut Ui, state: &mut AppState) {
    ui.heading("프로퍼티");
    ui.add_space(4.0);

    let Some(info) = state.selection_info() else {
        ui.label("선택된 노드가 없습니다.");
        return;
    };

    egui::ScrollArea::vertical()
        .id_salt("wcr-properties-scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            egui::Grid::new("wcr-properties")
                .num_columns(2)
                .striped(true)
                .show(ui, |ui| {
                    for (key, value) in &info.rows {
                        ui.label(key);
                        ui.label(value);
                        ui.end_row();
                    }
                });

            ui.add_space(6.0);

            if info.image_openable {
                ui.horizontal(|ui| {
                    if ui.button("내부 노드 열기").clicked()
                        && let Err(error) = state.open_selected_image()
                    {
                        state.status = format!("이미지 열기 실패: {error}");
                    }
                    if info.children.is_none() {
                        ui.weak("아직 열지 않음");
                    }
                });
            }

            if let Some(error) = &info.image_error {
                ui.colored_label(
                    egui::Color32::RED,
                    format!("이 항목만 실패했다(앱은 계속 동작): {error}"),
                );
            }
        });
}
