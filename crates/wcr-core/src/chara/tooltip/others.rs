//! 스킬·몹·NPC·세트 툴팁 카드 (Slice 2, CHR-03~05·CHR-10).
//!
//! 원본 렌더러는 각각 다른 모양(스킬은 넓은 카드, 몹/NPC는 그림+2열, 세트는 좌우 카드)이지만,
//! 데이터는 같은 [`TooltipCard`]로 표현한다. 줄 순서와 색은 원본에서 가져왔다:
//!
//! * `SkillTooltipRender2.RenderSkill`(이름 → 마스터 레벨 → desc → 현재레벨/다음레벨 → 속성 → 연결 스킬)
//! * `MobTooltipRenderer.Render`(이름+ID → 그림 → 플래그 → 스탯 → 속성)
//! * `NpcTooltipRenderer.Render`(이름+ID → 그림 → 등장위치)
//! * `SetItemTooltipRender.RenderSetItem`(세트 이름 → 부위 목록 → `n세트효과`)
//!
//! 원본과 다른 점(의도):
//!
//! * 툴팁 카드 폭은 261px 고정이다(원본 스킬은 430px 와이드). 카드 IR과 페인터가 한 폭을 쓰도록
//!   Slice 2에서 통일했다 — 긴 문구는 접힌다.
//! * 몹/NPC 그림은 원본처럼 오른쪽에 두지 않고 제목 아래에 놓는다(카드 폭이 좁아서).
//! * 세트 부위의 캐시 아이콘·`byGender` 하위 목록은 Slice 3(세트 렌더러)로 미룬다.

use crate::chara::mob::Mob;
use crate::chara::npc::Npc;
use crate::chara::potential::Potential;
use crate::chara::setitem::{OptionRef, SetItem, SetItemEffectProp};
use crate::chara::skill::Skill;
use crate::chara::text::{SignFlag, gear_prop_string};
use crate::string_linker::{SkillText, StringLinker, StringTable};
use crate::summary::{LevelSkillSource, SummaryOptions, substitute};

use super::{
    CardBlock, GREEN, IconImage, LINE_HEIGHT, MUTED_COLOR, ORANGE, ORANGE_BRIGHT, TEXT_COLOR,
    TooltipCard, push_markup,
};

/// 스킬 카드 — 원본 `SkillTooltipRender2.RenderSkill`.
#[must_use]
pub fn skill_card(
    skill: &Skill,
    text: Option<&SkillText>,
    level: i32,
    linker: &StringLinker,
) -> TooltipCard {
    let mut card = TooltipCard::new();
    let level = skill.clamp_level(level);
    let name = text
        .map(|text| text.name.clone())
        .or_else(|| linker.skill_name(skill.id).map(str::to_owned))
        .unwrap_or_else(|| "(null)".to_owned());
    card.blocks.push(CardBlock::Title {
        text: name,
        color: TEXT_COLOR,
    });

    if skill.hyper_stat {
        card.centered(format!("[최대 레벨 : {}]", skill.max_level()), TEXT_COLOR);
    } else if !skill.pre_bb_skill() {
        card.centered(format!("[마스터 레벨 : {}]", skill.max_level()), TEXT_COLOR);
    }

    let source = LevelSkillSource { skill, level };
    if let Some(desc) = text.and_then(|text| text.desc.as_deref()) {
        let resolved = substitute(desc, level, Some(&source), SummaryOptions::default());
        push_markup(&mut card, &resolved, TEXT_COLOR);
    }

    card.blocks.push(CardBlock::Divider);

    if level > 0
        && let Some(summary) = text.and_then(|text| text.summary(level))
    {
        card.centered(format!("[현재레벨 {level}]"), TEXT_COLOR);
        let resolved = substitute(summary, level, Some(&source), SummaryOptions::default());
        push_markup(&mut card, &resolved, TEXT_COLOR);
    }

    let max_level = skill.max_level();
    if max_level > 0 && level < max_level && !skill.disable_next_level_info {
        let next = if level == 0 { 1 } else { level + 1 };
        if let Some(summary) = text.and_then(|text| text.summary(next)) {
            card.centered(format!("[다음레벨 {next}]"), TEXT_COLOR);
            let next_source = LevelSkillSource { skill, level: next };
            let resolved = substitute(summary, next, Some(&next_source), SummaryOptions::default());
            push_markup(&mut card, &resolved, TEXT_COLOR);
        }
    }

    // 선행 스킬.
    for (skill_id, required) in &skill.req_skill {
        let name = linker
            .skill_name(*skill_id)
            .map_or_else(|| skill_id.to_string(), str::to_owned);
        card.line(
            format!("필요 스킬 : {name} {required}레벨 이상"),
            ORANGE_BRIGHT,
        );
    }

    // 속성 요약(원본 `ShowProperties` 기본 참).
    let mut attributes = Vec::new();
    if skill.req_level > 0 {
        attributes.push(format!("필요 레벨: {}", skill.req_level));
    }
    if skill.invisible {
        attributes.push("스킬창에 표시되지 않음".to_owned());
    }
    if let Some(hyper) = skill.hyper.label() {
        attributes.push(format!("하이퍼스킬: {hyper}"));
    }
    if skill.combat_orders {
        attributes.push("컴뱃오더스 적용 가능".to_owned());
    }
    if skill.not_removed {
        attributes.push("버프 해제 불가".to_owned());
    }
    if skill.master_level > 0 && skill.master_level < skill.max_level() {
        attributes.push(format!(
            "마스터리북 미사용시 마스터 레벨: Lv.{}",
            skill.master_level
        ));
    }
    if skill.is_sequence_on {
        attributes.push("스킬 시퀀스 등록 가능".to_owned());
    }
    if skill.is_pet_auto_buff {
        attributes.push("펫 버프 자동스킬 등록 가능".to_owned());
    }
    if skill.block_in_boss_fieldset {
        attributes.push("사냥 맵이 아닌 일부 맵 사용 불가".to_owned());
    }
    if skill.time_limited {
        attributes.push("기간 한정 스킬".to_owned());
    }
    if !attributes.is_empty() {
        card.blocks.push(CardBlock::Divider);
        card.push_spans(vec![(attributes.join(", "), ORANGE)]);
    }

    // 연결 스킬(콤비네이션/어시스트) 이름.
    for (label, skill_id) in [
        ("콤비네이션 스킬", skill.add_attack_tooltip_desc_skill),
        ("어시스트 스킬", skill.assist_skill_link),
    ] {
        if skill_id != 0 {
            let name = linker
                .skill_name(skill_id)
                .map_or_else(|| skill_id.to_string(), str::to_owned);
            card.line(format!("[{label}] {name}"), ORANGE);
        }
    }

    // 기준 직업(직업별 값이 있을 때).
    if skill.per_job_index() != 0 {
        let job_id = skill.per_job_index();
        let job_label =
            crate::chara::text::job_name(job_id).map_or_else(|| job_id.to_string(), str::to_owned);
        card.line(format!("[기준 직업] {job_label}"), MUTED_COLOR);
    }

    card
}

/// 몹 카드 — 원본 `MobTooltipRenderer.Render`.
#[must_use]
pub fn mob_card(
    mob: &Mob,
    linker: &StringLinker,
    portrait: Option<IconImage>,
    locations: &[(i32, Option<String>)],
) -> TooltipCard {
    let mut card = TooltipCard::new();
    let name = linker
        .mob(mob.id)
        .map_or_else(|| "(null)".to_owned(), |entry| entry.name.clone());
    card.blocks.push(CardBlock::Title {
        text: name,
        color: TEXT_COLOR,
    });
    card.centered(format!("{}", mob.id), MUTED_COLOR);

    if portrait.is_some() {
        card.blocks.push(CardBlock::Portrait {
            image: portrait,
            max_width: 120,
            max_height: 120,
        });
    }

    let mut flags: Vec<String> = Vec::new();
    if mob.boss {
        flags.push("[보스]".to_owned());
    }
    if mob.undead {
        flags.push("[언데드]".to_owned());
    }
    if mob.first_attack {
        flags.push("[선제공격]".to_owned());
    }
    if !mob.body_attack {
        // 원본 `Kagamia` `MobTooltipRenderer`: `无触碰伤害` (`seotbeo`는 "없음"을 빠뜨린 오역).
        flags.push("[바디어택 없음]".to_owned());
    }
    if mob.damaged_by_mob {
        flags.push("[몬스터의 데미지를 받음]".to_owned());
    }
    if mob.invincible {
        flags.push("[무적]".to_owned());
    }
    if mob.not_attack {
        flags.push("[공격하지 않음]".to_owned());
    }
    if mob.fixed_damage > 0 {
        // 원본 `MobTooltipRenderer` 126: `"[" + FixedDamage + "의 고정 데미지를 받음]"`
        flags.push(format!("[{}의 고정 데미지를 받음]", mob.fixed_damage));
    }
    if !flags.is_empty() {
        card.line(flags.join(" "), GREEN);
    }
    if mob.remove_after > 0 {
        card.line(
            format!("생성 {}초 후 자동으로 사라짐", mob.remove_after),
            GREEN,
        );
    }

    card.line(format!("레벨: {}", mob.level), TEXT_COLOR);
    card.line(format!("HP: {}", mob.hp_text()), TEXT_COLOR);
    card.line(format!("MP: {}", mob.mp_text()), TEXT_COLOR);
    card.line(format!("물리공격력: {}", mob.padamage), TEXT_COLOR);
    card.line(format!("마법공격력: {}", mob.madamage), TEXT_COLOR);
    if mob.pddamage >= 0 {
        card.line(format!("물리방어력: {}", mob.pddamage), TEXT_COLOR);
    }
    if mob.mddamage >= 0 {
        card.line(format!("마법방어력: {}", mob.mddamage), TEXT_COLOR);
    }
    if mob.pdrate >= 0 {
        card.line(format!("물리방어율: {}%", mob.pdrate), TEXT_COLOR);
    }
    if mob.mdrate >= 0 {
        card.line(format!("마법방어율: {}%", mob.mdrate), TEXT_COLOR);
    }
    card.line(format!("명중치: {}", mob.acc), TEXT_COLOR);
    card.line(format!("회피치: {}", mob.eva), TEXT_COLOR);
    card.line(
        format!(
            "넉백: {}",
            crate::chara::mob::comma_separators(i64::from(mob.pushed))
        ),
        TEXT_COLOR,
    );
    card.line(
        format!(
            "경험치: {}",
            crate::chara::mob::comma_separators(i64::from(mob.exp))
        ),
        TEXT_COLOR,
    );
    let rows = mob.elem_attr.text_rows();
    card.blocks.push(CardBlock::Spacer { height: 2 });
    card.line(rows[0].clone(), TEXT_COLOR);
    card.line(rows[1].clone(), TEXT_COLOR);

    if !mob.revive.is_empty() {
        let mut counts: Vec<(i32, usize)> = Vec::new();
        for id in &mob.revive {
            match counts.iter_mut().find(|(candidate, _)| candidate == id) {
                Some((_, count)) => *count += 1,
                None => counts.push((*id, 1)),
            }
        }
        let entries: Vec<String> = counts
            .iter()
            .map(|(id, count)| {
                let name = linker
                    .mob(*id)
                    .map_or_else(|| "(null)".to_owned(), |entry| entry.name.clone());
                if *count > 1 {
                    format!("{name}({id:07})*{count}")
                } else {
                    format!("{name}({id:07})")
                }
            })
            .collect();
        card.blocks.push(CardBlock::Spacer { height: 2 });
        card.line(format!("죽을 시 소환: {}", entries.join(", ")), GREEN);
    }

    if !locations.is_empty() {
        card.blocks.push(CardBlock::Divider);
        for (map_id, map_name) in locations {
            card.line(
                format!(" - {}({map_id})", map_name.as_deref().unwrap_or("null")),
                MUTED_COLOR,
            );
        }
    }

    card
}

/// NPC 카드 — 원본 `NpcTooltipRenderer.Render`.
#[must_use]
pub fn npc_card(
    npc: &Npc,
    linker: &StringLinker,
    portrait: Option<IconImage>,
    locations: &[(i32, Option<String>)],
) -> TooltipCard {
    let mut card = TooltipCard::new();
    let name = linker
        .npc(npc.id)
        .map_or_else(|| "(null)".to_owned(), |entry| entry.name.clone());
    card.blocks.push(CardBlock::Title {
        text: name,
        color: TEXT_COLOR,
    });
    card.centered(format!("ID:{}", npc.id), MUTED_COLOR);

    if portrait.is_some() {
        card.blocks.push(CardBlock::Portrait {
            image: portrait,
            max_width: 120,
            max_height: 120,
        });
    }

    card.blocks.push(CardBlock::Spacer {
        height: LINE_HEIGHT,
    });
    card.line("등장위치 :", GREEN);
    if locations.is_empty() {
        card.line(" 불명", TEXT_COLOR);
    } else {
        for (map_id, map_name) in locations {
            card.line(
                format!(" {}({map_id})", map_name.as_deref().unwrap_or("null")),
                TEXT_COLOR,
            );
        }
    }
    if npc.shop {
        card.line("상점 운영", ORANGE_BRIGHT);
    }
    card
}

/// 세트 카드 — 원본 `SetItemTooltipRender.RenderSetItem` + `RenderEffect`.
///
/// `potentials`는 `Item/ItemOption.img`를 연 쪽이 넘기는 해석기다(WZ를 여는 일은 앱 몫).
#[must_use]
pub fn setitem_card(
    set: &SetItem,
    linker: &StringLinker,
    potentials: &dyn Fn(OptionRef) -> Option<Potential>,
) -> TooltipCard {
    let mut card = TooltipCard::new();
    let name = set
        .name
        .clone()
        .or_else(|| {
            linker
                .get(StringTable::SetItem, set.id)
                .map(|entry| entry.name.clone())
        })
        .unwrap_or_else(|| format!("세트 {}", set.id));
    card.blocks.push(CardBlock::Title {
        text: name.clone(),
        color: GREEN,
    });

    if set.item_parts.is_empty() {
        for _ in 0..set.complete_count.clamp(0, 64) {
            card.blocks.push(CardBlock::Row {
                left: vec![("(없음)".to_owned(), MUTED_COLOR)],
                right: vec![("미착용".to_owned(), MUTED_COLOR)],
            });
        }
    } else {
        for part in &set.item_parts {
            let item_id = part.item_ids.first().copied().unwrap_or(0);
            let mut item_name = part.represent_name.clone();
            if item_name.is_none() {
                let eqp = linker.eqp(item_id).map(|entry| entry.name.clone());
                item_name = eqp.or_else(|| linker.item(item_id).map(|entry| entry.name.clone()));
                if let Some(name) = item_name.as_mut() {
                    match crate::chara::gear::gender_of(
                        crate::chara::gear_type::GearType::from_code(item_id),
                        item_id,
                    ) {
                        0 => name.push_str(" (남)"),
                        1 => name.push_str(" (여)"),
                        _ => {}
                    }
                }
            }
            let item_name = item_name.unwrap_or_else(|| "(null)".to_owned());
            let type_name = part.type_name.clone().or_else(|| {
                if item_id / 10_000 == 500 {
                    Some("펫".to_owned())
                } else if item_id / 1_000_000 == 5 {
                    Some(String::new())
                } else {
                    crate::chara::gear_type::GearType::from_code(item_id)
                        .label()
                        .map(str::to_owned)
                }
            });
            let type_name = type_name.unwrap_or_else(|| "장비".to_owned());
            let type_text = if type_name.starts_with('(')
                || type_name.starts_with('（')
                || type_name.starts_with('[')
                || type_name.is_empty()
            {
                type_name
            } else {
                format!("({type_name})")
            };
            card.blocks.push(CardBlock::Row {
                left: vec![(item_name, TEXT_COLOR)],
                right: vec![(type_text, TEXT_COLOR)],
            });
        }
    }

    card.blocks.push(CardBlock::Divider);

    for (count, effect) in &set.effects {
        let title = if set.id < 0 {
            format!("월드 내 중복 착용 효과({count} / {})", set.complete_count)
        } else {
            format!("{count}세트효과")
        };
        card.blocks.push(CardBlock::Section {
            text: title,
            color: GREEN,
        });
        for prop in &effect.props {
            match prop {
                SetItemEffectProp::Gear(prop_type, value) => {
                    if let Some(text) = gear_prop_string(*prop_type, *value, SignFlag::Auto) {
                        card.line(text, TEXT_COLOR);
                    }
                }
                SetItemEffectProp::Multi(prop_type, values) => {
                    let text = if values.len() == 2
                        && matches!(
                            prop_type,
                            crate::chara::gear_prop::GearPropType::IncAllStatIncMhp
                                | crate::chara::gear_prop::GearPropType::IncAllStatIncMhpIncMmp
                        ) {
                        let second = if *prop_type
                            == crate::chara::gear_prop::GearPropType::IncAllStatIncMhp
                        {
                            "최대 HP"
                        } else {
                            "최대 HP / 최대 MP"
                        };
                        format!("올스탯: +{}, {second} : +{}", values[0], values[1])
                    } else {
                        let joined: Vec<String> = values.iter().map(i32::to_string).collect();
                        format!("{}: {}", prop_type.original_name(), joined.join(", "))
                    };
                    card.line(text, TEXT_COLOR);
                }
                SetItemEffectProp::Option(options) => {
                    for option in options {
                        if let Some(potential) = potentials(*option)
                            && let Some(summary) = potential.summary()
                        {
                            push_markup(&mut card, &summary, TEXT_COLOR);
                        }
                    }
                }
                SetItemEffectProp::OptionToMob(options) => {
                    for option in options {
                        let target = option.mob_name.clone().unwrap_or_else(|| {
                            option
                                .mobs
                                .first()
                                .map_or_else(|| "몬스터".to_owned(), i32::to_string)
                        });
                        let mut parts = vec![format!("{target} 공격시")];
                        for (prop_type, value) in &option.props {
                            if *prop_type == crate::chara::gear_prop::GearPropType::DamR {
                                parts.push(format!("데미지 {value}% 증가"));
                            } else if let Some(text) =
                                gear_prop_string(*prop_type, *value, SignFlag::Auto)
                            {
                                parts.push(text);
                            }
                        }
                        card.line(parts.join(", "), TEXT_COLOR);
                    }
                }
                SetItemEffectProp::ActiveSkill(skills) => {
                    for skill in skills {
                        let name = linker
                            .skill_name(skill.skill_id)
                            .map_or_else(|| skill.skill_id.to_string(), str::to_owned);
                        card.line(
                            format!("<{}> 스킬 사용 가능", name.replace(['\r', '\n'], "")),
                            TEXT_COLOR,
                        );
                    }
                }
                SetItemEffectProp::BonusByTime(bonuses) => {
                    for bonus in bonuses {
                        card.line(format!("{}시간 후", bonus.term_start), TEXT_COLOR);
                        for (prop_type, value) in &bonus.props {
                            if let Some(text) = gear_prop_string(*prop_type, *value, SignFlag::Auto)
                            {
                                card.line(text, TEXT_COLOR);
                            }
                        }
                    }
                }
            }
        }
    }

    card
}

#[cfg(test)]
mod tests {
    use wcr_wz::WzNode;

    use super::mob_card;
    use crate::chara::Mob;
    use crate::string_linker::StringLinker;

    fn mob_with(info: &[(&str, i32)]) -> Mob {
        let mut node = WzNode::directory("0100100.img");
        let mut info_node = WzNode::directory("info");
        for (name, value) in info {
            info_node.push(WzNode::int(*name, *value));
        }
        node.push(info_node);
        Mob::from_node(100_100, &node)
    }

    /// 원본 `MobTooltipRenderer` 126은 고정 데미지 **값**을 문구에 넣는다.
    #[test]
    fn fixed_damage_flag_shows_the_amount() {
        let mob = mob_with(&[("fixedDamage", 12)]);
        let card = mob_card(&mob, &StringLinker::new(), None, &[]);
        let text = card.plain_text();
        assert!(
            text.contains("[12의 고정 데미지를 받음]"),
            "고정 데미지 값이 빠졌다: {text}"
        );
    }

    #[test]
    fn no_fixed_damage_flag_without_the_value() {
        let mob = mob_with(&[]);
        let card = mob_card(&mob, &StringLinker::new(), None, &[]);
        assert!(!card.plain_text().contains("고정 데미지"));
        assert!(card.plain_text().contains("[바디어택 없음]"));
        let ba_mob = mob_with(&[("bodyAttack", 1)]);
        let ba_card = mob_card(&ba_mob, &StringLinker::new(), None, &[]);
        assert!(!ba_card.plain_text().contains("[바디어택 없음]"));
    }

    #[test]
    fn issue1_model_and_linker_regressions() {
        use crate::chara::addition::Addition;
        use crate::chara::gear::Gear;
        use crate::chara::potential::Potential;
        use crate::chara::setitem::SetItem;
        use crate::chara::skill::Skill;
        use crate::chara::tooltip::{IconImage, gear_card, setitem_card, skill_card};
        use crate::chara::value::format_float;
        use crate::string_linker::SourceArea;

        // 1. format_float large and tiny values
        assert_ne!(format_float(1e20), "9223372036854775807");
        assert_ne!(format_float(1e-16), "0");

        // 2. IconImage::is_empty checked_mul overflow
        let huge = IconImage {
            width: 1 << 31,
            height: 1 << 31,
            scale: 1,
            rgba: Vec::new(),
            alt: String::new(),
        };
        assert!(huge.is_empty());

        // 3. Potential::from_node without level child -> None
        let mut pot_node = WzNode::directory("4030000");
        let mut pinfo = WzNode::directory("info");
        pinfo.push(WzNode::string("string", "STR : +#incSTR"));
        pot_node.push(pinfo);
        assert!(Potential::from_node(4_030_000, &pot_node, 1).is_none());

        // 4. SetItem combine_part i32::MAX + mixed part retention
        let mut set_node = WzNode::directory("1000");
        let mut ids = WzNode::directory("ItemID");
        let mut p = WzNode::directory("2147483647");
        p.push(WzNode::int("0", 1_300_000));
        p.push(WzNode::int("1", 1_002_000));
        ids.push(p);
        set_node.push(ids);
        let mut desc = WzNode::directory("Desc");
        desc.push(WzNode::string("weapon", "무기"));
        set_node.push(desc);
        let set = SetItem::from_node(1_000, &set_node);
        assert!(
            set.item_parts
                .iter()
                .any(|part| part.item_ids.contains(&1_002_000))
        );

        // 5. setitem_card complete_count bounded
        let huge_set = SetItem {
            id: 1,
            complete_count: i32::MAX,
            ..SetItem::default()
        };
        assert!(
            setitem_card(&huge_set, &StringLinker::new(), &|_| None)
                .blocks
                .len()
                <= 70
        );

        // 6. Gear hideDesc=0, NotExtend dedup, FixedGrade, NoPotential dedup
        let mut gnode = WzNode::directory("01002000.img");
        let mut ginfo = WzNode::directory("info");
        ginfo.push(WzNode::int("abilityTimeLimited", 1));
        ginfo.push(WzNode::int("notExtend", 1));
        ginfo.push(WzNode::int("fixedGrade", 2));
        ginfo.push(WzNode::int("noPotential", 1));
        ginfo.push(WzNode::int("tuc", 0));
        let mut add = WzNode::directory("addition");
        add.push(WzNode::int("hideDesc", 0));
        ginfo.push(add);
        gnode.push(ginfo);
        let gear = Gear::from_node(1_002_000, &gnode).expect("gear");
        assert!(!gear.addition_hide_desc);
        let attrs = gear.attribute_strings();
        assert_eq!(
            attrs
                .iter()
                .filter(|text| text.contains("연장 불가"))
                .count(),
            1
        );
        assert!(attrs.iter().any(|text| text.contains("재설정 불가")));
        let gcard = gear_card(&gear, &StringLinker::new());
        assert_eq!(gcard.grade, Some(crate::chara::GearGrade::B));
        assert_eq!(gcard.plain_text().matches("잠재능력 설정 불가").count(), 1);

        // 7. Addition MobDie mpRatioProp + newline, con multi/unknown, StatInc lowercase, HpMpChange mp
        let mut md = WzNode::directory("mobdie");
        md.push(WzNode::int("mpIncRatioOnMobDie", 5));
        md.push(WzNode::int("mpRatioProp", 30));
        let md_text = Addition::from_node(&md)
            .expect("mobdie")
            .prop_string()
            .expect("text");
        assert!(md_text.contains("30%의 확률로"));
        assert!(md_text.contains("\r\n일부 지역에서는 기능이 제한될 수 있다."));

        let mut boss = WzNode::directory("boss");
        boss.push(WzNode::int("damage", 10));
        let mut con = WzNode::directory("con");
        con.push(WzNode::int("job", 110));
        con.push(WzNode::int("level", 120));
        con.push(WzNode::int("unknown", 1));
        boss.push(con);
        assert_eq!(
            Addition::from_node(&boss)
                .expect("boss")
                .con_string()
                .as_deref(),
            Some("레벨 120 이상일 때")
        );

        let mut si = WzNode::directory("statinc");
        si.push(WzNode::int("incstr", 5));
        assert_eq!(
            Addition::from_node(&si)
                .expect("statinc")
                .prop_string()
                .as_deref(),
            Some("STR : +5")
        );

        let mut hm = WzNode::directory("hpmpchange");
        hm.push(WzNode::int("mpChangePerTime", 10));
        assert_eq!(
            Addition::from_node(&hm)
                .expect("hpmp")
                .prop_string()
                .as_deref(),
            Some("10초마다 MP 10 회복")
        );

        // 8. Skill case-insensitive override & empty skill_card next-level suppression
        let mut skn = WzNode::directory("1001002");
        let mut c = WzNode::directory("common");
        c.push(WzNode::string("X", "10"));
        skn.push(c);
        let mut lv = WzNode::directory("level");
        let mut l1 = WzNode::directory("1");
        l1.push(WzNode::string("x", "20"));
        lv.push(l1);
        skn.push(lv);
        let sk = Skill::from_node(1_001_002, &skn);
        assert_eq!(sk.property(1, "x").as_deref(), Some("20"));
        assert!(
            !skill_card(&Skill::default(), None, 0, &StringLinker::new())
                .plain_text()
                .contains("[다음레벨")
        );

        // 9. StringLinker update=true merges SkillText & h="" falls back to h1
        let mut linker = StringLinker::new();
        let mut base = WzNode::directory("Skill.img");
        let mut e1 = WzNode::directory("1001002");
        e1.push(WzNode::string("name", "슬래시"));
        e1.push(WzNode::string("desc", "설명"));
        e1.push(WzNode::string("h", ""));
        e1.push(WzNode::string("h1", "공격력 10"));
        base.push(e1);
        linker.load_image(SourceArea::String, "Skill.img", &base, false);
        assert_eq!(
            linker.skill_text(1_001_002).expect("text").h,
            vec!["공격력 10".to_owned()]
        );
        let mut delta = WzNode::directory("Skill.img");
        let mut e2 = WzNode::directory("1001002");
        e2.push(WzNode::string("name", "슬래시2"));
        delta.push(e2);
        linker.load_image(SourceArea::String, "Skill.img", &delta, true);
        let merged = linker.skill_text(1_001_002).expect("merged");
        assert_eq!(merged.name, "슬래시2");
        assert_eq!(merged.desc.as_deref(), Some("설명"));
        assert_eq!(merged.h, vec!["공격력 10".to_owned()]);
    }
}
