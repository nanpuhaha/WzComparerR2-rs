//! 포탈 연결 그래프와 지역 코드 (MAP-12 부분) — 원본 `MapData.LoadPortal`의 `Graph.img` 읽기.
//!
//! 포탈의 `tm`은 바로 다음 맵 하나지만, 원본은 `Map/Map/Graph.img`로 **여러 맵을 건너가는**
//! 연결(예: 마을 포탈 → 여러 사냥터)을 툴팁에 보여 준다. 구조는 이렇다:
//!
//! ```text
//! Graph.img/<맵ID/10000000 두 자리>/<맵ID 9자리>/portal/<n>/portalNum  (이 맵의 포탈 번호)
//!                                                        /targetMap  (건너갈 맵 ID)
//! ```
//!
//! 실제 데이터에는 `<맵ID/10000000>` 자리가 맞지 않는 맵도 있어, 원본은 못 찾으면 모든 자식에서
//! `<맵ID>`를 훑는다. 여기서도 같은 순서로 본다.
//!
//! `AreaCode.img`는 지역 코드 → 지역 이름 표다(예: `100` → 헤네시스 지역). 맵 ID의 앞 세 자리
//! (`id / 1_000_000`)가 지역 코드다.

use wcr_wz::WzNode;

use super::{int_of, text_of};

/// 포탈 하나의 연결(원본 `PortalItem.GraphTargetMap`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PortalGraph {
    /// `portalNum` — 이 맵의 포탈 번호.
    pub portal_num: i32,
    /// `targetMap` — 건너갈 맵 ID.
    pub target_map: i32,
}

/// `Graph.img` 루트에서 맵 하나의 포탈 연결을 읽는다.
///
/// 원본과 같이 `<맵ID/10000000>` 자리를 먼저 보고, 없으면 모든 자식에서 `<맵ID>`를 찾는다.
#[must_use]
pub fn graph_portals(root: &WzNode, map_id: i32) -> Vec<PortalGraph> {
    if map_id < 0 {
        return Vec::new();
    }
    let name = format!("{map_id:09}");
    let directory = map_id / 10_000_000;
    let map_node = root
        .find(&format!("{directory:02}"))
        .and_then(|group| group.find(&name))
        .or_else(|| root.children.iter().find_map(|child| child.find(&name)));
    let Some(portal_node) = map_node.and_then(|node| node.find("portal")) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in &portal_node.children {
        let (Some(portal_num), Some(target_map)) = (
            int_of(entry.find("portalNum")),
            int_of(entry.find("targetMap")),
        ) else {
            continue;
        };
        out.push(PortalGraph {
            portal_num,
            target_map,
        });
    }
    out
}

/// `AreaCode.img` 루트에서 (지역 코드, 이름) 목록을 읽는다.
///
/// 이름은 자식 값이 문자열인 경우(`AreaCode.img/<코드>`)와 `name` 자식인 경우를 모두 받는다.
#[must_use]
pub fn area_codes(root: &WzNode) -> Vec<(i32, String)> {
    root.children
        .iter()
        .filter_map(|child| {
            let code = child.name.parse().ok()?;
            let name = text_of(Some(child)).or_else(|| text_of(child.find("name")))?;
            (!name.is_empty()).then_some((code, name))
        })
        .collect()
}

/// 맵 ID의 지역 코드(앞 세 자리).
#[must_use]
pub const fn area_code_of(map_id: i32) -> i32 {
    map_id / 1_000_000
}

/// 지역 코드로 이름을 찾는다.
#[must_use]
pub fn area_name(codes: &[(i32, String)], map_id: i32) -> Option<&str> {
    if map_id < 0 {
        return None;
    }
    let code = area_code_of(map_id);
    codes
        .iter()
        .find(|(candidate, _)| *candidate == code)
        .map(|(_, name)| name.as_str())
}

#[cfg(test)]
mod tests {
    use wcr_wz::WzNode;

    use super::{area_code_of, area_codes, area_name, graph_portals};

    fn graph_root() -> WzNode {
        let mut root = WzNode::directory("Graph.img");
        // 100000000의 자리는 `100000000 / 10_000_000 = "10"`이다 — 올바른 자리에 둔다.
        let mut group = WzNode::directory("10");
        let mut map = WzNode::directory("100000000");
        let mut portal = WzNode::directory("portal");
        let mut first = WzNode::directory("0");
        first.push(WzNode::int("portalNum", 0));
        first.push(WzNode::int("targetMap", 100_000_001));
        let mut second = WzNode::directory("1");
        second.push(WzNode::int("portalNum", 3));
        second.push(WzNode::int("targetMap", 100_000_002));
        let mut broken = WzNode::directory("2");
        broken.push(WzNode::int("portalNum", 4));
        portal.push(first);
        portal.push(second);
        portal.push(broken);
        map.push(portal);
        group.push(map);
        root.push(group);
        // 자리(`<id/10000000>`)가 틀린 맵을 이웃 자리에 둔다 — 원본의 폴백 경로를 본다.
        let mut wrong = WzNode::directory("02");
        let mut wrong_map = WzNode::directory("200000000");
        let mut wrong_portal = WzNode::directory("portal");
        let mut entry = WzNode::directory("0");
        entry.push(WzNode::int("portalNum", 1));
        entry.push(WzNode::int("targetMap", 200_000_005));
        wrong_portal.push(entry);
        wrong_map.push(wrong_portal);
        wrong.push(wrong_map);
        // 올바른 자리에 있는 같은 ID의 가짜 엔트리 — 기본(`/ 10_000_000`) 경로가 이기기 위해
        // 전부 선형 폴백으로 찾지 않는지 보는 대조군이다.
        let mut decoy_map = WzNode::directory("100000000");
        let mut decoy_portal = WzNode::directory("portal");
        let mut decoy_entry = WzNode::directory("0");
        decoy_entry.push(WzNode::int("portalNum", 0));
        decoy_entry.push(WzNode::int("targetMap", 100_000_099));
        decoy_portal.push(decoy_entry);
        decoy_map.push(decoy_portal);
        wrong.push(decoy_map);
        root.push(wrong);
        root
    }

    #[test]
    fn reads_portal_graph_entries() {
        let root = graph_root();
        // 자리에 맞게 둔 맵은 `map_id / 10_000_000` 기본 경로로 찾는다(다른 자리의 가짜
        // 엔트리를 집지 않는다).
        let entries = graph_portals(&root, 100_000_000);
        assert_eq!(entries.len(), 2);
        assert_eq!(
            entries[0],
            super::PortalGraph {
                portal_num: 0,
                target_map: 100_000_001
            }
        );
        assert_eq!(entries[1].portal_num, 3);
        assert!(!entries.iter().any(|entry| entry.target_map == 100_000_099));
        // 자리와 무관하게 다른 그룹의 맵도 찾는다(원본의 폴백).
        let fallback = graph_portals(&root, 200_000_000);
        assert_eq!(fallback.len(), 1);
        assert_eq!(fallback[0].target_map, 200_000_005);
        assert!(graph_portals(&root, 300_000_000).is_empty());
    }

    #[test]
    fn reads_area_codes_and_names() {
        let mut root = WzNode::directory("AreaCode.img");
        root.push(WzNode::string("100", "헤네시스"));
        let mut region = WzNode::directory("200");
        region.push(WzNode::string("name", "커닝시티"));
        root.push(region);
        let codes = area_codes(&root);
        assert_eq!(codes.len(), 2);
        assert_eq!(area_name(&codes, 100_000_000), Some("헤네시스"));
        assert_eq!(area_name(&codes, 200_040_000), Some("커닝시티"));
        assert_eq!(area_name(&codes, 300_000_000), None);
        assert_eq!(area_code_of(100_000_000), 100);

        let mut island_codes = codes;
        island_codes.push((0, "메이플 아일랜드".to_owned()));
        assert_eq!(area_name(&island_codes, 100), Some("메이플 아일랜드"));
        assert_eq!(area_name(&island_codes, -1), None);
        assert!(graph_portals(&root, -1).is_empty());
    }
}
