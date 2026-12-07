//! EasyComparer 차이 골든(`golden/compare/`) — CHR-11.
//!
//! 같은 픽스처를 두 버전으로 만들어 **차이 목록의 순서·분류·문구**를 바이트로 고정한다.
//! 다시 만들려면:
//!
//! ```text
//! WCR_UPDATE_GOLDEN=1 cargo test -p wcr-core --test golden_compare
//! cargo xtask verify-golden --update
//! ```

// 테스트 코드다: 실패는 panic으로, 다시 만들기는 표준출력으로 알린다.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::print_stdout
)]

use std::path::PathBuf;

use wcr_core::chara::{Gear, Item, Mob, Npc, Skill};
use wcr_core::compare::chara::{diff_gear, diff_item, diff_mob, diff_npc, diff_skill};
use wcr_wz::{WzNode, WzValue};

fn golden_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../golden/compare")
}

fn check(name: &str, actual: String) {
    let dir = golden_dir();
    let path = dir.join(name);
    if std::env::var("WCR_UPDATE_GOLDEN").is_ok() {
        std::fs::create_dir_all(&dir).expect("golden dir");
        std::fs::write(&path, &actual).expect("golden write");
        println!("골든 갱신: {}", path.display());
        return;
    }
    let expected = std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("{}를 읽지 못했다: {error}", path.display()));
    assert_eq!(actual, expected, "{name}이 골든과 다르다");
}

fn gear_node(props: &[(&str, i32)]) -> WzNode {
    let mut node = WzNode::directory("01002000.img");
    let mut info = WzNode::directory("info");
    for (name, value) in props {
        info.push(WzNode::int(*name, *value));
    }
    node.push(info);
    node
}

#[test]
fn gear_diff_matches_golden() {
    let old = Gear::from_node(
        1_002_000,
        &gear_node(&[
            ("reqLevel", 10),
            ("incSTR", 3),
            ("incPAD", 7),
            ("incPDD", 12),
            ("tuc", 7),
            ("incMHP", 15),
        ]),
    )
    .expect("old gear");
    let new = Gear::from_node(
        1_002_000,
        &gear_node(&[
            ("reqLevel", 10),
            ("incSTR", 5),
            ("incPAD", 9),
            ("incPDD", 9),
            ("tuc", 8),
        ]),
    )
    .expect("new gear");
    check(
        "gear_diff.txt",
        format!("{}\n", diff_gear(&old, &new, "빨간 모자").plain_text()),
    );
}

#[test]
fn item_diff_matches_golden() {
    let mut old_node = WzNode::directory("02000000.img");
    let mut old_info = WzNode::directory("info");
    old_info.push(WzNode::int("price", 100));
    old_info.push(WzNode::int("tradeBlock", 1));
    old_node.push(old_info);
    let mut new_node = WzNode::directory("02000000.img");
    let mut new_info = WzNode::directory("info");
    new_info.push(WzNode::int("price", 120));
    new_info.push(WzNode::string("samplePath", "Effect/BasicEff.img/levelup"));
    new_node.push(new_info);

    let old = Item::from_node(2_000_000, &old_node).expect("old item");
    let new = Item::from_node(2_000_000, &new_node).expect("new item");
    check(
        "item_diff.txt",
        format!("{}\n", diff_item(&old, &new, "빨간 포션").plain_text()),
    );
}

fn skill_node(damage: &str, attack_count: &str) -> WzNode {
    let mut node = WzNode::directory("1001002.img");
    let mut common = WzNode::directory("common");
    common.push(WzNode::string("maxLevel", "10"));
    common.push(WzNode::string("damage", damage));
    common.push(WzNode::string("attackCount", attack_count));
    common.push(WzNode::new("lt0", WzValue::Vector { x: -100, y: -100 }));
    common.push(WzNode::new("rb0", WzValue::Vector { x: 100, y: 100 }));
    node.push(common);
    let mut action = WzNode::directory("action");
    action.push(WzNode::string("0", "swingO1"));
    node.push(action);
    node
}

#[test]
fn skill_diff_matches_golden() {
    let old = Skill::from_node(1_001_002, &skill_node("x * 10", "2"));
    let new = Skill::from_node(1_001_002, &skill_node("x * 12", "3"));
    check(
        "skill_diff.txt",
        format!(
            "{}\n",
            diff_skill(&old, &new, 5, "테스트 스킬").plain_text()
        ),
    );
}

#[test]
fn skill_diff_detects_lt_rb_area_changes() {
    let old = Skill::from_node(1_001_002, &skill_node("x * 10", "2"));
    let mut new_node = skill_node("x * 10", "2");
    if let Some(common) = new_node.find_mut("common") {
        if let Some(lt) = common.find_mut("lt0") {
            lt.value = WzValue::Vector { x: -150, y: -100 };
        }
        if let Some(rb) = common.find_mut("rb0") {
            rb.value = WzValue::Vector { x: 150, y: 120 };
        }
    }
    let new = Skill::from_node(1_001_002, &new_node);
    let diff = diff_skill(&old, &new, 5, "테스트 스킬");
    let area = diff.find("area0").expect("area0 diff");
    assert_eq!(area.label, "범위0");
    assert_eq!(
        area.old.as_deref(),
        Some("좌 -100, 우 100, 상 -100, 하 100")
    );
    assert_eq!(
        area.new.as_deref(),
        Some("좌 -150, 우 150, 상 -100, 하 120")
    );
}

fn mob_node(level: i32, hp: i32, elem: &str, boss: bool) -> WzNode {
    let mut node = WzNode::directory("0100000.img");
    let mut info = WzNode::directory("info");
    info.push(WzNode::int("level", level));
    info.push(WzNode::int("maxHP", hp));
    info.push(WzNode::string("elemAttr", elem));
    info.push(WzNode::int("boss", i32::from(boss)));
    info.push(WzNode::int("exp", 15));
    node.push(info);
    node
}

#[test]
fn mob_diff_matches_golden() {
    let old = Mob::from_node(1_000_000, &mob_node(3, 100, "F1", false));
    let new = Mob::from_node(1_000_000, &mob_node(4, 120, "F2", true));
    check(
        "mob_diff.txt",
        format!("{}\n", diff_mob(&old, &new, "달팽이").plain_text()),
    );
}

#[test]
fn npc_diff_matches_golden() {
    let mut old_node = WzNode::directory("0100100.img");
    let mut old_info = WzNode::directory("info");
    old_info.push(WzNode::int("shop", 1));
    old_node.push(old_info);

    let mut new_node = WzNode::directory("0100100.img");
    let mut new_info = WzNode::directory("info");
    new_info.push(WzNode::int("shop", 0));
    new_info.push(WzNode::int("link", 9_000_000));
    new_node.push(new_info);

    let old = Npc::from_node(1_001_000, &old_node);
    let new = Npc::from_node(1_001_000, &new_node);
    check(
        "npc_diff.txt",
        format!("{}\n", diff_npc(&old, &new, "상점 NPC").plain_text()),
    );
}
