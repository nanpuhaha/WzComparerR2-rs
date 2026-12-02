//! 뷰어 탭: 선택 노드 요약 + 미리보기 캔버스 자리.

use egui::{Align2, FontId, Sense, Ui};

use crate::{access, state::AppState};

/// 뷰어 탭 내용.
pub fn show(ui: &mut Ui, state: &mut AppState) {
    ui.heading("뷰어");
    ui.add_space(4.0);

    match state.selected.clone() {
        Some(path) => {
            ui.label(format!("경로: {path}"));
            if let Some(node) = state.selected_node() {
                ui.label(format!("값: {}", wcr_core::compare::summary(&node.value)));
                ui.label(format!("자식: {}개", node.len()));
            }
        }
        None => {
            ui.label("왼쪽 트리에서 노드를 선택하세요.");
        }
    }

    ui.add_space(8.0);

    // 렌더 계층(`wcr-render`)의 씬 그래프를 그대로 읽어 표시한다. M3에서 이 자리에
    // 실제 wgpu 텍스처(툴팁·아바타·맵)가 들어간다.
    let layers: Vec<&str> = state
        .scene
        .draw_order()
        .iter()
        .map(|l| l.name.as_str())
        .collect();
    ui.label(format!("씬 레이어: {}", layers.join(" → ")));

    // M3에서 여기에 wgpu 텍스처(툴팁·아바타·맵)를 그린다. 지금은 자리만 잡아 두어
    // 레이아웃과 접근성 이름이 미리 고정되게 한다.
    let (rect, response) = ui.allocate_exact_size(
        egui::vec2(ui.available_width().max(1.0), 200.0),
        Sense::hover(),
    );
    let painter = ui.painter();
    painter.rect_filled(rect, 4.0, ui.visuals().extreme_bg_color);
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        "미리보기 캔버스 (M3)",
        FontId::proportional(14.0),
        ui.visuals().weak_text_color(),
    );
    let _ = access::label_a11y(response, egui::Role::Image, "미리보기 캔버스");
}
