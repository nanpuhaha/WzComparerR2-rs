//! 데미지 스킨 모델 (CHR-06) — 원본 `WzComparerR2.Common/CharaSim/DamageSkin.cs`.
//!
//! `Etc/DamageSkin.img/<ID>`(또는 `Effect/DamageSkin.img/<ID>`)의 `effect` 아래
//! `NoRed0`(작은 숫자)·`NoRed1`(큰 숫자)·`NoCri0`(작은 크리)·`NoCri1`(큰 크리)·`NoCustom`(단위)을
//! 읽는다. 예전 형식은 같은 이름이 루트 바로 아래에 있다.
//!
//! # 원본과 같은 점
//!
//! * 숫자 노드가 캔버스/UOL이면 그림 하나, 자식이 둘 이상이면 **첫 캔버스/UOL 자식** 하나,
//!   아니면 `numberSpace`(자간)·`bottomFix`(아래 정렬)·`dotSpace`(단위 자간)로 읽는다.
//! * `NoCustom` 안의 `customType`은 문자열.
//!
//! # 원본과 다른 점(의도)
//!
//! * 그림은 디코드하지 않고 **개수만** 센다(`DamageSkinSet::images`) — 픽셀은 앱이 읽는다.

use wcr_wz::{WzNode, WzValue};

use crate::chara::value::{read_int_ex as read_int, read_string};

/// 한 묶음(작은/큰 × 일반/크리 × 숫자/단위)의 정보.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DamageSkinSet {
    /// 그림 개수(원본 `Dictionary`의 항목 수).
    pub images: usize,
    /// 자간(`numberSpace`).
    pub spacing: i32,
    /// 아래 정렬(`bottomFix`).
    pub bottom_fix: bool,
    /// 단위 자간(`dotSpace`, 단위 묶음만).
    pub dot_space: i32,
}

/// 데미지 스킨 하나(원본 `DamageSkin`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DamageSkin {
    /// 스킨 ID.
    pub id: i32,
    /// 추출 아이템 ID(`extractID`).
    pub extract_item_id: i32,
    /// 설명.
    pub desc: Option<String>,
    /// 커스텀 종류(`NoCustom/customType`).
    pub custom_type: Option<String>,
    /// 작은 일반 숫자(`NoRed0`).
    pub mini_digit: DamageSkinSet,
    /// 큰 일반 숫자(`NoRed1`).
    pub big_digit: DamageSkinSet,
    /// 작은 크리 숫자(`NoCri0`).
    pub mini_critical_digit: DamageSkinSet,
    /// 큰 크리 숫자(`NoCri1`).
    pub big_critical_digit: DamageSkinSet,
    /// 작은 단위(`NoCustom/NoRed0`).
    pub mini_unit: DamageSkinSet,
    /// 큰 단위(`NoCustom/NoRed1`).
    pub big_unit: DamageSkinSet,
    /// 작은 크리 단위(`NoCustom/NoCri0`).
    pub mini_critical_unit: DamageSkinSet,
    /// 큰 크리 단위(`NoCustom/NoCri1`).
    pub big_critical_unit: DamageSkinSet,
    /// 미리보기 그림(`sample`)이 있는가.
    pub has_sample: bool,
}

impl DamageSkin {
    /// 노드에서 데미지 스킨을 만든다(원본 `DamageSkin.CreateFromNode`).
    #[must_use]
    pub fn from_node(node: &WzNode) -> Option<Self> {
        let id = node.name.trim().parse().ok()?;
        let mut skin = Self {
            id,
            ..Self::default()
        };
        for sub in &node.children {
            match sub.name.as_str() {
                "desc" => skin.desc = read_string(sub),
                "extractID" => skin.extract_item_id = read_int(sub).unwrap_or(0),
                "sample" => skin.has_sample = is_image(sub),
                "effect" => {
                    for effect in &sub.children {
                        skin.read_set(effect);
                    }
                }
                // 예전 형식(루트 바로 아래).
                "NoRed0" | "NoRed1" | "NoCri0" | "NoCri1" | "NoCustom" => skin.read_set(sub),
                _ => {}
            }
        }
        Some(skin)
    }

    fn read_set(&mut self, effect: &WzNode) {
        match effect.name.as_str() {
            "NoRed0" => read_digits(effect, &mut self.mini_digit),
            "NoRed1" => read_digits(effect, &mut self.big_digit),
            "NoCri0" => read_digits(effect, &mut self.mini_critical_digit),
            "NoCri1" => read_digits(effect, &mut self.big_critical_digit),
            "NoCustom" => {
                for sub in &effect.children {
                    match sub.name.as_str() {
                        "NoRed0" => read_units(sub, &mut self.mini_unit),
                        "NoRed1" => read_units(sub, &mut self.big_unit),
                        "NoCri0" => read_units(sub, &mut self.mini_critical_unit),
                        "NoCri1" => read_units(sub, &mut self.big_critical_unit),
                        "customType" => self.custom_type = read_string(sub),
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }
}

fn is_image(node: &WzNode) -> bool {
    matches!(node.value, WzValue::Canvas(_) | WzValue::Uol(_))
}

fn read_digits(effect: &WzNode, set: &mut DamageSkinSet) {
    read_entries(effect, set, false);
}

fn read_units(effect: &WzNode, set: &mut DamageSkinSet) {
    read_entries(effect, set, true);
}

fn read_entries(effect: &WzNode, set: &mut DamageSkinSet, dot_space: bool) {
    for entry in &effect.children {
        if is_image(entry) {
            set.images += 1;
        } else if entry.children.len() > 1 {
            if entry.children.iter().any(is_image) {
                set.images += 1;
            }
        } else if entry.name == "numberSpace" {
            set.spacing = read_int(entry).unwrap_or(0);
        } else if entry.name == "bottomFix" {
            set.bottom_fix = read_int(entry).unwrap_or(0) > 0;
        } else if dot_space && entry.name == "dotSpace" {
            set.dot_space = read_int(entry).unwrap_or(0);
        }
    }
}

#[cfg(test)]
mod tests {
    use wcr_wz::{WzCanvas, WzNode, WzValue};

    use super::DamageSkin;

    fn canvas(name: &str) -> WzNode {
        WzNode::new(
            name,
            WzValue::Canvas(WzCanvas {
                width: 10,
                height: 12,
                format: 1,
                scale: 0,
                pages: 0,
                unknown1: 0,
                data_offset: 0,
                data_length: 0,
            }),
        )
    }

    fn digit_set(name: &str, images: usize, spacing: i32, bottom: i32) -> WzNode {
        let mut node = WzNode::directory(name);
        for index in 0..images {
            node.push(canvas(&index.to_string()));
        }
        node.push(WzNode::int("numberSpace", spacing));
        node.push(WzNode::int("bottomFix", bottom));
        node
    }

    #[test]
    fn parses_effect_sets() {
        let mut node = WzNode::directory("1000");
        node.push(WzNode::string("desc", "스킨"));
        node.push(WzNode::int("extractID", 5_000_000));
        node.push(canvas("sample"));
        let mut effect = WzNode::directory("effect");
        effect.push(digit_set("NoRed0", 10, 2, 1));
        effect.push(digit_set("NoRed1", 10, 3, 0));
        effect.push(digit_set("NoCri0", 2, 0, 0));
        effect.push(digit_set("NoCri1", 2, 0, 0));
        let mut custom = WzNode::directory("NoCustom");
        let mut unit = digit_set("NoRed0", 3, 1, 1);
        unit.push(WzNode::int("dotSpace", 4));
        custom.push(unit);
        custom.push(WzNode::string("customType", "fancy"));
        effect.push(custom);
        node.push(effect);

        let skin = DamageSkin::from_node(&node).expect("skin");
        assert_eq!(skin.id, 1000);
        assert_eq!(skin.extract_item_id, 5_000_000);
        assert_eq!(skin.desc.as_deref(), Some("스킨"));
        assert!(skin.has_sample);
        assert_eq!(skin.mini_digit.images, 10);
        assert_eq!(skin.mini_digit.spacing, 2);
        assert!(skin.mini_digit.bottom_fix);
        assert_eq!(skin.big_digit.spacing, 3);
        assert!(!skin.big_digit.bottom_fix);
        assert_eq!(skin.mini_unit.images, 3);
        assert_eq!(skin.mini_unit.dot_space, 4);
        assert_eq!(skin.custom_type.as_deref(), Some("fancy"));
    }

    #[test]
    fn legacy_root_nodes_are_read() {
        let node = {
            let mut node = WzNode::directory("7");
            node.push(digit_set("NoRed0", 1, 0, 0));
            node
        };
        let skin = DamageSkin::from_node(&node).expect("skin");
        assert_eq!(skin.mini_digit.images, 1);
    }

    #[test]
    fn nested_digit_nodes_take_the_first_image() {
        let mut node = WzNode::directory("1");
        let mut effect = WzNode::directory("effect");
        let mut set = WzNode::directory("NoRed0");
        let mut group = WzNode::directory("0");
        group.push(canvas("0"));
        group.push(canvas("1"));
        set.push(group);
        effect.push(set);
        node.push(effect);
        let skin = DamageSkin::from_node(&node).expect("skin");
        assert_eq!(skin.mini_digit.images, 1, "자식이 둘 이상이면 그림 1개");
    }

    #[test]
    fn non_numeric_ids_are_not_skins() {
        assert!(DamageSkin::from_node(&WzNode::directory("DamageSkin.img")).is_none());
    }
}
