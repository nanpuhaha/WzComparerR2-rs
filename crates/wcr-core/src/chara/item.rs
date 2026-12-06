//! 아이템 모델 (CHR-02).
//!
//! 원본 `WzComparerR2.Common/CharaSim/Item.cs`의 `Item.CreateFromNode`(82)를 옮겼다. 장비가 아닌
//! 소비/설치/기타/캐시/펫 아이템이다. `info` 자식 이름을 [`ItemPropType`]으로, `spec` 자식 이름을
//! [`ItemSpecType`](crate::chara::item_prop::ItemSpecType)으로 파싱한다(원본과 같은 `Enum.TryParse` 방식, 대소문자 무시).
//!
//! # 미룬 것(Slice 2)
//!
//! * `info/level`(성장), `info/option`, `corespec` 자식 노드 보관(`CoreSpecs`는 `Wz_Node`를 들고
//!   있다 — Rust에서는 빌림 수명이 필요해 카드에 필요한 `Ctrl_*` 값만 옮긴다).
//! * `SetItem`/`Recipe`/`Familiar` 모델(CHR-05).

use std::collections::BTreeMap;

use wcr_wz::{WzNode, WzValue};

use crate::chara::item_prop::ItemPropType;
use crate::chara::value::{read_i64, read_int, read_string};
use crate::error::Result;

/// 아이템 대분류(`Item.ItemType`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub enum ItemType {
    /// 알 수 없음.
    #[default]
    Unknown,
    /// 소비(2xxxxxx).
    Consume,
    /// 설치(3xxxxxx).
    Install,
    /// 기타(4xxxxxx).
    Etc,
    /// 캐시(5xxxxxx, 펫 제외).
    Cash,
    /// 펫(500xxxx).
    Pet,
}

impl ItemType {
    /// 코드로 분류 — 원본 `Item.GetItemType`(74).
    #[must_use]
    pub const fn from_code(code: i32) -> Self {
        match code / 1_000_000 {
            2 => Self::Consume,
            3 => Self::Install,
            4 => Self::Etc,
            5 => {
                if code / 10_000 != 500 {
                    Self::Cash
                } else {
                    Self::Pet
                }
            }
            _ => Self::Unknown,
        }
    }

    /// 화면 표시 이름.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Unknown => "기타",
            Self::Consume => "소비",
            Self::Install => "설치",
            Self::Etc => "기타",
            Self::Cash => "캐시",
            Self::Pet => "펫",
        }
    }
}

/// 아이템 한 개.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Item {
    /// 아이템 ID.
    pub id: i32,
    /// 대분류.
    pub kind: ItemType,
    /// 속성(`Item.Props`).
    pub props: BTreeMap<ItemPropType, i64>,
    /// 스펙(`Item.Specs`: recipe·cosmetic·morph …).
    pub specs: BTreeMap<crate::chara::item_prop::ItemSpecType, i64>,
    /// 레시피 ID 목록(`spec/recipe`).
    pub recipes: Vec<i32>,
    /// 추가 툴팁 ID 목록(`info/addTooltip`).
    pub add_tooltips: Vec<i32>,
    /// `info/lv`.
    pub level: i32,
    /// `info/grade`(0 일반 … 4 레전드리, 숫자/문자 모두).
    pub grade: i32,
    /// `info/consumableFrom`.
    pub consumable_from: Option<String>,
    /// `info/endUseDate`.
    pub end_use_date: Option<String>,
    /// `info/samplePath`.
    pub sample_path: Option<String>,
}

impl Item {
    /// `.img` 이름에서 아이템 ID를 꺼낸다(`NNNNNNNN.img` 또는 `NNNNNNNN`).
    #[must_use]
    pub fn id_from_name(name: &str) -> Option<i32> {
        let stem = name.strip_suffix(".img").unwrap_or(name);
        if stem.is_empty() || !stem.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        stem.parse().ok()
    }

    /// 이름이 아이템 노드인지(장비 8자리 + 그 외 자릿수).
    #[must_use]
    pub fn is_item_name(name: &str) -> bool {
        Self::id_from_name(name).is_some()
    }

    /// 노드에서 아이템을 만든다.
    ///
    /// 실제 `Item/Special/*.img`처럼 `info`가 없는 아이템도 있다(원본 `Item.CreateFromNode`도
    /// `infoNode != null`일 때만 속성을 읽는다). 그래서 `info`가 없어도 오류가 아니라 **이름·분류만**
    /// 있는 아이템을 돌려준다.
    ///
    /// # Errors
    ///
    /// 지금은 실패하지 않는다(호출 계약 유지를 위해 `Result`).
    pub fn from_node(id: i32, node: &WzNode) -> Result<Self> {
        let empty = WzNode::directory("info");
        let info = node.find("info").unwrap_or(&empty);

        let mut item = Self {
            id,
            kind: ItemType::from_code(id),
            ..Self::default()
        };

        for sub in &info.children {
            match sub.name.as_str() {
                "icon" | "iconRaw" | "sample" => {}
                "lv" => {
                    if let Some(value) = read_int(sub) {
                        item.level = value;
                    }
                }
                "grade" => {
                    item.grade = match &sub.value {
                        WzValue::String(text) => match text.as_str() {
                            "rare" => 1,
                            "epic" => 2,
                            "unique" => 3,
                            "legendary" => 4,
                            _ => 0,
                        },
                        _ => read_int(sub).unwrap_or(0),
                    };
                }
                "consumableFrom" => item.consumable_from = read_string(sub),
                "endUseDate" => item.end_use_date = read_string(sub),
                "samplePath" => item.sample_path = read_string(sub),
                "addTooltip" => {
                    if sub.children.is_empty() {
                        if let Some(value) = read_int(sub) {
                            item.add_tooltips.push(value);
                        }
                    } else {
                        item.add_tooltips
                            .extend(sub.children.iter().filter_map(read_int));
                    }
                }
                "exp" => {
                    for child in &sub.children {
                        if let Some(prop) = ItemPropType::from_name(&format!("exp_{}", child.name))
                            && let Some(value) = read_i64(child)
                        {
                            item.props.insert(prop, value);
                        }
                    }
                }
                "level" | "option" => {}
                name => {
                    if name.bytes().all(|b| b.is_ascii_digit()) {
                        continue;
                    }
                    if let Some(prop) = ItemPropType::from_name(name)
                        && let Some(value) = read_i64(sub)
                    {
                        item.props.insert(prop, value);
                    }
                }
            }
        }

        // 원본: `info/customChair/self/tamingMob`이 있으면 덮어쓴다.
        if let Some(taming) = node
            .find_path("info/customChair/self/tamingMob")
            .and_then(read_i64)
        {
            item.props.insert(ItemPropType::TamingMob, taming);
        }

        if let Some(spec) = node.find("spec") {
            for sub in &spec.children {
                if sub.name == "recipe" {
                    if sub.children.is_empty() {
                        if let Some(value) = read_int(sub) {
                            item.recipes.push(value);
                        }
                    } else {
                        item.recipes
                            .extend(sub.children.iter().filter_map(read_int));
                    }
                } else if let Some(prop) =
                    crate::chara::item_prop::ItemSpecType::from_name(&sub.name)
                    && let Some(value) = read_i64(sub)
                {
                    item.specs.insert(prop, value);
                }
            }
        }

        if node.find("corespec").is_some() {
            // 원본은 corespec이 있으면 tradeBlock을 지운다(390 부근).
            item.props.remove(&ItemPropType::TradeBlock);
        }

        Ok(item)
    }

    /// 속성 값(없으면 0).
    #[must_use]
    pub fn value(&self, prop: ItemPropType) -> i64 {
        self.props.get(&prop).copied().unwrap_or(0)
    }

    /// 0이 아닌가.
    #[must_use]
    pub fn flag(&self, prop: ItemPropType) -> bool {
        self.value(prop) != 0
    }

    /// 캐시 아이템인가.
    #[must_use]
    pub fn is_cash(&self) -> bool {
        self.flag(ItemPropType::Cash)
    }

    /// 코스메틱(성형/헤어)인가.
    #[must_use]
    pub fn is_cosmetic(&self) -> bool {
        self.specs
            .get(&crate::chara::item_prop::ItemSpecType::Cosmetic)
            .is_some_and(|value| *value > 0)
    }
}

#[cfg(test)]
mod tests {
    use wcr_wz::WzNode;

    use super::{Item, ItemType};
    use crate::chara::item_prop::{ItemPropType, ItemSpecType};

    fn potion_node() -> WzNode {
        let mut node = WzNode::directory("02000000.img");
        let mut info = WzNode::directory("info");
        info.push(WzNode::int("price", 100));
        info.push(WzNode::int("tradeBlock", 1));
        info.push(WzNode::int("lv", 30));
        info.push(WzNode::int("slotMax", 200));
        node.push(info);
        node
    }

    #[test]
    fn parses_props_and_kind() {
        let item = Item::from_node(2_000_000, &potion_node()).expect("item");
        assert_eq!(item.kind, ItemType::Consume);
        assert_eq!(item.value(ItemPropType::Price), 100);
        assert!(item.flag(ItemPropType::TradeBlock));
        assert_eq!(item.level, 30);
    }

    #[test]
    fn item_type_matches_upstream_ranges() {
        assert_eq!(ItemType::from_code(2_000_000), ItemType::Consume);
        assert_eq!(ItemType::from_code(3_000_000), ItemType::Install);
        assert_eq!(ItemType::from_code(4_000_000), ItemType::Etc);
        assert_eq!(ItemType::from_code(5_100_000), ItemType::Cash);
        assert_eq!(ItemType::from_code(5_000_000), ItemType::Pet);
        assert_eq!(ItemType::from_code(1_000_000), ItemType::Unknown);
    }

    #[test]
    fn parses_spec_and_recipes() {
        let mut node = WzNode::directory("02000000.img");
        node.push(WzNode::directory("info"));
        let mut spec = WzNode::directory("spec");
        spec.push(WzNode::int("cosmetic", 1));
        let mut recipe = WzNode::directory("recipe");
        recipe.push(WzNode::int("0", 42));
        spec.push(recipe);
        node.push(spec);
        let item = Item::from_node(2_000_000, &node).expect("item");
        assert!(item.is_cosmetic());
        assert_eq!(item.recipes, vec![42]);
        assert_eq!(item.specs.get(&ItemSpecType::Cosmetic), Some(&1));
    }

    #[test]
    fn grade_accepts_numbers_and_names() {
        let mut node = WzNode::directory("02000000.img");
        let mut info = WzNode::directory("info");
        info.push(WzNode::string("grade", "legendary"));
        node.push(info);
        let item = Item::from_node(2_000_000, &node).expect("item");
        assert_eq!(item.grade, 4);
    }

    #[test]
    fn preserves_i64_values_exceeding_i32_max() {
        let mut node = WzNode::directory("02000000.img");
        let mut info = WzNode::directory("info");
        info.push(WzNode::new("price", wcr_wz::WzValue::Long(5_000_000_000)));
        node.push(info);
        let mut spec = WzNode::directory("spec");
        spec.push(WzNode::new("morph", wcr_wz::WzValue::Long(3_000_000_000)));
        node.push(spec);
        let item = Item::from_node(2_000_000, &node).expect("item");
        assert_eq!(item.value(ItemPropType::Price), 5_000_000_000);
        assert_eq!(item.specs.get(&ItemSpecType::Morph), Some(&3_000_000_000));
    }
}
