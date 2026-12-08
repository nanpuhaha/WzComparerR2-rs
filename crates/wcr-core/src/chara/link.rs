//! 다른 WZ 이미지의 노드를 경로로 찾는 조회기 — 원본 `GlobalFindNodeFunction` 대응.
//!
//! 원본 `*::CreateFromNode(node, findNode, wzf)`는 `findNode("Map\\Map\\Map1\\100000000.img")`처럼
//! **워크스페이스 밖의 다른 이미지**를 경로로 찾아 쓴다(맵의 등장 몹·NPC, 퀘스트의 Check/Act,
//! 리액터의 link …). `wcr-core`는 열린 문서를 소유하지 않으므로, 모델은 [`NodeLookup`]을
//! **받아서** 묻는다. 구현은 앱(`wcr-app`)이 맡는다 — 열린 WZ 패키지·`.ms`에서 이미지를 열어
//! 경로를 따라 내려간다.
//!
//! 경로 표기는 원본과 같은 `\` 구분자를 그대로 받아들인다(`/`도 받는다).

use wcr_wz::WzNode;

/// 다른 이미지의 노드를 경로로 찾는 조회기(원본 `GlobalFindNodeFunction`).
///
/// 경로는 `Set/분류/이미지.img/안쪽/경로` 꼴이고 `\`·`/`를 모두 받는다. 찾지 못하면 `None`.
/// **없는 것을 오류로 만들지 않는다** — 원본도 `findNode`가 `null`이면 그 분기를 건너뛴다.
pub trait NodeLookup {
    /// 경로에 있는 노드(없으면 `None`).
    fn find(&self, path: &str) -> Option<&WzNode>;
}

/// 아무것도 찾지 못하는 조회기 — `findNode` 없이 부르는 원본 호출과 같다.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct NoLookup;

impl NodeLookup for NoLookup {
    fn find(&self, _path: &str) -> Option<&WzNode> {
        None
    }
}

/// 원본 경로 문자열을 `/` 구분 조각으로 나눈다(`\`도 `/`로 본다, 빈 조각은 버린다).
#[must_use]
pub fn path_segments(path: &str) -> Vec<&str> {
    path.split(['/', '\\'])
        .filter(|segment| !segment.is_empty())
        .collect()
}

/// 경로를 비교용 정규형으로 만든다(`\`→`/`, 빈 조각·중복 구분자 제거).
///
/// [`NodeBag::insert_image`]·[`NodeBag::contains`]·[`NodeBag::find`]가 **같은 규칙**을 쓴다.
/// 예전에는 넣을 때는 `\`를 그대로 두고 찾을 때만 바꿔서, `Map\\Map\\Map1\\a.img`로 넣은
/// 이미지를 어떤 경로로도 찾지 못했다(`if !bag.contains(p) { bag.insert_image(p, …) }`가
/// 매번 다시 넣어 메모리가 샜다).
#[must_use]
pub fn normalize_path(path: &str) -> String {
    path_segments(path).join("/")
}

/// 이미 열어 둔 이미지들로 만든 조회기(원본 `findNode`의 실물).
///
/// 경로는 `이미지까지의 경로/이미지.img[/안쪽/경로]` 꼴이고, `\`도 받는다.
/// **가장 긴 이미지 경로가 이긴다**(`Map/Map0/a.img`와 `Map/Map0/a.img/b`가 둘 다 있을 때).
/// 이미지는 [`NodeBag::insert_image`]로 미리 열어 두어야 한다(조회 중에는 열지 않는다 —
/// `wcr-core`가 열린 문서를 소유하지 않기 때문이다).
#[derive(Debug, Default)]
pub struct NodeBag {
    entries: Vec<(String, wcr_wz::WzImage)>,
}

impl NodeBag {
    /// 빈 조회기.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// 이미지를 넣는다(키는 `Set/분류/이름.img` 꼴, `\`도 받는다).
    ///
    /// 같은 키를 다시 넣으면 **덮어쓴다**(중복 항목을 쌓지 않는다). 정규형이 빈 경로는
    /// 받지 않는다 — 빈 키는 모든 경로의 접두사가 되어 엉뚱한 이미지를 돌려준다.
    pub fn insert_image(&mut self, path: impl Into<String>, image: wcr_wz::WzImage) {
        upsert(&mut self.entries, &path.into(), image);
    }

    /// 경로의 이미지가 있는가(열지 않고 확인).
    #[must_use]
    pub fn contains(&self, path: &str) -> bool {
        contains_path(&self.entries, path)
    }

    /// 넣은 이미지 수.
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// 비었는가.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

impl NodeLookup for NodeBag {
    fn find(&self, path: &str) -> Option<&WzNode> {
        let normalized = normalize_path(path);
        if normalized.is_empty() {
            return None;
        }
        let (key, image) = best_entry(&self.entries, &normalized)?;
        if normalized == key {
            return Some(&image.root);
        }
        let rest = normalized.strip_prefix(key)?.strip_prefix('/')?;
        image.root.find_path(rest)
    }
}

/// 이미지 목록에 키를 넣는다(정규형 키, 같은 키는 덮어쓰기) — [`NodeBag::insert_image`]의 본체.
///
/// `WzImage`를 만들 수 없는 곳(단위 테스트)에서도 같은 규칙을 검사하도록 이미지 타입을
/// 일반화해 둔다.
fn upsert<T>(entries: &mut Vec<(String, T)>, path: &str, value: T) {
    let key = normalize_path(path);
    if key.is_empty() {
        return;
    }
    if let Some((_, existing)) = entries.iter_mut().find(|(stored, _)| *stored == key) {
        *existing = value;
        return;
    }
    entries.push((key, value));
}

/// 경로가 어느 이미지의 키와 같거나 그 아래인가 — [`NodeBag::contains`]의 본체.
fn contains_path<T>(entries: &[(String, T)], path: &str) -> bool {
    let normalized = normalize_path(path);
    if normalized.is_empty() {
        return false;
    }
    entries.iter().any(|(key, _)| {
        normalized == *key
            || normalized
                .strip_prefix(key.as_str())
                .is_some_and(|rest| rest.starts_with('/'))
    })
}

/// 가장 긴 이미지 키가 이긴다(`Map/Map0/a.img`와 `Map/Map0/a.img/b`가 둘 다 있을 때).
fn best_entry<'a, T>(entries: &'a [(String, T)], normalized: &str) -> Option<(&'a str, &'a T)> {
    let mut best: Option<(&str, &T)> = None;
    let mut best_len = 0_usize;
    for (key, value) in entries {
        if key.len() < best_len {
            continue;
        }
        let matches = normalized == key
            || normalized
                .strip_prefix(key.as_str())
                .is_some_and(|rest| rest.starts_with('/'));
        if matches {
            best = Some((key.as_str(), value));
            best_len = key.len();
        }
    }
    best
}

/// 조회기로 노드를 찾는다(원본 `findNode(...)`).
#[must_use]
pub fn lookup<'a, L: NodeLookup + ?Sized>(lookup: &'a L, path: &str) -> Option<&'a WzNode> {
    lookup.find(path)
}

/// 정수 자식(없으면 `default`) — 원본 `FindNodeByPath(x).GetValueEx<int>(default)`.
#[must_use]
pub fn child_int(node: Option<&WzNode>, name: &str, default: i32) -> i32 {
    node.and_then(|node| node.find(name))
        .and_then(super::value::read_int_ex)
        .unwrap_or(default)
}

/// 문자열 자식(없으면 `None`).
#[must_use]
pub fn child_string(node: Option<&WzNode>, name: &str) -> Option<String> {
    node.and_then(|node| node.find(name))
        .and_then(super::value::read_string)
}

/// 0이 아닌 정수 자식인가(`GetValueEx<int>(0) != 0`).
#[must_use]
pub fn child_flag(node: Option<&WzNode>, name: &str) -> bool {
    child_int(node, name, 0) != 0
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use wcr_wz::WzNode;

    use super::{
        NoLookup, NodeLookup, child_flag, child_int, child_string, contains_path, normalize_path,
        path_segments, upsert,
    };

    struct Bag<'a> {
        nodes: BTreeMap<String, &'a WzNode>,
    }

    impl NodeLookup for Bag<'_> {
        fn find(&self, path: &str) -> Option<&WzNode> {
            self.nodes.get(path).copied()
        }
    }

    #[test]
    fn segments_accept_both_separators() {
        assert_eq!(
            path_segments(r"Map\Map\Map1\100000000.img"),
            vec!["Map", "Map", "Map1", "100000000.img"]
        );
        assert_eq!(
            path_segments("Npc/0100000.img//info"),
            vec!["Npc", "0100000.img", "info"]
        );
    }

    #[test]
    fn no_lookup_finds_nothing() {
        assert!(NoLookup.find("anything").is_none());
    }

    #[test]
    fn bag_lookup_returns_the_node() {
        let info = WzNode::directory("info");
        let mut bag_nodes = BTreeMap::new();
        bag_nodes.insert("Npc/0100000.img/info".to_owned(), &info);
        let bag = Bag { nodes: bag_nodes };
        assert!(bag.find("Npc/0100000.img/info").is_some());
        assert!(bag.find("Npc/0100000.img").is_none());
    }

    /// 회귀(교차 리뷰 B5): `\`로 넣고 `/`로 묻는 경로가 같은 키로 취급되어야 한다.
    #[test]
    fn node_bag_normalizes_and_dedupes_keys() {
        assert_eq!(
            normalize_path(r"Map\Map\Map1\100000000.img"),
            "Map/Map/Map1/100000000.img"
        );
        assert_eq!(normalize_path("Npc/0100000.img//"), "Npc/0100000.img");
        assert_eq!(normalize_path("/"), "");

        let mut entries: Vec<(String, i32)> = Vec::new();
        upsert(&mut entries, r"Map\Map\Map1\100000000.img", 1);
        assert_eq!(entries.len(), 1);
        assert!(contains_path(&entries, "Map/Map/Map1/100000000.img"));
        assert!(contains_path(&entries, "Map/Map/Map1/100000000.img/life"));
        assert!(!contains_path(&entries, "Map/Map/Map1/100000000.imgx"));
        assert!(!contains_path(&entries, ""));

        // 같은 키를 다시 넣으면 늘지 않고 값만 바뀐다(메모리 누수 방지).
        upsert(&mut entries, "Map/Map/Map1/100000000.img", 2);
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].1, 2);

        // 빈 정규형 키는 버린다(모든 경로에 매칭되는 것을 막는다).
        upsert(&mut entries, "/", 3);
        assert_eq!(entries.len(), 1);
    }

    #[test]
    fn node_bag_longest_key_wins() {
        let mut entries: Vec<(String, i32)> = Vec::new();
        upsert(&mut entries, "Map/Map0/a.img", 1);
        upsert(&mut entries, "Map/Map0/a.img/b", 2);
        let best = super::best_entry(&entries, "Map/Map0/a.img/b/c").expect("best");
        assert_eq!(best.0, "Map/Map0/a.img/b");
        assert_eq!(*best.1, 2);
        let best = super::best_entry(&entries, "Map/Map0/a.img/info").expect("best");
        assert_eq!(best.0, "Map/Map0/a.img");
    }

    #[test]
    fn child_helpers_fall_back_like_upstream() {
        let mut info = WzNode::directory("info");
        info.push(WzNode::int("shop", 1));
        info.push(WzNode::string("name", "상인"));
        assert_eq!(child_int(Some(&info), "shop", 0), 1);
        assert_eq!(child_int(Some(&info), "missing", 7), 7);
        assert_eq!(child_string(Some(&info), "name").as_deref(), Some("상인"));
        assert!(child_flag(Some(&info), "shop"));
        assert!(!child_flag(None, "shop"));
        assert_eq!(child_int(None, "shop", -1), -1);
    }
}
