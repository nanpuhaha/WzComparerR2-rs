//! 데모용 WZ 트리.
//!
//! 실제 `WZ` 파일을 읽기 전(WZ-01)에도 UI·비교·툴팁 코드를 개발하고 테스트할 수 있도록,
//! `String.wz` / `Item.wz` 모양을 흉내 낸 고정 트리를 제공한다.
//! **게임 자산이 아니라 구조만 흉내 낸 더미 데이터다.**

use wcr_wz::{WzNode, WzValue};

/// 현재 버전 트리.
#[must_use]
pub fn demo_tree() -> WzNode {
    let mut root = WzNode::directory("KMS 1.2.403");

    let mut string_wz = WzNode::directory("String.wz");
    let mut mob_img = WzNode::directory("Mob.img");
    mob_img.push(WzNode::string("100100", "달팽이"));
    mob_img.push(WzNode::string("100101", "파란 달팽이"));
    mob_img.push(WzNode::new(
        "icon",
        WzValue::Pixels {
            width: 2,
            height: 2,
            data: vec![255; 16],
        },
    ));
    string_wz.push(mob_img);

    let mut item_img = WzNode::directory("Item.img");
    item_img.push(WzNode::string("200000", "빨간 포션"));
    string_wz.push(item_img);

    let mut item_wz = WzNode::directory("Item.wz");
    let mut consume = WzNode::directory("Consume");
    let mut potion = WzNode::directory("0200");
    let mut info = WzNode::directory("info");
    info.push(WzNode::int("reqLevel", 0));
    info.push(WzNode::int("tuc", 0));
    potion.push(info);
    consume.push(potion);
    item_wz.push(consume);

    root.push(string_wz);
    root.push(item_wz);
    root
}

/// 다음 버전 트리(비교 데모용). 값 하나 변경, 이름 하나 변경, 노드 하나 삭제, 노드 하나 추가.
#[must_use]
pub fn demo_tree_next() -> WzNode {
    let mut root = WzNode::directory("KMS 1.2.404");

    let mut string_wz = WzNode::directory("String.wz");
    let mut mob_img = WzNode::directory("Mob.img");
    mob_img.push(WzNode::string("100100", "달팽이"));
    mob_img.push(WzNode::string("100101", "푸른 달팽이")); // 이름 변경
    mob_img.push(WzNode::new(
        "icon",
        WzValue::Pixels {
            width: 2,
            height: 2,
            data: vec![255; 16],
        },
    ));
    mob_img.push(WzNode::string("100102", "빨간 달팽이")); // 추가
    string_wz.push(mob_img);
    // Item.img 는 삭제됨

    let mut item_wz = WzNode::directory("Item.wz");
    let mut consume = WzNode::directory("Consume");
    let mut potion = WzNode::directory("0200");
    let mut info = WzNode::directory("info");
    info.push(WzNode::int("reqLevel", 10)); // 값 변경
    info.push(WzNode::int("tuc", 0));
    potion.push(info);
    consume.push(potion);
    item_wz.push(consume);

    root.push(string_wz);
    root.push(item_wz);
    root
}

#[cfg(test)]
mod tests {
    use super::{demo_tree, demo_tree_next};

    #[test]
    fn demo_trees_are_not_empty() {
        assert!(demo_tree().node_count() > 5);
        assert!(demo_tree_next().node_count() > 5);
    }

    #[test]
    fn demo_trees_differ() {
        let differences = wcr_core::diff(&demo_tree(), &demo_tree_next());
        assert!(!differences.is_empty());
    }
}
