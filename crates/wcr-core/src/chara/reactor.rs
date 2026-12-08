//! 리액터 모델 (CHR-06) — 원본 `WzComparerR2.Common/CharaSim/Reactor.cs`.
//!
//! `Reactor/<ID>.img`의 `info`(link·viewName·name)·`action`·클립(`0`, `1`, …)을 읽는다.
//!
//! # 원본과 같은 점
//!
//! * `.img` 이름이 `^(\d+)\.img$`일 때만 리액터다.
//! * `info/link`가 있으면 **연결된 리액터를 먼저 만든 뒤** 그 값을 바탕으로 하고, 마지막에 현재
//!   ID·이름·action으로 덮는다(원본 `InnerCreateFromNode`). 링크 순환은 `visited`로 끊는다.
//! * 이름은 `info/viewName` → `info/name` → `info/info` 순서.
//! * 클립 수는 `0`부터 이름이 이어지는 자식 수이고, 썸네일은 각 클립의 `0` 캔버스 중
//!   **1×1이 아닌 첫 것**이다.
//!
//! # 원본과 다른 점(의도)
//!
//! * 픽셀은 디코드하지 않는다 — 썸네일 크기만 기록하고 디코드는 앱이 한다.
//! * 연결 ID를 [`Reactor::link`]에 남긴다(원본은 지역 변수라 버린다 — 진단·테스트용).
//! * 링크 경로는 `Reactor/{id:07}.img`를 먼저 묻고 원래 표기(`Reactor/{id}.img`)로 한 번 더
//!   묻는다. 원본은 패딩 없이 묻는데, 실제 배포본은 `Reactor/0002000.img`처럼 7자리다.
//! * 링크 재귀 깊이에 상한(64)을 둔다 — 원본은 제한이 없어 비정상 데이터에서 스택이 넘칠 수 있다.

use std::collections::BTreeSet;

use wcr_wz::{WzNode, WzValue};

use crate::chara::link::{NoLookup, NodeLookup, child_string, lookup};
use crate::chara::value::read_int_ex as read_int;

/// 리액터 하나(원본 `Reactor`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Reactor {
    /// 리액터 ID.
    pub id: i32,
    /// 표시 이름.
    pub name: Option<String>,
    /// 동작 이름(`action`).
    pub action: Option<String>,
    /// 클립(프레임 묶음) 수.
    pub clip_count: i32,
    /// 썸네일 크기(원본 `Thumbnail`).
    pub thumbnail_size: Option<(i32, i32)>,
    /// `info/link`(원본은 지역 변수).
    pub link: Option<i32>,
}

impl Reactor {
    /// 연결 링크를 따라가는 최대 깊이 — 순화은 `visited`가 끊으므로 이 값은 방어용이다.
    ///
    /// 원본 C#도 깊이 제한이 없지만, 재귀는 스택에 쌓이므로 비정상 데이터(수천 단계 체인)에서
    /// 프로세스가 죽지 않도록 상한을 둔다.
    const MAX_LINK_DEPTH: usize = 64;

    /// `.img` 이름에서 리액터 ID를 꺼낸다(원본 `^(\d+)\.img$`).
    #[must_use]
    pub fn id_from_name(name: &str) -> Option<i32> {
        let stem = name.strip_suffix(".img")?;
        if stem.is_empty() || !stem.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        stem.parse().ok()
    }

    /// 노드에서 리액터를 만든다(원본 `Reactor.CreateFromNode`).
    ///
    /// `info/link`를 풀려면 조회기가 필요하다 — 없으면 현재 노드 값만 쓴다.
    #[must_use]
    pub fn from_node(node: &WzNode) -> Option<Self> {
        Self::from_node_with(node, &NoLookup)
    }

    /// 조회기를 쓰는 `from_node`(원본 `findNode` 인자).
    #[must_use]
    pub fn from_node_with<L: NodeLookup + ?Sized>(node: &WzNode, find: &L) -> Option<Self> {
        let mut visited = BTreeSet::new();
        Self::inner(node, find, &mut visited, 0)
    }

    fn inner<L: NodeLookup + ?Sized>(
        node: &WzNode,
        find: &L,
        visited: &mut BTreeSet<i32>,
        depth: usize,
    ) -> Option<Self> {
        let reactor_id = Self::id_from_name(&node.name)?;
        let mut reactor = Self::default();
        let info = node.find("info");
        if let Some(info) = info {
            let mut link = None;
            if let Some(link_id) = info.find("link").and_then(read_int)
                && link_id >= 0
            {
                link = Some(link_id);
                if visited.insert(reactor_id) && depth < Self::MAX_LINK_DEPTH {
                    // 원본은 `Reactor/{linkID}.img`로 그대로 묻지만, 실제 배포본은
                    // `Reactor/0002000.img`처럼 7자리 0패딩이다(`{link_id:07}`는 7자리 이상이면
                    // 그대로라 큰 ID도 안전하다).
                    let path = format!("Reactor/{link_id:07}.img");
                    if let Some(linked) = lookup(find, &path)
                        .or_else(|| lookup(find, &format!("Reactor/{link_id}.img")))
                        .and_then(|linked| Self::inner(linked, find, visited, depth + 1))
                    {
                        reactor = linked;
                    }
                }
            }
            reactor.link = link;
            reactor.name = child_string(Some(info), "viewName")
                .or_else(|| child_string(Some(info), "name"))
                .or_else(|| child_string(Some(info), "info"));
        }

        reactor.id = reactor_id;
        reactor.action = child_string(Some(node), "action");

        if reactor.clip_count <= 0 {
            let mut count = 0_i32;
            while let Some(clip) = node.find(&count.to_string()) {
                count += 1;
                if reactor.thumbnail_size.is_none()
                    && let Some(canvas) = clip.find("0")
                    && let WzValue::Canvas(canvas) = &canvas.value
                    && (canvas.width > 1 || canvas.height > 1)
                {
                    reactor.thumbnail_size = Some((canvas.width, canvas.height));
                }
            }
            reactor.clip_count = count;
        }
        Some(reactor)
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use wcr_wz::{WzCanvas, WzNode, WzValue};

    use super::Reactor;
    use crate::chara::link::NodeLookup;

    struct Bag<'a> {
        nodes: BTreeMap<String, &'a WzNode>,
    }

    impl NodeLookup for Bag<'_> {
        fn find(&self, path: &str) -> Option<&WzNode> {
            self.nodes.get(path).copied()
        }
    }

    fn clip_canvas(width: i32, height: i32) -> WzNode {
        WzNode::new(
            "0",
            WzValue::Canvas(WzCanvas {
                width,
                height,
                format: 1,
                scale: 0,
                pages: 0,
                unknown1: 0,
                data_offset: 0,
                data_length: 0,
            }),
        )
    }

    #[test]
    fn parses_name_action_and_clips() {
        let mut node = WzNode::directory("1000.img");
        let mut info = WzNode::directory("info");
        info.push(WzNode::string("viewName", "나무 상자"));
        node.push(info);
        node.push(WzNode::string("action", "hit"));
        let mut first = WzNode::directory("0");
        first.push(clip_canvas(60, 40));
        node.push(first);
        let mut second = WzNode::directory("1");
        second.push(clip_canvas(60, 40));
        node.push(second);

        let reactor = Reactor::from_node(&node).expect("reactor");
        assert_eq!(reactor.id, 1000);
        assert_eq!(reactor.name.as_deref(), Some("나무 상자"));
        assert_eq!(reactor.action.as_deref(), Some("hit"));
        assert_eq!(reactor.clip_count, 2);
        assert_eq!(reactor.thumbnail_size, Some((60, 40)));
    }

    #[test]
    fn link_copies_linked_reactor_but_keeps_own_id() {
        let mut linked = WzNode::directory("2000.img");
        let mut linked_info = WzNode::directory("info");
        linked_info.push(WzNode::string("name", "연결 이름"));
        linked.push(linked_info);
        let mut linked_clip = WzNode::directory("0");
        linked_clip.push(clip_canvas(30, 30));
        linked.push(linked_clip);

        let mut node = WzNode::directory("1000.img");
        let mut info = WzNode::directory("info");
        info.push(WzNode::int("link", 2000));
        node.push(info);

        let mut nodes = BTreeMap::new();
        nodes.insert("Reactor/2000.img".to_owned(), &linked);
        let bag = Bag { nodes };
        let reactor = Reactor::from_node_with(&node, &bag).expect("reactor");
        assert_eq!(reactor.id, 1000, "현재 ID로 덮는다");
        assert_eq!(reactor.link, Some(2000));
        // 원본 quirk: 현재 info에 viewName/name/info가 없으면 연결 이름을 None으로 덮는다.
        assert_eq!(reactor.name, None);
        assert_eq!(reactor.clip_count, 1, "연결 리액터의 클립 수를 물려받는다");
    }

    #[test]
    fn link_cycles_terminate() {
        let mut first = WzNode::directory("1.img");
        let mut first_info = WzNode::directory("info");
        first_info.push(WzNode::int("link", 2));
        first_info.push(WzNode::string("name", "첫째"));
        first.push(first_info);
        let mut second = WzNode::directory("2.img");
        let mut second_info = WzNode::directory("info");
        second_info.push(WzNode::int("link", 1));
        second.push(second_info);

        let mut nodes = BTreeMap::new();
        nodes.insert("Reactor/2.img".to_owned(), &second);
        nodes.insert("Reactor/1.img".to_owned(), &first);
        let bag = Bag { nodes };
        let reactor = Reactor::from_node_with(&first, &bag).expect("reactor");
        assert_eq!(reactor.id, 1);
        assert_eq!(reactor.name.as_deref(), Some("첫째"));
    }

    /// 7자리 0패딩 링크(실제 배포본 모양) 해석.
    #[test]
    fn link_lookup_is_zero_padded() {
        let mut linked = WzNode::directory("2000.img");
        let mut info = WzNode::directory("info");
        info.push(WzNode::string("name", "연결"));
        linked.push(info);
        let mut clip = WzNode::directory("0");
        clip.push(clip_canvas(12, 8));
        linked.push(clip);

        let mut node = WzNode::directory("1000.img");
        let mut own_info = WzNode::directory("info");
        own_info.push(WzNode::int("link", 2000));
        node.push(own_info);

        let mut nodes = BTreeMap::new();
        nodes.insert("Reactor/0002000.img".to_owned(), &linked);
        let bag = Bag { nodes };
        let reactor = Reactor::from_node_with(&node, &bag).expect("reactor");
        assert_eq!(reactor.link, Some(2000));
        assert_eq!(reactor.clip_count, 1);
        assert_eq!(reactor.thumbnail_size, Some((12, 8)));
    }

    /// 긴 링크 사슬도 깊이 상한에서 멈춘다(무한 재귀·스택 고갈 없음).
    #[test]
    fn long_link_chains_stop_at_the_depth_cap() {
        let images: Vec<WzNode> = (0..200)
            .map(|index| {
                let mut node = WzNode::directory(format!("{}.img", index + 1));
                let mut info = WzNode::directory("info");
                info.push(WzNode::int("link", index + 2));
                node.push(info);
                node
            })
            .collect();
        let mut nodes = BTreeMap::new();
        for (index, node) in images.iter().enumerate() {
            nodes.insert(format!("Reactor/{:07}.img", index + 1), node);
        }
        let bag = Bag { nodes };
        let reactor = Reactor::from_node_with(&images[0], &bag).expect("reactor");
        assert_eq!(reactor.id, 1);
        assert!(reactor.link.is_some());
    }

    #[test]
    fn non_numeric_names_are_not_reactors() {
        assert!(Reactor::from_node(&WzNode::directory("info")).is_none());
        assert_eq!(Reactor::id_from_name("1000.img"), Some(1000));
    }
}
