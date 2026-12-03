//! WZ 트리 탭: 접기/펼치기 · 검색 · 패키지 경고 · 항목별 이미지 오류.
//!
//! # 상태를 경로로 두는 이유
//!
//! 실제 WZ에는 같은 이름의 자식이 여럿 있다. 이름으로 펼침 상태를 두면 두 번째 `dup`을 펼칠 때
//! 첫 번째도 같이 펼쳐지고 egui `Id`도 충돌한다. 그래서 [`NodePath`]를 그대로 키로 쓴다.
//!
//! # 이미지 노드
//!
//! 디렉터리 `.img`의 내용은 파일에 미리 들어 있지 않다(`Document`가 필요할 때 연다).
//! 펼치기 전에는 `document.children()`이 `None`이라 안쪽이 보이지 않고, 펼치면 연 뒤에 보인다.
//! 열기에 실패한 이미지는 **그 행에만** "이미지 오류"가 붙고 나머지 트리는 그대로 동작한다.

use std::collections::HashSet;

use egui::{Color32, RichText, Ui};
use wcr_wz::{WzNode, WzValue};

use crate::access;
use crate::document::Document;
use crate::path::NodePath;
use crate::state::AppState;

/// 트리 탭 내용.
pub fn show(ui: &mut Ui, state: &mut AppState) {
    ui.heading("WZ 트리");
    ui.add_space(4.0);

    ui.horizontal(|ui| {
        let response = ui.add(
            egui::TextEdit::singleline(&mut state.filter)
                .hint_text("이름 검색")
                .desired_width(150.0),
        );
        let _ = access::label_a11y(response, egui::Role::TextInput, "노드 이름 검색");
        if ui.button("모두 펼치기").clicked() {
            state.expand_all();
        }
        if ui.button("모두 접기").clicked() {
            state.collapse_all();
        }
    });
    state.ensure_expanded_images();

    if state.document.is_none() {
        start_screen(ui, state);
        return;
    }
    let Some(document) = state.document.as_ref() else {
        return;
    };

    warnings_section(ui, document);

    let filter = state.filter.trim().to_lowercase();
    let selected = state.selected.clone();
    let expanded = &state.expanded;
    let mut clicked: Option<NodePath> = None;
    let mut toggled: Option<NodePath> = None;

    egui::ScrollArea::vertical()
        .id_salt("wz-tree-scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            let root = document.root();
            row(
                ui,
                document,
                &NodePath::root(),
                root,
                0,
                &[],
                &selected,
                expanded,
                &filter,
                &mut clicked,
                &mut toggled,
            );
        });

    if let Some(path) = toggled {
        state.toggle(&path);
    }
    if let Some(path) = clicked {
        state.select(&path);
    }
}

/// 문서를 열지 않았을 때: 안내 + 최근 문서(APP-02).
fn start_screen(ui: &mut Ui, state: &mut AppState) {
    ui.add_space(6.0);
    ui.label("문서를 열지 않았습니다.");
    ui.weak("도구 모음의 '파일 열기…'·'폴더 열기…'를 누르거나, 경로 칸에 .wz·.ms 파일이나 폴더 경로를 넣고 '열기'를 누르세요.");
    ui.add_space(10.0);

    let recent: Vec<std::path::PathBuf> = state.recent().to_vec();
    if recent.is_empty() {
        ui.weak("최근에 연 문서가 없습니다.");
        return;
    }

    ui.heading("최근 문서");
    let mut open: Option<std::path::PathBuf> = None;
    for path in &recent {
        if ui
            .button(format!("최근: {}", path.display()))
            .on_hover_text(path.display().to_string())
            .clicked()
        {
            open = Some(path.clone());
        }
    }
    if ui.button("최근 문서 비우기").clicked() {
        state.clear_recent();
    }
    if let Some(path) = open
        && let Err(error) = state.open_path(&path)
    {
        state.status = format!("최근 문서를 열지 못했다: {error}");
    }
}

/// 패키지 병합 경고(폴더 연결 실패·분할 조각 누락 등).
fn warnings_section(ui: &mut Ui, document: &Document) {
    let warnings = document.warnings();
    if warnings.is_empty() {
        return;
    }
    egui::CollapsingHeader::new(format!("패키지 경고 {}건", warnings.len()))
        .id_salt("wcr-package-warnings")
        .show(ui, |ui| {
            for warning in warnings {
                ui.label(format!("• {warning}"));
            }
        });
}

/// 한 행과 (펼쳐져 있으면) 자식들을 그린다.
#[allow(clippy::too_many_arguments)]
fn row(
    ui: &mut Ui,
    document: &Document,
    path: &NodePath,
    node: &WzNode,
    index: usize,
    siblings: &[WzNode],
    selected: &Option<NodePath>,
    expanded: &HashSet<NodePath>,
    filter: &str,
    clicked: &mut Option<NodePath>,
    toggled: &mut Option<NodePath>,
) {
    if !subtree_matches(node, filter) {
        return;
    }

    let label = display_name(node, index, siblings);
    let is_image = matches!(node.value, WzValue::Image(_) | WzValue::MsImage(_));
    let children = document.children(path);
    let has_children = children.is_some_and(|children| !children.is_empty());
    let has_toggle = has_children || is_image;
    let filtering = !filter.is_empty();
    let open = expanded.contains(path) || (filtering && has_children);

    ui.horizontal(|ui| {
        if has_toggle {
            let arrow = if open { "\u{25BC}" } else { "\u{25B6}" };
            let toggle_label = format!("{label} {}", if open { "접기" } else { "펼치기" });
            if access::icon_button(ui, arrow, &toggle_label).clicked() {
                *toggled = Some(path.clone());
            }
        } else {
            ui.add_space(18.0);
        }

        let response = ui.selectable_label(selected.as_ref() == Some(path), &label);
        if response.clicked() {
            *clicked = Some(path.clone());
        }

        let badge = type_badge(node);
        if !badge.is_empty() {
            ui.weak(badge);
        }
        if document.image_error(path).is_some() {
            ui.colored_label(Color32::RED, RichText::new("\u{26A0} 이미지 오류").small());
        }
    });

    if !open {
        return;
    }
    match children {
        Some(children) => {
            for (child_index, child) in children.iter().enumerate() {
                let child_path = path.join(child_index, child.name.clone());
                ui.indent(path.key(), |ui| {
                    row(
                        ui,
                        document,
                        &child_path,
                        child,
                        child_index,
                        children,
                        selected,
                        expanded,
                        filter,
                        clicked,
                        toggled,
                    );
                });
            }
        }
        None if is_image => {
            ui.indent(path.key(), |ui| {
                if let Some(error) = document.image_error(path) {
                    ui.colored_label(Color32::RED, format!("이 이미지에서 실패: {error}"));
                } else {
                    ui.weak("이미지를 열지 못해 안쪽을 볼 수 없다");
                }
            });
        }
        None => {}
    }
}

/// 화면에 보이는 이름. 같은 이름 형제가 있으면 색인을 붙여 구분한다.
fn display_name(node: &WzNode, index: usize, siblings: &[WzNode]) -> String {
    let duplicates = siblings
        .iter()
        .filter(|sibling| sibling.name == node.name)
        .count();
    if duplicates > 1 {
        format!("{} [{}]", node.name, index)
    } else {
        node.name.clone()
    }
}

/// 값 종류 배지(디렉터리는 빈 문자열).
fn type_badge(node: &WzNode) -> &'static str {
    match node.value {
        WzValue::None => "",
        WzValue::Image(_) => "이미지",
        WzValue::MsImage(_) => "MS 이미지",
        WzValue::Canvas(_) => "canvas",
        WzValue::Sound(_) => "sound",
        WzValue::Uol(_) => "uol",
        WzValue::String(_) => "string",
        WzValue::RawData(_) => "rawdata",
        WzValue::Video(_) => "video",
        WzValue::Lua(_) => "lua",
        _ => "",
    }
}

/// 검색어가 이 노드나 (보이는) 하위 트리에 있는가.
///
/// 이미지 안쪽은 열기 전에는 검색 대상이 아니다(트리에 없는 것과 같다).
fn subtree_matches(node: &WzNode, filter: &str) -> bool {
    if filter.is_empty() {
        return true;
    }
    if node.name.to_lowercase().contains(filter) {
        return true;
    }
    if let WzValue::String(text) = &node.value
        && text.to_lowercase().contains(filter)
    {
        return true;
    }
    node.children
        .iter()
        .any(|child| subtree_matches(child, filter))
}

#[cfg(test)]
mod tests {
    use super::{display_name, subtree_matches};
    use wcr_wz::WzNode;

    #[test]
    fn duplicate_names_get_index_suffix() {
        let siblings = [
            WzNode::int("dup", 1),
            WzNode::string("other", "x"),
            WzNode::int("dup", 2),
        ];
        assert_eq!(display_name(&siblings[1], 1, &siblings), "other");
        assert_eq!(display_name(&siblings[2], 2, &siblings), "dup [2]");
    }

    #[test]
    fn search_matches_names_and_string_values() {
        let mut root = WzNode::directory("Root");
        let mut info = WzNode::directory("info");
        info.push(WzNode::string("name", "달팽이"));
        root.push(info);

        assert!(subtree_matches(&root, ""));
        assert!(subtree_matches(&root, "달팽"));
        assert!(subtree_matches(&root, "info"));
        assert!(!subtree_matches(&root, "없는이름"));
    }
}
