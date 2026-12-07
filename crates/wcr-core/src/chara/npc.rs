//! NPC 모델 (CHR-04) — 원본 `Npc.cs`.
//!
//! `Npc/<7자리>.img`의 `info`에서 상점 여부·링크·아바타 구성(`component`)·일러스트 유무를 읽는다.
//! 이름과 대사는 `String.wz`의 `Npc.img`(`func`/`n0`…`f0`…)에 있다.
//!
//! # 원본과 같은 점
//!
//! * 이름은 7자리 `.img`에서만 나온다(아니면 `None`).
//! * `info/shop`, `info/link`, `info/component`, `info/default`, `info/illustration2`.
//! * 기본 그림이 없으면 `link` 몹의 `stand`/`move`/`fly` → `stand/0` 순서로 찾는다(앱이 한다).
//!
//! # 원본과 다른 점(의도)
//!
//! * `illustration2`의 **합성**(base + face)과 스파인은 앱/이미지 계층의 일이다. 모델은
//!   `has_illustration`, `face_count`만 기록한다.
//! * `NpcQuote`(seotbeo 대사 목록)는 Slice 3.

use wcr_wz::WzNode;

use crate::chara::value::{read_int, read_link_id};

/// NPC 하나(원본 `Npc`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Npc {
    /// NPC ID.
    pub id: i32,
    /// 상점 NPC인가.
    pub shop: bool,
    /// 링크 NPC ID.
    pub link: Option<i32>,
    /// 아바타 구성 정보가 있는가(`info/component`).
    pub has_component: bool,
    /// 일러스트가 있는가(`info/illustration2`).
    pub has_illustration: bool,
    /// 일러스트 얼굴 수(`illustration2/face/*`).
    pub face_count: usize,
    /// 기본 그림이 `info/default`에 있는가.
    pub has_default_canvas: bool,
}

impl Default for Npc {
    fn default() -> Self {
        Self {
            id: -1,
            shop: false,
            link: None,
            has_component: false,
            has_illustration: false,
            face_count: 0,
            has_default_canvas: false,
        }
    }
}

impl Npc {
    /// `.img` 이름에서 NPC ID를 꺼낸다(원본 `^(\d{7})\.img$`).
    #[must_use]
    pub fn id_from_name(name: &str) -> Option<i32> {
        let stem = name.strip_suffix(".img").unwrap_or(name);
        if stem.len() != 7 || !stem.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        stem.parse().ok()
    }

    /// `info`를 가진 노드에서 만든다.
    #[must_use]
    pub fn from_node(id: i32, node: &WzNode) -> Self {
        let mut npc = Self {
            id,
            ..Self::default()
        };
        let Some(info) = node.find("info") else {
            return npc;
        };
        for prop in &info.children {
            match prop.name.as_str() {
                "shop" => npc.shop = read_int(prop).unwrap_or(0) != 0,
                "link" => npc.link = read_link_id(prop),
                "component" => npc.has_component = true,
                "default" => npc.has_default_canvas = true,
                "illustration2" => {
                    npc.has_illustration = true;
                    npc.face_count = prop.find("face").map_or(0, |face| face.children.len());
                }
                _ => {}
            }
        }
        npc
    }
}

#[cfg(test)]
mod tests {
    use wcr_wz::WzNode;

    use super::Npc;

    #[test]
    fn parses_shop_link_and_illustration() {
        let mut node = WzNode::directory("2000.img");
        let mut info = WzNode::directory("info");
        info.push(WzNode::int("shop", 1));
        info.push(WzNode::int("link", 2_001));
        let mut illustration = WzNode::directory("illustration2");
        let mut face = WzNode::directory("face");
        face.push(WzNode::directory("0"));
        face.push(WzNode::directory("1"));
        illustration.push(face);
        info.push(illustration);
        node.push(info);
        let npc = Npc::from_node(2_000, &node);
        assert!(npc.shop);
        assert_eq!(npc.link, Some(2_001));
        assert!(npc.has_illustration);
        assert_eq!(npc.face_count, 2);
        assert!(!npc.has_default_canvas);
    }

    #[test]
    fn id_from_name_needs_seven_digits() {
        assert_eq!(Npc::id_from_name("0200001.img"), Some(200_001));
        assert_eq!(Npc::id_from_name("200001.img"), None);
    }

    #[test]
    fn link_accepts_numeric_strings_and_ignores_non_numeric() {
        let mut node = WzNode::directory("0200000.img");
        let mut info = WzNode::directory("info");
        info.push(WzNode::string("link", "0200001"));
        node.push(info);
        assert_eq!(Npc::from_node(200_000, &node).link, Some(200_001));

        let mut bad = WzNode::directory("0200000.img");
        let mut bad_info = WzNode::directory("info");
        bad_info.push(WzNode::string("link", "bad_id"));
        bad.push(bad_info);
        assert_eq!(Npc::from_node(200_000, &bad).link, None);
    }
}
