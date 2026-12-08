//! 레시피 모델 (CHR-06) — 원본 `Recipe.cs`·`RecipeItemInfo.cs`·`RecipePropType.cs`.
//!
//! `Skill/Recipe_<ID>.img/<레시피ID>` 노드의 `target/*`(만들 것)·`recipe/*`(재료)·속성
//! (`reqSkillLevel` 등)을 읽는다.
//!
//! # 원본과 같은 점
//!
//! * 노드 이름이 정수가 아니면 레시피가 아니다(`Int32.TryParse`).
//! * `target`/`recipe`의 `0`,`1`,… 자식이 끊길 때까지 읽는다.
//! * 속성 이름은 `RecipePropType`의 정확한 이름(`reqSkillLevel` …)과 대소문자까지 맞춰야 한다
//!   (`Enum.TryParse` 기본은 대소문자 구분) — 숫자가 아닌 값은 버린다(`Convert.ToInt32`가 던지는
//!   자리).

use wcr_wz::WzNode;

use crate::chara::value::{read_int_ex, value_text};

/// 레시피 속성(원본 `RecipePropType`, 값 그대로).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum RecipePropType {
    /// `reqSkillLevel`(1).
    ReqSkillLevel = 1,
    /// `reqSkillProficiency`(2).
    ReqSkillProficiency = 2,
    /// `coolTimeSec`(3).
    CoolTimeSec = 3,
    /// `intFatigability`(4).
    IntFatigability = 4,
    /// `incSkillMasterProficiency`(5).
    IncSkillMasterProficiency = 5,
    /// `probMod`(6).
    ProbMod = 6,
}

impl RecipePropType {
    /// 이름으로 찾는다(대소문자 구분 — 원본 `Enum.TryParse`).
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "reqSkillLevel" => Some(Self::ReqSkillLevel),
            "reqSkillProficiency" => Some(Self::ReqSkillProficiency),
            "coolTimeSec" => Some(Self::CoolTimeSec),
            "intFatigability" => Some(Self::IntFatigability),
            "incSkillMasterProficiency" => Some(Self::IncSkillMasterProficiency),
            "probMod" => Some(Self::ProbMod),
            _ => None,
        }
    }
}

/// 레시피 항목 한 줄(원본 `RecipeItemInfo`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RecipeItemInfo {
    /// 아이템 ID.
    pub item_id: i32,
    /// 수량.
    pub count: i32,
    /// 확률 가중치(`probWeight`, target 전용).
    pub prob_weight: i32,
}

/// 레시피 하나(원본 `Recipe`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Recipe {
    /// 레시피 ID.
    pub recipe_id: i32,
    /// 만들어지는 것.
    pub target_items: Vec<RecipeItemInfo>,
    /// 재료.
    pub recipe_items: Vec<RecipeItemInfo>,
    /// 속성.
    pub props: std::collections::BTreeMap<RecipePropType, i32>,
}

impl Recipe {
    /// 노드에서 레시피를 만든다(원본 `Recipe.CreateFromNode`).
    #[must_use]
    pub fn from_node(node: &WzNode) -> Option<Self> {
        let recipe_id = node.name.trim().parse().ok()?;
        let mut recipe = Self {
            recipe_id,
            ..Self::default()
        };
        for sub in &node.children {
            match sub.name.as_str() {
                "target" => {
                    for entry in numbered_children(sub) {
                        recipe.target_items.push(RecipeItemInfo {
                            item_id: child_int(entry, "item"),
                            count: child_int(entry, "count"),
                            prob_weight: child_int(entry, "probWeight"),
                        });
                    }
                }
                "recipe" => {
                    for entry in numbered_children(sub) {
                        recipe.recipe_items.push(RecipeItemInfo {
                            item_id: child_int(entry, "item"),
                            count: child_int(entry, "count"),
                            prob_weight: 0,
                        });
                    }
                }
                name => {
                    if let Some(prop) = RecipePropType::from_name(name)
                        && let Some(text) = value_text(sub)
                        && let Ok(value) = text.trim().parse::<i32>()
                    {
                        recipe.props.insert(prop, value);
                    }
                }
            }
        }
        Some(recipe)
    }

    /// 첫 target 아이템 ID(원본 `MainTargetItemID`).
    #[must_use]
    pub fn main_target_item_id(&self) -> i32 {
        self.target_items.first().map_or(0, |item| item.item_id)
    }
}

fn numbered_children(node: &WzNode) -> Vec<&WzNode> {
    let mut out = Vec::new();
    let mut index = 0_i32;
    while let Some(child) = node.find(&index.to_string()) {
        out.push(child);
        index += 1;
    }
    out
}

fn child_int(node: &WzNode, name: &str) -> i32 {
    // 원본은 `GetValueEx<int>` — 숫자 문자열로 인코딩된 `item`/`count`도 읽는다.
    node.find(name).and_then(read_int_ex).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use wcr_wz::WzNode;

    use super::{Recipe, RecipePropType};

    #[test]
    fn parses_target_recipe_and_props() {
        let mut node = WzNode::directory("12345");
        let mut target = WzNode::directory("target");
        let mut first = WzNode::directory("0");
        first.push(WzNode::int("item", 1_000_000));
        first.push(WzNode::int("count", 1));
        first.push(WzNode::int("probWeight", 100));
        target.push(first);
        node.push(target);

        let mut materials = WzNode::directory("recipe");
        let mut material = WzNode::directory("0");
        material.push(WzNode::int("item", 4_000_000));
        material.push(WzNode::int("count", 5));
        materials.push(material);
        node.push(materials);

        node.push(WzNode::int("reqSkillLevel", 10));
        node.push(WzNode::int("coolTimeSec", 3));

        let recipe = Recipe::from_node(&node).expect("recipe");
        assert_eq!(recipe.recipe_id, 12_345);
        assert_eq!(recipe.main_target_item_id(), 1_000_000);
        assert_eq!(recipe.target_items[0].prob_weight, 100);
        assert_eq!(recipe.recipe_items[0].count, 5);
        assert_eq!(recipe.props.get(&RecipePropType::ReqSkillLevel), Some(&10));
        assert_eq!(recipe.props.get(&RecipePropType::CoolTimeSec), Some(&3));
    }

    #[test]
    fn prop_names_are_case_sensitive_like_upstream() {
        let mut node = WzNode::directory("1");
        node.push(WzNode::int("ReqSkillLevel", 10));
        node.push(WzNode::string("probMod", "15"));
        let recipe = Recipe::from_node(&node).expect("recipe");
        assert_eq!(recipe.props.get(&RecipePropType::ReqSkillLevel), None);
        // 정확한 이름(`probMod`)은 문자열 "15"로도 읽는다.
        assert_eq!(recipe.props.get(&RecipePropType::ProbMod), Some(&15));
    }

    #[test]
    fn numeric_string_props_are_read() {
        let mut node = WzNode::directory("1");
        node.push(WzNode::string("probMod", "15"));
        let recipe = Recipe::from_node(&node).expect("recipe");
        assert_eq!(recipe.props.get(&RecipePropType::ProbMod), Some(&15));
    }

    #[test]
    fn non_numeric_names_are_not_recipes() {
        assert!(Recipe::from_node(&WzNode::directory("Recipe_1.img")).is_none());
    }

    #[test]
    fn numbering_stops_at_first_gap() {
        let mut node = WzNode::directory("1");
        let mut target = WzNode::directory("target");
        let mut second = WzNode::directory("1");
        second.push(WzNode::int("item", 5));
        target.push(second);
        node.push(target);
        let recipe = Recipe::from_node(&node).expect("recipe");
        assert!(recipe.target_items.is_empty(), "0이 없으면 거기서 멈춘다");
    }
}
