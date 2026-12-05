//! 세트 아이템 모델 (CHR-05) — 원본 `SetItem.cs`와 `SetItem*` 보조 클래스.
//!
//! `Etc.wz/SetItemInfo.img/<세트ID>`를 읽는다(원본은 `StringLinker.StringSetItem`과 같이 쓴다).
//! 카드 문구는 `SetItemTooltipRender`의 순서를 따른다: 세트 이름 → 부위 목록 → `n세트효과` 블록.
//!
//! # 원본과 같은 점
//!
//! * `setItemName`/`completeCount`/`parts`/`expandToolTip`, `ItemID/<n>`(값 또는
//!   `representName`/`typeName`/`byGender` + 번호별 ID), `Effect/<n>`.
//! * `Effect`의 `Option`(잠재 옵션 참조 — `option`/`level`), `OptionToMob`, `activeSkill`,
//!   `bonusByTime`, 그 외 속성은 [`GearPropType`] 값으로.
//! * `Desc/weapon|subweapon|pocket|emblem`은 그 분류에 해당하는 부위를 하나로 합친다
//!   (원본 `CombinePart`).
//!
//! # 원본과 다른 점(의도)
//!
//! * 잠재 옵션(`Option`)은 **코드와 레벨만** 들고 있다. 실제 문구는 앱이 `Item/ItemOption.img`를
//!   열어 [`crate::chara::potential::Potential`]으로 만들고 카드에 넘긴다(`wcr-core`는 다른
//!   WZ를 열지 않는다).
//! * 원본의 다중 값 속성(`incAllStat_incMHP` 등)은 [`SetItemEffectProp::Multi`]로 보존한다.

use std::collections::BTreeMap;

use wcr_wz::WzNode;

use crate::chara::gear_prop::GearPropType;
use crate::chara::gear_type::GearType;
use crate::chara::value::{read_int, value_text};

/// 세트 부위 하나(원본 `SetItemIDPart`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SetItemPart {
    /// 부위 번호(`ItemID/<n>`의 `n`).
    pub part: i32,
    /// 이 부위에 속한 장비 ID.
    pub item_ids: Vec<i32>,
    /// 표시 이름(`representName`).
    pub represent_name: Option<String>,
    /// 표시 분류(`typeName`).
    pub type_name: Option<String>,
    /// 성별별로 나누어 보여 주는가.
    pub by_gender: bool,
}

pub use crate::chara::potential::OptionRef;

/// 몬스터별 추가 데미지(원본 `SetItemOptionToMob`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MobOption {
    /// 대상 몹 ID.
    pub mobs: Vec<i32>,
    /// 대상 몹 이름(있으면 ID 대신).
    pub mob_name: Option<String>,
    /// 속성 값.
    pub props: BTreeMap<GearPropType, i64>,
}

/// 세트 효과로 쓰는 스킬(원본 `SetItemActiveSkill`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ActiveSkill {
    /// 스킬 ID.
    pub skill_id: i32,
    /// 스킬 레벨.
    pub level: i32,
}

/// 시간 경과 후 추가 효과(원본 `SetItemBonusByTime`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BonusByTime {
    /// 시작 시각(`termStart`).
    pub term_start: i32,
    /// 속성 값.
    pub props: BTreeMap<GearPropType, i64>,
}

/// 세트 효과의 속성 하나.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SetItemEffectProp {
    /// 단일 값 속성.
    Gear(GearPropType, i64),
    /// 여러 값을 가진 속성(원본 `List<int>`).
    Multi(GearPropType, Vec<i32>),
    /// 잠재 옵션 참조.
    Option(Vec<OptionRef>),
    /// 몬스터별 추가 데미지.
    OptionToMob(Vec<MobOption>),
    /// 사용 가능 스킬.
    ActiveSkill(Vec<ActiveSkill>),
    /// 시간 경과 추가 효과.
    BonusByTime(Vec<BonusByTime>),
}

/// 세트 효과 하나(원본 `SetItemEffect`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SetItemEffect {
    /// 속성 목록(원본 `SortedDictionary` 순서).
    pub props: Vec<SetItemEffectProp>,
}

/// 세트 아이템 하나(원본 `SetItem`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SetItem {
    /// 세트 ID.
    pub id: i32,
    /// 세트 이름(`setItemName`).
    pub name: Option<String>,
    /// 완성 개수(`completeCount`).
    pub complete_count: i32,
    /// `parts`.
    pub parts: bool,
    /// 툴팁 확장(`expandToolTip`).
    pub expand_tooltip: bool,
    /// 부위 목록.
    pub item_parts: Vec<SetItemPart>,
    /// `n세트효과` 목록.
    pub effects: BTreeMap<i32, SetItemEffect>,
}

impl SetItem {
    /// 세트 노드에서 만든다. 노드 이름이 숫자가 아니어도 `id`를 그대로 쓴다.
    #[must_use]
    pub fn from_node(id: i32, node: &WzNode) -> Self {
        let mut set = Self {
            id,
            ..Self::default()
        };
        let mut desc: BTreeMap<String, String> = BTreeMap::new();
        for child in &node.children {
            match child.name.as_str() {
                "setItemName" => set.name = value_text(child),
                "completeCount" => set.complete_count = read_int(child).unwrap_or(0),
                "parts" => set.parts = read_int(child).unwrap_or(0) != 0,
                "expandToolTip" => set.expand_tooltip = read_int(child).unwrap_or(0) != 0,
                "ItemID" => read_item_ids(child, &mut set.item_parts),
                "Effect" => read_effects(child, &mut set.effects),
                "Desc" => {
                    for entry in &child.children {
                        if let Some(text) = value_text(entry) {
                            desc.insert(entry.name.clone(), text);
                        }
                    }
                }
                _ => {}
            }
        }
        for (key, value) in desc {
            let predicate: Option<(GearMatcher, GearType)> = match key.as_str() {
                "weapon" => Some((|gear_type| gear_type.is_weapon(), GearType::WEAPON)),
                "subweapon" => Some((|gear_type| gear_type.is_sub_weapon(), GearType::SUB_WEAPON)),
                "pocket" => Some((|gear_type| gear_type == GearType::POCKET, GearType::POCKET)),
                "emblem" => Some((|gear_type| gear_type == GearType::EMBLEM, GearType::EMBLEM)),
                _ => None,
            };
            if let Some((matches, type_constant)) = predicate
                && let Some(part_index) = combine_part(&mut set.item_parts, matches)
                && let Some(part) = set
                    .item_parts
                    .iter_mut()
                    .find(|candidate| candidate.part == part_index)
            {
                part.represent_name = Some(value);
                part.type_name = type_constant.label().map(str::to_owned);
            }
        }
        set
    }
}

fn read_item_ids(node: &WzNode, parts: &mut Vec<SetItemPart>) {
    for child in &node.children {
        let Ok(index) = child.name.parse::<i32>() else {
            continue;
        };
        if child.children.is_empty() {
            let Some(item_id) = read_int(child) else {
                continue;
            };
            parts.push(SetItemPart {
                part: index,
                item_ids: vec![item_id],
                ..SetItemPart::default()
            });
            continue;
        }
        let mut part = SetItemPart {
            part: index,
            ..SetItemPart::default()
        };
        for entry in &child.children {
            match entry.name.as_str() {
                "representName" => part.represent_name = value_text(entry),
                "typeName" => part.type_name = value_text(entry),
                "byGender" => part.by_gender = read_int(entry).unwrap_or(0) != 0,
                name => {
                    // 키가 0부터 시작할 수 있다(원본 주석).
                    if name.parse::<i32>().is_ok_and(|index| index >= 0)
                        && let Some(item_id) = read_int(entry)
                    {
                        part.item_ids.push(item_id);
                    }
                }
            }
        }
        parts.push(part);
    }
}

fn read_effects(node: &WzNode, effects: &mut BTreeMap<i32, SetItemEffect>) {
    for child in &node.children {
        let Ok(count) = child.name.parse::<i32>() else {
            continue;
        };
        let mut effect = SetItemEffect::default();
        for prop in &child.children {
            match prop.name.as_str() {
                "Option" => {
                    let options: Vec<OptionRef> = prop
                        .children
                        .iter()
                        .map(|entry| OptionRef {
                            option: entry.find("option").and_then(read_int).unwrap_or(0),
                            level: entry.find("level").and_then(read_int).unwrap_or(0),
                        })
                        .collect();
                    effect.props.push(SetItemEffectProp::Option(options));
                }
                "OptionToMob" => {
                    let mut options = Vec::new();
                    for entry in crate::chara::value::indexed_children_from_one(prop) {
                        let mut option = MobOption::default();
                        for field in &entry.children {
                            match field.name.as_str() {
                                "mob" => {
                                    for mob in &field.children {
                                        option.mobs.push(read_int(mob).unwrap_or(0));
                                    }
                                }
                                "mobName" => option.mob_name = value_text(field),
                                name => {
                                    if let Some(prop_type) = GearPropType::from_name(name)
                                        && let Some(value) = read_int(field)
                                    {
                                        option.props.insert(prop_type, i64::from(value));
                                    }
                                }
                            }
                        }
                        options.push(option);
                    }
                    effect.props.push(SetItemEffectProp::OptionToMob(options));
                }
                "activeSkill" => {
                    let mut skills = Vec::new();
                    for entry in crate::chara::value::indexed_children(prop) {
                        skills.push(ActiveSkill {
                            skill_id: entry.find("id").and_then(read_int).unwrap_or(0),
                            level: entry.find("level").and_then(read_int).unwrap_or(0),
                        });
                    }
                    effect.props.push(SetItemEffectProp::ActiveSkill(skills));
                }
                "bonusByTime" => {
                    let mut bonuses = Vec::new();
                    for entry in crate::chara::value::indexed_children(prop) {
                        let mut bonus = BonusByTime::default();
                        for field in &entry.children {
                            if field.name == "termStart" {
                                bonus.term_start = read_int(field).unwrap_or(0);
                            } else if let Some(prop_type) = GearPropType::from_name(&field.name)
                                && let Some(value) = read_int(field)
                            {
                                bonus.props.insert(prop_type, i64::from(value));
                            }
                        }
                        bonuses.push(bonus);
                    }
                    effect.props.push(SetItemEffectProp::BonusByTime(bonuses));
                }
                name => {
                    let Some(prop_type) = GearPropType::from_name(name) else {
                        continue;
                    };
                    if prop.children.is_empty() {
                        if let Some(value) = read_int(prop) {
                            effect
                                .props
                                .push(SetItemEffectProp::Gear(prop_type, i64::from(value)));
                        }
                    } else {
                        let values: Vec<i32> = prop.children.iter().filter_map(read_int).collect();
                        effect
                            .props
                            .push(SetItemEffectProp::Multi(prop_type, values));
                    }
                }
            }
        }
        effects.insert(count, effect);
    }
}

/// 장비 분류 술어(`weapon`/`subweapon`/`pocket`/`emblem`).
type GearMatcher = fn(GearType) -> bool;

/// 원본 `CombinePart`: 조건에 맞는 부위들을 하나로 합치고 새 부위 번호를 돌려준다.
fn combine_part(parts: &mut Vec<SetItemPart>, matches: GearMatcher) -> Option<i32> {
    let mut collected = Vec::new();
    let mut max_index: Option<i32> = None;
    for part in parts.iter() {
        max_index = Some(max_index.map_or(part.part, |current| current.max(part.part)));
        for item_id in &part.item_ids {
            if matches(GearType::from_code(*item_id)) {
                collected.push(*item_id);
            }
        }
    }
    if collected.is_empty() {
        return None;
    }
    // 맞는 ID만 덜어 낸다. 같은 부위에 무기와 모자가 섞여 있어도 모자를 지우지 않는다
    // (예전에는 부위를 통째로 지워 `Desc/weapon`이 `Cap`을 없앴다).
    for part in parts.iter_mut() {
        part.item_ids
            .retain(|item_id| !matches(GearType::from_code(*item_id)));
    }
    parts.retain(|part| !part.item_ids.is_empty());
    // 부위 번호 `i32::MAX`에서 `+ 1`이 넘쳐 패닉하던 것을 피하고(교차 리뷰 재현),
    // 남은 부위가 이미 쓰는 번호를 다시 쓰지 않는다. `i32::MAX` 부위가 살아남으면 더 올릴 수
    // 없으므로 부위가 쓰지 않는 가장 작은 번호를 고른다(예전에는 같은 번호를 받아
    // `SetItem::from_node`가 먼저 찾은 부위에 무기 설명을 붙였다).
    let mut part = max_index.unwrap_or(0).saturating_add(1);
    if parts.iter().any(|existing| existing.part == part) {
        part = 0;
        while parts.iter().any(|existing| existing.part == part) {
            part += 1;
        }
    }
    parts.push(SetItemPart {
        part,
        item_ids: collected,
        ..SetItemPart::default()
    });
    Some(part)
}

#[cfg(test)]
mod tests {
    use wcr_wz::WzNode;

    use super::{SetItem, SetItemEffectProp, SetItemPart};
    use crate::chara::gear_prop::GearPropType;

    fn setitem_node() -> WzNode {
        let mut node = WzNode::directory("1000");
        node.push(WzNode::string("setItemName", "빨간 세트"));
        node.push(WzNode::int("completeCount", 3));
        let mut item_ids = WzNode::directory("ItemID");
        item_ids.push(WzNode::int("0", 1_002_000));
        let mut cap = WzNode::directory("1");
        cap.push(WzNode::string("representName", "빨간 모자"));
        cap.push(WzNode::string("typeName", "모자"));
        cap.push(WzNode::int("0", 1_002_000));
        item_ids.push(cap);
        node.push(item_ids);
        let mut effects = WzNode::directory("Effect");
        let mut three = WzNode::directory("3");
        three.push(WzNode::int("incSTR", 5));
        three.push(WzNode::int("incPAD", 2));
        let mut option = WzNode::directory("Option");
        let mut first = WzNode::directory("0");
        first.push(WzNode::int("option", 4_030_000));
        first.push(WzNode::int("level", 3));
        option.push(first);
        three.push(option);
        effects.push(three);
        node.push(effects);
        node
    }

    #[test]
    fn parses_parts_and_effects() {
        let set = SetItem::from_node(1_000, &setitem_node());
        assert_eq!(set.name.as_deref(), Some("빨간 세트"));
        assert_eq!(set.complete_count, 3);
        assert_eq!(set.item_parts.len(), 2);
        assert_eq!(set.item_parts[1].type_name.as_deref(), Some("모자"));
        let effect = set.effects.get(&3).expect("3세트");
        assert!(
            effect
                .props
                .iter()
                .any(|prop| matches!(prop, SetItemEffectProp::Gear(GearPropType::IncStr, 5)))
        );
        assert!(effect.props.iter().any(|prop| matches!(
            prop,
            SetItemEffectProp::Option(options) if options.len() == 1 && options[0].level == 3
        )));
    }

    #[test]
    fn desc_weapon_combines_matching_parts() {
        let mut node = setitem_node();
        let mut desc = WzNode::directory("Desc");
        desc.push(WzNode::string("weapon", "무기"));
        node.push(desc);
        let mut item_ids = node.find("ItemID").expect("ItemID").clone();
        item_ids.push(WzNode::int("2", 1_300_000));
        *node.find_mut("ItemID").expect("ItemID") = item_ids;
        let set = SetItem::from_node(1_000, &node);
        let weapon = set
            .item_parts
            .iter()
            .find(|part| part.represent_name.as_deref() == Some("무기"))
            .expect("합쳐진 무기 부위");
        assert_eq!(weapon.item_ids, vec![1_300_000]);
        assert_eq!(weapon.type_name.as_deref(), Some("무기"));
    }

    /// `ItemID/<i32::MAX>`에서 부위 번호를 더할 때 넘치지 않는다(교차 리뷰 재현).
    #[test]
    fn combine_part_does_not_overflow_the_part_number() {
        let mut parts = vec![SetItemPart {
            part: i32::MAX,
            item_ids: vec![1_300_000],
            ..SetItemPart::default()
        }];
        let combined = super::combine_part(&mut parts, |gear_type| gear_type.is_weapon());
        assert_eq!(combined, Some(i32::MAX));
        assert_eq!(parts.len(), 1);
        assert_eq!(parts[0].item_ids, vec![1_300_000]);
    }

    /// 한 부위에 무기와 모자가 섞여 있으면 무기만 합치고 모자는 남긴다(교차 리뷰 재현).
    #[test]
    fn combine_part_keeps_non_matching_ids_in_a_mixed_part() {
        let mut parts = vec![SetItemPart {
            part: 1,
            item_ids: vec![1_300_000, 1_002_000],
            ..SetItemPart::default()
        }];
        let combined = super::combine_part(&mut parts, |gear_type| gear_type.is_weapon());
        assert_eq!(combined, Some(2));
        assert!(
            parts.iter().any(|part| part.item_ids == vec![1_002_000]),
            "모자가 사라졌다: {parts:?}"
        );
        assert!(
            parts
                .iter()
                .any(|part| part.part == 2 && part.item_ids == vec![1_300_000])
        );
    }

    /// `i32::MAX` 부위가 살아남아도 새 부위는 **쓰이지 않은** 번호를 받는다(교차 리뷰 재현).
    #[test]
    fn combine_part_avoids_a_max_index_that_survives() {
        let mut parts = vec![SetItemPart {
            part: i32::MAX,
            item_ids: vec![1_300_000, 1_002_000],
            ..SetItemPart::default()
        }];
        let combined = super::combine_part(&mut parts, |gear_type| gear_type.is_weapon());
        let combined = combined.expect("합친 부위");
        assert_ne!(combined, i32::MAX, "부위 번호가 겹쳤다: {parts:?}");
        let mut numbers: Vec<i32> = parts.iter().map(|part| part.part).collect();
        numbers.sort_unstable();
        numbers.dedup();
        assert_eq!(
            numbers.len(),
            parts.len(),
            "부위 번호가 중복됐다: {parts:?}"
        );
        assert!(
            parts
                .iter()
                .any(|part| part.part == i32::MAX && part.item_ids == vec![1_002_000]),
            "모자가 자기 부위에 남지 않았다: {parts:?}"
        );
    }

    /// 위 경우를 `from_node`로 끝까지 돌려 모자가 자기 설명을, 무기가 새 부위를 갖는다.
    #[test]
    fn max_index_part_keeps_its_description() {
        let mut node = setitem_node();
        let mut item_ids = WzNode::directory("ItemID");
        let mut mixed = WzNode::directory(&i32::MAX.to_string());
        mixed.push(WzNode::string("representName", "빨간 모자"));
        mixed.push(WzNode::string("typeName", "모자"));
        mixed.push(WzNode::int("0", 1_002_000));
        mixed.push(WzNode::int("1", 1_300_000));
        item_ids.push(mixed);
        *node.find_mut("ItemID").expect("ItemID") = item_ids;
        let mut desc = WzNode::directory("Desc");
        desc.push(WzNode::string("weapon", "무기"));
        node.push(desc);

        let set = SetItem::from_node(1_000, &node);
        let cap = set
            .item_parts
            .iter()
            .find(|part| part.item_ids == vec![1_002_000])
            .expect("모자 부위");
        assert_eq!(cap.represent_name.as_deref(), Some("빨간 모자"));
        assert_eq!(cap.type_name.as_deref(), Some("모자"));
        let weapon = set
            .item_parts
            .iter()
            .find(|part| part.represent_name.as_deref() == Some("무기"))
            .expect("합쳐진 무기 부위");
        assert_eq!(weapon.item_ids, vec![1_300_000]);
        assert_ne!(weapon.part, cap.part, "부위 번호가 겹쳤다");
    }
}
