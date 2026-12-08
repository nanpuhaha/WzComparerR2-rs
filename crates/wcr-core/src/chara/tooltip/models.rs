//! CHR-06 모델 카드(간단판) — 업적·퀘스트·맵·리액터·모프·레시피·패밀리어·캐시 패키지·
//! 데미지 스킨·전용 장비.
//!
//! 원본의 전용 렌더러(`AchievementTooltipRenderer`·`QuestTooltipRender` 등)는 아직 옮기지
//! 않았다(이슈 #31의 후속 — "툴팁 렌더러 이슈"). 여기서는 **모델이 실제로 읽힌 것**을
//! 카드 한 장으로 보여 주는 요약판이다: 이름·핵심 값·목록 몇 줄.
//!
//! 원본과 다른 점: 색·아이콘·인라인 이미지·줄 나눔은 원본 렌더러를 따르지 않는다(요약만).

use crate::chara::achievement::Achievement;
use crate::chara::cashpackage::CashPackage;
use crate::chara::damageskin::DamageSkin;
use crate::chara::equip::ExclusiveEquip;
use crate::chara::familiar::Familiar;
use crate::chara::map::Map;
use crate::chara::morph::Morph;
use crate::chara::quest::Quest;
use crate::chara::reactor::Reactor;
use crate::chara::recipe::Recipe;
use crate::chara::tooltip::{CardBlock, MUTED_COLOR, ORANGE, TEXT_COLOR, TooltipCard};
use crate::string_linker::{StringLinker, StringTable};

fn title(card: &mut TooltipCard, text: impl Into<String>, missing: &str) {
    let text = text.into();
    card.blocks.push(CardBlock::Title {
        text: if text.is_empty() {
            missing.to_owned()
        } else {
            text
        },
        color: TEXT_COLOR,
    });
}

fn line(card: &mut TooltipCard, text: impl Into<String>) {
    card.blocks.push(CardBlock::Line {
        text: text.into(),
        color: TEXT_COLOR,
    });
}

fn muted(card: &mut TooltipCard, text: impl Into<String>) {
    card.blocks.push(CardBlock::Line {
        text: text.into(),
        color: MUTED_COLOR,
    });
}

fn section(card: &mut TooltipCard, text: impl Into<String>) {
    card.blocks.push(CardBlock::Section {
        text: text.into(),
        color: ORANGE,
    });
}

fn item_name(linker: &StringLinker, id: i32) -> String {
    entry_name(linker.item(id).or_else(|| linker.eqp(id))).unwrap_or_else(|| format!("{id}"))
}

fn mob_name(linker: &StringLinker, id: i32) -> String {
    entry_name(linker.mob(id)).unwrap_or_else(|| format!("{id}"))
}

fn npc_name(linker: &StringLinker, id: i32) -> String {
    entry_name(linker.npc(id)).unwrap_or_else(|| format!("{id}"))
}

/// 사전 항목의 이름 — 빈 문자열은 "이름 없음"으로 본다.
///
/// 실제 `String.wz`에는 이름이 빈 항목이 있고, 빈 문자열을 그대로 쓰면 `Some("")`이
/// 폴백 이름(`맵 100000000` 등)을 가린다.
fn entry_name(entry: Option<&crate::string_linker::StringResult>) -> Option<String> {
    entry
        .map(|entry| entry.name.clone())
        .filter(|name| !name.is_empty())
}

/// 업적 카드.
#[must_use]
pub fn achievement_card(achievement: &Achievement, linker: &StringLinker) -> TooltipCard {
    let mut card = TooltipCard::new();
    let name = entry_name(linker.get(StringTable::Achievement, achievement.id)).unwrap_or_default();
    title(&mut card, name, &format!("업적 {}", achievement.id));
    line(&mut card, format!("[{}점]", achievement.score));
    let mut category = Vec::new();
    if let Some(main) = achievement.main_category_label() {
        category.push(main.to_owned());
    }
    if let Some(sub) = achievement.sub_category_label() {
        category.push(sub.to_owned());
    }
    if !category.is_empty() {
        line(&mut card, category.join(" · "));
    }
    card.blocks.push(CardBlock::Divider);
    if achievement.show_missions() {
        section(&mut card, "[미션]");
        for mission in achievement.missions.iter().take(8) {
            line(&mut card, format!("· {mission}"));
        }
    }
    if achievement.has_rewards() {
        section(&mut card, "[보상]");
        for reward in achievement.rewards.iter().take(8) {
            line(
                &mut card,
                format!("{} — {}", item_name(linker, reward.id), reward.desc),
            );
        }
    }
    if let (Some(start), Some(end)) = (&achievement.start, &achievement.end) {
        muted(&mut card, format!("기간 {start} ~ {end}"));
    }
    if achievement.hidden() {
        muted(&mut card, "숨김 업적");
    }
    card
}

/// 퀘스트 카드.
#[must_use]
pub fn quest_card(quest: &Quest, linker: &StringLinker) -> TooltipCard {
    let mut card = TooltipCard::new();
    let name = entry_name(linker.get(StringTable::Quest, quest.id))
        .or_else(|| quest.name.clone().filter(|name| !name.is_empty()))
        .unwrap_or_default();
    title(&mut card, name, &format!("퀘스트 {}", quest.id));
    if quest.lv_min > 0 || quest.lv_max > 0 {
        // 원본 툴팁은 `[레벨 N]`/`[레벨 N 이상]`처럼 한쪽만 있는 경우를 따로 쓴다.
        // 예전에는 `lvmax = 0`일 때도 `[레벨 10 ~ 0]`처럼 역전된 범위를 찍었다.
        let text = match (quest.lv_min > 0, quest.lv_max > 0) {
            (true, true) => format!("[레벨 {} ~ {}]", quest.lv_min, quest.lv_max),
            (true, false) => format!("[레벨 {} 이상]", quest.lv_min),
            (false, true) => format!("[레벨 {} 이하]", quest.lv_max),
            (false, false) => String::new(),
        };
        card.blocks.push(CardBlock::Centered {
            text,
            color: TEXT_COLOR,
        });
    }
    if let Some(summary) = &quest.summary {
        line(&mut card, summary);
    }
    for desc in quest.desc.iter().flatten() {
        line(&mut card, desc);
    }
    if let Some(demand) = &quest.demand_base {
        line(&mut card, format!("요구: {demand}"));
    }
    card.blocks.push(CardBlock::Divider);
    if let Some(npc) = &quest.check0_npc {
        line(&mut card, format!("시작 NPC: {}", npc_name(linker, npc.id)));
    }
    if quest.check1_npc_id != 0 {
        line(
            &mut card,
            format!("완료 NPC: {}", npc_name(linker, quest.check1_npc_id)),
        );
    }
    if !quest.check1_items.is_empty() {
        section(&mut card, "[수집]");
        for (key, item) in quest.check1_items.iter().take(8) {
            let kind = if key.starts_with("mob") {
                "몹"
            } else {
                "아이템"
            };
            let name = if kind == "몹" {
                mob_name(linker, item.id)
            } else {
                item_name(linker, item.id)
            };
            line(&mut card, format!("{kind} {name} ×{}", item.count));
        }
    }
    for (label, reward) in [("보상", &quest.reward), ("완료 보상", &quest.act1_reward)] {
        if !reward.has_values() {
            continue;
        }
        section(&mut card, format!("[{label}]"));
        if reward.exp > 0 {
            line(&mut card, format!("경험치 {}", reward.exp));
        }
        if reward.meso > 0 {
            line(&mut card, format!("메소 {}", reward.meso));
        }
        if reward.pop > 0 {
            line(&mut card, format!("인기도 {}", reward.pop));
        }
        for item in reward.items.iter().take(8) {
            line(
                &mut card,
                format!("{} ×{}", item_name(linker, item.id), item.count),
            );
        }
    }
    card
}

/// 맵 카드(마을 이름·배경음·등장 몹/NPC).
#[must_use]
pub fn map_card(map: &Map, linker: &StringLinker) -> TooltipCard {
    let mut card = TooltipCard::new();
    let name = linker
        .get(StringTable::Map, map.map_id)
        .map(|entry| entry.name.clone())
        .unwrap_or_default();
    title(&mut card, name, &format!("맵 {}", map.map_id));
    if let Some(bgm) = &map.bgm {
        muted(&mut card, format!("BGM {bgm}"));
    }
    if map.has_minimap {
        muted(
            &mut card,
            format!("미니맵 {}×{}", map.minimap_width, map.minimap_height),
        );
    }
    card.blocks.push(CardBlock::Divider);
    if !map.mobs.is_empty() {
        section(&mut card, format!("[몹 {}종]", map.mobs.len()));
        for id in map.mobs.iter().take(8) {
            line(&mut card, mob_name(linker, *id));
        }
    }
    if !map.npcs.is_empty() {
        section(&mut card, format!("[NPC {}명]", map.npcs.len()));
        for id in map.npcs.iter().take(8) {
            line(&mut card, npc_name(linker, *id));
        }
    }
    card
}

/// 리액터 카드.
#[must_use]
pub fn reactor_card(reactor: &Reactor) -> TooltipCard {
    let mut card = TooltipCard::new();
    title(
        &mut card,
        reactor.name.clone().unwrap_or_default(),
        &format!("리액터 {}", reactor.id),
    );
    if let Some(action) = &reactor.action {
        line(&mut card, format!("동작 {action}"));
    }
    line(&mut card, format!("클립 {}개", reactor.clip_count));
    if let Some((width, height)) = reactor.thumbnail_size {
        muted(&mut card, format!("그림 {width}×{height}"));
    }
    card
}

/// 모프 카드.
#[must_use]
pub fn morph_card(morph: &Morph) -> TooltipCard {
    let mut card = TooltipCard::new();
    title(&mut card, format!("모프 {}", morph.id), "");
    line(
        &mut card,
        format!(
            "이동 {} · 점프 {} · 수영 {} · fs {}",
            morph.speed, morph.jump, morph.swim, morph.fs
        ),
    );
    line(&mut card, format!("변신 효과 {}", morph.morph_effect));
    let mut flags = Vec::new();
    if morph.no_cancel_damage {
        flags.push("피격 유지");
    }
    if morph.no_cancel_mouse {
        flags.push("마우스 유지");
    }
    if morph.superman {
        flags.push("슈퍼맨");
    }
    if morph.kaiser {
        flags.push("카이저");
    }
    if !flags.is_empty() {
        muted(&mut card, flags.join(" · "));
    }
    if let Some((width, height)) = morph.default_size {
        muted(&mut card, format!("그림 {width}×{height}"));
    }
    card
}

/// 레시피 카드.
#[must_use]
pub fn recipe_card(recipe: &Recipe, linker: &StringLinker) -> TooltipCard {
    let mut card = TooltipCard::new();
    title(&mut card, format!("레시피 {}", recipe.recipe_id), "");
    if let Some(target) = recipe.target_items.first() {
        line(
            &mut card,
            format!("만드는 것: {}", item_name(linker, target.item_id)),
        );
    }
    if !recipe.recipe_items.is_empty() {
        section(&mut card, "[재료]");
        for item in recipe.recipe_items.iter().take(10) {
            line(
                &mut card,
                format!("{} ×{}", item_name(linker, item.item_id), item.count),
            );
        }
    }
    if !recipe.props.is_empty() {
        section(&mut card, "[조건]");
        for (prop, value) in &recipe.props {
            line(&mut card, format!("{}: {value}", recipe_prop_label(*prop)));
        }
    }
    card
}

fn recipe_prop_label(prop: crate::chara::recipe::RecipePropType) -> &'static str {
    use crate::chara::recipe::RecipePropType as P;
    match prop {
        P::ReqSkillLevel => "요구 스킬 레벨",
        P::ReqSkillProficiency => "요구 숙련도",
        P::CoolTimeSec => "재사용 대기(초)",
        P::IntFatigability => "피로도",
        P::IncSkillMasterProficiency => "숙련도 상승",
        P::ProbMod => "확률 보정",
    }
}

/// 패밀리어 카드.
#[must_use]
pub fn familiar_card(familiar: &Familiar, linker: &StringLinker) -> TooltipCard {
    let mut card = TooltipCard::new();
    // 제목은 패밀리어(몹) 이름이다. 예전에는 `FamiliarSkill` 이름을 제목에 써서
    // "HP 회복"이 패밀리어 이름이 됐다. 스킬 이름은 스킬 줄에 붙인다.
    title(
        &mut card,
        mob_name(linker, familiar.mob_id),
        &format!("패밀리어 {}", familiar.id),
    );
    line(
        &mut card,
        format!(
            "분류 {} · 속성 {} · 사거리 {}",
            familiar.category, familiar.attribute, familiar.range
        ),
    );
    muted(&mut card, format!("패밀리어 {}", familiar.id));
    if familiar.skill_id != 0 {
        let skill_name = entry_name(linker.get(StringTable::FamiliarSkill, familiar.skill_id));
        line(
            &mut card,
            match skill_name {
                Some(name) => format!("스킬 {name} ({})", familiar.skill_id),
                None => format!("스킬 {}", familiar.skill_id),
            },
        );
    }
    if let Some((width, height)) = familiar.cover_size {
        muted(&mut card, format!("그림 {width}×{height}"));
    }
    card
}

/// 캐시 패키지 카드.
#[must_use]
pub fn cashpackage_card(package: &CashPackage, linker: &StringLinker) -> TooltipCard {
    let mut card = TooltipCard::new();
    let name = package
        .name
        .clone()
        .or_else(|| linker.item(package.item_id).map(|entry| entry.name.clone()))
        .unwrap_or_default();
    title(&mut card, name, &format!("캐시 패키지 {}", package.item_id));
    if let Some(desc) = &package.desc {
        line(&mut card, desc);
    }
    if package.only_cash != 0 {
        muted(&mut card, "캐시 전용");
    }
    line(&mut card, format!("포함 상품 {}개", package.sn.len()));
    card
}

/// 데미지 스킨 카드.
#[must_use]
pub fn damageskin_card(skin: &DamageSkin) -> TooltipCard {
    let mut card = TooltipCard::new();
    title(&mut card, format!("데미지 스킨 {}", skin.id), "");
    if let Some(desc) = &skin.desc {
        line(&mut card, desc);
    }
    line(
        &mut card,
        format!(
            "숫자 그림 {}개 · 크리 {}개",
            skin.mini_digit.images, skin.mini_critical_digit.images
        ),
    );
    if skin.extract_item_id != 0 {
        muted(&mut card, format!("추출 아이템 {}", skin.extract_item_id));
    }
    if let Some(kind) = &skin.custom_type {
        muted(&mut card, format!("커스텀 {kind}"));
    }
    card
}

/// 전용 장비 카드.
#[must_use]
pub fn exclusive_equip_card(equip: &ExclusiveEquip, linker: &StringLinker) -> TooltipCard {
    let mut card = TooltipCard::new();
    title(
        &mut card,
        equip.info.clone().unwrap_or_default(),
        "전용 장비",
    );
    if let Some(msg) = &equip.msg {
        line(&mut card, msg);
    }
    for id in equip.items.iter().take(12) {
        line(&mut card, item_name(linker, *id));
    }
    card
}

#[cfg(test)]
mod tests {
    use wcr_wz::WzNode;

    use super::{
        achievement_card, damageskin_card, familiar_card, map_card, morph_card, quest_card,
        reactor_card,
    };
    use crate::chara::achievement::Achievement;
    use crate::chara::damageskin::DamageSkin;
    use crate::chara::familiar::Familiar;
    use crate::chara::map::Map;
    use crate::chara::morph::Morph;
    use crate::chara::quest::Quest;
    use crate::chara::reactor::Reactor;
    use crate::string_linker::{StringLinker, StringResult, StringTable};

    fn linker() -> StringLinker {
        let mut linker = StringLinker::new();
        linker.insert(
            StringTable::Achievement,
            1,
            StringResult {
                name: "첫 업적".to_owned(),
                ..StringResult::default()
            },
        );
        linker.insert(
            StringTable::Quest,
            2,
            StringResult {
                name: "첫 퀘스트".to_owned(),
                ..StringResult::default()
            },
        );
        linker.insert(
            StringTable::Map,
            100_000_000,
            StringResult {
                name: "마을".to_owned(),
                ..StringResult::default()
            },
        );
        linker.insert(
            StringTable::Mob,
            100_100,
            StringResult {
                name: "달팽이".to_owned(),
                ..StringResult::default()
            },
        );
        linker
    }

    #[test]
    fn achievement_card_shows_score_and_missions() {
        let mut node = WzNode::directory("1.img");
        let mut info = WzNode::directory("info");
        info.push(WzNode::int("score", 10));
        info.push(WzNode::string("mainCategory", "growth"));
        let mut ui = WzNode::directory("uiType");
        ui.push(WzNode::string("uiForm", "all"));
        info.push(ui);
        node.push(info);
        let mut mission = WzNode::directory("mission");
        let mut first = WzNode::directory("0");
        first.push(WzNode::string("name", "미션 하나"));
        mission.push(first);
        node.push(mission);
        let achievement = Achievement::from_node(&node).expect("achievement");
        let plain = achievement_card(&achievement, &linker()).plain_text();
        assert!(plain.contains("첫 업적"));
        assert!(plain.contains("[10점]"));
        assert!(plain.contains("미션 하나"));
    }

    #[test]
    fn quest_card_shows_levels_and_rewards() {
        let mut info = WzNode::directory("QuestInfo");
        info.push(WzNode::string("name", "이름"));
        info.push(WzNode::string("summary", "요약"));
        let quest = Quest::from_info_node(2, &info, &crate::chara::link::NoLookup);
        let plain = quest_card(&quest, &linker()).plain_text();
        assert!(plain.contains("첫 퀘스트"));
        assert!(plain.contains("요약"));
    }

    /// 회귀(교차 리뷰 Minor): 한쪽 레벨만 있을 때 `[레벨 10 ~ 0]`처럼 역전해 찍지 않는다.
    #[test]
    fn quest_card_does_not_print_reversed_level_range() {
        let mut node = WzNode::directory("2.img");
        let mut check = WzNode::directory("Check");
        let mut check0 = WzNode::directory("0");
        check0.push(WzNode::int("lvmin", 10));
        check.push(check0);
        node.push(check);
        let quest = Quest::from_node(&node).expect("quest");
        let plain = quest_card(&quest, &linker()).plain_text();
        assert!(plain.contains("[레벨 10 이상]"), "카드: {plain}");
        assert!(!plain.contains("~ 0]"), "카드: {plain}");
    }

    /// 회귀(교차 리뷰 M8): 패밀리어 카드 제목은 몹 이름이고 스킬 줄에 스킬 이름이 붙는다.
    #[test]
    fn familiar_card_titles_with_the_mob_and_names_the_skill() {
        let mut linker = linker();
        linker.insert(
            StringTable::FamiliarSkill,
            800_000,
            StringResult {
                name: "HP 회복".to_owned(),
                ..StringResult::default()
            },
        );
        let mut node = WzNode::directory("1000.img");
        let mut info = WzNode::directory("info");
        info.push(WzNode::int("MobID", 100_100));
        let mut skill = WzNode::directory("skill");
        skill.push(WzNode::int("id", 800_000));
        info.push(skill);
        node.push(info);
        let familiar = Familiar::from_node(&node).expect("familiar");
        let plain = familiar_card(&familiar, &linker).plain_text();
        assert!(plain.starts_with("달팽이"), "카드: {plain}");
        assert!(plain.contains("스킬 HP 회복 (800000)"), "카드: {plain}");
    }

    #[test]
    fn map_card_lists_mobs() {
        let mut node = WzNode::directory("100000000.img");
        let mut life = WzNode::directory("life");
        let mut mob = WzNode::directory("0");
        mob.push(WzNode::string("type", "m"));
        mob.push(WzNode::int("id", 100_100));
        life.push(mob);
        node.push(life);
        let map = Map::from_node(&node).expect("map");
        let plain = map_card(&map, &linker()).plain_text();
        assert!(plain.contains("마을"));
        assert!(plain.contains("달팽이"));
    }

    #[test]
    fn reactor_and_morph_cards_have_ids() {
        let reactor = Reactor::from_node(&WzNode::directory("1000.img")).expect("reactor");
        assert!(reactor_card(&reactor).plain_text().contains("리액터 1000"));
        let morph = Morph::from_node(&WzNode::directory("0001.img")).expect("morph");
        assert!(morph_card(&morph).plain_text().contains("모프 1"));
    }

    #[test]
    fn damageskin_card_shows_counts() {
        let skin = DamageSkin::from_node(&WzNode::directory("7")).expect("skin");
        assert!(
            damageskin_card(&skin)
                .plain_text()
                .contains("데미지 스킨 7")
        );
    }
}
