//! 조건부 표시 데이터 (MAP-02, 이슈 #38 S1, ADR 0017).
//!
//! 원본 `Patches2/QuestInfo.cs`(`QuestInfo`·`QuestExInfo`)와 `BackItem`·`ObjItem`·`ParticleItem`·
//! `LifeItem`이 노드에서 태그·퀘스트 조건을 읽는 규칙을 옮겼다. 여기서는 **읽기만** 한다 —
//! 어떤 퀘스트 상태에서 보이는지 판정(`PatchVisibility`)은 S2다.
//!
//! # 원본과 같은 점
//!
//! * 태그 분할은 두 규칙이다. `back/backTags`·`obj/tags`는 `,`로 나눠 앞뒤 공백만 지운다(빈 항목도
//!   남는다). `particle/tags`는 빈 항목을 버리고 중복을 지운다.
//! * 배경은 `backTags` **전체**가 정수일 때만 `(id, 1)` 조건이다. 오브젝트는 태그마다 정수 또는
//!   `q<정수>`면 `(id, 1)` 조건이다(배경은 `q` 접두어를 모른다).
//! * 이름으로 자식을 찾을 때는 원본 `Nodes[name]`처럼 **같은 이름 중 마지막**을 쓴다(`find_last`).
//! * 정수 파싱은 .NET `int.TryParse`처럼 앞뒤 공백·부호를 받는다(`trim().parse::<i32>()`).
//!
//! # 원본과 다른 점
//!
//! * `quest/<id>`의 값이 숫자가 아닌 문자열이면 원본 `Convert.ToInt32`는 예외를 던져 **맵 로드
//!   전체**가 실패한다. 여기서는 그 항목만 버린다.

use wcr_wz::{WzNode, WzValue};

use crate::chara::value::read_int_ex;

use super::text_of;

/// 퀘스트 상태 조건(원본 `QuestInfo`) — 이 퀘스트가 `state`일 때만 보인다.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QuestCondition {
    /// 퀘스트 ID.
    pub id: i32,
    /// 요구 상태(태그에서 온 조건은 1).
    pub state: i32,
}

/// 퀘스트 확장 키 조건(원본 `QuestExInfo`) — `questex/<id>/{key,value}`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuestExCondition {
    /// 퀘스트 ID.
    pub id: i32,
    /// `key`(문자열로 읽지 못하면 `None` — 원본 `GetValueEx<string>(null)`).
    pub key: Option<String>,
    /// `value`(숫자가 아니면 -1 — 원본 `GetValueEx<int>(-1)`).
    pub state: i32,
}

/// 한 항목(배경·오브젝트·파티클)의 조건부 표시 정보.
///
/// 원본은 `SceneItem.Tags`·`Quest`·`Questex`를 따로 들지만, 판정(S2)은 셋을 함께 보므로 한
/// 묶음으로 둔다. 원본 `Tags == null`과 빈 배열은 판정에서 같으므로 빈 `Vec`로 통일한다.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DisplayCondition {
    /// 태그(맵 옵션에서 켜고 끄는 이름).
    pub tags: Vec<String>,
    /// 퀘스트 상태 조건(파일 순서, 중복 보존).
    pub quests: Vec<QuestCondition>,
    /// 퀘스트 확장 키 조건(오브젝트만).
    pub quest_exs: Vec<QuestExCondition>,
}

impl DisplayCondition {
    /// 조건이 하나도 없는가(항상 보인다).
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.tags.is_empty() && self.quests.is_empty() && self.quest_exs.is_empty()
    }

    /// 배경(`backTags`, 원본 `BackItem.LoadFromNode`).
    #[must_use]
    pub fn from_back(node: &WzNode) -> Self {
        let mut condition = Self::default();
        if let Some(text) = text_of(node.find_last("backTags")) {
            condition.tags = split_tags_keep_empty(&text);
            if !condition.tags.is_empty()
                && let Some(id) = parse_net_int(&text)
            {
                condition.quests.push(QuestCondition { id, state: 1 });
            }
        }
        condition
    }

    /// 오브젝트(`tags`·`quest`·`questex`, 원본 `ObjItem.LoadFromNode`).
    #[must_use]
    pub fn from_obj(node: &WzNode) -> Self {
        let tags = text_of(node.find_last("tags"))
            .map(|text| split_tags_keep_empty(&text))
            .unwrap_or_default();
        let mut quests = quests_from_tags(&tags);
        quests.extend(read_quest_list(node.find_last("quest")));
        Self {
            tags,
            quests,
            quest_exs: read_quest_ex_list(node.find_last("questex")),
        }
    }
}

/// `,`로 나눠 앞뒤 공백을 지운다. 공백뿐이면 빈 목록, 빈 항목은 남긴다(원본 Back/Obj).
pub(crate) fn split_tags_keep_empty(text: &str) -> Vec<String> {
    if text.trim().is_empty() {
        return Vec::new();
    }
    text.split(',').map(|tag| tag.trim().to_owned()).collect()
}

/// `,`로 나눠 앞뒤 공백을 지우고 빈 항목·중복을 버린다(원본 `ParticleItem.ReadTags`).
pub(crate) fn split_tags_distinct(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for tag in text.split(',').map(str::trim) {
        if !tag.is_empty() && !out.iter().any(|seen| seen == tag) {
            out.push(tag.to_owned());
        }
    }
    out
}

/// 오브젝트 태그 중 `123`·`q123` 꼴을 `(id, 1)` 조건으로(원본 `ObjItem`).
pub(crate) fn quests_from_tags(tags: &[String]) -> Vec<QuestCondition> {
    tags.iter()
        .filter_map(|tag| {
            parse_net_int(tag).or_else(|| tag.strip_prefix('q').and_then(parse_net_int))
        })
        .map(|id| QuestCondition { id, state: 1 })
        .collect()
}

/// `quest/<id>` = 상태 목록. 이름이 정수가 아니거나 값을 정수로 못 바꾸면 건너뛴다.
pub(crate) fn read_quest_list(node: Option<&WzNode>) -> Vec<QuestCondition> {
    let Some(node) = node else {
        return Vec::new();
    };
    node.children
        .iter()
        .filter_map(|child| {
            let id = parse_net_int(&child.name)?;
            let state = convert_to_int32(child)?;
            Some(QuestCondition { id, state })
        })
        .collect()
}

/// `questex/<id>/{key,value}` 목록 — `key`와 `value` 노드가 둘 다 있을 때만.
fn read_quest_ex_list(node: Option<&WzNode>) -> Vec<QuestExCondition> {
    let Some(node) = node else {
        return Vec::new();
    };
    node.children
        .iter()
        .filter_map(|child| {
            let id = parse_net_int(&child.name)?;
            let key = child.find_last("key")?;
            let value = child.find_last("value")?;
            Some(QuestExCondition {
                id,
                key: text_of(Some(key)),
                // 원본 `GetValueEx<int>(-1)`는 실수도 `Convert`로 바꾼다(짝수 반올림).
                state: read_int_ex(value).unwrap_or(-1),
            })
        })
        .collect()
}

/// 원본 `Convert.ToInt32(node.Value)` — 값 없음(디렉터리)은 0, 숫자 문자열·실수(짝수 반올림)도 받는다.
pub(crate) fn convert_to_int32(node: &WzNode) -> Option<i32> {
    if matches!(node.value, WzValue::None) {
        return Some(0);
    }
    read_int_ex(node)
}

/// .NET `int.TryParse`(`NumberStyles.Integer`) — 앞뒤 공백·부호 허용, ASCII 숫자만.
pub(crate) fn parse_net_int(text: &str) -> Option<i32> {
    text.trim().parse().ok()
}

#[cfg(test)]
mod tests {
    use wcr_wz::{WzNode, WzValue};

    use super::{
        DisplayCondition, QuestCondition, QuestExCondition, split_tags_distinct,
        split_tags_keep_empty,
    };

    fn q(id: i32, state: i32) -> QuestCondition {
        QuestCondition { id, state }
    }

    #[test]
    fn back_quest_only_when_whole_tag_text_is_int() {
        let mut node = WzNode::directory("0");
        node.push(WzNode::string("backTags", " 123 "));
        let condition = DisplayCondition::from_back(&node);
        assert_eq!(condition.tags, vec!["123"]);
        assert_eq!(condition.quests, vec![q(123, 1)]);

        for text in ["123,456", "q12", "12,"] {
            let mut node = WzNode::directory("0");
            node.push(WzNode::string("backTags", text));
            let condition = DisplayCondition::from_back(&node);
            assert!(condition.quests.is_empty(), "{text}");
        }
        let mut node = WzNode::directory("0");
        node.push(WzNode::string("backTags", "12,"));
        assert_eq!(DisplayCondition::from_back(&node).tags, vec!["12", ""]);

        let mut node = WzNode::directory("0");
        node.push(WzNode::string("backTags", "   "));
        assert!(DisplayCondition::from_back(&node).is_empty());

        // 정수 값도 문자열로 본다.
        let mut node = WzNode::directory("0");
        node.push(WzNode::int("backTags", 77));
        assert_eq!(DisplayCondition::from_back(&node).quests, vec![q(77, 1)]);
    }

    #[test]
    fn obj_tags_make_quest_conditions_before_quest_nodes() {
        let mut node = WzNode::directory("0");
        node.push(WzNode::string("tags", "12, q34 ,abc,q,Q5,q 7,+8,-1,1,1"));
        let mut quest = WzNode::directory("quest");
        quest.push(WzNode::int("900", 2));
        quest.push(WzNode::string("901", "1"));
        quest.push(WzNode::directory("902"));
        quest.push(WzNode::string("903", "abc"));
        quest.push(WzNode::int("info", 1));
        quest.push(WzNode::new("904", WzValue::Double(2.5)));
        node.push(quest);
        let condition = DisplayCondition::from_obj(&node);
        assert_eq!(condition.tags.len(), 10);
        assert_eq!(condition.tags[1], "q34");
        assert_eq!(
            condition.quests,
            vec![
                q(12, 1),
                q(34, 1),
                q(7, 1),
                q(8, 1),
                q(-1, 1),
                q(1, 1),
                q(1, 1),
                q(900, 2),
                q(901, 1),
                q(902, 0),
                q(904, 2),
            ]
        );
    }

    #[test]
    fn obj_questex_needs_both_key_and_value() {
        let mut node = WzNode::directory("0");
        let mut questex = WzNode::directory("questex");
        let mut full = WzNode::directory("100");
        full.push(WzNode::string("key", "stage"));
        full.push(WzNode::string("value", "x"));
        questex.push(full);
        let mut key_only = WzNode::directory("101");
        key_only.push(WzNode::string("key", "stage"));
        questex.push(key_only);
        let mut dir_key = WzNode::directory("102");
        dir_key.push(WzNode::directory("key"));
        dir_key.push(WzNode::int("value", 3));
        questex.push(dir_key);
        let mut float_value = WzNode::directory("103");
        float_value.push(WzNode::string("key", "k"));
        float_value.push(WzNode::new("value", WzValue::Double(2.5)));
        questex.push(float_value);
        let mut bad_name = WzNode::directory("abc");
        bad_name.push(WzNode::string("key", "k"));
        bad_name.push(WzNode::int("value", 1));
        questex.push(bad_name);
        node.push(questex);
        let condition = DisplayCondition::from_obj(&node);
        assert_eq!(
            condition.quest_exs,
            vec![
                QuestExCondition {
                    id: 100,
                    key: Some("stage".to_owned()),
                    state: -1,
                },
                QuestExCondition {
                    id: 102,
                    key: None,
                    state: 3,
                },
                QuestExCondition {
                    id: 103,
                    key: Some("k".to_owned()),
                    state: 2,
                },
            ]
        );
    }

    #[test]
    fn duplicate_names_use_the_last_child_like_upstream_indexer() {
        let mut node = WzNode::directory("0");
        node.push(WzNode::string("tags", "first"));
        node.push(WzNode::string("tags", "q9"));
        let condition = DisplayCondition::from_obj(&node);
        assert_eq!(condition.tags, vec!["q9"]);
        assert_eq!(condition.quests, vec![q(9, 1)]);
    }

    #[test]
    fn tag_split_rules() {
        assert_eq!(split_tags_keep_empty(","), vec!["", ""]);
        assert!(split_tags_keep_empty("").is_empty());
        assert_eq!(split_tags_distinct(" a , a ,b,,"), vec!["a", "b"]);
        assert!(split_tags_distinct("").is_empty());
    }
}
