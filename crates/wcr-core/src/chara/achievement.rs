//! 업적 모델 (CHR-06) — 원본 `WzComparerR2.Common/CharaSim/Achievement.cs`.
//!
//! `Etc/Achievement/AchievementData/<ID>.img`의 `info`(점수·분류·기간)·`mission/*/name`·
//! `reward/*`(id·desc)를 읽는다. 분류 이름은 원본 `GetMainCategoryStr`/`GetSubCategoryStr`의
//! 한국어 표를 그대로 옮겼다.
//!
//! # 원본과 같은 점
//!
//! * `.img` 이름이 `^(\d+)\.img$`일 때만 업적이다(아니면 `None`).
//! * `info/prior/achievement_id`, 없으면 `info/prior/values/*/achievement_id`(값이 -1 이하이면
//!   **기존 priorID**를 넣는다 — 원본의 `prior.GetValueEx<int>(priorID)` quirk 그대로).
//! * `info/uiType/uiForm`(기본 `basic`), `info/block`(기본 `none`), `info/difficulty`(기본 `normal`),
//!   `info/period/start`·`end`, `info/prior/condition`.
//! * `mission/*/name`이 비어 있지 않은 것만, `reward/*`는 `id >= 0` **그리고** `desc`가 있는 것만.
//! * `show_missions` = `uiForm`이 `mission`/`all`이고 미션이 있을 때.
//!
//! # 원본과 다른 점(의도)
//!
//! * 이름은 문자열 사전(`StringTable::Achievement`)에서만 온다 — 모델은 ID·분류 코드만 갖고,
//!   표시 문구는 카드/앱이 `StringLinker`로 붙인다(원본도 `UpdateString`이 따로 있다).

use wcr_wz::WzNode;

use crate::chara::link::{child_int, child_string};
use crate::chara::value::{read_int_ex as read_int, read_string};

/// 업적 보상 한 줄(원본 `Achievement.AchievementReward`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AchievementReward {
    /// 보상 아이템 ID.
    pub id: i32,
    /// 보상 설명.
    pub desc: String,
}

/// 업적 하나(원본 `Achievement`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Achievement {
    /// 업적 ID.
    pub id: i32,
    /// 점수.
    pub score: i32,
    /// 대분류 코드(`general`·`growth` …).
    pub main_category: Option<String>,
    /// 소분류 코드(`level`·`stat` …).
    pub sub_category: Option<String>,
    /// 난이도(`normal` 기본).
    pub difficulty: String,
    /// 표시 형식(`basic` 기본, `mission`·`all`).
    pub ui_form: String,
    /// 차단 상태(`none` 기본, `hide`).
    pub block: String,
    /// 선행 조건 문구(`info/prior/condition`).
    pub prior_condition: Option<String>,
    /// 시작 시각(`info/period/start`).
    pub start: Option<String>,
    /// 종료 시각(`info/period/end`).
    pub end: Option<String>,
    /// 선행 업적 ID.
    pub prior_ids: Vec<i32>,
    /// 미션 이름.
    pub missions: Vec<String>,
    /// 보상.
    pub rewards: Vec<AchievementReward>,
}

impl Default for Achievement {
    fn default() -> Self {
        Self {
            id: -1,
            score: 0,
            main_category: None,
            sub_category: None,
            difficulty: "normal".to_owned(),
            ui_form: "basic".to_owned(),
            block: "none".to_owned(),
            prior_condition: None,
            start: None,
            end: None,
            prior_ids: Vec::new(),
            missions: Vec::new(),
            rewards: Vec::new(),
        }
    }
}

impl Achievement {
    /// `.img` 이름에서 업적 ID를 꺼낸다(원본 `^(\d+)\.img$`).
    #[must_use]
    pub fn id_from_name(name: &str) -> Option<i32> {
        let stem = name.strip_suffix(".img")?;
        if stem.is_empty() || !stem.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        stem.parse().ok()
    }

    /// 노드에서 업적을 만든다(원본 `Achievement.CreateFromNode`).
    ///
    /// 노드 이름이 `<ID>.img`가 아니면 `None`(원본도 `null`).
    #[must_use]
    pub fn from_node(node: &WzNode) -> Option<Self> {
        let id = Self::id_from_name(&node.name)?;
        Some(Self::from_node_with_id(id, node))
    }

    /// ID를 이미 아는 상태에서 노드만 읽는다(`fromInfoNode` 경로).
    #[must_use]
    pub fn from_node_with_id(id: i32, node: &WzNode) -> Self {
        let mut achievement = Self {
            id,
            ..Self::default()
        };
        let Some(info) = node.find("info") else {
            return Self::read_missions(node, Self::read_rewards(node, achievement));
        };
        for prop in &info.children {
            match prop.name.as_str() {
                "score" => achievement.score = read_int(prop).unwrap_or(0),
                "mainCategory" => achievement.main_category = read_string(prop),
                "subCategory" => achievement.sub_category = read_string(prop),
                "difficulty" => {
                    achievement.difficulty =
                        read_string(prop).unwrap_or_else(|| "normal".to_owned());
                }
                "prior" => {
                    if let Some(prior) = prop.find("achievement_id") {
                        achievement.prior_ids.push(read_int(prior).unwrap_or(-1));
                    } else if let Some(values) = prop.find("values") {
                        for value in &values.children {
                            let Some(prior) = value.find("achievement_id") else {
                                continue;
                            };
                            let value_id = read_int(prior).unwrap_or(-1);
                            if value_id > -1 {
                                achievement.prior_ids.push(value_id);
                            }
                        }
                    }
                    achievement.prior_condition = child_string(Some(prop), "condition");
                }
                "uiType" => {
                    achievement.ui_form = child_string(Some(prop), "uiForm")
                        .unwrap_or_else(|| "basic".to_owned());
                }
                "block" => {
                    achievement.block =
                        read_string(prop).unwrap_or_else(|| "none".to_owned());
                }
                "period" => {
                    achievement.start = child_string(Some(prop), "start");
                    achievement.end = child_string(Some(prop), "end");
                }
                _ => {}
            }
        }
        Self::read_missions(node, Self::read_rewards(node, achievement))
    }

    fn read_missions(source: &WzNode, mut achievement: Self) -> Self {
        if let Some(missions) = source.find("mission") {
            for mission in &missions.children {
                if let Some(name) = child_string(Some(mission), "name")
                    && !name.is_empty()
                {
                    achievement.missions.push(name);
                }
            }
        }
        achievement
    }

    fn read_rewards(source: &WzNode, mut achievement: Self) -> Self {
        if let Some(rewards) = source.find("reward") {
            for reward in &rewards.children {
                let id = child_int(Some(reward), "id", -1);
                let desc = child_string(Some(reward), "desc");
                if id >= 0
                    && let Some(desc) = desc
                    && !desc.is_empty()
                {
                    achievement.rewards.push(AchievementReward { id, desc });
                }
            }
        }
        achievement
    }

    /// 대분류 표시 이름(원본 `GetMainCategoryStr`).
    #[must_use]
    pub fn main_category_label(&self) -> Option<&str> {
        match self.main_category.as_deref() {
            Some("general") => Some("일반"),
            Some("growth") => Some("육성"),
            Some("job") => Some("직업"),
            Some("item") => Some("아이템"),
            Some("adventure") => Some("모험"),
            Some("battle") => Some("전투"),
            Some("social") => Some("소셜"),
            Some("event") => Some("이벤트"),
            Some("memory") => Some("추억"),
            other => other,
        }
    }

    /// 소분류 표시 이름(원본 `GetSubCategoryStr`).
    ///
    /// `general`·`event`·`memory`는 원본처럼 소분류를 쓰지 않는다(`None`).
    #[must_use]
    pub fn sub_category_label(&self) -> Option<&str> {
        match self.main_category.as_deref() {
            Some("general" | "event" | "memory") => return None,
            _ => {}
        }
        match self.sub_category.as_deref() {
            Some("level") => Some("레벨"),
            Some("stat") => Some("능력치"),
            Some("personality") => Some("성향"),
            Some("makingSkill") => Some("전문기술"),
            Some("union") => Some("유니온"),
            Some("story") => Some("스토리"),
            Some("jobChange") => Some("전직"),
            Some("skill") => Some("스킬"),
            Some("vMatrix") => Some("V 매트릭스"),
            Some("linkSkill") => Some("링크스킬"),
            Some("collection") => Some("수집"),
            Some("enchantment") => Some("강화"),
            Some("equip") => Some("착용"),
            Some("exploration") => Some("탐험"),
            Some("quest") => Some("퀘스트"),
            Some("cooperation") => Some("협동"),
            Some("special") => Some("스페셜"),
            Some("field") => Some("필드"),
            Some("boss") => Some("보스"),
            Some("loot") => Some("전리품"),
            Some("party") => Some("파티"),
            Some("guild") => Some("길드"),
            Some("trade") => Some("거래"),
            Some("etc") => Some("기타"),
            Some("progress") => Some("진행 중인 이벤트"),
            Some("complete") => Some("지나간 이벤트"),
            other => other,
        }
    }

    /// 미션을 보여 주는가(원본 `ShowMissions`).
    #[must_use]
    pub fn show_missions(&self) -> bool {
        matches!(self.ui_form.as_str(), "mission" | "all") && !self.missions.is_empty()
    }

    /// 보상이 있는가(원본 `HasRewards`).
    #[must_use]
    pub fn has_rewards(&self) -> bool {
        !self.rewards.is_empty()
    }

    /// 숨김 업적인가(원본 `Hide`).
    #[must_use]
    pub fn hidden(&self) -> bool {
        self.block == "hide"
    }
}

#[cfg(test)]
mod tests {
    use wcr_wz::WzNode;

    use super::Achievement;

    fn achievement_node() -> WzNode {
        let mut node = WzNode::directory("1234.img");
        let mut info = WzNode::directory("info");
        info.push(WzNode::int("score", 30));
        info.push(WzNode::string("mainCategory", "growth"));
        info.push(WzNode::string("subCategory", "level"));
        info.push(WzNode::int("difficulty", 0));
        let mut prior = WzNode::directory("prior");
        prior.push(WzNode::int("achievement_id", 1200));
        prior.push(WzNode::string("condition", "선행 업적"));
        info.push(prior);
        let mut ui_type = WzNode::directory("uiType");
        ui_type.push(WzNode::string("uiForm", "all"));
        info.push(ui_type);
        let mut period = WzNode::directory("period");
        period.push(WzNode::string("start", "2026010100"));
        period.push(WzNode::string("end", "2026123123"));
        info.push(period);
        node.push(info);

        let mut mission = WzNode::directory("mission");
        let mut first = WzNode::directory("0");
        first.push(WzNode::string("name", "레벨 200 달성"));
        mission.push(first);
        let mut second = WzNode::directory("1");
        second.push(WzNode::string("name", ""));
        mission.push(second);
        node.push(mission);

        let mut reward = WzNode::directory("reward");
        let mut first_reward = WzNode::directory("0");
        first_reward.push(WzNode::int("id", 2_000_000));
        first_reward.push(WzNode::string("desc", "경험치 2배 쿠폰"));
        reward.push(first_reward);
        let mut broken_reward = WzNode::directory("1");
        broken_reward.push(WzNode::int("id", 2_000_001));
        reward.push(broken_reward);
        node.push(reward);
        node
    }

    #[test]
    fn parses_info_missions_and_rewards() {
        let achievement = Achievement::from_node(&achievement_node()).expect("achievement");
        assert_eq!(achievement.id, 1234);
        assert_eq!(achievement.score, 30);
        assert_eq!(achievement.main_category_label(), Some("육성"));
        assert_eq!(achievement.sub_category_label(), Some("레벨"));
        // `difficulty`가 정수면 문자열이 아니다 — 원본 기본값 `normal`.
        assert_eq!(achievement.difficulty, "normal");
        assert_eq!(achievement.ui_form, "all");
        assert_eq!(achievement.prior_ids, vec![1200]);
        assert_eq!(
            achievement.prior_condition.as_deref(),
            Some("선행 업적")
        );
        assert_eq!(achievement.start.as_deref(), Some("2026010100"));
        assert_eq!(achievement.end.as_deref(), Some("2026123123"));
        assert_eq!(achievement.missions, vec!["레벨 200 달성"]);
        assert!(achievement.show_missions());
        assert_eq!(achievement.rewards.len(), 1, "desc 없는 보상은 버린다");
        assert_eq!(achievement.rewards[0].id, 2_000_000);
        assert!(achievement.has_rewards());
        assert!(!achievement.hidden());
    }

    #[test]
    fn prior_values_fall_back_to_upstream_quirk() {
        let mut node = WzNode::directory("77.img");
        let mut info = WzNode::directory("info");
        let mut prior = WzNode::directory("prior");
        let mut values = WzNode::directory("values");
        for (name, id) in [("0", 10), ("1", -1), ("2", 30)] {
            let mut value = WzNode::directory(name);
            value.push(WzNode::int("achievement_id", id));
            values.push(value);
        }
        prior.push(values);
        info.push(prior);
        node.push(info);
        let achievement = Achievement::from_node(&node).expect("achievement");
        // 원본 `prior.GetValueEx<int>(priorID)` — -1이면 그 -1을 넣는다(리터럴 quirk).
        assert_eq!(achievement.prior_ids, vec![10, 30]);
    }

    #[test]
    fn non_numeric_names_are_not_achievements() {
        assert!(Achievement::from_node(&WzNode::directory("info")).is_none());
        assert!(Achievement::from_node(&WzNode::directory("12a.img")).is_none());
        assert_eq!(Achievement::id_from_name("0001.img"), Some(1));
    }

    #[test]
    fn sub_category_is_hidden_for_general() {
        let mut node = WzNode::directory("9.img");
        let mut info = WzNode::directory("info");
        info.push(WzNode::string("mainCategory", "general"));
        info.push(WzNode::string("subCategory", "level"));
        node.push(info);
        let achievement = Achievement::from_node(&node).expect("achievement");
        assert_eq!(achievement.sub_category_label(), None);
    }

    #[test]
    fn missing_info_still_reads_missions() {
        let mut node = WzNode::directory("5.img");
        let mut mission = WzNode::directory("mission");
        let mut entry = WzNode::directory("0");
        entry.push(WzNode::string("name", "미션"));
        mission.push(entry);
        node.push(mission);
        let achievement = Achievement::from_node(&node).expect("achievement");
        assert_eq!(achievement.missions, vec!["미션"]);
        assert_eq!(achievement.ui_form, "basic");
        assert!(!achievement.show_missions(), "uiForm이 basic이면 미션 숨김");
    }
}
