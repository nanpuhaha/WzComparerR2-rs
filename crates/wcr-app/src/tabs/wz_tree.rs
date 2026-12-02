//! WZ 트리 탭.
//!
//! 스타터 단계에서는 **전부 펼친 들여쓰기 목록**이다. 모든 행이 `selectable_label`이라
//! 접근성 이름이 자동으로 붙고, `egui_kittest`가 이름으로 클릭할 수 있다.
//!
//! TODO(APP-01): 수천 노드짜리 실제 WZ를 위해 `ScrollArea::show_rows` + 접기/펼치기
//! (`CollapsingHeader`)로 바꾼다. 지금 구조는 `(node, path)`만 넘기므로 교체 범위가 이 파일이다.

use egui::Ui;
use wcr_wz::WzNode;

use crate::state::AppState;

/// 트리 탭 내용.
pub fn show(ui: &mut Ui, state: &mut AppState) {
    ui.heading("WZ 트리");
    ui.add_space(4.0);

    let mut clicked: Option<String> = None;
    egui::ScrollArea::vertical()
        .id_salt("wz-tree-scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            node_rows(ui, &state.tree, "", &state.selected, &mut clicked);
        });

    if let Some(path) = clicked {
        state.select(&path);
    }
}

fn node_rows(
    ui: &mut Ui,
    node: &WzNode,
    parent_path: &str,
    selected: &Option<String>,
    clicked: &mut Option<String>,
) {
    let path = node.path(parent_path);
    let is_selected = selected.as_deref() == Some(path.as_str());

    // 디렉터리는 뒤에 `/`를 붙여 값 노드와 구분한다(라벨은 화면 텍스트 그대로 접근성 이름이 된다).
    let text = if node.children.is_empty() {
        node.name.clone()
    } else {
        format!("{}/", node.name)
    };

    if ui.selectable_label(is_selected, text).clicked() {
        *clicked = Some(path.clone());
    }

    for child in &node.children {
        ui.indent(path.as_str(), |ui| {
            node_rows(ui, child, &path, selected, clicked);
        });
    }
}
