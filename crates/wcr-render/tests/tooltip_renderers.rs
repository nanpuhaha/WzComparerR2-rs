//! 툴팁 렌더러 11종의 **픽셀 골든**(이슈 #32).
//!
//! 카드 11종 + 전용 장비 카드를 `wcr-render`의 CPU 페인터로 그려 크기와 FNV-1a 64 체크섬을
//! `golden/charasim/renderer_checksums.txt`와 비교한다. 글리프는 [`StubGlyphSource`](글자당
//! 6.6px)라 폰트 없이도 결정적이다.
//!
//! ```text
//! WCR_UPDATE_GOLDEN=1 cargo test -p wcr-render --test tooltip_renderers
//! cargo xtask verify-golden --update
//! ```
//!
//! `wcr-app`에 두지 않는 이유: 페인터는 이 크레이트의 것이고, 앱 테스트는 링크가 무거워
//! 2코어 환경에서 돌지 않는다(브리프가 허용한 `cargo check` + CI 대체 경로).
//! `wcr-wz`는 **개발 의존성**으로만 쓴다(테스트 픽스처 전용 — 아키텍처 규칙에 같은 이유를 적었다).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::PathBuf;

use wcr_core::chara::cashpackage::{CashPackage, Commodity};
use wcr_core::chara::tooltip::{
    AchievementSources, CashPackageSources, DamageSkinSources, FamiliarSources, MapSources,
    QuestSources, QuestState, TooltipCard, WorldArchiveLines, achievement_card_with,
    cashpackage_card_with, damageskin_card_with, exclusive_equip_card, familiar_card_with,
    help_card, map_card_with, morph_card_with, quest_card_with, reactor_card_with, recipe_card,
    world_archive_card,
};
use wcr_core::chara::{
    Achievement, DamageSkin, ExclusiveEquip, Familiar, Map, Morph, Quest, Reactor, Recipe,
    TooltipHelp,
};
use wcr_core::string_linker::{StringLinker, StringResult, StringTable};
use wcr_render::tooltip::{PaintOptions, StubGlyphSource, paint_card};

fn golden_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../golden/charasim")
}

fn fnv1a64(bytes: &[u8]) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

fn linker() -> StringLinker {
    let mut linker = StringLinker::new();
    for (table, id, name) in [
        (StringTable::Eqp, 1_002_000, "빨간 모자"),
        (StringTable::Item, 2_000_000, "빨간 포션"),
        (StringTable::Item, 4_000_000, "달팽이의 껍질"),
        (StringTable::Mob, 100_100, "달팽이"),
        (StringTable::Npc, 9_000_000, "로저"),
        (StringTable::FamiliarSkill, 800_000, "HP 회복"),
        (StringTable::Achievement, 1, "첫 업적"),
        (StringTable::Quest, 1234, "첫 퀘스트"),
    ] {
        linker.insert(
            table,
            id,
            StringResult {
                name: name.to_owned(),
                ..StringResult::default()
            },
        );
    }
    linker
}

fn quest() -> Quest {
    let mut node = wcr_wz::WzNode::directory("1234.img");
    let mut info = wcr_wz::WzNode::directory("QuestInfo");
    info.push(wcr_wz::WzNode::string("name", "첫 퀘스트"));
    info.push(wcr_wz::WzNode::string("summary", "달팽이를 잡아 보자."));
    info.push(wcr_wz::WzNode::string(
        "0",
        "#p9000000#에게 가서 #t2000000#을 받아라.\\n#o100100# 처치",
    ));
    info.push(wcr_wz::WzNode::string("1", "#a12341# 마리를 잡았다."));
    node.push(info);
    let mut check = wcr_wz::WzNode::directory("Check");
    let mut zero = wcr_wz::WzNode::directory("0");
    zero.push(wcr_wz::WzNode::int("lvmin", 10));
    check.push(zero);
    let mut one = wcr_wz::WzNode::directory("1");
    let mut mob = wcr_wz::WzNode::directory("mob");
    let mut mob0 = wcr_wz::WzNode::directory("0");
    mob0.push(wcr_wz::WzNode::int("id", 100_100));
    mob0.push(wcr_wz::WzNode::int("count", 5));
    mob.push(mob0);
    one.push(mob);
    one.push(wcr_wz::WzNode::int("npc", 9_000_000));
    check.push(one);
    node.push(check);
    Quest::from_node(&node).expect("quest")
}

/// 렌더러 11종 + 전용 장비 카드(이슈 #32가 옮긴 것).
fn renderer_cards() -> Vec<(&'static str, TooltipCard)> {
    let linker = linker();
    let mut cards = Vec::new();

    let mut achievement_node = wcr_wz::WzNode::directory("1.img");
    let mut info = wcr_wz::WzNode::directory("info");
    info.push(wcr_wz::WzNode::int("score", 30));
    let mut ui = wcr_wz::WzNode::directory("uiType");
    ui.push(wcr_wz::WzNode::string("uiForm", "all"));
    info.push(ui);
    achievement_node.push(info);
    let mut mission = wcr_wz::WzNode::directory("mission");
    let mut first = wcr_wz::WzNode::directory("0");
    first.push(wcr_wz::WzNode::string("name", "레벨 200 달성"));
    mission.push(first);
    achievement_node.push(mission);
    let achievement = Achievement::from_node(&achievement_node).expect("achievement");
    cards.push((
        "achievement",
        achievement_card_with(&achievement, &linker, &AchievementSources::default()),
    ));

    for (state, name) in [
        (QuestState::Available, "quest_available"),
        (QuestState::InProgress, "quest_progress"),
        (QuestState::Completed, "quest_completed"),
    ] {
        cards.push((
            name,
            quest_card_with(
                &quest(),
                &linker,
                &QuestSources {
                    state,
                    ..QuestSources::default()
                },
            ),
        ));
    }

    let mut map_node = wcr_wz::WzNode::directory("100000000.img");
    let mut map_info = wcr_wz::WzNode::directory("info");
    map_info.push(wcr_wz::WzNode::int("barrier", 20));
    map_info.push(wcr_wz::WzNode::string("bgm", "Bgm00/GoPicnic"));
    map_node.push(map_info);
    let mut life = wcr_wz::WzNode::directory("life");
    let mut mob = wcr_wz::WzNode::directory("0");
    mob.push(wcr_wz::WzNode::string("type", "m"));
    mob.push(wcr_wz::WzNode::int("id", 100_100));
    life.push(mob);
    map_node.push(life);
    let map = Map::from_node(&map_node).expect("map");
    cards.push(("map", map_card_with(&map, &linker, &MapSources::default())));

    let mut familiar_node = wcr_wz::WzNode::directory("1000.img");
    let mut familiar_info = wcr_wz::WzNode::directory("info");
    familiar_info.push(wcr_wz::WzNode::int("MobID", 100_100));
    let mut skill = wcr_wz::WzNode::directory("skill");
    skill.push(wcr_wz::WzNode::int("id", 800_000));
    familiar_info.push(skill);
    familiar_node.push(familiar_info);
    let familiar = Familiar::from_node(&familiar_node).expect("familiar");
    cards.push((
        "familiar",
        familiar_card_with(&familiar, &linker, &FamiliarSources::default()),
    ));

    let mut skin_node = wcr_wz::WzNode::directory("7");
    let mut no_custom = wcr_wz::WzNode::directory("NoCustom");
    no_custom.push(wcr_wz::WzNode::string("customType", "hangul"));
    skin_node.push(no_custom);
    let skin = DamageSkin::from_node(&skin_node).expect("skin");
    cards.push((
        "damageskin",
        damageskin_card_with(&skin, &DamageSkinSources::default()),
    ));

    let mut package_node = wcr_wz::WzNode::directory("9999");
    package_node.push(wcr_wz::WzNode::string("name", "스타터 패키지"));
    let mut sn = wcr_wz::WzNode::directory("SN");
    sn.push(wcr_wz::WzNode::int("0", 100));
    package_node.push(sn);
    let package = CashPackage::from_node(&package_node, Some(&package_node)).expect("package");
    cards.push((
        "cashpackage",
        cashpackage_card_with(
            &package,
            &linker,
            &CashPackageSources {
                commodities: vec![Commodity {
                    sn: 100,
                    item_id: 2_000_000,
                    count: 3,
                    price: 500,
                    ..Commodity::default()
                }],
                ..CashPackageSources::default()
            },
        ),
    ));

    let mut recipe_node = wcr_wz::WzNode::directory("92000000");
    let mut target = wcr_wz::WzNode::directory("target");
    let mut target0 = wcr_wz::WzNode::directory("0");
    target0.push(wcr_wz::WzNode::int("item", 2_000_000));
    target0.push(wcr_wz::WzNode::int("count", 1));
    target0.push(wcr_wz::WzNode::int("probWeight", 100));
    target.push(target0);
    recipe_node.push(target);
    let mut materials = wcr_wz::WzNode::directory("recipe");
    let mut material = wcr_wz::WzNode::directory("0");
    material.push(wcr_wz::WzNode::int("item", 4_000_000));
    material.push(wcr_wz::WzNode::int("count", 10));
    materials.push(material);
    recipe_node.push(materials);
    let recipe = Recipe::from_node(&recipe_node).expect("recipe");
    cards.push(("recipe", recipe_card(&recipe, &linker)));

    let mut reactor_node = wcr_wz::WzNode::directory("1000.img");
    let mut reactor_info = wcr_wz::WzNode::directory("info");
    reactor_info.push(wcr_wz::WzNode::string("viewName", "나무 상자"));
    reactor_node.push(reactor_info);
    reactor_node.push(wcr_wz::WzNode::string("action", "hit"));
    let reactor = Reactor::from_node(&reactor_node).expect("reactor");
    cards.push(("reactor", reactor_card_with(&reactor, None)));

    let morph = Morph::from_node(&wcr_wz::WzNode::directory("0001.img")).expect("morph");
    cards.push(("morph", morph_card_with(&morph, None)));

    cards.push((
        "help",
        help_card(&TooltipHelp::new(
            "강화 안내",
            "강화는 {0}회까지 가능합니다.",
        )),
    ));

    cards.push((
        "world_archive",
        world_archive_card(&WorldArchiveLines {
            world_archive: Some("아카이브 설명\\n둘째 줄".to_owned()),
            monster_book: Some("몬스터북 설명".to_owned()),
            npc_quote: Some("대사 하나".to_owned()),
        }),
    ));

    let equip = ExclusiveEquip {
        info: Some("전용 장비".to_owned()),
        items: vec![1_002_000],
        msg: Some("함께 착용하면 효과가 있다.".to_owned()),
    };
    cards.push(("exclusive_equip", exclusive_equip_card(&equip, &linker)));
    cards
}

#[test]
fn renderer_cards_have_png_checksums() {
    let mut report = String::new();
    for (name, card) in renderer_cards() {
        let image = paint_card(&card, &StubGlyphSource, &PaintOptions::default());
        assert!(
            image.width > 0 && image.height > 0,
            "{name}: 빈 카드가 나왔다"
        );
        report.push_str(&format!(
            "{name} {}x{} fnv1a64={:016x}\n",
            image.width,
            image.height,
            fnv1a64(&image.pixels)
        ));
    }

    let dir = golden_dir();
    let path = dir.join("renderer_checksums.txt");
    if std::env::var("WCR_UPDATE_GOLDEN").is_ok() {
        std::fs::create_dir_all(&dir).expect("golden dir");
        std::fs::write(&path, &report).expect("golden write");
        return;
    }
    let expected = std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("{}를 읽지 못했다: {error}", path.display()));
    assert_eq!(report, expected, "렌더러 픽셀 체크섬이 골든과 다르다");
}
