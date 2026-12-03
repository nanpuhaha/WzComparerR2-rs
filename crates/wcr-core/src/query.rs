//! 노드 검색 (SRCH-01) / WzQuery(SRCH-02)의 최소 모델.
//!
//! 원본은 조건 트리(대상/제외/값), 정규식·인용 패턴, 페이지네이션을 갖춘 질의 UI다.
//! 이 스타터는 그중 **가장 자주 쓰는 조건**(이름 포함, 값 포함, 깊이 제한)만 구현하고
//! 조건 트리·정규식은 SRCH-02에서 얹을 수 있게 `matches`를 작은 단위로 쪼개 둔다.

use wcr_wz::{WzNode, WzValue};

/// 단순 노드 질의.
#[derive(Debug, Clone, Default)]
pub struct NodeQuery {
    /// 이름에 포함되어야 하는 문자열(대소문자 구분).
    pub name_contains: Option<String>,
    /// 값의 문자열 표현에 포함되어야 하는 문자열(대소문자 구분).
    pub value_contains: Option<String>,
    /// 루트 기준 최대 깊이(0 = 루트만).
    pub max_depth: Option<usize>,
}

impl NodeQuery {
    /// 빈 질의(모든 노드와 일치).
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// 이름 조건을 추가한다.
    #[must_use]
    pub fn with_name(mut self, needle: impl Into<String>) -> Self {
        self.name_contains = Some(needle.into());
        self
    }

    /// 값 조건을 추가한다.
    #[must_use]
    pub fn with_value(mut self, needle: impl Into<String>) -> Self {
        self.value_contains = Some(needle.into());
        self
    }

    /// 깊이 제한을 추가한다.
    #[must_use]
    pub const fn with_max_depth(mut self, depth: usize) -> Self {
        self.max_depth = Some(depth);
        self
    }

    /// 노드 하나가 질의와 일치하는가(깊이 조건 제외 — 호출자가 판단한다).
    #[must_use]
    pub fn matches(&self, node: &WzNode) -> bool {
        if let Some(needle) = &self.name_contains
            && !node.name.contains(needle.as_str())
        {
            return false;
        }
        if let Some(needle) = &self.value_contains
            && !value_text(&node.value).contains(needle.as_str())
        {
            return false;
        }
        true
    }

    /// 트리 전체를 훑어 일치하는 노드를 경로와 함께 돌려준다.
    #[must_use]
    pub fn run<'a>(&self, root: &'a WzNode) -> Vec<(&'a WzNode, String)> {
        let mut hits = Vec::new();
        self.run_inner(root, "", 0, &mut hits);
        hits
    }

    fn run_inner<'a>(
        &self,
        node: &'a WzNode,
        path: &str,
        depth: usize,
        hits: &mut Vec<(&'a WzNode, String)>,
    ) {
        let node_path = node.path(path);

        if self.matches(node) && self.max_depth.is_none_or(|max| depth <= max) {
            hits.push((node, node_path.clone()));
        }

        for child in &node.children {
            self.run_inner(child, &node_path, depth + 1, hits);
        }
    }
}

fn value_text(value: &WzValue) -> String {
    match value {
        WzValue::String(text) => text.clone(),
        WzValue::Uol(text) => text.clone(),
        WzValue::Int(v) => v.to_string(),
        WzValue::UInt(v) => v.to_string(),
        WzValue::Long(v) => v.to_string(),
        WzValue::Short(v) => v.to_string(),
        WzValue::Bool(v) => v.to_string(),
        WzValue::Float(v) => v.to_string(),
        WzValue::Double(v) => v.to_string(),
        WzValue::Vector { x, y } => format!("{x},{y}"),
        WzValue::Convex { points } => format!("<convex {} points>", points.len()),
        WzValue::Raw(bytes) => format!("<raw {} bytes>", bytes.len()),
        WzValue::Image(image) => format!("<image {} bytes>", image.size),
        WzValue::MsImage(image) => format!("<ms image {} bytes>", image.size),
        WzValue::Canvas(canvas) => format!("{}x{}", canvas.width, canvas.height),
        WzValue::Sound(sound) => format!("<sound {}ms>", sound.duration_ms),
        WzValue::RawData(data) => format!("<rawdata {} bytes>", data.data_length),
        WzValue::Video(video) => format!("<video {} bytes>", video.data_length),
        WzValue::Lua(code) => format!("<lua {} bytes>", code.len()),
        WzValue::Pixels { width, height, .. } => format!("{width}x{height}"),
        WzValue::None | WzValue::Null => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use wcr_wz::WzNode;

    use super::NodeQuery;

    fn fixture() -> WzNode {
        let mut root = WzNode::directory("String.wz");
        let mut mob = WzNode::directory("Mob.img");
        mob.push(WzNode::string("100100", "달팽이"));
        mob.push(WzNode::string("100101", "파란 달팽이"));
        root.push(mob);
        root.push(WzNode::int("top", 1));
        root
    }

    #[test]
    fn matches_name_and_value() {
        let root = fixture();

        let hits = NodeQuery::new().with_value("달팽이").run(&root);
        assert_eq!(hits.len(), 2);
        assert_eq!(hits[0].1, "String.wz/Mob.img/100100");

        let hits = NodeQuery::new().with_name("1001").run(&root);
        assert_eq!(hits.len(), 2);

        let hits = NodeQuery::new().with_name("없는이름").run(&root);
        assert!(hits.is_empty());
    }

    #[test]
    fn respects_max_depth() {
        let root = fixture();
        let hits = NodeQuery::new().with_max_depth(1).run(&root);

        // 루트(0) + Mob.img(1) + top(1) = 3, 100100/100101(2)는 제외
        assert_eq!(hits.len(), 3);
        assert!(hits.iter().all(|(_, path)| path.matches('/').count() <= 1));
    }

    #[test]
    fn empty_query_matches_everything() {
        let root = fixture();
        let hits = NodeQuery::new().run(&root);
        assert_eq!(hits.len(), root.node_count());
    }
}
