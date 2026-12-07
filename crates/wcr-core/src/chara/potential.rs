//! 잠재능력 한 줄 (CHR-01 확장) — 원본 `Potential.cs`.
//!
//! `Item/ItemOption.img`의 항목 하나(`NNNNNN`)를 **미리 연 노드**로 받아 해석한다.
//! `wcr-core`는 다른 WZ를 열지 않으므로(경계), 앱이 `ItemOption.img`를 찾아
//! [`Potential::from_node`]에 넘긴다. 카드에는 [`Potential::summary`]의 문자열이 들어간다.
//!
//! # 원본과 같은 점
//!
//! * `info/optionType`·`reqLevel`·`weight`·`string`, `level/<레벨>/<속성>` 값을 읽는다.
//! * `string`의 `#<속성 이름>`을 **긴 이름부터** 값으로 바꾼다(원본 `ConvertSummary`).
//! * `face`는 값이 없어도 0으로 넣는다(원본 분기).
//! * `#` 접두 이름이 없으면 `string`을 그대로 돌려준다.
//!
//! # 원본과 다른 점
//!
//! * `level` 노드에 요청 레벨이 없으면 `None`(원본 `null`) — 호출자는 그 옵션을 건너뛴다.
//! * `propsF`(실수 속성)를 따로 두지 않고 [`PotentialValue`] 하나로 합친다(정수/실수 구분은
//!   표시 문자열에만 쓰인다).

use std::collections::BTreeMap;

use wcr_wz::WzNode;

use crate::chara::gear_prop::GearPropType;
use crate::chara::value::{format_float, read_f64, read_i64, read_int, value_text};

/// 잠재 옵션 값(정수 또는 실수).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PotentialValue {
    /// 정수.
    Int(i64),
    /// 실수.
    Float(f64),
}

impl PotentialValue {
    /// 표시 문자열(원본 `ToString()`).
    #[must_use]
    pub fn text(self) -> String {
        match self {
            Self::Int(value) => value.to_string(),
            Self::Float(value) => format_float(value),
        }
    }
}

/// 잠재 옵션 참조(`info/option/<n>`의 `option`·`level`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct OptionRef {
    /// 옵션 코드.
    pub option: i32,
    /// 옵션 레벨.
    pub level: i32,
}

/// 잠재 옵션 하나(원본 `Potential`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Potential {
    /// 옵션 코드(`NNNNNN`).
    pub code: i32,
    /// 적용 부위(`info/optionType`).
    pub option_type: i32,
    /// 요구 레벨(`info/reqLevel`).
    pub req_level: i32,
    /// 가중치(`info/weight`).
    pub weight: i32,
    /// 표시 문자열(`info/string`, `#속성` 자리 포함).
    pub string_summary: Option<String>,
    /// 레벨별 속성 값.
    pub props: BTreeMap<GearPropType, PotentialValue>,
}

impl Potential {
    /// `.img` 없이 코드와 요약문만으로 만든다(테스트·카드 합성용).
    #[must_use]
    pub fn new(code: i32, string_summary: impl Into<String>) -> Self {
        Self {
            code,
            string_summary: Some(string_summary.into()),
            ..Self::default()
        }
    }

    /// `ItemOption.img`의 항목 노드에서 잠재 옵션을 만든다.
    ///
    /// `level` 자식 노드가 없으면 `None`이다(예전에는 빈 `props`의 `Some`을 돌려줘 카드에
    /// 값 없는 잠재 옵션이 붙었다).
    #[must_use]
    pub fn from_node(code: i32, node: &WzNode, level: i32) -> Option<Self> {
        let mut potential = Self {
            code,
            ..Self::default()
        };
        let mut has_levels = false;
        for sub in &node.children {
            match sub.name.as_str() {
                "info" => {
                    for info in &sub.children {
                        match info.name.as_str() {
                            "optionType" => {
                                potential.option_type = read_int(info).unwrap_or(0);
                            }
                            "reqLevel" => potential.req_level = read_int(info).unwrap_or(0),
                            "weight" => potential.weight = read_int(info).unwrap_or(0),
                            "string" => potential.string_summary = value_text(info),
                            _ => {}
                        }
                    }
                }
                "level" => {
                    has_levels = true;
                    let level_node = sub.find(&level.to_string())?;
                    for prop in &level_node.children {
                        let Some(prop_type) = GearPropType::from_name(&prop.name) else {
                            continue;
                        };
                        if prop_type == GearPropType::Face {
                            potential.props.insert(prop_type, PotentialValue::Int(0));
                        } else if let Some(value) = read_i64(prop) {
                            potential
                                .props
                                .insert(prop_type, PotentialValue::Int(value));
                        } else if let Some(value) = read_f64(prop) {
                            potential
                                .props
                                .insert(prop_type, PotentialValue::Float(value));
                        }
                    }
                }
                _ => {}
            }
        }
        has_levels.then_some(potential)
    }

    /// 카드에 넣을 문구(원본 `ConvertSummary`). `string`이 없으면 `None`.
    #[must_use]
    pub fn summary(&self) -> Option<String> {
        let template = self.string_summary.as_ref()?;
        let mut names: Vec<(&GearPropType, &PotentialValue)> = self.props.iter().collect();
        names.sort_by_key(|(prop, _)| std::cmp::Reverse(prop.original_name().len()));
        let mut text = template.clone();
        for (prop, value) in names {
            text = text.replace(&format!("#{}", prop.original_name()), &value.text());
        }
        Some(text)
    }

    /// `info/optionType`이 이 장비 분류에 붙는가(원본 `CheckOptionType`).
    ///
    /// `0`은 공용, `10`은 무기·보조무기·방패, `11`은 그 외, `20`은 방어구, `40`은 액세서리,
    /// `51`~`55`는 모자·상의·하의·장갑·신발이다.
    #[must_use]
    pub fn applies_to(&self, gear_type: crate::chara::gear_type::GearType) -> bool {
        use crate::chara::gear_type::GearType;
        match self.option_type {
            0 => true,
            10 => {
                gear_type.is_weapon() || gear_type.is_sub_weapon() || gear_type == GearType::SHIELD
            }
            11 => !Self {
                option_type: 10,
                ..Self::default()
            }
            .applies_to(gear_type),
            20 => {
                gear_type.is_sub_weapon()
                    || matches!(
                        gear_type,
                        GearType::PANTS
                            | GearType::SHOES
                            | GearType::CAP
                            | GearType::COAT
                            | GearType::LONGCOAT
                            | GearType::GLOVE
                            | GearType::CAPE
                            | GearType::BELT
                            | GearType::SHOULDER_PAD
                    )
            }
            40 => matches!(
                gear_type,
                GearType::FACE_ACCESSORY
                    | GearType::EYE_ACCESSORY
                    | GearType::RING
                    | GearType::EARRINGS
                    | GearType::PENDANT
            ),
            51 => gear_type == GearType::CAP,
            52 => matches!(gear_type, GearType::COAT | GearType::LONGCOAT),
            53 => gear_type == GearType::PANTS,
            54 => gear_type == GearType::GLOVE,
            55 => gear_type == GearType::SHOES,
            _ => false,
        }
    }

    /// 요구 레벨에 해당하는 잠재 레벨(원본 `GetPotentialLevel`).
    #[must_use]
    pub fn level_for_req_level(gear_req_level: i32) -> i32 {
        if gear_req_level <= 0 {
            1
        } else if gear_req_level >= 200 {
            20
        } else {
            (gear_req_level + 9) / 10
        }
    }
}

#[cfg(test)]
mod tests {
    use wcr_wz::WzNode;

    use super::{Potential, PotentialValue};
    use crate::chara::gear_prop::GearPropType;
    use crate::chara::gear_type::GearType;

    fn option_node() -> WzNode {
        let mut node = WzNode::directory("4030000");
        let mut info = WzNode::directory("info");
        info.push(WzNode::string("string", "STR : +#incSTR, DEX : +#incDEX"));
        info.push(WzNode::int("optionType", 0));
        info.push(WzNode::int("reqLevel", 100));
        node.push(info);
        let mut level = WzNode::directory("level");
        let mut first = WzNode::directory("3");
        first.push(WzNode::int("incSTR", 12));
        first.push(WzNode::int("incDEX", 6));
        level.push(first);
        node.push(level);
        node
    }

    #[test]
    fn parses_level_props_and_summary() {
        let option = Potential::from_node(4_030_000, &option_node(), 3).expect("option");
        assert_eq!(
            option.props.get(&GearPropType::IncStr),
            Some(&PotentialValue::Int(12))
        );
        assert_eq!(
            option.props.get(&GearPropType::IncDex),
            Some(&PotentialValue::Int(6))
        );
        assert_eq!(option.summary().as_deref(), Some("STR : +12, DEX : +6"));
        assert_eq!(option.req_level, 100);
    }

    #[test]
    fn missing_level_is_none() {
        assert!(Potential::from_node(4_030_000, &option_node(), 4).is_none());
    }

    #[test]
    fn every_property_token_is_replaced() {
        let mut node = WzNode::directory("4030000");
        let mut info = WzNode::directory("info");
        info.push(WzNode::string("string", "#incSTR / #incDEX"));
        node.push(info);
        let mut level = WzNode::directory("level");
        let mut first = WzNode::directory("1");
        first.push(WzNode::int("incSTR", 5));
        first.push(WzNode::int("incDEX", 3));
        level.push(first);
        node.push(level);
        let option = Potential::from_node(4_030_000, &node, 1).expect("option");
        assert_eq!(option.summary().as_deref(), Some("5 / 3"));
    }

    #[test]
    fn option_type_matches_upstream_slots() {
        let weapon = Potential {
            option_type: 10,
            ..Potential::default()
        };
        assert!(weapon.applies_to(GearType::OH_SWORD));
        assert!(!weapon.applies_to(GearType::CAP));
        let cap = Potential {
            option_type: 51,
            ..Potential::default()
        };
        assert!(cap.applies_to(GearType::CAP));
        assert_eq!(Potential::level_for_req_level(120), 12);
        assert_eq!(Potential::level_for_req_level(0), 1);
    }

    #[test]
    fn preserves_i64_values_exceeding_i32_max() {
        let mut node = WzNode::directory("4030000");
        let mut info = WzNode::directory("info");
        info.push(WzNode::string("string", "HP : +#incMHP"));
        node.push(info);
        let mut level = WzNode::directory("level");
        let mut first = WzNode::directory("1");
        first.push(WzNode::new("incMHP", wcr_wz::WzValue::Long(5_000_000_000)));
        level.push(first);
        node.push(level);
        let option = Potential::from_node(4_030_000, &node, 1).expect("option");
        assert_eq!(
            option.props.get(&GearPropType::IncMhp),
            Some(&PotentialValue::Int(5_000_000_000))
        );
        assert_eq!(option.summary().as_deref(), Some("HP : +5000000000"));
    }
}
