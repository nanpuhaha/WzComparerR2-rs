//! 비교 탭: 구/신 트리를 비교해 차이 목록을 보여 준다(CMP-01 연결 지점).

use egui::Ui;

use crate::state::AppState;

/// 비교 탭 내용.
pub fn show(ui: &mut Ui, state: &mut AppState) {
    ui.heading("비교");
    ui.add_space(4.0);

    let mut only_changes = state.only_changes;
    ui.horizontal(|ui| {
        if ui.button("차이 계산").clicked() {
            state.recompute_diff();
        }
        if ui.checkbox(&mut only_changes, "바뀐 항목만").changed() {
            state.set_only_changes(only_changes);
        }
    });

    ui.separator();

    let unchanged = if state.only_changes {
        Vec::new()
    } else {
        collect_unchanged(&state.base, &state.target)
    };

    if state.differences.is_empty() && unchanged.is_empty() {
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
            for (path, summary) in &unchanged {
                ui.weak(format!("[same] {path}  {summary}"));
            }
        });
}

/// 두 트리에 모두 있고 값이 같은 노드를 모은다(중복 이름은 `wcr_core::diff`와 같이 첫 일치만).
fn collect_unchanged(old: &wcr_wz::WzNode, new: &wcr_wz::WzNode) -> Vec<(String, String)> {
    fn walk(
        old: &wcr_wz::WzNode,
        new: &wcr_wz::WzNode,
        path: &str,
        out: &mut Vec<(String, String)>,
    ) {
        if old.value == new.value {
            out.push((path.to_owned(), wcr_core::compare::summary(&old.value)));
        }
        for child in &old.children {
            if let Some(other) = new.children.iter().find(|cand| cand.name == child.name) {
                let child_path = format!("{path}/{}", child.name);
                walk(child, other, &child_path, out);
            }
        }
    }

    let mut out = Vec::new();
    walk(old, new, &old.name, &mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::collect_unchanged;
    use wcr_wz::WzNode;

    #[test]
    fn unchanged_lists_matching_equal_nodes() {
        let mut old = WzNode::directory("Root");
        old.push(WzNode::int("same", 5));
        old.push(WzNode::int("changed", 1));

        let mut new = WzNode::directory("Root");
        new.push(WzNode::int("same", 5));
        new.push(WzNode::int("changed", 2));

        let same = collect_unchanged(&old, &new);
        assert!(
            same.iter()
                .any(|(path, val)| path == "Root/same" && val == "5")
        );
        assert!(!same.iter().any(|(path, _)| path == "Root/changed"));
    }
}
