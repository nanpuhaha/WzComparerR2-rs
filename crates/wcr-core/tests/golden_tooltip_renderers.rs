//! 툴팁 렌더러 11종·`ItemStringHelper` 골든(`golden/charasim/`) — 이슈 #32.
//!
//! 원본 `CharaSimControl/` 렌더러의 **줄 순서와 문구**를 바이트로 고정한다. 그림은 넣지 않는다
//! (그림이 내용인 카드의 픽셀 골든은 `wcr-app/tests/charsim_slice5.rs`가 맡는다).
//!
//! 다시 만들려면:
//!
//! ```text
//! WCR_UPDATE_GOLDEN=1 cargo test -p wcr-core --test golden_tooltip_renderers
//! cargo xtask verify-golden --update
//! ```

// 테스트 코드다: 실패는 panic으로, 다시 만들기는 표준출력으로 알린다.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::print_stdout
)]

use std::collections::BTreeMap;
use std::path::PathBuf;

use wcr_core::chara::cashpackage::{CashPackage, Commodity};
use wcr_core::chara::equip::AstraSubWeaponInfo;
use wcr_core::chara::gear_prop::GearPropType;
use wcr_core::chara::gear_type::GearType;
use wcr_core::chara::item::ItemType;
use wcr_core::chara::item_prop::{ItemCoreSpecType, ItemPropType};
use wcr_core::chara::item_string::{
    SignFlag, astra_extra_job_req_string, attack_speed_string, extra_job_req_string,
    extra_job_req_string_for_spec_job, extra_job_req_string_list, fifth_job_name,
    gear_prop_diff_string, gear_prop_diff_string22, gear_prop_string, gear_prop_string22,
    gear_type_string, gear_type_text, item_category_name, item_core_spec_string, item_prop_string,
    job_name, mob_category_name, mob_skill_name, set_item_gear_type_string, skill_req_amount,
    to_cjk_number_expr, to_thousands_number_expr,
};
use wcr_core::chara::recipe::RecipePropType;
use wcr_core::chara::tooltip::{
    AchievementSources, CashPackageSources, DamageSkinSources, MapSources, QuestSources,
    QuestState, WorldArchiveLines, achievement_card_with, cashpackage_card_with,
    damageskin_card_with, exclusive_equip_card, familiar_card_with, help_card, map_card_with,
    morph_card_with, quest_card_with, reactor_card_with, recipe_card, world_archive_card,
};
use wcr_core::chara::{
    Achievement, DamageSkin, ExclusiveEquip, Familiar, Map, Morph, Quest, Reactor, Recipe,
    TooltipHelp,
};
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
    for (table, id, name) in [
        (StringTable::Eqp, 1_002_000, "빨간 모자"),
        (StringTable::Item, 2_000_000, "빨간 포션"),
        (StringTable::Item, 4_000_000, "달팽이의 껍질"),
        (StringTable::Mob, 100_100, "달팽이"),
        (StringTable::Npc, 9_000_000, "로저"),
        (StringTable::FamiliarSkill, 800_000, "HP 회복"),
        (StringTable::Achievement, 1, "첫 업적"),
        (StringTable::Quest, 1234, "첫 퀘스트"),
        (StringTable::Quest, 5678, "다음 퀘스트"),
    ] {
        linker.insert(
            table,
            id,
            StringResult {
                name: name.to_owned(),
                desc: None,
                extra: BTreeMap::new(),
            },
        );
    }
    let mut map_extra = BTreeMap::new();
    map_extra.insert("streetName".to_owned(), "빅토리아 아일랜드".to_owned());
    map_extra.insert("mapName".to_owned(), "헤네시스".to_owned());
    linker.insert(
        StringTable::Map,
        100_000_000,
        StringResult {
            name: "헤네시스".to_owned(),
            desc: Some("평화로운 마을이다.".to_owned()),
            extra: map_extra,
        },
    );
    linker
}

fn quest() -> Quest {
    let mut node = WzNode::directory("1234.img");
    let mut info = WzNode::directory("QuestInfo");
    info.push(WzNode::string("name", "첫 퀘스트"));
    info.push(WzNode::string("summary", "달팽이를 잡아 보자."));
    info.push(WzNode::string("demandSummary", "\"달팽이\"를 5마리 처치"));
    info.push(WzNode::string("placeSummary", "헤네시스 사냥터"));
    info.push(WzNode::string(
        "0",
        "#p9000000#에게 가서 #t2000000#을 받아라.\\n#o100100# 처치",
    ));
    info.push(WzNode::string("1", "#a12341# 마리를 잡았다."));
    info.push(WzNode::string(
        "2",
        "#p9000000#에게 돌아가 보상 #i4000000#을 받자.",
    ));
    // 보상은 `QuestInfo/reward`다(원본 `Quest.CreateFromNode`의 `case "reward"`) — 노드를 닫기 전에 넣는다.
    let mut reward = WzNode::directory("reward");
    reward.push(WzNode::int("exp", 100));
    reward.push(WzNode::int("meso", 500));
    // 보상 아이템은 `reward/item/<n>`이다(원본 `QuestReward.CreateFromNode`).
    let mut item_group = WzNode::directory("item");
    let mut item = WzNode::directory("0");
    item.push(WzNode::int("id", 2_000_000));
    item.push(WzNode::int("count", 3));
    item_group.push(item);
    reward.push(item_group);
    info.push(reward);
    node.push(info);
    let mut check = WzNode::directory("Check");
    let mut zero = WzNode::directory("0");
    zero.push(WzNode::int("lvmin", 10));
    check.push(zero);
    let mut one = WzNode::directory("1");
    let mut mob = WzNode::directory("mob");
    let mut mob0 = WzNode::directory("0");
    mob0.push(WzNode::int("id", 100_100));
    mob0.push(WzNode::int("count", 5));
    mob.push(mob0);
    one.push(mob);
    one.push(WzNode::int("npc", 9_000_000));
    check.push(one);
    node.push(check);
    let mut act = WzNode::directory("Act");
    let mut act1 = WzNode::directory("1");
    act1.push(WzNode::int("exp", 500));
    // `Act/1/item/<n>`·`Act/1/sp/<n>`(원본 `CreateFromAct1Node`).
    let mut items = WzNode::directory("item");
    let mut act_item = WzNode::directory("0");
    act_item.push(WzNode::int("id", 4_000_000));
    act_item.push(WzNode::int("count", 1));
    act_item.push(WzNode::int("prop", 400));
    act_item.push(WzNode::int("job", 0b101));
    act_item.push(WzNode::int("gender", 0));
    items.push(act_item);
    act1.push(items);
    let mut sps = WzNode::directory("sp");
    let mut sp = WzNode::directory("0");
    sp.push(WzNode::int("sp_value", 3));
    let mut jobs = WzNode::directory("job");
    jobs.push(WzNode::int("0", 112));
    jobs.push(WzNode::int("1", 122));
    sp.push(jobs);
    sps.push(sp);
    act1.push(sps);
    act1.push(WzNode::int("charismaEXP", 10));
    act.push(act1);
    node.push(act);
    Quest::from_node(&node).expect("quest")
}

#[test]
fn quest_card_golden() {
    let linker = linker();
    let quest = quest();
    let mut out = String::new();
    for (state, label) in [
        (QuestState::Available, "시작 가능"),
        (QuestState::InProgress, "진행 중"),
        (QuestState::Completed, "완료"),
    ] {
        let card = quest_card_with(
            &quest,
            &linker,
            &QuestSources {
                state,
                ..QuestSources::default()
            },
        );
        out.push_str(&format!("== {label} ==\n{}\n\n", card.plain_text()));
    }
    check("quest_card.txt", out);
}

#[test]
fn achievement_card_golden() {
    let mut node = WzNode::directory("1.img");
    let mut info = WzNode::directory("info");
    info.push(WzNode::int("score", 30));
    info.push(WzNode::string("difficulty", "hard"));
    let mut ui = WzNode::directory("uiType");
    ui.push(WzNode::string("uiForm", "all"));
    info.push(ui);
    let mut period = WzNode::directory("period");
    period.push(WzNode::string("start", "20261201000000"));
    period.push(WzNode::string("end", "20261231235959"));
    info.push(period);
    // 선행 업적은 `prior/values/<n>/achievement_id`다(원본 `case "prior"`).
    let mut prior = WzNode::directory("prior");
    let mut values = WzNode::directory("values");
    let mut value0 = WzNode::directory("0");
    value0.push(WzNode::int("achievement_id", 2));
    values.push(value0);
    prior.push(values);
    info.push(prior);
    node.push(info);
    let mut mission = WzNode::directory("mission");
    for (index, name) in [(0, "미션 하나"), (1, "미션 둘")] {
        let mut entry = WzNode::directory(index.to_string());
        entry.push(WzNode::string("name", name));
        mission.push(entry);
    }
    node.push(mission);
    let achievement = Achievement::from_node(&node).expect("achievement");
    let card = achievement_card_with(&achievement, &linker(), &AchievementSources::default());
    check("achievement_card.txt", card.plain_text());
}

#[test]
fn map_card_golden() {
    let mut node = WzNode::directory("100000000.img");
    let mut info = WzNode::directory("info");
    info.push(WzNode::int("barrier", 20));
    info.push(WzNode::string("bgm", "Bgm00/GoPicnic"));
    info.push(WzNode::string("mapMark", "Henesys"));
    node.push(info);
    let mut life = WzNode::directory("life");
    let mut mob = WzNode::directory("0");
    mob.push(WzNode::string("type", "m"));
    mob.push(WzNode::int("id", 100_100));
    life.push(mob);
    let mut npc = WzNode::directory("1");
    npc.push(WzNode::string("type", "n"));
    npc.push(WzNode::int("id", 9_000_000));
    life.push(npc);
    node.push(life);
    let map = Map::from_node(&node).expect("map");
    let mut sources = MapSources::default();
    sources.mob_levels.insert(100_100, 3);
    check(
        "map_card.txt",
        map_card_with(&map, &linker(), &sources).plain_text(),
    );
}

#[test]
fn familiar_card_golden() {
    let mut node = WzNode::directory("1000.img");
    let mut info = WzNode::directory("info");
    info.push(WzNode::int("MobID", 100_100));
    let mut skill = WzNode::directory("skill");
    skill.push(WzNode::int("id", 800_000));
    info.push(skill);
    node.push(info);
    let familiar = Familiar::from_node(&node).expect("familiar");
    check(
        "familiar_card.txt",
        familiar_card_with(
            &familiar,
            &linker(),
            &wcr_core::chara::tooltip::FamiliarSources::default(),
        )
        .plain_text(),
    );
}

#[test]
fn damageskin_card_golden() {
    let mut node = WzNode::directory("7");
    // `customType`은 `NoCustom`(또는 `effect/<n>/NoCustom`) 아래에 있다
    // (원본 `GetDamageSkinData`의 `case "NoCustom"`).
    let mut no_custom = WzNode::directory("NoCustom");
    no_custom.push(WzNode::string("customType", "hangul"));
    node.push(no_custom);
    node.push(WzNode::string("desc", "한글 단위로 표시된다."));
    let skin = DamageSkin::from_node(&node).expect("skin");
    check(
        "damageskin_card.txt",
        damageskin_card_with(
            &skin,
            &DamageSkinSources {
                number: 12_345_678,
                ..DamageSkinSources::default()
            },
        )
        .plain_text(),
    );
}

#[test]
fn cashpackage_card_golden() {
    let mut node = WzNode::directory("9999");
    node.push(WzNode::string("name", "스타터 패키지"));
    node.push(WzNode::string("desc", "처음 시작하는 분께."));
    let mut sn = WzNode::directory("SN");
    sn.push(WzNode::int("0", 100));
    sn.push(WzNode::int("1", 101));
    node.push(sn);
    let package = CashPackage::from_node(&node, Some(&node)).expect("package");
    let commodities = vec![
        Commodity {
            sn: 100,
            item_id: 2_000_000,
            count: 10,
            price: 500,
            original_price: 1_000,
            ..Commodity::default()
        },
        Commodity {
            sn: 101,
            item_id: 4_000_000,
            count: 1,
            price: 300,
            bonus: 1,
            period: 30,
            ..Commodity::default()
        },
    ];
    let package_commodity = Commodity {
        sn: 999,
        item_id: 9_999,
        term_start: 2_026_120_100,
        term_end: Some("20261231/235959".to_owned()),
        limit_max: 2,
        ..Commodity::default()
    };
    let sources = CashPackageSources {
        commodities,
        package_commodity: Some(package_commodity),
        ..CashPackageSources::default()
    };
    check(
        "cashpackage_card.txt",
        cashpackage_card_with(&package, &linker(), &sources).plain_text(),
    );
}

#[test]
fn recipe_card_golden() {
    let mut node = WzNode::directory("92000000");
    let mut target = WzNode::directory("target");
    let mut zero = WzNode::directory("0");
    zero.push(WzNode::int("item", 2_000_000));
    zero.push(WzNode::int("count", 1));
    zero.push(WzNode::int("probWeight", 60));
    target.push(zero);
    let mut one = WzNode::directory("1");
    one.push(WzNode::int("item", 1_002_000));
    one.push(WzNode::int("count", 1));
    one.push(WzNode::int("probWeight", 40));
    target.push(one);
    node.push(target);
    let mut recipe = WzNode::directory("recipe");
    let mut material = WzNode::directory("0");
    material.push(WzNode::int("item", 4_000_000));
    material.push(WzNode::int("count", 10));
    recipe.push(material);
    node.push(recipe);
    node.push(WzNode::int("reqSkillLevel", 5));
    let recipe = Recipe::from_node(&node).expect("recipe");
    let card = recipe_card(&recipe, &linker());
    let mut out = card.plain_text();
    out.push_str(&format!(
        "\n\n[조건] 요구 스킬 레벨 = {:?}\n",
        recipe.props.get(&RecipePropType::ReqSkillLevel)
    ));
    check("recipe_card.txt", out);
}

#[test]
fn reactor_morph_help_world_archive_goldens() {
    let mut node = WzNode::directory("1000.img");
    let mut info = WzNode::directory("info");
    info.push(WzNode::string("viewName", "나무 상자"));
    node.push(info);
    node.push(WzNode::string("action", "hit"));
    let reactor = Reactor::from_node(&node).expect("reactor");
    check(
        "reactor_card.txt",
        reactor_card_with(&reactor, None).plain_text(),
    );

    let mut node = WzNode::directory("0001.img");
    let mut info = WzNode::directory("info");
    info.push(WzNode::int("speed", 100));
    node.push(info);
    let morph = Morph::from_node(&node).expect("morph");
    check("morph_card.txt", morph_card_with(&morph, None).plain_text());

    check(
        "help_card.txt",
        help_card(&TooltipHelp::new(
            "강화 안내",
            "강화는 {0}회까지 가능합니다.\\n실패하면 하락합니다.",
        ))
        .plain_text(),
    );

    check(
        "world_archive_card.txt",
        world_archive_card(&WorldArchiveLines {
            world_archive: Some("아카이브 설명 첫줄\\n둘째 줄".to_owned()),
            monster_book: Some("몬스터북 설명".to_owned()),
            npc_quote: Some("대사 하나\\n대사 둘".to_owned()),
        })
        .plain_text(),
    );

    let equip = ExclusiveEquip {
        info: Some("전용 장비".to_owned()),
        items: vec![1_002_000, 2_000_000],
        msg: Some("함께 착용하면 효과가 있다.".to_owned()),
    };
    check(
        "exclusive_equip_card.txt",
        exclusive_equip_card(&equip, &linker()).plain_text(),
    );
}

/// 원본 `ItemStringHelper.cs`의 static 26종 표본 — 함수마다 최소 한 줄.
#[test]
fn item_string_helper_golden() {
    let mut out = String::new();
    out.push_str("== GetGearPropString ==\n");
    for (prop, value) in [
        (GearPropType::IncStr, 10),
        (GearPropType::IncPaDr, 12),
        (GearPropType::BdR, 30),
        (GearPropType::ReduceReq, 3),
        (GearPropType::CuttableCount, 2),
        (GearPropType::TradeBlock, 1),
        (GearPropType::TradeBlock, 0),
    ] {
        out.push_str(&format!(
            "{prop:?}({value}) = {:?}\n",
            gear_prop_string(prop, value, SignFlag::Auto)
        ));
    }
    out.push_str("\n== GetGearPropString22 ==\n");
    for prop in [
        GearPropType::IncPad,
        GearPropType::IncAllStatIncMhp25,
        GearPropType::Knockback,
        GearPropType::CuttableCount,
    ] {
        out.push_str(&format!(
            "{prop:?} = {:?}\n",
            gear_prop_string22(prop, 3, SignFlag::Auto)
        ));
    }
    out.push_str("\n== GetGearPropDiffString ==\n");
    out.push_str(&format!(
        "incPAD 12/10 = {:?}\n",
        gear_prop_diff_string(GearPropType::IncPad, 12, 10)
    ));
    out.push_str(&format!(
        "bdR 30/20 = {:?}\n",
        gear_prop_diff_string(GearPropType::BdR, 30, 20)
    ));
    out.push_str(&format!(
        "incPAD 10/10 = {:?}\n",
        gear_prop_diff_string(GearPropType::IncPad, 10, 10)
    ));
    out.push_str("\n== GetGearPropDiffString22 ==\n");
    out.push_str(&format!(
        "incPAD 12/10 = {:?}\n",
        gear_prop_diff_string22(GearPropType::IncPad, 12, 10)
    ));
    out.push_str("\n== GetGearGradeString ==\n");
    for grade in [
        wcr_core::chara::GearGrade::C,
        wcr_core::chara::GearGrade::B,
        wcr_core::chara::GearGrade::A,
        wcr_core::chara::GearGrade::S,
        wcr_core::chara::GearGrade::Ss,
        wcr_core::chara::GearGrade::Special,
    ] {
        out.push_str(&format!("{grade:?} = {:?}\n", grade.label()));
    }
    out.push_str("\n== GetGearTypeString / GetSetItemGearTypeString ==\n");
    for gear_type in [
        GearType::CAP,
        GearType::OH_SWORD,
        GearType::TH_SWORD,
        GearType::SHIELD,
    ] {
        out.push_str(&format!(
            "{gear_type:?} = {:?} / {:?}\n",
            gear_type_string(gear_type),
            set_item_gear_type_string(gear_type)
        ));
    }
    out.push_str("\n== GetAttackSpeedString ==\n");
    for speed in 2..=10 {
        out.push_str(&format!("{speed} = {}\n", attack_speed_string(speed)));
    }
    out.push_str("\n== GetExtraJobReqString ==\n");
    let none: [AstraSubWeaponInfo; 0] = [];
    for gear_type in [
        GearType::HERO_MEDAL,
        GearType::KATARA,
        GearType::ARAN_PENDULUM,
        GearType::SHIELD,
    ] {
        out.push_str(&format!(
            "{gear_type:?} = {:?}\n",
            extra_job_req_string(gear_type, false, &none, 0)
        ));
    }
    out.push_str(&format!(
        "spec 172 = {:?}\n",
        extra_job_req_string_for_spec_job(172)
    ));
    out.push_str(&format!(
        "list [1,2] = {:?}\n",
        extra_job_req_string_list(&[1, 2], false)
    ));
    out.push_str(&format!(
        "astra = {:?}\n",
        astra_extra_job_req_string(
            &[AstraSubWeaponInfo {
                id: 1_092_000,
                index: 0,
                job: 1112,
            }],
            1_092_000
        )
    ));
    out.push_str("\n== GetItemPropString ==\n");
    for prop in [
        ItemPropType::TradeBlock,
        ItemPropType::UseTradeBlock,
        ItemPropType::MultiPet,
        ItemPropType::Quest,
        ItemPropType::Price,
    ] {
        out.push_str(&format!("{prop:?} = {:?}\n", item_prop_string(prop, 1)));
    }
    out.push_str("\n== GetItemCoreSpecString ==\n");
    for (spec, value, desc) in [
        (ItemCoreSpecType::CtrlMobLv, 200, None),
        (ItemCoreSpecType::CtrlMobHpRate, 50, None),
        (ItemCoreSpecType::CtrlChangeMob, 0, Some("슬라임")),
        (ItemCoreSpecType::CtrlChangeBgm, 0, Some("헤네시스")),
        (ItemCoreSpecType::CtrlAddMob, 3, Some("달팽이")),
    ] {
        out.push_str(&format!(
            "{spec:?} = {:?}\n",
            item_core_spec_string(spec, value, desc)
        ));
    }
    out.push_str("\n== GetSkillReqAmount ==\n");
    out.push_str(&format!("{}\n", skill_req_amount(112_000_000, 3)));
    out.push_str(&format!("{}\n", skill_req_amount(113_000_000, 3)));
    out.push_str("\n== GetJobName / GetFifthJobName ==\n");
    for job in [0, 112, 232, 1112, 40000, 50006, 123_456] {
        out.push_str(&format!("{job} = {:?}\n", job_name(job)));
    }
    out.push_str(&format!(
        "5차 112,122 = {}\n",
        fifth_job_name(1_120_000, &[112, 122])
    ));
    out.push_str(&format!(
        "5차 1112 = {}\n",
        fifth_job_name(1_120_000, &[1112])
    ));
    out.push_str("\n== ToCJKNumberExpr ==\n");
    for value in [0, 9_999, 10_000, 12_345, 123_456_789, -12_345] {
        out.push_str(&format!(
            "{value} = {} / {}\n",
            to_cjk_number_expr(value, false),
            to_cjk_number_expr(value, true)
        ));
    }
    out.push_str("\n== ToThousandsNumberExpr ==\n");
    for value in [0, 999, 1_500, 1_250_000, 2_000_000_000] {
        out.push_str(&format!(
            "{value} = {} / {}\n",
            to_thousands_number_expr(value, false),
            to_thousands_number_expr(value, true)
        ));
    }
    out.push_str("\n== GetMobSkillName ==\n");
    for id in [100, 120, 146, 999] {
        out.push_str(&format!("{id} = {:?}\n", mob_skill_name(id)));
    }
    out.push_str("\n== GetMobCategoryName ==\n");
    for category in [0, 1, 7, 9] {
        out.push_str(&format!("{category} = {:?}\n", mob_category_name(category)));
    }
    out.push_str("\n== GetItemCategoryName ==\n");
    for item_type in [
        ItemType::Consume,
        ItemType::Install,
        ItemType::Etc,
        ItemType::Cash,
        ItemType::Pet,
        ItemType::Unknown,
    ] {
        out.push_str(&format!(
            "{item_type:?} = {:?}\n",
            item_category_name(item_type)
        ));
    }
    out.push_str("\n== 장비 분류 문구(gear_type_text) ==\n");
    for (gear_type, cash) in [
        (GearType::CAP, false),
        (GearType::OH_SWORD, false),
        (GearType::TH_SWORD, false),
    ] {
        out.push_str(&format!(
            "{gear_type:?} = {:?}\n",
            gear_type_text(gear_type, cash)
        ));
    }
    check("item_string_helper.txt", out);
}
