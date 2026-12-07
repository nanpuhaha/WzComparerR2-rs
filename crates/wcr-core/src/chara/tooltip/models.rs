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
    linker
        .item(id)
        .or_else(|| linker.eqp(id))
        .map_or_else(|| format!("{id}"), |entry| entry.name.clone())
}

fn mob_name(linker: &StringLinker, id: i32) -> String {
    linker
        .mob(id)
        .map_or_else(|| format!("{id}"), |entry| entry.name.clone())
}

fn npc_name(linker: &StringLinker, id: i32) -> String {
    linker
        .npc(id)
        .map_or_else(|| format!("{id}"), |entry| entry.name.clone())
}

/// 업적 카드.
#[must_use]
pub fn achievement_card(achievement: &Achievement, linker: &StringLinker) -> TooltipCard {
    let mut card = TooltipCard::new();
    let name = linker
        .get(StringTable::Achievement, achievement.id)
        .map_or_else(String::new, |entry| entry.name.clone());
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
    let name = linker
        .get(StringTable::Quest, quest.id)
        .map(|entry| entry.name.clone())
        .or_else(|| quest.name.clone())
        .unwrap_or_default();
    title(&mut card, name, &format!("퀘스트 {}", quest.id));
    if quest.lv_min > 0 || quest.lv_max > 0 {
        card.blocks.push(CardBlock::Centered {
            text: format!("[레벨 {} ~ {}]", quest.lv_min, quest.lv_max),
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
    let name = linker
        .get(StringTable::FamiliarSkill, familiar.skill_id)
        .map_or_else(String::new, |entry| entry.name.clone());
    title(&mut card, name, &format!("패밀리어 {}", familiar.id));
    line(
        &mut card,
        format!("몹 {}", mob_name(linker, familiar.mob_id)),
    );
    line(
        &mut card,
        format!(
            "분류 {} · 속성 {} · 사거리 {}",
            familiar.category, familiar.attribute, familiar.range
        ),
    );
    if familiar.skill_id != 0 {
        line(&mut card, format!("스킬 {}", familiar.skill_id));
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
        achievement_card, damageskin_card, map_card, morph_card, quest_card, reactor_card,
    };
    use crate::chara::achievement::Achievement;
    use crate::chara::damageskin::DamageSkin;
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
