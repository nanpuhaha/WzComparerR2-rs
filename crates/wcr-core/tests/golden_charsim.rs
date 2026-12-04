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
use wcr_core::chara::text::{SignFlag, gear_prop_string};
use wcr_core::chara::tooltip::{gear_card, item_card};
use wcr_core::string_linker::{StringLinker, StringResult, StringTable};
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
