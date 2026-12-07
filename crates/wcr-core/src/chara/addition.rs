//! 추가 속성(플레임) — 원본 `Addition.cs`, `AdditionType.cs`.
//!
//! 장비 `info/addition/<종류>` 노드를 [`Addition`]으로 읽고, 툴팁에 넣을 문구를 만든다.
//! 원본은 종류마다 다른 문구를 만들며 `GetConString`(발동 조건)과 `GetPropString`(효과)을
//! 따로 그린다. 여기서도 둘을 그대로 나눈다.
//!
//! # 원본과 같은 점
//!
//! * `skill`(1) · `mobcategory`(2) · `elemboost`(3) · `hpmpchange`(4) · `critical`(5) ·
//!   `mobdie`(6) · `boss`(7) · `statinc`(8)만 인식한다(`AdditionType` 값 그대로).
//! * `con`의 `job`/`level`/`craft`/`weekDay`를 발동 조건으로 읽는다.
//! * `statinc`는 속성 이름을 [`GearPropType`]으로 바꿔 [`crate::chara::text::gear_prop_string`]으로
//!   문구를 만든다.
//!
//! # 원본과 다른 점(의도)
//!
//! * 원본의 중국어 문구(예: `每10秒恢复`)와 몬스터 분류 이름은 **한국어 클라이언트 문구**로 옮겼다.
//!   (`mobcategory`의 분류 이름 9종)
//! * `GetPersonalityLevel`(손재주 경험치)는 문구가 빈 문자열이라 계산하지 않는다(원본도 빈 문자열).
//! * `skill`의 특정 스킬 ID 표는 원본과 같고, 표에 없는 ID는 `None`.

use std::collections::BTreeMap;

use wcr_wz::WzNode;

use crate::chara::gear_prop::GearPropType;
use crate::chara::text::{SignFlag, gear_prop_string};
use crate::chara::value::{read_int, read_string, value_text};

/// 추가 속성 종류(원본 `AdditionType` 값 그대로).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AdditionType {
    /// 확률적 상태이상(1).
    Skill,
    /// 몬스터 분류별 추가 데미지(2).
    MobCategory,
    /// 속성 강화(3).
    ElemBoost,
    /// 주기적 HP/MP 회복(4).
    HpMpChange,
    /// 크리티컬(5).
    Critical,
    /// 몬스터 사망 시 회복(6).
    MobDie,
    /// 보스 추가 데미지(7).
    Boss,
    /// 능력치 증가(8).
    StatInc,
}

impl AdditionType {
    /// 이름으로 찾는다(원본 `Enum.GetValues` 순회와 같은 이름 비교).
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "skill" => Some(Self::Skill),
            "mobcategory" => Some(Self::MobCategory),
            "elemboost" => Some(Self::ElemBoost),
            "hpmpchange" => Some(Self::HpMpChange),
            "critical" => Some(Self::Critical),
            "mobdie" => Some(Self::MobDie),
            "boss" => Some(Self::Boss),
            "statinc" => Some(Self::StatInc),
            _ => None,
        }
    }
}

/// 추가 속성 하나(원본 `Addition`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Addition {
    /// 종류.
    pub kind: Option<AdditionType>,
    /// 발동 조건 속성(원본 `ConType`).
    pub con_type: Option<GearPropType>,
    /// 발동 조건 값(직업·레벨·요일 번호).
    pub con_values: Vec<i32>,
    /// 효과 값(`damage`, `prob`, `id` …).
    pub props: BTreeMap<String, String>,
}

impl Addition {
    /// `info/addition/<종류>` 노드에서 만든다.
    #[must_use]
    pub fn from_node(node: &WzNode) -> Option<Self> {
        let kind = AdditionType::from_name(&node.name)?;
        let mut addition = Self {
            kind: Some(kind),
            ..Self::default()
        };
        for sub in &node.children {
            if sub.name == "con" {
                for con in &sub.children {
                    let condition = match con.name.as_str() {
                        "job" => Some(GearPropType::ReqJob),
                        "level" => Some(GearPropType::ReqLevel),
                        "craft" => Some(GearPropType::ReqCraft),
                        "weekDay" => Some(GearPropType::ReqWeekDay),
                        _ => None,
                    };
                    let Some(condition) = condition else {
                        continue;
                    };
                    // 조건 종류가 바뀌면 값을 비운다. `job = 110` + `level = 120`이 섞이면
                    // `con_type`은 마지막(`level`)인데 값에 110이 남아 "레벨 110 이상일 때"가 됐다.
                    if addition.con_type != Some(condition) {
                        addition.con_type = Some(condition);
                        addition.con_values.clear();
                    }
                    if con.children.is_empty() {
                        if let Some(value) = read_int(con) {
                            addition.con_values.push(value);
                        } else if let Some(value) =
                            read_string(con).and_then(|text| weekday_of(&text))
                        {
                            addition.con_values.push(value);
                        }
                    } else {
                        for value in &con.children {
                            if let Some(number) = read_int(value) {
                                addition.con_values.push(number);
                            } else if let Some(number) =
                                read_string(value).and_then(|text| weekday_of(&text))
                            {
                                addition.con_values.push(number);
                            }
                        }
                    }
                }
            } else if let Some(text) = value_text(sub) {
                addition.props.insert(sub.name.clone(), text);
            }
        }
        Some(addition)
    }

    /// 발동 조건 문구(원본 `GetConString`).
    #[must_use]
    pub fn con_string(&self) -> Option<String> {
        match self.con_type {
            Some(GearPropType::ReqJob) => {
                if self.con_values.is_empty() {
                    return None;
                }
                let names: Vec<String> = self
                    .con_values
                    .iter()
                    .map(|job| {
                        crate::chara::text::job_name(*job)
                            .map_or_else(|| job.to_string(), str::to_owned)
                    })
                    .collect();
                Some(format!("직업이 {}일 때", names.join(" 또는 ")))
            }
            Some(GearPropType::ReqLevel) => self
                .con_values
                .first()
                .map(|level| format!("레벨 {level} 이상일 때")),
            Some(GearPropType::ReqCraft) => Some(String::new()),
            Some(GearPropType::ReqWeekDay) => {
                if self.con_values.is_empty() {
                    return None;
                }
                let names: Vec<&str> = self
                    .con_values
                    .iter()
                    .map(|day| weekday_name(*day))
                    .collect();
                Some(format!("{}일 때", names.join(", ")))
            }
            _ => None,
        }
    }

    /// 효과 문구(원본 `GetPropString`).
    #[must_use]
    pub fn prop_string(&self) -> Option<String> {
        match self.kind? {
            AdditionType::Boss => {
                let damage = self.props.get("damage")?;
                let mut text = String::from("보스 공격 시, ");
                if let Some(prob) = self.props.get("prob") {
                    text.push_str(&format!("{prob}%의 확률로 "));
                }
                text.push_str(&format!("{damage}%의 데미지 추가"));
                Some(text)
            }
            AdditionType::Critical => {
                let mut lines = Vec::new();
                if let Some(prob) = self.props.get("prob") {
                    lines.push(format!("크리티컬 확률 {prob}%"));
                }
                if let Some(damage) = self.props.get("damage") {
                    lines.push(format!("크리티컬 데미지 {damage}%증가"));
                }
                (!lines.is_empty()).then(|| lines.join("\r\n"))
            }
            AdditionType::ElemBoost => {
                let value = self.props.get("elemVol")?;
                let mut chars = value.chars();
                let element = match chars.next()? {
                    'I' => "얼음",
                    'F' => "불",
                    'L' => "전기",
                    other => return Some(format!("{other}속성 효과 {}% 강화", chars.as_str())),
                };
                Some(format!("{element}속성 효과 {}% 강화", chars.as_str()))
            }
            AdditionType::HpMpChange => {
                let mut lines = Vec::new();
                if let Some(value) = self.props.get("hpChangePerTime") {
                    lines.push(format!("10초마다 HP {value} 회복"));
                }
                if let Some(value) = self.props.get("mpChangePerTime") {
                    lines.push(format!("10초마다 MP {value} 회복"));
                }
                (!lines.is_empty()).then(|| lines.join("\r\n"))
            }
            AdditionType::MobCategory => {
                let category = self.props.get("category")?.parse::<i32>().ok()?;
                let damage = self.props.get("damage")?;
                Some(format!(
                    "{} 몬스터 공격 시, {damage}% 추가 데미지",
                    mob_category_name(category)?
                ))
            }
            AdditionType::MobDie => {
                let mut lines = Vec::new();
                if let Some(value) = self.props.get("hpIncOnMobDie") {
                    lines.push(format!("몬스터 사망 시 HP {value} 회복"));
                }
                if let Some(value) = self.props.get("hpIncRatioOnMobDie") {
                    lines.push(format!(
                        "몬스터 사망 시 {}%의 확률로 데미지의 {value}%의 HP 회복 ( 단 최대 HP의 10%를 넘을 수 없다. )",
                        self.props.get("hpRatioProp").map(String::as_str).unwrap_or("0")
                    ));
                }
                if let Some(value) = self.props.get("mpIncOnMobDie") {
                    lines.push(format!("몬스터 사망 시 MP {value} 회복"));
                }
                if let Some(value) = self.props.get("mpIncRatioOnMobDie") {
                    lines.push(format!(
                        "몬스터 사망 시 {}%의 확률로 데미지의 {value}%의 MP 회복 ( 단 최대 MP의 10%를 넘을 수 없다. )",
                        self.props.get("mpRatioProp").map(String::as_str).unwrap_or("0")
                    ));
                }
                (!lines.is_empty()).then(|| {
                    let mut text = lines.join("\r\n");
                    // 원본은 면책 문구를 줄바꿈 없이 마지막 줄에 붙였지만, 그러면
                    // "…넘을 수 없다. )일부 지역에서는"처럼 한 줄이 된다(교차 리뷰 결함).
                    text.push_str("\r\n일부 지역에서는 기능이 제한될 수 있다.");
                    text
                })
            }
            AdditionType::Skill => {
                let id = self.props.get("id")?.parse::<i32>().ok()?;
                let text = match id {
                    90_001_001 => "확률적으로 기절 효과 추가",
                    90_001_002 => "확률적으로 슬로우 효과 추가",
                    90_001_003 => "확률적으로 독 효과 추가",
                    90_001_004 => "확률적으로 암흑 효과 추가",
                    90_001_005 => "확률적으로 봉인 효과 추가",
                    90_001_006 => "확률적으로 결빙 효과 추가",
                    _ => return None,
                };
                Some(text.to_owned())
            }
            AdditionType::StatInc => {
                let mut props: Vec<(GearPropType, &str)> = self
                    .props
                    .iter()
                    .filter_map(|(name, raw)| {
                        GearPropType::from_name(name).map(|prop| (prop, raw.as_str()))
                    })
                    .collect();
                props.sort_by_key(|(prop, _)| *prop);
                let lines: Vec<String> = props
                    .into_iter()
                    .filter_map(|(prop, raw)| {
                        let value = raw.trim().parse::<i64>().ok()?;
                        gear_prop_string(prop, value, SignFlag::Auto)
                    })
                    .collect();
                (!lines.is_empty()).then(|| lines.join("\r\n"))
            }
        }
    }

    /// 카드에 넣을 한 덩어리(원본 `RenderAddition`의 `- 조건 / 효과`).
    #[must_use]
    pub fn summary(&self) -> Option<Vec<String>> {
        let mut lines = Vec::new();
        if let Some(con) = self.con_string()
            && !con.is_empty()
        {
            lines.push(format!("- {con}"));
        }
        if let Some(prop) = self.prop_string()
            && !prop.is_empty()
        {
            for line in prop.split("\r\n") {
                lines.push(line.to_owned());
            }
        }
        (!lines.is_empty()).then_some(lines)
    }
}

fn weekday_of(text: &str) -> Option<i32> {
    match text.to_ascii_lowercase().as_str() {
        "sunday" => Some(0),
        "monday" => Some(1),
        "tuesday" => Some(2),
        "wednesday" => Some(3),
        "thursday" => Some(4),
        "friday" => Some(5),
        "saturday" => Some(6),
        _ => None,
    }
}

fn weekday_name(day: i32) -> &'static str {
    match day {
        0 => "일요일",
        1 => "월요일",
        2 => "화요일",
        3 => "수요일",
        4 => "목요일",
        5 => "금요일",
        6 => "토요일",
        _ => "알 수 없는 요일",
    }
}

/// 원본 `GetMobCategoryName`(한국어 문구).
#[must_use]
pub fn mob_category_name(category: i32) -> Option<&'static str> {
    match category {
        0 => Some("무형태"),
        1 => Some("동물형"),
        2 => Some("식물형"),
        3 => Some("어류형"),
        4 => Some("파충류형"),
        5 => Some("정령형"),
        6 => Some("악마형"),
        7 => Some("불사형"),
        8 => Some("무형"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use wcr_wz::WzNode;

    use super::{Addition, AdditionType};
    use crate::chara::gear_prop::GearPropType;

    #[test]
    fn boss_addition_keeps_probability_text() {
        let mut node = WzNode::directory("boss");
        node.push(WzNode::string("prob", "10"));
        node.push(WzNode::string("damage", "20"));
        let addition = Addition::from_node(&node).expect("addition");
        assert_eq!(addition.kind, Some(AdditionType::Boss));
        assert_eq!(
            addition.prop_string().as_deref(),
            Some("보스 공격 시, 10%의 확률로 20%의 데미지 추가")
        );
    }

    #[test]
    fn statinc_uses_gear_prop_strings() {
        let mut node = WzNode::directory("statinc");
        node.push(WzNode::int("incSTR", 5));
        node.push(WzNode::int("incPAD", 3));
        let addition = Addition::from_node(&node).expect("addition");
        let text = addition.prop_string().expect("text");
        assert!(text.contains("STR : +5"), "{text}");
        assert!(text.contains("공격력 : +3"), "{text}");
    }

    #[test]
    fn con_job_becomes_korean_condition() {
        let mut node = WzNode::directory("boss");
        let mut con = WzNode::directory("con");
        let mut job = WzNode::directory("job");
        job.push(WzNode::int("0", 110));
        job.push(WzNode::int("1", 120));
        con.push(job);
        node.push(con);
        node.push(WzNode::string("damage", "5"));
        let addition = Addition::from_node(&node).expect("addition");
        assert_eq!(addition.con_type, Some(GearPropType::ReqJob));
        assert_eq!(
            addition.con_string().as_deref(),
            Some("직업이 파이터 또는 페이지일 때")
        );
    }

    #[test]
    fn unknown_kind_is_none() {
        let node = WzNode::directory("mystery");
        assert!(Addition::from_node(&node).is_none());
    }

    #[test]
    fn statinc_matches_case_and_whitespace_insensitive_keys() {
        let mut node = WzNode::directory("statinc");
        node.push(WzNode::int("incStr", 7));
        node.push(WzNode::int(" incPAD ", 4));
        let addition = Addition::from_node(&node).expect("addition");
        let text = addition.prop_string().expect("text");
        assert!(text.contains("STR : +7"), "{text}");
        assert!(text.contains("공격력 : +4"), "{text}");
    }

    #[test]
    fn con_keeps_valid_sibling_and_skips_empty_con_values() {
        let mut node = WzNode::directory("boss");
        let mut con = WzNode::directory("con");
        con.push(WzNode::int("job", 110));
        con.push(WzNode::int("unknownCond", 1));
        node.push(con);
        let addition = Addition::from_node(&node).expect("addition");
        assert_eq!(addition.con_type, Some(GearPropType::ReqJob));
        assert_eq!(addition.con_string().as_deref(), Some("직업이 파이터일 때"));

        let empty_job = Addition {
            kind: Some(AdditionType::Boss),
            con_type: Some(GearPropType::ReqJob),
            con_values: Vec::new(),
            ..Addition::default()
        };
        assert_eq!(empty_job.con_string(), None);

        let empty_day = Addition {
            kind: Some(AdditionType::Boss),
            con_type: Some(GearPropType::ReqWeekDay),
            con_values: Vec::new(),
            ..Addition::default()
        };
        assert_eq!(empty_day.con_string(), None);
    }

    #[test]
    fn hpmpchange_formats_both_hp_and_mp() {
        let mut node = WzNode::directory("hpmpchange");
        node.push(WzNode::int("hpChangePerTime", 50));
        node.push(WzNode::int("mpChangePerTime", 25));
        let addition = Addition::from_node(&node).expect("addition");
        let text = addition.prop_string().expect("text");
        assert!(text.contains("10초마다 HP 50 회복"), "{text}");
        assert!(text.contains("10초마다 MP 25 회복"), "{text}");
    }
}
