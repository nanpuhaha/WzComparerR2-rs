//! 장비 성장·봉인 정보 (CHR-06) — 원본 `GearLevelInfo.cs`·`GearSealedInfo.cs`.
//!
//! `Character/<분류>/<분류>.wz/<ID>.img/info/level/info/<n>`(성장)과
//! `info/sealed/info/<n>`(봉인)을 읽는다.
//!
//! # 원본과 같은 점
//!
//! * 성장 정보의 `exp`·`point`·`decPoint`는 정수, 나머지 자식은 이름 끝의 `Min`/`Max`를 떼어
//!   [`GearPropType`]으로 읽고 [`BonusRange`]에 최소/최대를 채운다(`Min`/`Max`가 없으면 둘 다 같은
//!   값 — 원본 `range.Min = range.Max = child.GetValue(0)`).
//! * 봉인의 `exp`·속성, `icon`/`iconRaw` 유무.
//!
//! # 원본과 다른 점(의도)
//!
//! * 아이콘 픽셀은 디코드하지 않는다(`GearSealedInfo::has_icon`만).

use std::collections::BTreeMap;

use wcr_wz::WzNode;

use crate::chara::gear_prop::GearPropType;
use crate::chara::value::read_int_ex as read_int;

/// 성장 단계에서 오르는 속성 범위(원본 `GearLevelInfo.Range`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct BonusRange {
    /// 최소.
    pub min: i32,
    /// 최대.
    pub max: i32,
}

/// 장비 성장 한 단계(원본 `GearLevelInfo`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GearLevelInfo {
    /// 단계(레벨).
    pub level: i32,
    /// 오르는 속성.
    pub bonus_props: BTreeMap<GearPropType, BonusRange>,
    /// 필요 경험치.
    pub exp: i32,
    /// 포인트.
    pub point: i32,
    /// 감소 포인트.
    pub dec_point: i32,
    /// 설명(`case/<level>/hs`).
    pub hs: Option<String>,
    /// 확률(`case/<n>/prob`).
    pub prob: i32,
    /// 확률 합(원본 `ProbTotal`).
    pub prob_total: i32,
    /// 무작위 스킬(스킬 ID → 레벨).
    pub skills: BTreeMap<i32, i32>,
    /// 장비 스킬(스킬 ID → 레벨).
    pub equipment_skills: BTreeMap<i32, i32>,
}

impl GearLevelInfo {
    /// 노드에서 성장 단계를 만든다(원본 `GearLevelInfo.CreateFromNode`).
    ///
    /// 단계 번호는 노드 이름에서 정수로 읽는다(원본은 호출자가 `Level`을 따로 채운다 —
    /// [`GearLevelInfo::from_node_with_level`]도 같은 일을 한다).
    #[must_use]
    pub fn from_node(node: &WzNode) -> Self {
        let level = node.name.trim().parse().unwrap_or(0);
        Self::from_node_with_level(level, node)
    }

    /// 단계 번호를 지정해 읽는다(원본 `info.Level = Int32.TryParse(levelInfoNode.Text)`).
    #[must_use]
    pub fn from_node_with_level(level: i32, node: &WzNode) -> Self {
        let mut info = Self {
            level,
            ..Self::default()
        };
        for child in &node.children {
            match child.name.as_str() {
                "exp" => {
                    info.exp = read_int(child).unwrap_or(0);
                    continue;
                }
                "point" => {
                    info.point = read_int(child).unwrap_or(0);
                    continue;
                }
                "decPoint" => {
                    info.dec_point = read_int(child).unwrap_or(0);
                    continue;
                }
                _ => {}
            }
            let (prefix, min, max) = if let Some(prefix) = child.name.strip_suffix("Min") {
                (prefix, true, false)
            } else if let Some(prefix) = child.name.strip_suffix("Max") {
                (prefix, false, true)
            } else {
                (child.name.as_str(), false, false)
            };
            let Some(prop) = GearPropType::from_name(prefix) else {
                continue;
            };
            let value = read_int(child).unwrap_or(0);
            let range = info.bonus_props.entry(prop).or_default();
            if min {
                range.min = value;
            } else if max {
                range.max = value;
            } else {
                range.min = value;
                range.max = value;
            }
        }
        info
    }
}

/// 장비 봉인 한 단계(원본 `GearSealedInfo`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GearSealedInfo {
    /// 단계(레벨).
    pub level: i32,
    /// 오르는 속성.
    pub bonus_props: BTreeMap<GearPropType, i32>,
    /// 필요 경험치.
    pub exp: i32,
    /// 아이콘이 있는가(`icon`·`iconRaw` 중 하나).
    pub has_icon: bool,
}

impl GearSealedInfo {
    /// 노드에서 봉인 단계를 만든다(원본 `GearSealedInfo.CreateFromNode`).
    #[must_use]
    pub fn from_node(node: &WzNode) -> Self {
        let level = node.name.trim().parse().unwrap_or(0);
        Self::from_node_with_level(level, node)
    }

    /// 단계 번호를 지정해 읽는다.
    #[must_use]
    pub fn from_node_with_level(level: i32, node: &WzNode) -> Self {
        let mut info = Self {
            level,
            ..Self::default()
        };
        for child in &node.children {
            match child.name.as_str() {
                "exp" => info.exp = read_int(child).unwrap_or(0),
                "icon" | "iconRaw" => info.has_icon = true,
                name => {
                    if let Some(prop) = GearPropType::from_name(name) {
                        info.bonus_props.insert(prop, read_int(child).unwrap_or(0));
                    }
                }
            }
        }
        info
    }
}

#[cfg(test)]
mod tests {
    use wcr_wz::WzNode;

    use super::{GearLevelInfo, GearSealedInfo};
    use crate::chara::gear_prop::GearPropType;

    #[test]
    fn parses_growth_ranges() {
        let mut node = WzNode::directory("1");
        node.push(WzNode::int("exp", 100));
        node.push(WzNode::int("point", 1));
        node.push(WzNode::int("incSTRMin", 1));
        node.push(WzNode::int("incSTRMax", 3));
        node.push(WzNode::int("incPAD", 2));
        node.push(WzNode::int("unknownProp", 9));
        let info = GearLevelInfo::from_node(&node);
        assert_eq!(info.level, 1);
        assert_eq!(info.exp, 100);
        assert_eq!(info.point, 1);
        let str_range = info.bonus_props.get(&GearPropType::IncStr).copied();
        assert_eq!(str_range.map(|range| (range.min, range.max)), Some((1, 3)));
        let pad = info.bonus_props.get(&GearPropType::IncPad).copied();
        assert_eq!(pad.map(|range| (range.min, range.max)), Some((2, 2)));
        assert_eq!(info.bonus_props.len(), 2);
    }

    #[test]
    fn min_only_range_keeps_zero_max() {
        let mut node = WzNode::directory("2");
        node.push(WzNode::int("incDEXMin", 4));
        let info = GearLevelInfo::from_node(&node);
        let range = info.bonus_props.get(&GearPropType::IncDex).copied();
        assert_eq!(range.map(|range| (range.min, range.max)), Some((4, 0)));
    }

    #[test]
    fn parses_sealed_info() {
        let mut node = WzNode::directory("3");
        node.push(WzNode::int("exp", 50));
        node.push(WzNode::directory("icon"));
        node.push(WzNode::int("incMHP", 100));
        let info = GearSealedInfo::from_node(&node);
        assert_eq!(info.level, 3);
        assert_eq!(info.exp, 50);
        assert!(info.has_icon);
        assert_eq!(info.bonus_props.get(&GearPropType::IncMhp), Some(&100));
    }

    #[test]
    fn explicit_level_overrides_name() {
        let node = WzNode::directory("not-a-number");
        let info = GearLevelInfo::from_node_with_level(7, &node);
        assert_eq!(info.level, 7);
    }
}
