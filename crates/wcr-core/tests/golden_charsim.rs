//! CharaSim 툴팁 카드 골든(`golden/charasim/`).
//!
//! 카드의 **줄 순서와 문구**를 바이트로 고정한다(ADR 0013: 픽셀 동일성은 Slice 2에서
//! `CharaSimResource` 프레임과 함께). 다시 만들려면:
//!
//! ```text
//! WCR_UPDATE_GOLDEN=1 cargo test -p wcr-core --test golden_charsim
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

use wcr_core::chara::Item;
use wcr_core::chara::gear::{Gear, GearGrade};
use wcr_core::chara::gear_prop::GearPropType;
use wcr_core::chara::potential::{OptionRef, Potential};
use wcr_core::chara::setitem::SetItem;
use wcr_core::chara::skill::Skill;
use wcr_core::chara::text::{SignFlag, gear_prop_string};
use wcr_core::chara::tooltip::{
    GearCardSources, gear_card, gear_card_with_sources, item_card, mob_card, npc_card,
    setitem_card, skill_card,
};
use wcr_core::chara::{Mob, Npc};
use wcr_core::string_linker::{SkillText, StringLinker, StringResult, StringTable};
use wcr_wz::WzNode;

fn golden_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../golden/charasim")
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

fn linker() -> StringLinker {
    let mut linker = StringLinker::new();
    linker.insert(
        StringTable::Eqp,
        1_002_000,
        StringResult {
            name: "빨간 모자".to_owned(),
            desc: None,
            ..StringResult::default()
        },
    );
    linker.insert(
        StringTable::Item,
        2_000_000,
        StringResult {
            name: "빨간 포션".to_owned(),
            desc: Some("HP를 50 회복한다.".to_owned()),
            ..StringResult::default()
        },
    );
    linker
}

fn gear_node() -> WzNode {
    let mut node = WzNode::directory("01002000.img");
    let mut info = WzNode::directory("info");
    for (name, value) in [
        ("reqLevel", 10),
        ("reqSTR", 20),
        ("reqDEX", 0),
        ("reqINT", 0),
        ("reqLUK", 0),
        ("incSTR", 3),
        ("incDEX", 1),
        ("incMHP", 15),
        ("incPAD", 7),
        ("incPDD", 12),
        ("tuc", 7),
        ("tradeBlock", 1),
        ("fixedGrade", 2),
    ] {
        info.push(WzNode::int(name, value));
    }
    node.push(info);
    node
}

#[test]
fn gear_tooltip_card_matches_golden() {
    let gear = Gear::from_node(1_002_000, &gear_node()).expect("gear");
    let card = gear_card(&gear, &linker());
    check("gear_card.txt", format!("{}\n", card.plain_text()));
}

#[test]
fn gear_tooltip_plain_text_matches_golden() {
    let gear = Gear::from_node(1_002_000, &gear_node()).expect("gear");
    let card = gear_card(&gear, &linker());
    // 평문은 "화면에 보이는 글자"의 정본이다(마크업·색 제외).
    let mut text = String::new();
    for block in &card.blocks {
        text.push_str(&format!("{block:?}\n"));
    }
    check("gear_blocks.txt", text);
}

#[test]
fn item_tooltip_card_matches_golden() {
    let mut node = WzNode::directory("02000000.img");
    let mut info = WzNode::directory("info");
    info.push(WzNode::int("price", 100));
    info.push(WzNode::int("tradeBlock", 1));
    node.push(info);
    let item = Item::from_node(2_000_000, &node).expect("item");
    let card = item_card(&item, &linker());
    check("item_card.txt", format!("{}\n", card.plain_text()));
}

#[test]
fn item_string_helper_subset_matches_golden() {
    let mut text = String::new();
    for prop in [
        GearPropType::IncStr,
        GearPropType::IncStRr,
        GearPropType::IncPad,
        GearPropType::IncMhp,
        GearPropType::BdR,
        GearPropType::ImdR,
        GearPropType::DamR,
        GearPropType::IncCr,
        GearPropType::IncCDr,
        GearPropType::IncArc,
        GearPropType::IncAut,
        GearPropType::IncAllStatIncMhp25,
        GearPropType::TradeBlock,
        GearPropType::AccountSharable,
        GearPropType::CuttableCount,
        GearPropType::Etuc,
    ] {
        let line = gear_prop_string(prop, 12, SignFlag::Auto)
            .unwrap_or_else(|| format!("(없음: {})", prop.original_name()));
        text.push_str(&format!("{}\t{}\n", prop.original_name(), line));
    }
    check("gear_prop_strings.txt", text);
}

#[test]
fn gear_potential_flame_scroll_card_matches_golden() {
    let mut node = gear_node();
    let info = node.find_mut("info").expect("info");
    let mut option = WzNode::directory("option");
    let mut first = WzNode::directory("0");
    first.push(WzNode::int("option", 4_030_000));
    first.push(WzNode::int("level", 3));
    option.push(first);
    info.push(option);
    let mut addition = WzNode::directory("addition");
    let mut statinc = WzNode::directory("statinc");
    statinc.push(WzNode::int("incSTR", 5));
    addition.push(statinc);
    info.push(addition);
    let mut gear = Gear::from_node(1_002_000, &node).expect("gear");
    gear.star = 3;
    gear.scroll_up = 2;
    let sources = GearCardSources {
        icon: None,
        potentials: vec![Potential::new(4_030_000, "STR : +12, DEX : +6")],
        additional_potentials: Vec::new(),
    };
    let card = gear_card_with_sources(&gear, &linker(), &sources);
    check(
        "gear_potential_card.txt",
        format!("{}\n", card.plain_text()),
    );
}

#[test]
fn grade_labels_match_upstream() {
    let mut text = String::new();
    for grade in [
        GearGrade::C,
        GearGrade::B,
        GearGrade::A,
        GearGrade::S,
        GearGrade::Ss,
        GearGrade::Special,
    ] {
        text.push_str(&format!(
            "{:?}\t{}\n",
            grade,
            grade.label().unwrap_or("(없음)")
        ));
    }
    check("gear_grades.txt", text);
}

// ---------------------------------------------------------------------------
// Slice 2 — 스킬·몹·NPC·세트 카드
// ---------------------------------------------------------------------------

fn chara_linker() -> StringLinker {
    let mut linker = linker();
    linker.insert(
        StringTable::Mob,
        100_100,
        StringResult {
            name: "달팽이".to_owned(),
            ..StringResult::default()
        },
    );
    linker.insert(
        StringTable::Npc,
        200_000,
        StringResult {
            name: "로저".to_owned(),
            ..StringResult::default()
        },
    );
    linker
}

#[test]
fn skill_tooltip_card_matches_golden() {
    let mut node = WzNode::directory("1001002");
    let mut common = WzNode::directory("common");
    common.push(WzNode::int("maxLevel", 10));
    common.push(WzNode::string("x", "x * 2"));
    node.push(common);
    let mut levels = WzNode::directory("level");
    let mut first = WzNode::directory("1");
    first.push(WzNode::int("x", 2));
    levels.push(first);
    let mut second = WzNode::directory("2");
    second.push(WzNode::int("x", 5));
    levels.push(second);
    node.push(levels);
    let skill = Skill::from_node(1_001_002, &node);
    // ADR 0014 D3: `%`는 값 뒤에서도 지우지 않고, `#c…#` 마크업은 강조로 남는다.
    let text = SkillText {
        name: "슬래시 블러스트".to_owned(),
        desc: Some("전방을 공격한다.".to_owned()),
        h: vec![
            "공격력 #x% 증가".to_owned(),
            "공격력 #x% 증가, #c추가 피해# 효과".to_owned(),
        ],
        ..SkillText::default()
    };
    // 1레벨·2레벨(다음레벨 없음)·0레벨(다음레벨 1)을 한 파일에 고정한다.
    let mut out = String::new();
    for level in [1, 2, 0] {
        out.push_str(&format!(
            "## 레벨 {level}\n{}\n",
            skill_card(&skill, Some(&text), level, &chara_linker()).plain_text()
        ));
    }
    check("skill_card.txt", out);
}

#[test]
fn mob_tooltip_card_matches_golden() {
    let mut node = WzNode::directory("0100100.img");
    let mut info = WzNode::directory("info");
    info.push(WzNode::int("level", 10));
    info.push(WzNode::int("maxHP", 1_250));
    info.push(WzNode::int("maxMP", 30));
    info.push(WzNode::int("PADamage", 30));
    info.push(WzNode::int("MADamage", 12));
    info.push(WzNode::int("PDDamage", 5));
    info.push(WzNode::int("PDRate", 10));
    info.push(WzNode::int("acc", 40));
    info.push(WzNode::int("eva", 2));
    info.push(WzNode::int("pushed", 1_500));
    info.push(WzNode::int("exp", 12));
    info.push(WzNode::string("elemAttr", "F1P2"));
    info.push(WzNode::int("boss", 1));
    // `bodyAttack = 1`인 몹에만 "[바디어택]"이 붙는다(예전 조건은 반전되어 있었다).
    info.push(WzNode::int("bodyAttack", 1));
    node.push(info);
    let mob = Mob::from_node(100_100, &node);
    let card = mob_card(&mob, &chara_linker(), None, &[]);
    check("mob_card.txt", format!("{}\n", card.plain_text()));
}

#[test]
fn npc_tooltip_card_matches_golden() {
    let mut node = WzNode::directory("0200000.img");
    let mut info = WzNode::directory("info");
    info.push(WzNode::int("shop", 1));
    node.push(info);
    let npc = Npc::from_node(200_000, &node);
    let card = npc_card(
        &npc,
        &chara_linker(),
        None,
        &[(100_000_000, Some("헤네시스 : 헤네시스".to_owned()))],
    );
    check("npc_card.txt", format!("{}\n", card.plain_text()));
}

#[test]
fn setitem_tooltip_card_matches_golden() {
    let mut node = WzNode::directory("1000");
    node.push(WzNode::string("setItemName", "빨간 세트"));
    node.push(WzNode::int("completeCount", 3));
    let mut item_ids = WzNode::directory("ItemID");
    let mut cap = WzNode::directory("0");
    cap.push(WzNode::string("representName", "빨간 모자"));
    cap.push(WzNode::string("typeName", "모자"));
    cap.push(WzNode::int("0", 1_002_000));
    item_ids.push(cap);
    node.push(item_ids);
    let mut effects = WzNode::directory("Effect");
    let mut three = WzNode::directory("3");
    three.push(WzNode::int("incSTR", 5));
    let mut option = WzNode::directory("Option");
    let mut first = WzNode::directory("0");
    first.push(WzNode::int("option", 4_030_000));
    first.push(WzNode::int("level", 3));
    option.push(first);
    three.push(option);
    effects.push(three);
    node.push(effects);
    let set = SetItem::from_node(1_000, &node);
    let lookup = |_option: OptionRef| Some(Potential::new(4_030_000, "STR : +12"));
    let card = setitem_card(&set, &chara_linker(), &lookup);
    check("setitem_card.txt", format!("{}\n", card.plain_text()));
}
