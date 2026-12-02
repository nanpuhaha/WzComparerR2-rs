//! 씬 그래프 골격 (MAP-01).
//!
//! 원본 `MapScene`은 `Back, Layers(0..7), Fly, TopObj, Front, Effect` 순서로 그린다.
//! 여기서는 "z 순서로 정렬된 레이어 목록"이라는 최소 계약만 잡는다.
//! ECS까지 갈 필요는 없다 — 노드 수가 수천 개 수준이고 정렬은 프레임마다 안 바뀐다.

/// 씬 레이어 하나.
#[derive(Debug, Clone, PartialEq)]
pub struct SceneLayer {
    /// 그리기 순서(z가 작을수록 먼저).
    pub z: i32,
    /// 디버그·리포트용 이름.
    pub name: String,
    /// 화면 표시 여부.
    pub visible: bool,
}

impl SceneLayer {
    /// 레이어를 만든다(기본 표시).
    #[must_use]
    pub fn new(z: i32, name: impl Into<String>) -> Self {
        Self {
            z,
            name: name.into(),
            visible: true,
        }
    }
}

/// z 순서로 정렬된 레이어 묶음.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Scene {
    layers: Vec<SceneLayer>,
}

impl Scene {
    /// 빈 씬.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// 레이어를 추가한다.
    pub fn push(&mut self, layer: SceneLayer) {
        self.layers.push(layer);
    }

    /// 레이어 수.
    #[must_use]
    pub fn len(&self) -> usize {
        self.layers.len()
    }

    /// 레이어가 없는가.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.layers.is_empty()
    }

    /// 보이는 레이어를 z 오름차순으로 돌려준다(같은 z면 삽입 순서 유지).
    #[must_use]
    pub fn draw_order(&self) -> Vec<&SceneLayer> {
        let mut visible: Vec<&SceneLayer> = self.layers.iter().filter(|l| l.visible).collect();
        visible.sort_by_key(|layer| layer.z);
        visible
    }
}

#[cfg(test)]
mod tests {
    use super::{Scene, SceneLayer};

    #[test]
    fn sorts_by_z_and_skips_hidden() {
        let mut scene = Scene::new();
        assert!(scene.is_empty());

        scene.push(SceneLayer::new(10, "front"));
        scene.push(SceneLayer::new(-5, "back"));
        scene.push(SceneLayer::new(0, "layer0"));
        let mut hidden = SceneLayer::new(1, "hidden");
        hidden.visible = false;
        scene.push(hidden);

        let order: Vec<&str> = scene.draw_order().iter().map(|l| l.name.as_str()).collect();
        assert_eq!(order, vec!["back", "layer0", "front"]);
        assert_eq!(scene.len(), 4);
    }

    #[test]
    fn stable_for_equal_z() {
        let mut scene = Scene::new();
        scene.push(SceneLayer::new(0, "first"));
        scene.push(SceneLayer::new(0, "second"));

        let order: Vec<&str> = scene.draw_order().iter().map(|l| l.name.as_str()).collect();
        assert_eq!(order, vec!["first", "second"]);
    }
}
