//! 스킬 모델 (CHR-03) — 원본 `Skill.cs`.
//!
//! `Skill/<분류>.img/skill/<스킬ID>` 노드를 [`Skill`]로 읽는다. 툴팁 문구는
//! `String.wz`의 `Skill.img`(이름·설명·`h` 요약)와 [`crate::summary`]가 만들고, 여기서는
//! **값의 원천**(`common`·`level/<n>`)만 들고 있는다.
//!
//! # 원본과 같은 점
//!
//! * `common`(공통 값, `maxLevel` 포함), `level/<n>`(레벨별 덮어쓰기), `PVPcommon`.
//! * `lt`/`rb` 벡터, `attackInfo/<직업ID>`(직업별 값), `req`(레벨·양·선행 스킬), `action`.
//! * `hyper`(0 None/1 S/2 P/3 A), `hyperStat`, `vSkill`, `origin`/`ascent`,
//!   `masterLevel`, `disableNextLevelInfo`, `blockInBossFieldset`, `timeLimited`,
//!   `relationSkill`, `addAttack/toolTipDesc(+Skill)`, `assistSkillLink/skill`.
//! * `PreBBSkill` = `level` 목록이 있는가(원본 372 부근).
//! * 레벨 상한: `combatOrders`/`vSkill`/에반(`id/100000 == 4000`)은 100, 그 외 `maxLevel`.
//!
//! # 원본과 다른 점(의도)
//!
//! * 아이콘 비트맵(`icon`/`iconMouseOver`/`iconDisabled`)과 포스 아이콘 덧그리기는 앱이
//!   캔버스를 디코드해 처리한다(모델은 픽셀을 모른다).
//! * `GetCommon`은 `BTreeMap` 복사 대신 [`Skill::merged_common`]으로 필요한 레벨만 만든다.
//! * `FindSkill`(다른 스킬 참조)는 앱이 문서에서 찾아 넘긴다 — 여기서는 `#[id]` 참조를
//!   해석하지 않는다(`crate::summary`가 미해석 토큰을 그대로 남긴다).

use std::collections::BTreeMap;

use wcr_wz::WzNode;

use crate::chara::value::{indexed_children, indexed_children_from_one, read_int, value_text};

/// 하이퍼 스킬 분류(원본 `HyperSkillType`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum HyperSkillType {
    /// 없음.
    #[default]
    None,
    /// S(강화).
    S,
    /// P(패시브).
    P,
    /// A(액티브).
    A,
}

impl HyperSkillType {
    /// 숫자 값 → 분류.
    #[must_use]
    pub const fn from_code(code: i32) -> Self {
        match code {
            1 => Self::S,
            2 => Self::P,
            3 => Self::A,
            _ => Self::None,
        }
    }

    /// 표시 이름.
    #[must_use]
    pub const fn label(self) -> Option<&'static str> {
        match self {
            Self::None => None,
            Self::S => Some("S"),
            Self::P => Some("P"),
            Self::A => Some("A"),
        }
    }
}

/// 스킬 하나(원본 `Skill`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Skill {
    /// 스킬 ID.
    pub id: i32,
    /// 공통 값(`common`).
    pub common: BTreeMap<String, String>,
    /// 레벨별 값(`level/1`, `level/2` …).
    pub level_common: Vec<BTreeMap<String, String>>,
    /// PVP 값.
    pub pvp_common: BTreeMap<String, String>,
    /// 직업별 값(`common/attackInfo/<직업ID>`).
    pub per_job_attack_info: BTreeMap<i32, BTreeMap<String, String>>,
    /// `lt*` 벡터(원본 `Lt`).
    pub lt: BTreeMap<String, (i32, i32)>,
    /// `rb*` 벡터(원본 `Rb`).
    pub rb: BTreeMap<String, (i32, i32)>,
    /// 선행 스킬(`req/<스킬ID>` → 레벨).
    pub req_skill: BTreeMap<i32, i32>,
    /// `action` 목록.
    pub action: Vec<String>,
    /// 하이퍼 분류.
    pub hyper: HyperSkillType,
    /// 하이퍼 스탯 스킬인가.
    pub hyper_stat: bool,
    /// 스킬창에 보이지 않음.
    pub invisible: bool,
    /// 컴뱃오더스 적용 가능.
    pub combat_orders: bool,
    /// 버프 해제 불가.
    pub not_removed: bool,
    /// V 스킬.
    pub v_skill: bool,
    /// V 스킬 값.
    pub v_skill_value: i32,
    /// 6차 오리진.
    pub origin: bool,
    /// 6차 어센트.
    pub ascent: bool,
    /// 기간 한정.
    pub time_limited: bool,
    /// 관계 스킬(`(skillID, periodMin)`).
    pub relation_skill: Option<(i32, i32)>,
    /// 펫 버프 자동스킬 등록 가능.
    pub is_pet_auto_buff: bool,
    /// 스킬 시퀀스 등록 가능.
    pub is_sequence_on: bool,
    /// 다음 레벨 정보 숨김.
    pub disable_next_level_info: bool,
    /// 마스터리북 미사용 마스터 레벨.
    pub master_level: i32,
    /// 필요 레벨(`reqLev` 또는 `req/level`).
    pub req_level: i32,
    /// 필요 양(`req/reqAmount`).
    pub req_amount: i32,
    /// 보스 필드셋 일부 사용 불가.
    pub block_in_boss_fieldset: bool,
    /// 콤비네이션 스킬(추가 공격 툴팁).
    pub add_attack_tooltip_desc_skill: i32,
    /// 어시스트 스킬.
    pub assist_skill_link: i32,
    /// 탈것 ID.
    pub vehicle_id: i32,
}

impl Skill {
    /// 스킬 노드에서 만든다. 노드 이름이 숫자가 아니면 `None`.
    #[must_use]
    pub fn from_node(id: i32, node: &WzNode) -> Self {
        let mut skill = Self {
            id,
            ..Self::default()
        };
        for child in &node.children {
            match child.name.as_str() {
                "icon" | "iconMouseOver" | "iconDisabled" => {}
                "common" => read_common(child, &mut skill),
                "PVPcommon" => {
                    for entry in &child.children {
                        if let Some(text) = value_text(entry) {
                            skill.pvp_common.insert(entry.name.clone(), text);
                        }
                    }
                }
                "level" => {
                    for level_node in indexed_children_from_one(child) {
                        let mut map = BTreeMap::new();
                        for entry in &level_node.children {
                            if let Some(text) = value_text(entry) {
                                map.insert(entry.name.clone(), text);
                            }
                        }
                        skill.level_common.push(map);
                    }
                }
                "hyper" => skill.hyper = HyperSkillType::from_code(read_int(child).unwrap_or(0)),
                "hyperStat" => skill.hyper_stat = read_int(child).unwrap_or(0) != 0,
                "invisible" => skill.invisible = read_int(child).unwrap_or(0) != 0,
                "combatOrders" => skill.combat_orders = read_int(child).unwrap_or(0) != 0,
                "notRemoved" => skill.not_removed = read_int(child).unwrap_or(0) != 0,
                "vSkill" => {
                    skill.v_skill = read_int(child).unwrap_or(0) != 0;
                    skill.v_skill_value = read_int(child).unwrap_or(0);
                }
                "origin" => skill.origin = read_int(child).unwrap_or(0) != 0,
                "ascent" => skill.ascent = read_int(child).unwrap_or(0) != 0,
                "timeLimited" => skill.time_limited = read_int(child).unwrap_or(0) != 0,
                "relationSkill" => {
                    let skill_id = child.find("skillID").and_then(read_int).unwrap_or_default();
                    let period = child
                        .find("periodMin")
                        .and_then(read_int)
                        .unwrap_or_default();
                    skill.relation_skill = Some((skill_id, period));
                }
                "isPetAutoBuff" => skill.is_pet_auto_buff = read_int(child).unwrap_or(0) != 0,
                "isSequenceOn" => skill.is_sequence_on = read_int(child).unwrap_or(0) != 0,
                "disableNextLevelInfo" => {
                    skill.disable_next_level_info = read_int(child).unwrap_or(0) != 0;
                }
                "masterLevel" => skill.master_level = read_int(child).unwrap_or(0),
                "reqLev" => skill.req_level = read_int(child).unwrap_or(0),
                "req" => {
                    for req in &child.children {
                        match req.name.as_str() {
                            "level" => skill.req_level = read_int(req).unwrap_or(0),
                            "reqAmount" => skill.req_amount = read_int(req).unwrap_or(0),
                            name => {
                                if let Ok(skill_id) = name.parse::<i32>()
                                    && let Some(value) = read_int(req)
                                {
                                    skill.req_skill.insert(skill_id, value);
                                }
                            }
                        }
                    }
                }
                "action" => {
                    for action in indexed_children(child) {
                        if let Some(text) = value_text(action) {
                            skill.action.push(text);
                        }
                    }
                }
                "addAttack" => {
                    let has_desc = child.find("toolTipDesc").and_then(read_int).unwrap_or(0) != 0;
                    if has_desc {
                        skill.add_attack_tooltip_desc_skill = child
                            .find("toolTipDescSkill")
                            .and_then(read_int)
                            .unwrap_or(0);
                    }
                }
                "assistSkillLink" => {
                    skill.assist_skill_link = child.find("skill").and_then(read_int).unwrap_or(0);
                }
                "vehicleID" => skill.vehicle_id = read_int(child).unwrap_or(0),
                "blockInBossFieldset" => {
                    skill.block_in_boss_fieldset = read_int(child).unwrap_or(0) != 0;
                }
                _ => {}
            }
        }
        skill
    }

    /// `level` 목록이 있는가(원본 `PreBBSkill`).
    #[must_use]
    pub fn pre_bb_skill(&self) -> bool {
        !self.level_common.is_empty()
    }

    /// 최대 레벨(원본 `MaxLevel`).
    #[must_use]
    pub fn max_level(&self) -> i32 {
        if self.pre_bb_skill() {
            return i32::try_from(self.level_common.len()).unwrap_or(0);
        }
        self.common
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case("maxLevel"))
            .and_then(|(_, value)| value.parse::<i32>().ok())
            .unwrap_or(0)
    }

    /// 레벨 상한(원본 `Level` setter의 상한).
    #[must_use]
    pub fn level_cap(&self) -> i32 {
        let can_break = self.combat_orders || self.v_skill || self.id / 100_000 == 4000;
        if can_break {
            self.max_level().max(100)
        } else {
            self.max_level()
        }
    }

    /// 요청 레벨을 원본과 같이 자른다.
    #[must_use]
    pub fn clamp_level(&self, level: i32) -> i32 {
        level.clamp(0, self.level_cap().max(0))
    }

    /// 그 레벨의 값 묶음(원본 `GetCommon`): 공통 + `level/<n>` 덮어쓰기.
    #[must_use]
    pub fn merged_common(&self, level: i32) -> BTreeMap<String, String> {
        let mut map = self.common.clone();
        if level > 0
            && let Some(overrides) = usize::try_from(level - 1)
                .ok()
                .and_then(|index| self.level_common.get(index))
        {
            for (key, value) in overrides {
                map.retain(|existing, _| !existing.eq_ignore_ascii_case(key));
                map.insert(key.clone(), value.clone());
            }
        }
        map
    }

    /// 속성 이름으로 식 문자열을 찾는다(원본 `SkillPropertyResolver.TryGetProperty`, 대소문자 무시).
    #[must_use]
    pub fn property(&self, level: i32, name: &str) -> Option<String> {
        if level > 0
            && let Some(overrides) = usize::try_from(level - 1)
                .ok()
                .and_then(|index| self.level_common.get(index))
            && let Some((_, value)) = overrides
                .iter()
                .find(|(key, _)| key.eq_ignore_ascii_case(name))
        {
            return Some(value.clone());
        }
        self.common
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.clone())
    }

    /// 직업별 값에서 찾는다(`attackInfo`).
    #[must_use]
    pub fn per_job_property(&self, name: &str) -> Option<String> {
        self.per_job_attack_info
            .get(&self.per_job_index())
            .and_then(|map| {
                map.iter()
                    .find(|(key, _)| key.eq_ignore_ascii_case(name))
                    .map(|(_, value)| value.clone())
            })
    }

    /// 직업별 값의 기준 직업 ID(첫 항목 — 원본 `PerJobIndex` 기본 0).
    #[must_use]
    pub fn per_job_index(&self) -> i32 {
        self.per_job_attack_info
            .keys()
            .next()
            .copied()
            .unwrap_or_default()
    }

    /// 직업별 값의 속성 이름 목록(원본 `ExtraPropNames`).
    #[must_use]
    pub fn extra_prop_names(&self) -> Vec<String> {
        let mut names: Vec<String> = self
            .per_job_attack_info
            .values()
            .flat_map(|map| map.keys().cloned())
            .collect();
        names.sort();
        names.dedup();
        names
    }
}

fn read_common(node: &WzNode, skill: &mut Skill) {
    for entry in &node.children {
        if entry.name == "attackInfo" {
            for job in &entry.children {
                let Ok(job_id) = job.name.parse::<i32>() else {
                    continue;
                };
                let mut map = BTreeMap::new();
                for info in &job.children {
                    if let Some(text) = value_text(info) {
                        map.insert(info.name.clone(), text);
                    }
                }
                skill.per_job_attack_info.insert(job_id, map);
            }
            continue;
        }
        if let Some(vector) = crate::chara::value::read_vector(entry) {
            // 원본 정규식 `^(lt|rb)([0-9]*)$`
            if let Some(rest) = entry.name.strip_prefix("lt") {
                if rest.bytes().all(|b| b.is_ascii_digit()) {
                    skill.lt.insert(rest.to_owned(), vector);
                }
            } else if let Some(rest) = entry.name.strip_prefix("rb")
                && rest.bytes().all(|b| b.is_ascii_digit())
            {
                skill.rb.insert(rest.to_owned(), vector);
            }
            continue;
        }
        if let Some(text) = value_text(entry) {
            skill.common.insert(entry.name.clone(), text);
        }
    }
}

#[cfg(test)]
mod tests {
    use wcr_wz::WzNode;

    use super::{HyperSkillType, Skill};

    fn skill_node() -> WzNode {
        let mut node = WzNode::directory("1001002");
        let mut common = WzNode::directory("common");
        common.push(WzNode::int("maxLevel", 20));
        common.push(WzNode::string("x", "level * 2"));
        let mut lt = WzNode::directory("lt");
        lt.value = wcr_wz::WzValue::Vector { x: -100, y: -50 };
        common.push(WzNode::new(
            "lt0",
            wcr_wz::WzValue::Vector { x: -100, y: -50 },
        ));
        common.push(WzNode::new(
            "rb0",
            wcr_wz::WzValue::Vector { x: 100, y: 50 },
        ));
        let mut job = WzNode::directory("attackInfo");
        let mut warrior = WzNode::directory("110");
        warrior.push(WzNode::int("attackCount", 3));
        job.push(warrior);
        common.push(job);
        node.push(common);

        let mut levels = WzNode::directory("level");
        let mut first = WzNode::directory("1");
        first.push(WzNode::int("x", 2));
        levels.push(first);
        let mut second = WzNode::directory("2");
        second.push(WzNode::int("x", 4));
        levels.push(second);
        node.push(levels);

        let mut req = WzNode::directory("req");
        req.push(WzNode::int("level", 10));
        req.push(WzNode::int("reqAmount", 5));
        req.push(WzNode::int("1000002", 3));
        node.push(req);
        let mut hyper = WzNode::int("hyper", 1);
        hyper.name = "hyper".to_owned();
        node.push(hyper);
        node
    }

    #[test]
    fn parses_common_levels_and_requirements() {
        let skill = Skill::from_node(1_001_002, &skill_node());
        assert_eq!(skill.max_level(), 2);
        assert!(skill.pre_bb_skill());
        assert_eq!(skill.req_level, 10);
        assert_eq!(skill.req_amount, 5);
        assert_eq!(skill.req_skill.get(&1_000_002), Some(&3));
        assert_eq!(skill.hyper, HyperSkillType::S);
        assert_eq!(skill.lt.get("0"), Some(&(-100, -50)));
        assert_eq!(
            skill.merged_common(2).get("x").map(String::as_str),
            Some("4")
        );
        assert_eq!(skill.property(1, "X").as_deref(), Some("2"));
        assert_eq!(skill.extra_prop_names(), vec!["attackCount".to_owned()]);
        assert_eq!(skill.per_job_property("attackcount").as_deref(), Some("3"));
    }

    #[test]
    fn max_level_falls_back_to_common_max_level() {
        let mut node = WzNode::directory("2000000");
        let mut common = WzNode::directory("common");
        common.push(WzNode::int("maxLevel", 30));
        node.push(common);
        let skill = Skill::from_node(2_000_000, &node);
        assert_eq!(skill.max_level(), 30);
        assert!(!skill.pre_bb_skill());
        assert_eq!(skill.level_cap(), 30);
    }

    #[test]
    fn combat_orders_raise_the_cap_to_100() {
        let mut node = WzNode::directory("2000000");
        let mut common = WzNode::directory("common");
        common.push(WzNode::int("maxLevel", 10));
        node.push(common);
        node.push(WzNode::int("combatOrders", 1));
        let skill = Skill::from_node(2_000_000, &node);
        assert_eq!(skill.level_cap(), 100);
        assert_eq!(skill.clamp_level(120), 100);
        assert_eq!(skill.clamp_level(-3), 0);
    }
}
