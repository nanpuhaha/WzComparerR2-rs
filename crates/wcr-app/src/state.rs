//! 화면 상태. UI와 데이터를 분리해 두면 `egui_kittest`가 상태를 직접 검사할 수 있다.

use wcr_core::{Difference, StringLinker};
use wcr_render::{Scene, SceneLayer};
use wcr_wz::WzNode;

use crate::fixture;

/// 애플리케이션 상태.
#[derive(Debug)]
pub struct AppState {
    /// 현재 열린 WZ 트리.
    pub tree: WzNode,
    /// 비교 기준(구 버전).
    pub base: WzNode,
    /// 비교 대상(신 버전).
    pub target: WzNode,
    /// 문자열 사전(`string.wz`).
    pub linker: StringLinker,
    /// 선택된 노드 경로(`root/a/b`).
    pub selected: Option<String>,
    /// 상태 표시줄 문구.
    pub status: String,
    /// 마지막 비교 결과.
    pub differences: Vec<Difference>,
    /// 비교 탭에서 바뀐 항목만 볼지 여부.
    pub only_changes: bool,
    /// 미리보기 씬 그래프(MAP-01). 렌더 계층과의 연결 지점을 보여 준다.
    pub scene: Scene,
}

impl AppState {
    /// 데모 데이터로 상태를 만든다(실제 WZ 로딩은 WZ-01 이후).
    #[must_use]
    pub fn demo() -> Self {
        let mut linker = StringLinker::new();
        linker.insert("Mob", 100_100, "달팽이");
        linker.insert("Mob", 100_101, "파란 달팽이");
        linker.insert("Item", 200_000, "빨간 포션");

        Self {
            tree: fixture::demo_tree(),
            base: fixture::demo_tree(),
            target: fixture::demo_tree_next(),
            linker,
            selected: None,
            status: "준비됨 — WZ 파일 로딩은 WZ-01에서 연결된다".to_owned(),
            differences: Vec::new(),
            only_changes: true,
            scene: demo_scene(),
        }
    }

    /// 노드를 선택한다.
    pub fn select(&mut self, path: &str) {
        self.selected = Some(path.to_owned());
        self.status = format!("선택: {path}");
    }

    /// 선택된 노드(없으면 `None`).
    #[must_use]
    pub fn selected_node(&self) -> Option<&WzNode> {
        self.selected
            .as_deref()
            .and_then(|path| self.tree.find_path(path))
    }

    /// 비교를 다시 계산한다.
    pub fn recompute_diff(&mut self) {
        self.differences = wcr_core::diff(&self.base, &self.target);
        self.status = format!("비교 완료: 차이 {}건", self.differences.len());
    }
}

/// 뷰어가 그릴 씬(맵 레이어 데모).
fn demo_scene() -> Scene {
    let mut scene = Scene::new();
    scene.push(SceneLayer::new(-10, "back"));
    scene.push(SceneLayer::new(0, "layer0"));
    scene.push(SceneLayer::new(5, "object"));
    scene.push(SceneLayer::new(10, "front"));
    scene
}

#[cfg(test)]
mod tests {
    use super::AppState;

    #[test]
    fn select_sets_status_and_resolves_node() {
        let mut state = AppState::demo();
        assert!(state.selected_node().is_none());

        state.select("String.wz/Mob.img/100100");
        assert_eq!(state.selected.as_deref(), Some("String.wz/Mob.img/100100"));
        assert_eq!(
            state.selected_node().map(|node| node.name.as_str()),
            Some("100100")
        );
        assert!(state.status.contains("100100"));
    }

    #[test]
    fn recompute_diff_fills_differences() {
        let mut state = AppState::demo();
        assert!(state.differences.is_empty());

        state.recompute_diff();
        assert!(!state.differences.is_empty());
        assert!(state.status.contains("비교 완료"));
    }

    #[test]
    fn dangling_selection_yields_none() {
        let mut state = AppState::demo();
        state.select("Nope/Nowhere");
        assert!(state.selected_node().is_none());
    }
}
