//! 장비 모델 (CHR-01, CHR-06 확장).
//!
//! 원본 `WzComparerR2.Common/CharaSim/Gear.cs`의 `Gear.CreateFromNode`(1126) 중
//! **`info` 노드 파싱** 부분을 옮겼다. 아이콘 픽셀은 앱이 디코드하고, 카드에 바로 쓰는
//! 속성·등급·요구치·잠재 가능 여부·스타 최대치까지 채운다.
//!
//! # 원본과 같은 점
//!
//! * `info` 자식 이름을 [`GearPropType::from_name`]으로 파싱한다(대소문자 무시, 숫자 이름 제외).
//! * `tuc`가 있으면 `has_tuc`/`can_potential`, `fixedGrade`는 [`GearGrade`] 매핑, `reqJob`/`reqLevel`/
//!   `reqSTR`/`reqDEX`/`reqINT`/`reqLUK`는 없으면 0으로 채운다.
//! * `demonShield`는 `incMMP`를 `incMDF`로 옮긴다(원본 1494 부근).
//! * **CHR-06 확장**: `info/level`(성장 단계·`case` 확률·스킬), `info/sealed`(봉인),
//!   `info/variableStat`(변동 스탯), `info/abilityTimeLimited`(한시 속성), `info/onlyUpgrade`,
//!   `info/epic/hs`, `info/specificTarget*/desc`.
//! * `Upgrade(infoNode, count)`(주문서 적용), `MakeTimeLimitedPropAvailable`,
//!   `GetMaxStar`의 제네시스·데스티니·아스트라 표, `GetGenesisSkillList`, `CombineProperties`(V5).
//!
//! # 원본과 다른 점(의도)
//!
//! * `findNode`(다른 WZ 조회)를 받지 않는다 — `wcr-core`는 열린 문서 밖을 모른다. 카탈로그 조회가
//!   필요한 `CuttableCount` 보정·아이콘 대체는 앱이 한다.
//! * `Star`/`ScrollUp`/`Hammer`는 로더가 채우는 값이라 0으로 둔다.
//! * `StandardProps` 백업 뒤 `MakeTimeLimitedPropAvailable`을 부른다(원본 순서 그대로).

use std::collections::BTreeMap;

use wcr_wz::{WzNode, WzValue};

use crate::chara::addition::Addition;
use crate::chara::equip::{AlienStone, AstraSubWeaponInfo};
use crate::chara::gear_level::{GearLevelInfo, GearSealedInfo};
use crate::chara::gear_prop::GearPropType;
use crate::chara::gear_type::GearType;
use crate::chara::potential::OptionRef;
use crate::chara::text::{SignFlag, gear_prop_string};
use crate::chara::value::read_f64_ex;
use crate::error::{CoreError, Result};

/// 장비 등급(`GearGrade.cs`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub enum GearGrade {
    /// C — 일반.
    #[default]
    C,
    /// B — 레어.
    B,
    /// A — 에픽.
    A,
    /// S — 유니크.
    S,
    /// SS — 레전드리.
    Ss,
    /// 스페셜.
    Special,
}

impl GearGrade {
    /// 이름 표시(원본 `ItemStringHelper.GetGearGradeString`).
    #[must_use]
    pub const fn label(self) -> Option<&'static str> {
        match self {
            Self::C => None,
            Self::B => Some("(레어 아이템)"),
            Self::A => Some("(에픽 아이템)"),
            Self::S => Some("(유니크 아이템)"),
            Self::Ss => Some("(레전드리 아이템)"),
            Self::Special => Some("(스페셜 아이템)"),
        }
    }

    /// 원본 `GetGearItemBorderPen` 계열이 쓰는 표시 번호(1..4).
    #[must_use]
    pub const fn index(self) -> u8 {
        match self {
            Self::C => 0,
            Self::B => 1,
            Self::A => 2,
            Self::S => 3,
            Self::Ss => 4,
            Self::Special => 5,
        }
    }
}

/// 한정 라벨(`GearLimitedLabel.cs`) 기본값.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GearLimitedLabel {
    /// 표시 이름.
    pub tooltip_name: String,
    /// 이름 색(`ARGB`).
    pub tooltip_name_color: i32,
    /// 캐시 아이콘 번호.
    pub icon_label_num: i32,
    /// 등급 문구(`%d` 포함 가능).
    pub grade_tooltip: Option<String>,
}

impl Default for GearLimitedLabel {
    fn default() -> Self {
        Self {
            tooltip_name: "LIMITED 라벨".to_owned(),
            tooltip_name_color: -483_199, // unchecked((int)0xFFF8C481)
            icon_label_num: 15,
            grade_tooltip: None,
        }
    }
}

/// 장비 한 벌.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Gear {
    /// 아이템 ID.
    pub id: i32,
    /// 분류(`Gear.type`).
    pub gear_type: GearType,
    /// 속성(`Gear.Props`).
    pub props: BTreeMap<GearPropType, i32>,
    /// 기본값을 채운 직후의 속성 사본(`Gear.StandardProps`).
    pub standard_props: BTreeMap<GearPropType, i32>,
    /// 등급.
    pub grade: GearGrade,
    /// 업그레이드 가능 횟수가 있는가(`Gear.HasTuc`).
    pub has_tuc: bool,
    /// 잠재능력 가능(`Gear.CanPotential`).
    pub can_potential: bool,
    /// 성장 레벨 고정(`Gear.FixLevel`).
    pub fix_level: bool,
    /// 직업 제한 목록(`Gear.ReqSpecJobs`).
    pub req_spec_jobs: Vec<i32>,
    /// 한정 라벨.
    pub limited_label: GearLimitedLabel,
    /// 잠재 옵션 참조(`info/option/*` — 원본 `Gear.Options`).
    ///
    /// 실제 문구는 `Item/ItemOption.img`를 연 쪽이 [`crate::chara::potential::Potential`]으로
    /// 만들어 카드에 넘긴다(`wcr-core`는 다른 WZ를 열지 않는다).
    pub option_slots: Vec<OptionRef>,
    /// 추가 속성(플레임, `info/addition/*` — 원본 `Gear.Additions`).
    pub additions: Vec<Addition>,
    /// 플레임 설명을 숨기는가(`info/addition/hideDesc`).
    pub addition_hide_desc: bool,
    /// 에디셔널 잠재 등급(원본 `Gear.AdditionGrade` — 로더가 채운다).
    pub addition_grade: GearGrade,
    /// 강화된 스타 수(원본 `Gear.Star` — 로더가 채운다).
    pub star: i32,
    /// 스크롤 강화 횟수(원본 `Gear.ScrollUp` — 로더가 채운다).
    pub scroll_up: i32,
    /// 성장 단계(`info/level/info/*` — 원본 `Gear.Levels`).
    pub levels: Vec<GearLevelInfo>,
    /// 봉인 단계(`info/sealed/info/*` — 원본 `Gear.Seals`).
    pub seals: Vec<GearSealedInfo>,
    /// 에일리언 스톤 슬롯(원본 `Gear.AlienStoneSlot` — 캐릭터 시뮬레이션이 채운다).
    pub alien_stone_slot: Option<AlienStone>,
    /// 변동 스탯(`info/variableStat/*` — 원본 `Gear.VariableStat`).
    pub variable_stat: BTreeMap<GearPropType, f64>,
    /// 한시 속성(`info/abilityTimeLimited/*` — 원본 `Gear.AbilityTimeLimited`).
    pub ability_time_limited: BTreeMap<GearPropType, i32>,
    /// 에픽 설명(`info/epic/hs` — 원본 `Gear.EpicHs`).
    pub epic_hs: Option<String>,
    /// 특정 대상 설명(`info/specificTarget*/desc` — 원본 `Gear.SpecificTargetDesc`).
    pub specific_target_desc: Option<String>,
}

impl Gear {
    /// `.img` 이름에서 장비 ID를 꺼낸다(원본 `^(\d{8})\.img$`).
    #[must_use]
    pub fn id_from_name(name: &str) -> Option<i32> {
        let stem = name.strip_suffix(".img").unwrap_or(name);
        if stem.len() != 8 || !stem.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        stem.parse().ok()
    }

    /// 이름이 장비 노드인지(`NNNNNNNN.img`).
    #[must_use]
    pub fn is_gear_name(name: &str) -> bool {
        Self::id_from_name(name).is_some()
    }

    /// `info`를 가진 노드에서 장비를 만든다.
    ///
    /// # Errors
    ///
    /// `info` 노드가 없으면 [`CoreError::Invalid`]를 돌려준다.
    pub fn from_node(id: i32, node: &WzNode) -> Result<Self> {
        let info = node
            .find("info")
            .ok_or_else(|| CoreError::Invalid(format!("{id}: info 노드가 없다")))?;

        let mut gear = Self {
            id,
            gear_type: GearType::from_code(id),
            ..Self::default()
        };

        for sub in &info.children {
            match sub.name.as_str() {
                // 그림은 앱이 캔버스를 디코드해 카드에 넣는다.
                "icon" | "iconRaw" | "sample" | "toolTipPreview" => {}
                "addition" => {
                    for entry in &sub.children {
                        if entry.name == "hideDesc" {
                            // `hideDesc = 0`은 숨기지 않는다는 뜻이다(예전에는 이름만 보고 숨겼다).
                            gear.addition_hide_desc = read_int(entry).unwrap_or(0) != 0;
                        } else if let Some(addition) = Addition::from_node(entry) {
                            gear.additions.push(addition);
                        }
                    }
                    gear.additions
                        .sort_by_key(|addition| addition.kind.map(|kind| kind as i32).unwrap_or(0));
                }
                "option" => {
                    for entry in &sub.children {
                        let option = entry.find("option").and_then(read_int).unwrap_or(0);
                        let level = entry.find("level").and_then(read_int).unwrap_or(0);
                        gear.option_slots.push(OptionRef { option, level });
                    }
                }
                "level" => {
                    // 원본 1216: `level/fixLevel`이 0이 아니면 성장 레벨 고정.
                    if sub
                        .find("fixLevel")
                        .and_then(read_int)
                        .is_some_and(|v| v != 0)
                    {
                        gear.fix_level = true;
                    }
                    if let Some(info) = sub.find("info") {
                        let mut level = 1_i32;
                        while let Some(entry) = info.find(&level.to_string()) {
                            gear.levels
                                .push(GearLevelInfo::from_node_with_level(level, entry));
                            level += 1;
                        }
                    }
                    if let Some(cases) = sub.find("case") {
                        let mut prob_total = 0_i32;
                        for case in &cases.children {
                            let prob = child_int(Some(case), "prob", 0);
                            prob_total = prob_total.saturating_add(prob);
                            for info in &mut gear.levels {
                                let Some(case_level) = case.find(&info.level.to_string()) else {
                                    continue;
                                };
                                if let Some(hs) = child_string(Some(case_level), "hs") {
                                    info.hs = Some(hs);
                                }
                                read_skill_levels(case_level, "Skill", &mut info.skills);
                                read_skill_levels(
                                    case_level,
                                    "EquipmentSkill",
                                    &mut info.equipment_skills,
                                );
                                info.prob = prob;
                            }
                        }
                        for info in &mut gear.levels {
                            info.prob_total = prob_total;
                        }
                    }
                    gear.props.insert(GearPropType::Level, 1);
                }
                "sealed" => {
                    if let Some(info) = sub.find("info") {
                        for entry in &info.children {
                            gear.seals.push(GearSealedInfo::from_node(entry));
                        }
                    }
                    gear.props.insert(GearPropType::Sealed, 1);
                }
                "variableStat" => {
                    for stat in &sub.children {
                        if let Some(prop) = GearPropType::from_name(&stat.name)
                            && let Some(value) = read_f64_ex(stat)
                        {
                            gear.variable_stat.insert(prop, value);
                        }
                    }
                }
                "abilityTimeLimited" => {
                    for stat in &sub.children {
                        if let Some(prop) = GearPropType::from_name(&stat.name)
                            && let Some(value) = read_int(stat)
                        {
                            gear.ability_time_limited.insert(prop, value);
                        }
                    }
                    // 원본은 자식만 훑으므로 스칼라 `abilityTimeLimited = 1`을 놓친다(플래그가
                    // 서지 않아 `attribute_strings()`에 한시 속성 문구가 빠진다). 스칼라로
                    // 인코딩된 데이터에서 의도가 분명하므로 값이 있으면 플래그로 받는다.
                    if gear.ability_time_limited.is_empty()
                        && let Some(value) = read_int(sub)
                    {
                        gear.props.insert(GearPropType::AbilityTimeLimited, value);
                    }
                }
                "onlyUpgrade" => {
                    // 원본 `subNode.Nodes["0"]?.GetValueEx(0)` — `onlyUpgrade/0`이 강화 아이템
                    // ID다. 스칼라 정수로 인코딩된 노드(자식 없음)에서 원본은 0을 넣어
                    // `max_star()`가 30을 돌려주는 오판이 생기므로, 그때는 값 자체를 ID로 본다.
                    let item_id = child_int(Some(sub), "0", 0);
                    let item_id = if item_id != 0 {
                        item_id
                    } else {
                        read_int(sub).unwrap_or(0)
                    };
                    gear.props.insert(GearPropType::OnlyUpgrade, item_id);
                }
                "epic" => {
                    if let Some(hs) = child_string(Some(sub), "hs") {
                        gear.epic_hs = Some(hs);
                    }
                }
                name if name.starts_with("specificTarget") => {
                    if let Some(desc) = child_string(Some(sub), "desc")
                        && !desc.is_empty()
                    {
                        gear.specific_target_desc = Some(desc);
                    }
                }
                "gatherTool" => {
                    // 원본은 `gatherTool_{자식 이름}` enum을 찾아 넣는다.
                    for child in &sub.children {
                        if let Some(prop) =
                            GearPropType::from_name(&format!("{}_{}", sub.name, child.name))
                            && let Some(value) = read_int(child)
                        {
                            gear.props.insert(prop, value);
                        }
                    }
                }
                "reqSpecJobs" => {
                    for job in &sub.children {
                        if let Some(value) = read_int(job) {
                            gear.req_spec_jobs.push(value);
                        }
                    }
                }
                "limitedLabelTooltipName" => {
                    if let Some(text) = read_string(sub) {
                        gear.limited_label.tooltip_name = text;
                    }
                }
                "limitedLabelTooltipNameColor" => {
                    if let Some(value) = read_int(sub) {
                        gear.limited_label.tooltip_name_color = value;
                    }
                }
                "limitedLabelIconLabelNum" => {
                    if let Some(value) = read_int(sub) {
                        gear.limited_label.icon_label_num = value;
                    }
                }
                "limitedLabelGradeTooltip" => {
                    gear.limited_label.grade_tooltip = read_string(sub);
                }
                name => {
                    if name.bytes().all(|b| b.is_ascii_digit()) {
                        continue;
                    }
                    if let Some(prop) = GearPropType::from_name(name)
                        && let Some(value) = read_int(sub)
                    {
                        gear.props.insert(prop, value);
                    }
                }
            }
        }

        let tuc = gear.value(GearPropType::Tuc);
        let tuc_ignore = gear.value(GearPropType::TucIgnoreForPotential);
        gear.has_tuc = tuc > 0;
        gear.can_potential = tuc > 0
            || special_can_potential(gear.gear_type)
            || gear.gear_type.is_sub_weapon()
            || tuc_ignore > 0;
        if matches!(
            gear.gear_type,
            GearType::MACHINE_ENGINE
                | GearType::MACHINE_ARMS
                | GearType::MACHINE_LEGS
                | GearType::MACHINE_BODY
                | GearType::MACHINE_TRANSISTORS
                | GearType::DRAGON_MASK
                | GearType::DRAGON_PENDANT
                | GearType::DRAGON_WINGS
                | GearType::DRAGON_TAIL
        ) {
            gear.can_potential = false;
        }

        gear.grade = match gear.value(GearPropType::FixedGrade) {
            2 => GearGrade::B,
            3 => GearGrade::A,
            5 => GearGrade::S,
            7 => GearGrade::Ss,
            value if value > 0 => match value - 1 {
                0 => GearGrade::C,
                1 => GearGrade::B,
                2 => GearGrade::A,
                3 => GearGrade::S,
                4 => GearGrade::Ss,
                5 => GearGrade::Special,
                _ => GearGrade::C,
            },
            _ => GearGrade::C,
        };

        // 원본: 요구치 4종은 항상 존재(0)으로 둔다.
        for prop in [
            GearPropType::ReqJob,
            GearPropType::ReqLevel,
            GearPropType::ReqStr,
            GearPropType::ReqDex,
            GearPropType::ReqInt,
            GearPropType::ReqLuk,
        ] {
            gear.props.entry(prop).or_insert(0);
        }

        // 악마 방패: incMMP → incMDF (원본 1494 부근).
        if gear.gear_type == GearType::DEMON_SHIELD
            && let Some(value) = gear.props.remove(&GearPropType::IncMmp)
        {
            gear.props.insert(GearPropType::IncMdf, value);
        }

        gear.standard_props = gear.props.clone();
        gear.make_time_limited_prop_available();

        Ok(gear)
    }

    /// 속성 값(없으면 0).
    #[must_use]
    pub fn value(&self, prop: GearPropType) -> i32 {
        self.props.get(&prop).copied().unwrap_or(0)
    }

    /// 0이 아닌가(`Gear.GetBooleanValue`).
    #[must_use]
    pub fn flag(&self, prop: GearPropType) -> bool {
        self.value(prop) != 0
    }

    /// 캐시 아이템인가.
    #[must_use]
    pub fn is_cash(&self) -> bool {
        self.flag(GearPropType::Cash)
    }

    /// 기간 한정인가.
    #[must_use]
    pub fn is_time_limited(&self) -> bool {
        self.flag(GearPropType::TimeLimited)
    }

    /// 성별(0 남, 1 여, 2 없음) — 원본 `Gear.GetGender`.
    #[must_use]
    pub fn gender(&self) -> i32 {
        gender_of(self.gear_type, self.id)
    }

    /// 교환·이동 제한 요약 줄(원본 `GearTooltipRender2.GetGearAttributeString` 1541).
    ///
    /// 원본은 `TextRenderer.MeasureText`로 248px을 넘으면 줄을 나눈다. 여기서는 **문구 목록**만
    /// 돌려주고, 나누기는 렌더러가 한다(폭을 아는 쪽).
    #[must_use]
    pub fn attribute_strings(&self) -> Vec<String> {
        let mut tags = Vec::new();
        push_prop(&mut tags, self, GearPropType::Only);
        push_prop(&mut tags, self, GearPropType::TradeBlock);
        push_prop(&mut tags, self, GearPropType::OnlyEquip);
        if can_prism(self.gear_type) {
            push_prop(&mut tags, self, GearPropType::NoPrism);
        }
        push_prop(&mut tags, self, GearPropType::Mintable);
        if self.flag(GearPropType::AbilityTimeLimited) {
            push_prop(&mut tags, self, GearPropType::AbilityTimeLimited);
            push_prop(&mut tags, self, GearPropType::NotExtend);
        }
        if self.flag(GearPropType::EquipTradeBlock) {
            // 원본은 아이템 목록(장비창) 상태에서만 equipTradeBlock 문구를 쓰고, 그 외에는
            // 교환 불가 문구로 바꾼다. 카드 미리보기에는 장비창 상태가 없으므로 교환 불가로 둔다.
            let trade_block = gear_prop_string(GearPropType::TradeBlock, 1, SignFlag::Auto)
                .unwrap_or_else(|| "교환 불가".to_owned());
            if !tags.contains(&trade_block) {
                tags.push(trade_block);
            }
        }
        if self.flag(GearPropType::AccountSharable) {
            if self.flag(GearPropType::SharableOnce)
                && let Some(text) = gear_prop_string(GearPropType::SharableOnce, 1, SignFlag::Auto)
            {
                tags.extend(text.split('\n').map(str::to_owned));
            } else {
                push_prop(&mut tags, self, GearPropType::AccountSharable);
            }
        }
        push_prop(&mut tags, self, GearPropType::BlockGoldHammer);
        push_prop(&mut tags, self, GearPropType::NoPotential);
        if self.flag(GearPropType::FixedPotential) || self.flag(GearPropType::FixedGrade) {
            // 원본도 둘 중 하나만 있어도 `fixedPotential` 문구를 쓰되, 값은 **마지막으로 읽은**
            // 값(없는 쪽은 `fixedGrade` 값)을 넘긴다. `fixedPotential = 0` + `fixedGrade = 2`에서
            // "잠재능력 재설정 불가"가 빠지던 결함(교차 리뷰 재현)을 이 순서로 맞춘다.
            let value = if self.flag(GearPropType::FixedPotential) {
                self.value(GearPropType::FixedPotential)
            } else {
                self.value(GearPropType::FixedGrade)
            };
            if let Some(text) = gear_prop_string(
                GearPropType::FixedPotential,
                i64::from(value),
                SignFlag::Auto,
            ) {
                tags.push(text);
            }
        }
        // `abilityTimeLimited`가 이미 `notExtend` 문구를 넣었으면 두 번 넣지 않는다.
        if self.flag(GearPropType::NotExtend)
            && let Some(text) = gear_prop_string(
                GearPropType::NotExtend,
                i64::from(self.value(GearPropType::NotExtend)),
                SignFlag::Auto,
            )
            && !tags.contains(&text)
        {
            tags.push(text);
        }
        push_prop(&mut tags, self, GearPropType::CantRepair);
        push_prop(&mut tags, self, GearPropType::ReissueBan);
        push_prop(&mut tags, self, GearPropType::NoLookChange);
        let category = self.id / 10_000;
        if (161..=165).contains(&category) || (194..=197).contains(&category) {
            tags.push("신비의 모루 사용 불가".to_owned());
        }
        tags
    }

    /// 최대 스타 수 — 원본 `Gear.GetMaxStar`.
    ///
    /// 데스티니·아스트라 표 없이 부르는 편의 함수([`Gear::max_star_with`]의 빈 표).
    #[must_use]
    pub fn max_star(&self) -> i32 {
        self.max_star_with(&DestinyWeapons::default(), &AstraSubWeapons::default())
    }

    /// 최대 스타 수 — 원본 `Gear.GetMaxStar(destinyWeapons, astraSubWeapons)`.
    ///
    /// * 제네시스 무기: 데스티니 2단계면 25, 아니면 22.
    /// * 아스트라 보조무기: 순서 0·1·2 → 15·20·30.
    /// * `tuc` 없음·캐시·`onlyUpgrade`·기계/드래곤 → 0.
    /// * 나머지는 요구 레벨 표(`starData`)의 값을 쓴다(슈페리어는 3열).
    #[must_use]
    pub fn max_star_with(&self, destiny: &DestinyWeapons, astra: &AstraSubWeapons) -> i32 {
        if self.is_genesis_weapon() {
            return if destiny.contains(self.id, 2) { 25 } else { 22 };
        }
        match astra.index_of(self.id) {
            0 => return 15,
            1 => return 20,
            2 => return 30,
            _ => {}
        }
        if !self.has_tuc || self.is_cash() || self.flag(GearPropType::OnlyUpgrade) {
            return 0;
        }
        if matches!(
            self.gear_type,
            GearType::MACHINE_ENGINE
                | GearType::MACHINE_ARMS
                | GearType::MACHINE_LEGS
                | GearType::MACHINE_BODY
                | GearType::MACHINE_TRANSISTORS
                | GearType::DRAGON_MASK
                | GearType::DRAGON_PENDANT
                | GearType::DRAGON_WINGS
                | GearType::DRAGON_TAIL
        ) {
            return 0;
        }
        let req_level = self.value(GearPropType::ReqLevel);
        let Some(row) = STAR_DATA.iter().rev().find(|row| req_level >= row[0]) else {
            return 0;
        };
        if self.flag(GearPropType::SuperiorEqp) {
            row[2]
        } else {
            row[1]
        }
    }

    /// 제네시스 무기인가 — 원본 `Gear.IsGenesisWeapon`.
    ///
    /// 세트 ID 886~890의 무기(원본도 하드코드 목록으로 본다).
    #[must_use]
    pub fn is_genesis_weapon(&self) -> bool {
        self.gear_type.is_weapon()
            && self
                .props
                .get(&GearPropType::SetItemId)
                .is_some_and(|set| (886..=890).contains(set))
    }

    /// 제네시스 무기의 스킬 목록 — 원본 `Gear.GetGenesisSkillList`.
    #[must_use]
    pub fn genesis_skill_list(&self, destiny: &DestinyWeapons) -> Vec<i32> {
        if destiny.contains(self.id, 2) {
            vec![80_004_115, 80_004_116, 80_004_118]
        } else if destiny.contains(self.id, 1) {
            vec![80_003_873, 80_003_874]
        } else if self.is_genesis_weapon() {
            vec![80_002_632, 80_002_633]
        } else {
            Vec::new()
        }
    }

    /// 주문서를 `count`번 적용한다 — 원본 `Gear.Upgrade`.
    ///
    /// 자식 이름이 정수가 아니고 [`GearPropType`]이며 **값이 100 미만**인 속성만 더하고,
    /// `tuc`가 있으면 `count`만큼 줄인다.
    pub fn upgrade(&mut self, info_node: &WzNode, count: i32) {
        self.scroll_up = self.scroll_up.saturating_add(count);
        for sub in &info_node.children {
            if sub.name.trim().parse::<i32>().is_ok() {
                continue;
            }
            let Some(prop) = GearPropType::from_name(&sub.name) else {
                continue;
            };
            if prop as i32 >= 100 {
                continue;
            }
            let Some(value) = read_int(sub) else {
                continue;
            };
            let entry = self.props.entry(prop).or_insert(0);
            *entry = entry.saturating_add(value.saturating_mul(count));
        }
        if let Some(tuc) = self.props.get_mut(&GearPropType::Tuc) {
            *tuc = tuc.saturating_sub(count);
        }
    }

    /// 한시 속성을 지금 속성에 더한다 — 원본 `Gear.MakeTimeLimitedPropAvailable`.
    ///
    /// 이미 `abilityTimeLimited`가 켜져 있으면 아무것도 하지 않는다.
    pub fn make_time_limited_prop_available(&mut self) {
        if self.ability_time_limited.is_empty() || self.flag(GearPropType::AbilityTimeLimited) {
            return;
        }
        for (prop, value) in self.ability_time_limited.clone() {
            let entry = self.props.entry(prop).or_insert(0);
            *entry = entry.saturating_add(value);
        }
        self.props.insert(GearPropType::AbilityTimeLimited, 1);
    }

    /// 표준 속성으로 되돌린다 — 원본 `Gear.RestoreStandardProperties`.
    pub fn restore_standard_properties(&mut self) {
        self.props = self.standard_props.clone();
    }

    /// 이 장비가 표준 속성과 얼마나 다른가 — 원본 `Gear.Compare(Gear)`.
    #[must_use]
    pub fn diff(&self) -> i32 {
        diff_props(&self.props, &self.standard_props)
    }
}

/// 원본 `Gear.starData`(156) — 기준 레벨, 일반 최대 별, 슈페리어 최대 별.
const STAR_DATA: [[i32; 3]; 6] = [
    [0, 5, 3],
    [95, 8, 5],
    [108, 10, 8],
    [118, 15, 10],
    [128, 20, 12],
    [138, 30, 15],
];

/// 데스티니 무기 목록(원본 `Dictionary<int, List<int>>` — 단계 → 무기 ID).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DestinyWeapons(BTreeMap<i32, Vec<i32>>);

impl DestinyWeapons {
    /// 단계에 무기를 넣는다.
    pub fn insert(&mut self, phase: i32, ids: Vec<i32>) {
        self.0.insert(phase, ids);
    }

    /// 그 단계에 이 무기가 있는가 — 원본 `Gear.IsDestinyWeapon`.
    #[must_use]
    pub fn contains(&self, id: i32, phase: i32) -> bool {
        self.0.get(&phase).is_some_and(|ids| ids.contains(&id))
    }

    /// 단계의 무기 목록.
    #[must_use]
    pub fn get(&self, phase: i32) -> Option<&[i32]> {
        self.0.get(&phase).map(Vec::as_slice)
    }
}

/// 아스트라 보조무기 표(원본 `Dictionary<int, AstraSubWeaponInfo>` — ID → 정보).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AstraSubWeapons(BTreeMap<i32, AstraSubWeaponInfo>);

impl AstraSubWeapons {
    /// 표에 넣는다.
    pub fn insert(&mut self, info: AstraSubWeaponInfo) {
        self.0.insert(info.id, info);
    }

    /// 이 ID의 순서(없으면 -1) — 원본 `Gear.GetAstraIndex`.
    #[must_use]
    pub fn index_of(&self, id: i32) -> i32 {
        self.0.get(&id).map_or(-1, |info| info.index)
    }

    /// 표의 항목 수.
    #[must_use]
    pub fn len(&self) -> usize {
        self.0.len()
    }

    /// 비었는가.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

/// `CombineProperties`가 돌려주는 값(정수 또는 정수 목록).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CombinedProp {
    /// 정수 하나.
    Int(i64),
    /// 정수 목록(`CombinePropertiesV2`의 `incAllStat_incMHP` 등).
    List(Vec<i64>),
}

impl CombinedProp {
    /// 정수로(목록이면 첫 값).
    #[must_use]
    pub fn as_int(&self) -> i64 {
        match self {
            Self::Int(value) => *value,
            Self::List(values) => values.first().copied().unwrap_or(0),
        }
    }
}

/// 속성 묶음 정리 — 원본 `Gear.CombineProperties`(정수판).
///
/// `incAllStat`+`incMHP`(×25) 같은 조합을 `incAllStat_incMHP25` 류로 합친다.
#[must_use]
pub fn combine_properties(
    props: impl IntoIterator<Item = (GearPropType, i64)>,
) -> Vec<(GearPropType, i64)> {
    combine_properties_objects(
        props
            .into_iter()
            .map(|(prop, value)| (prop, CombinedProp::Int(value))),
    )
    .into_iter()
    .map(|(prop, value)| (prop, value.as_int()))
    .collect()
}

/// 속성 묶음 정리 — 원본 `Gear.CombineProperties`(오브젝트판, V5 미지원).
#[must_use]
pub fn combine_properties_objects(
    props: impl IntoIterator<Item = (GearPropType, CombinedProp)>,
) -> Vec<(GearPropType, CombinedProp)> {
    combine_impl(props, false)
}

/// 속성 묶음 정리 — 원본 `Gear.CombinePropertiesV2`(목록 값을 쓴다).
#[must_use]
pub fn combine_properties_v2(
    props: impl IntoIterator<Item = (GearPropType, CombinedProp)>,
) -> Vec<(GearPropType, CombinedProp)> {
    combine_impl(props, true)
}

fn combine_impl(
    props: impl IntoIterator<Item = (GearPropType, CombinedProp)>,
    v2: bool,
) -> Vec<(GearPropType, CombinedProp)> {
    let cache: BTreeMap<GearPropType, CombinedProp> = props.into_iter().collect();
    let mut combined: BTreeMap<GearPropType, CombinedProp> = BTreeMap::new();
    for (prop, value) in &cache {
        let int_value = || value.as_int();
        let other = |other: GearPropType| cache.get(&other).map(CombinedProp::as_int);
        match prop {
            GearPropType::IncAllStat => {
                if v2 {
                    if combined.contains_key(&GearPropType::IncAllStatIncMhp)
                        || combined.contains_key(&GearPropType::IncAllStatIncMhpIncMmp)
                    {
                        continue;
                    }
                    if let Some(mhp) = other(GearPropType::IncMhp)
                        && !cache.contains_key(&GearPropType::IncMmp)
                    {
                        combined.insert(
                            GearPropType::IncAllStatIncMhp,
                            CombinedProp::List(vec![int_value(), mhp]),
                        );
                        continue;
                    }
                    if let (Some(mhp), Some(mmp)) =
                        (other(GearPropType::IncMhp), other(GearPropType::IncMmp))
                        && mhp == mmp
                    {
                        combined.insert(
                            GearPropType::IncAllStatIncMhpIncMmp,
                            CombinedProp::List(vec![int_value(), mhp]),
                        );
                        continue;
                    }
                } else {
                    if combined.contains_key(&GearPropType::IncAllStatIncMhp25)
                        || combined.contains_key(&GearPropType::IncAllStatIncMhp50IncMmp50)
                    {
                        continue;
                    }
                    if let Some(mhp) = other(GearPropType::IncMhp)
                        && int_value()
                            .checked_mul(25)
                            .is_some_and(|all_stat_x25| mhp == all_stat_x25)
                        && !cache.contains_key(&GearPropType::IncMmp)
                    {
                        combined.insert(GearPropType::IncAllStatIncMhp25, value.clone());
                        continue;
                    }
                    if let (Some(mhp), Some(mmp)) =
                        (other(GearPropType::IncMhp), other(GearPropType::IncMmp))
                        && int_value()
                            .checked_mul(50)
                            .is_some_and(|half| mhp == half && mmp == half)
                    {
                        combined.insert(GearPropType::IncAllStatIncMhp50IncMmp50, value.clone());
                        continue;
                    }
                }
                combined.insert(*prop, value.clone());
            }
            // 원본은 `incMHP`에서 자기 검사를 하고 `incMMP` 갈래로 그대로 넘어간다(`goto case`).
            //   * V1: `incAllStat_incMHP25`(합계 25배)
            //   * V2: `incAllStat_incMHP`(목록)
            // 그 뒤 `incMHP_incMMP`·`incAllStat_incMHP50_incMMP50`(V2는 `incAllStat_incMHP_incMMP`)
            // 검사를 공유한다. 예전에는 `incMHP` 갈래에 50배 검사가 빠져 있어
            // `incAllStat=1, incMHP=50, incMMP=50`이 `incAllStat_incMHP50_incMMP50`과
            // `incMHP_incMMP`를 **둘 다** 내보냈다(HP/MP 이중 표시).
            GearPropType::IncMhp | GearPropType::IncMmp => {
                let all_stat_hp = if v2 {
                    GearPropType::IncAllStatIncMhp
                } else {
                    GearPropType::IncAllStatIncMhp25
                };
                let all_stat_both = if v2 {
                    GearPropType::IncAllStatIncMhpIncMmp
                } else {
                    GearPropType::IncAllStatIncMhp50IncMmp50
                };
                if *prop == GearPropType::IncMhp && combined.contains_key(&all_stat_hp) {
                    continue;
                }
                if combined.contains_key(&GearPropType::IncMhpIncMmp)
                    || combined.contains_key(&all_stat_both)
                {
                    continue;
                }
                let twin = if *prop == GearPropType::IncMhp {
                    GearPropType::IncMmp
                } else {
                    GearPropType::IncMhp
                };
                if other(twin) == Some(int_value()) {
                    combined.insert(GearPropType::IncMhpIncMmp, value.clone());
                    continue;
                }
                combined.insert(*prop, value.clone());
            }
            GearPropType::IncMhPr | GearPropType::IncMmPr => {
                if combined.contains_key(&GearPropType::IncMhPrIncMmPr) {
                    continue;
                }
                let twin = if *prop == GearPropType::IncMhPr {
                    GearPropType::IncMmPr
                } else {
                    GearPropType::IncMhPr
                };
                if other(twin) == Some(int_value()) {
                    combined.insert(GearPropType::IncMhPrIncMmPr, value.clone());
                    continue;
                }
                combined.insert(*prop, value.clone());
            }
            GearPropType::IncPad | GearPropType::IncMad => {
                if combined.contains_key(&GearPropType::IncPadIncMad) {
                    continue;
                }
                let twin = if *prop == GearPropType::IncPad {
                    GearPropType::IncMad
                } else {
                    GearPropType::IncPad
                };
                if other(twin) == Some(int_value()) {
                    combined.insert(GearPropType::IncPadIncMad, value.clone());
                    continue;
                }
                combined.insert(*prop, value.clone());
            }
            GearPropType::IncPdd | GearPropType::IncMdd => {
                if combined.contains_key(&GearPropType::IncPddIncMdd) {
                    continue;
                }
                let twin = if *prop == GearPropType::IncPdd {
                    GearPropType::IncMdd
                } else {
                    GearPropType::IncPdd
                };
                if other(twin) == Some(int_value()) {
                    combined.insert(GearPropType::IncPddIncMdd, value.clone());
                    continue;
                }
                combined.insert(*prop, value.clone());
            }
            GearPropType::IncAcc | GearPropType::IncEva => {
                if combined.contains_key(&GearPropType::IncAccIncEva) {
                    continue;
                }
                let twin = if *prop == GearPropType::IncAcc {
                    GearPropType::IncEva
                } else {
                    GearPropType::IncAcc
                };
                if other(twin) == Some(int_value()) {
                    combined.insert(GearPropType::IncAccIncEva, value.clone());
                    continue;
                }
                combined.insert(*prop, value.clone());
            }
            _ => {
                combined.insert(*prop, value.clone());
            }
        }
    }
    combined.into_iter().collect()
}

/// 원본 `Gear.GetPropTypeWeight`(비교 가중치).
fn prop_type_weight(prop: GearPropType) -> i32 {
    if (prop as i32) < 100 {
        match prop {
            GearPropType::IncStr
            | GearPropType::IncDex
            | GearPropType::IncInt
            | GearPropType::IncLuk
            | GearPropType::IncPad
            | GearPropType::IncMad
            | GearPropType::IncSpeed
            | GearPropType::IncJump => 1,
            GearPropType::IncMhp | GearPropType::IncMmp => 100,
            GearPropType::IncPddIncMdd | GearPropType::IncPdd => 10,
            GearPropType::IncPadIncMad | GearPropType::IncAd => 2,
            GearPropType::IncMhpIncMmp => 200,
            _ => i32::MAX,
        }
    } else {
        i32::MAX
    }
}

/// 두 속성 집합의 차이(원본 `Gear.Compare`).
#[must_use]
pub fn diff_props(
    props: &BTreeMap<GearPropType, i32>,
    standard: &BTreeMap<GearPropType, i32>,
) -> i32 {
    let mut diff = 0_i32;
    for (prop, value) in props {
        let old = standard.get(prop).copied().unwrap_or(0);
        // `i32` 뺄셈은 `f64`로 바꾸기 전에 넘칠 수 있다(디버그 빌드 패닉). 실수로 뺀다.
        diff = diff.saturating_add(round_ties_even(
            (f64::from(*value) - f64::from(old)) / f64::from(prop_type_weight(*prop)),
        ));
    }
    for (prop, value) in standard {
        if !props.contains_key(prop) {
            diff = diff.saturating_sub(round_ties_even(
                f64::from(*value) / f64::from(prop_type_weight(*prop)),
            ));
        }
    }
    diff
}

/// C# `Math.Round(double)` — 짝수 반올림(`ToEven`, `round_ties_even`와 같다).
///
/// 예전 이름(`round_half_away`)은 반대 뜻이라 고쳤다(동작은 그대로 짝수 반올림).
fn round_ties_even(value: f64) -> i32 {
    value
        .round_ties_even()
        .clamp(f64::from(i32::MIN), f64::from(i32::MAX)) as i32
}

fn push_prop(tags: &mut Vec<String>, gear: &Gear, prop: GearPropType) {
    let value = gear.value(prop);
    if value != 0
        && let Some(text) = gear_prop_string(prop, i64::from(value), SignFlag::Auto)
    {
        tags.push(text);
    }
}

/// 원본 `Gear.CanPrism`(461).
#[must_use]
pub fn can_prism(gear_type: GearType) -> bool {
    matches!(
        gear_type,
        GearType::BODY
            | GearType::HEAD
            | GearType::CAP
            | GearType::FACE_ACCESSORY
            | GearType::EYE_ACCESSORY
            | GearType::EARRINGS
            | GearType::COAT
            | GearType::LONGCOAT
            | GearType::PANTS
            | GearType::SHOES
            | GearType::GLOVE
            | GearType::CAPE
            | GearType::SHIELD
            | GearType::CASH_WEAPON
    ) || gear_type.is_weapon()
}

/// 원본 `Gear.SpecialCanPotential`(857).
fn special_can_potential(gear_type: GearType) -> bool {
    matches!(
        gear_type,
        GearType::SOUL_SHIELD
            | GearType::DEMON_SHIELD
            | GearType::KATARA
            | GearType::MAGIC_ARROW
            | GearType::CARD
            | GearType::BOX
            | GearType::ORB
            | GearType::NOVA_MARROW
            | GearType::SOUL_BANGLE
            | GearType::MAILIN
            | GearType::EMBLEM
    )
}

/// 원본 `Gear.GetGender`(763).
#[must_use]
pub fn gender_of(gear_type: GearType, id: i32) -> i32 {
    if gear_type.is_sub_weapon()
        || matches!(
            gear_type,
            GearType::EMBLEM
                | GearType::POWER_SOURCE
                | GearType::BIT
                | GearType::JEWEL
                | GearType::EQUIP_BAG
        )
    {
        return 2;
    }
    if matches!(
        gear_type,
        GearType::HAIR
            | GearType::HAIR2
            | GearType::HAIR3
            | GearType::HAIR4
            | GearType::FACE
            | GearType::FACE2
            | GearType::FACE3
    ) {
        return cosmetic_gender(id) - 1;
    }
    if gear_type == GearType::LONGCOAT {
        return match id / 1000 % 10 {
            0 => 0,
            1 | 6 => 1,
            _ => 2,
        };
    }
    id / 1000 % 10
}

/// 원본 `Gear.GetCosmeticGender`(803): 1 남, 2 여, 3 공용.
#[must_use]
pub fn cosmetic_gender(id: i32) -> i32 {
    let check = id / 1000;
    match check / 10 {
        2 | 5 | 8 => match check % 10 {
            0 | 3 | 5 | 7 => 1,
            1 | 4 | 6 | 8 => 2,
            _ => 3,
        },
        3 | 4 | 6 | 7 => match check % 10 {
            0 | 3 | 5 | 6 => 1,
            1 | 4 | 7 | 8 => 2,
            _ => 3,
        },
        _ => 3,
    }
}

fn read_int(node: &WzNode) -> Option<i32> {
    // 원본 `GetValueEx<int>`는 숫자 문자열도 읽는다.
    crate::chara::value::read_int_ex(node)
}

fn read_string(node: &WzNode) -> Option<String> {
    match &node.value {
        WzValue::String(value) => Some(value.clone()),
        _ => None,
    }
}

fn child_int(node: Option<&WzNode>, name: &str, default: i32) -> i32 {
    node.and_then(|node| node.find(name))
        .and_then(read_int)
        .unwrap_or(default)
}

fn child_string(node: Option<&WzNode>, name: &str) -> Option<String> {
    node.and_then(|node| node.find(name)).and_then(read_string)
}

/// `case/<n>/<Skill|EquipmentSkill>/*`의 `id`·`level`을 모은다(원본 1251 부근).
fn read_skill_levels(node: &WzNode, name: &str, out: &mut BTreeMap<i32, i32>) {
    let Some(container) = node.find(name) else {
        return;
    };
    for skill in &container.children {
        let id = child_int(Some(skill), "id", -1);
        let level = child_int(Some(skill), "level", -1);
        if id >= 0 && level >= 0 {
            out.insert(id, level);
        }
    }
}

#[cfg(test)]
mod tests {
    use wcr_wz::WzNode;

    use super::{
        AstraSubWeapons, CombinedProp, DestinyWeapons, Gear, GearGrade, combine_properties,
        combine_properties_v2,
    };
    use crate::chara::equip::AstraSubWeaponInfo;
    use crate::chara::gear_prop::GearPropType;
    use crate::chara::gear_type::GearType;

    fn gear_node() -> WzNode {
        let mut node = WzNode::directory("01002000.img");
        let mut info = WzNode::directory("info");
        info.push(WzNode::int("reqLevel", 10));
        info.push(WzNode::int("reqSTR", 20));
        info.push(WzNode::int("incSTR", 3));
        info.push(WzNode::int("incPAD", 7));
        info.push(WzNode::int("tuc", 7));
        info.push(WzNode::int("cash", 0));
        info.push(WzNode::int("tradeBlock", 1));
        info.push(WzNode::string("notAProp", "x"));
        node.push(info);
        node
    }

    #[test]
    fn parses_props_and_derived_flags() {
        let gear = Gear::from_node(1_002_000, &gear_node()).expect("gear");
        assert_eq!(gear.gear_type, GearType::CAP);
        assert_eq!(gear.value(GearPropType::ReqLevel), 10);
        assert_eq!(gear.value(GearPropType::ReqStr), 20);
        assert_eq!(gear.value(GearPropType::IncStr), 3);
        assert_eq!(gear.value(GearPropType::IncPad), 7);
        assert_eq!(gear.value(GearPropType::Tuc), 7);
        assert!(gear.has_tuc);
        assert!(gear.can_potential);
        assert!(!gear.is_cash());
        assert!(gear.flag(GearPropType::TradeBlock));
        // 숫자·모르는 이름은 버린다.
        assert_eq!(gear.value(GearPropType::ReqLuk), 0);
    }

    #[test]
    fn defaults_requested_stats_to_zero() {
        let mut node = WzNode::directory("01002000.img");
        node.push(WzNode::directory("info"));
        let gear = Gear::from_node(1_002_000, &node).expect("gear");
        assert_eq!(gear.value(GearPropType::ReqLevel), 0);
        assert_eq!(gear.value(GearPropType::ReqJob), 0);
        assert!(!gear.has_tuc);
        assert!(!gear.can_potential);
        assert_eq!(gear.grade, GearGrade::C);
    }

    #[test]
    fn fixed_grade_maps_like_upstream() {
        for (raw, expected) in [
            (2, GearGrade::B),
            (3, GearGrade::A),
            (5, GearGrade::S),
            (7, GearGrade::Ss),
        ] {
            let mut node = WzNode::directory("01002000.img");
            let mut info = WzNode::directory("info");
            info.push(WzNode::int("fixedGrade", raw));
            node.push(info);
            let gear = Gear::from_node(1_002_000, &node).expect("gear");
            assert_eq!(gear.grade, expected, "fixedGrade={raw}");
        }
    }

    #[test]
    fn whitespace_padded_prop_names_are_parsed() {
        // .NET `Enum.TryParse`와 같다 — 실제 `Character.wz`에 `reqJob `·`reqLevel ` 키가 있다.
        assert_eq!(
            GearPropType::from_name("reqJob "),
            Some(GearPropType::ReqJob)
        );
        assert_eq!(
            GearPropType::from_name(" reqLevel"),
            Some(GearPropType::ReqLevel)
        );
        assert_eq!(
            GearPropType::from_name("\tincSTR\n"),
            Some(GearPropType::IncStr)
        );
    }

    #[test]
    fn demon_shield_moves_mmp_to_mdf() {
        let mut node = WzNode::directory("01099000.img");
        let mut info = WzNode::directory("info");
        info.push(WzNode::int("incMMP", 30));
        node.push(info);
        let gear = Gear::from_node(1_099_000, &node).expect("gear");
        assert_eq!(gear.gear_type, GearType::DEMON_SHIELD);
        assert_eq!(gear.value(GearPropType::IncMdf), 30);
        assert_eq!(gear.value(GearPropType::IncMmp), 0);
        assert!(gear.can_potential);
    }

    #[test]
    fn max_star_follows_level_table() {
        let mut node = WzNode::directory("01002000.img");
        let mut info = WzNode::directory("info");
        info.push(WzNode::int("reqLevel", 120));
        info.push(WzNode::int("tuc", 5));
        node.push(info);
        let gear = Gear::from_node(1_002_000, &node).expect("gear");
        assert_eq!(gear.max_star(), 15);
    }

    #[test]
    fn max_star_uses_destiny_and_astra_tables() {
        // 제네시스 무기: 세트 886~890 + 무기 + 데스티니 2단계 → 25, 아니면 22.
        let mut node = WzNode::directory("01302000.img");
        let mut info = WzNode::directory("info");
        info.push(WzNode::int("setItemID", 887));
        info.push(WzNode::int("tuc", 8));
        info.push(WzNode::int("reqLevel", 200));
        node.push(info);
        let gear = Gear::from_node(1_302_000, &node).expect("gear");
        assert!(gear.is_genesis_weapon());
        assert_eq!(gear.max_star(), 22);
        let mut destiny = DestinyWeapons::default();
        destiny.insert(2, vec![1_302_000]);
        assert_eq!(
            gear.max_star_with(&destiny, &AstraSubWeapons::default()),
            25
        );
        assert_eq!(
            gear.genesis_skill_list(&destiny),
            vec![80_004_115, 80_004_116, 80_004_118]
        );

        // 아스트라 보조무기: 표의 순서 0·1·2 → 15·20·30(요구 레벨·tuc보다 먼저).
        let mut astra_info = WzNode::directory("info");
        astra_info.push(WzNode::int("tuc", 8));
        astra_info.push(WzNode::int("reqLevel", 200));
        let mut astra_node = WzNode::directory("01723700.img");
        astra_node.push(astra_info);
        let astra_gear = Gear::from_node(1_723_700, &astra_node).expect("gear");
        let mut astra = AstraSubWeapons::default();
        astra.insert(AstraSubWeaponInfo {
            id: 1_723_700,
            index: 2,
            job: 0,
        });
        assert_eq!(astra.index_of(1_723_700), 2);
        assert_eq!(
            astra_gear.max_star_with(&DestinyWeapons::default(), &astra),
            30
        );
        assert_eq!(astra.index_of(1_000_000), -1);
    }

    #[test]
    fn star_table_matches_seotbeo_rows() {
        // 원본 `starData` 마지막 행은 138 → (30, 15)다.
        let mut node = WzNode::directory("01002000.img");
        let mut info = WzNode::directory("info");
        info.push(WzNode::int("reqLevel", 138));
        info.push(WzNode::int("tuc", 5));
        node.push(info);
        let gear = Gear::from_node(1_002_000, &node).expect("gear");
        assert_eq!(gear.max_star(), 30);
    }

    #[test]
    fn upgrade_adds_props_and_consumes_tuc() {
        let mut node = WzNode::directory("01302000.img");
        let mut info = WzNode::directory("info");
        info.push(WzNode::int("tuc", 7));
        info.push(WzNode::int("incPAD", 5));
        node.push(info);
        let mut gear = Gear::from_node(1_302_000, &node).expect("gear");
        let mut scroll = WzNode::directory("info");
        scroll.push(WzNode::int("incPAD", 2));
        scroll.push(WzNode::int("incSTR", 1));
        scroll.push(WzNode::int("reqLevel", 3));
        gear.upgrade(&scroll, 2);
        assert_eq!(gear.scroll_up, 2);
        assert_eq!(gear.value(GearPropType::IncPad), 9);
        assert_eq!(gear.value(GearPropType::IncStr), 2);
        assert_eq!(gear.value(GearPropType::Tuc), 5);
        // `reqLevel`은 enum 값 1000이라 100 미만 조건에서 빠진다(원본과 같다).
        assert_eq!(gear.value(GearPropType::ReqLevel), 0);
        assert_eq!(gear.diff(), 6, "(incPAD +4) + (incSTR +2)");
    }

    #[test]
    fn parses_growth_sealed_and_time_limited() {
        let mut node = WzNode::directory("01302000.img");
        let mut info = WzNode::directory("info");
        info.push(WzNode::int("tuc", 7));
        let mut level = WzNode::directory("level");
        level.push(WzNode::int("fixLevel", 1));
        let mut levels = WzNode::directory("info");
        let mut first = WzNode::directory("1");
        first.push(WzNode::int("exp", 100));
        levels.push(first);
        let mut second = WzNode::directory("2");
        second.push(WzNode::int("exp", 200));
        levels.push(second);
        level.push(levels);
        let mut cases = WzNode::directory("case");
        let mut case0 = WzNode::directory("0");
        case0.push(WzNode::int("prob", 60));
        let mut case_level = WzNode::directory("1");
        case_level.push(WzNode::string("hs", "공격력"));
        let mut skill = WzNode::directory("Skill");
        let mut skill0 = WzNode::directory("0");
        skill0.push(WzNode::int("id", 1_000_002));
        skill0.push(WzNode::int("level", 3));
        skill.push(skill0);
        case_level.push(skill);
        case0.push(case_level);
        cases.push(case0);
        level.push(cases);
        info.push(level);
        let mut sealed = WzNode::directory("sealed");
        let mut seals = WzNode::directory("info");
        let mut seal0 = WzNode::directory("1");
        seal0.push(WzNode::int("exp", 10));
        seals.push(seal0);
        sealed.push(seals);
        info.push(sealed);
        let mut variable = WzNode::directory("variableStat");
        variable.push(WzNode::new("incSTR", wcr_wz::WzValue::Float(1.5)));
        info.push(variable);
        let mut limited = WzNode::directory("abilityTimeLimited");
        limited.push(WzNode::int("incPAD", 10));
        info.push(limited);
        let mut epic = WzNode::directory("epic");
        epic.push(WzNode::string("hs", "에픽 설명"));
        info.push(epic);
        let mut target = WzNode::directory("specificTarget0");
        target.push(WzNode::string("desc", "특정 대상"));
        info.push(target);
        node.push(info);

        let gear = Gear::from_node(1_302_000, &node).expect("gear");
        assert!(gear.fix_level);
        assert_eq!(gear.levels.len(), 2);
        assert_eq!(gear.levels[1].exp, 200);
        assert_eq!(gear.levels[0].hs.as_deref(), Some("공격력"));
        assert_eq!(gear.levels[0].prob, 60);
        assert_eq!(gear.levels[0].prob_total, 60);
        assert_eq!(gear.levels[0].skills.get(&1_000_002), Some(&3));
        assert_eq!(gear.seals.len(), 1);
        assert_eq!(gear.value(GearPropType::Level), 1);
        assert_eq!(gear.value(GearPropType::Sealed), 1);
        assert_eq!(gear.variable_stat.get(&GearPropType::IncStr), Some(&1.5));
        assert_eq!(gear.value(GearPropType::AbilityTimeLimited), 1);
        assert_eq!(gear.value(GearPropType::IncPad), 10, "한시 속성을 더한다");
        assert_eq!(gear.epic_hs.as_deref(), Some("에픽 설명"));
        assert_eq!(gear.specific_target_desc.as_deref(), Some("특정 대상"));
        // 표준 속성은 한시 속성 적용 전 사본이다.
        assert_eq!(
            gear.standard_props.get(&GearPropType::IncPad).copied(),
            None
        );
        let mut restored = gear.clone();
        restored.restore_standard_properties();
        assert_eq!(restored.value(GearPropType::IncPad), 0);
    }

    #[test]
    fn combine_properties_matches_upstream_rules() {
        let combined = combine_properties([
            (GearPropType::IncAllStat, 1_i64),
            (GearPropType::IncMhp, 25),
        ]);
        assert_eq!(combined, vec![(GearPropType::IncAllStatIncMhp25, 1)]);

        // 같은 값의 incPAD·incMAD → incPAD_incMAD.
        let combined =
            combine_properties([(GearPropType::IncPad, 5_i64), (GearPropType::IncMad, 5)]);
        assert_eq!(combined, vec![(GearPropType::IncPadIncMad, 5)]);

        // V2는 목록 값을 쓴다.
        let combined = combine_properties_v2([
            (GearPropType::IncAllStat, CombinedProp::Int(2)),
            (GearPropType::IncMhp, CombinedProp::Int(50)),
        ]);
        assert_eq!(
            combined,
            vec![(
                GearPropType::IncAllStatIncMhp,
                CombinedProp::List(vec![2, 50])
            )]
        );
    }

    /// 회귀(교차 리뷰 B1): `incAllStat`·`incMHP`·`incMMP`가 한 장비에 다 있을 때 원본은
    /// `incAllStat_incMHP50_incMMP50`만 넣는다. 예전에는 `incMHP_incMMP`까지 같이 나와
    /// HP·MP가 두 번 표시됐다.
    #[test]
    fn combine_properties_do_not_emit_hp_and_mp_twice() {
        let combined = combine_properties([
            (GearPropType::IncAllStat, 1_i64),
            (GearPropType::IncMhp, 50),
            (GearPropType::IncMmp, 50),
        ]);
        assert_eq!(
            combined,
            vec![(GearPropType::IncAllStatIncMhp50IncMmp50, 1)]
        );

        // V2도 마찬가지로 `incAllStat_incMHP_incMMP` 하나만 낸다.
        let combined = combine_properties_v2([
            (GearPropType::IncAllStat, CombinedProp::Int(1)),
            (GearPropType::IncMhp, CombinedProp::Int(50)),
            (GearPropType::IncMmp, CombinedProp::Int(50)),
        ]);
        assert_eq!(
            combined,
            vec![(
                GearPropType::IncAllStatIncMhpIncMmp,
                CombinedProp::List(vec![1, 50])
            )]
        );

        // `incAllStat`이 없으면 `incMHP`+`incMMP`는 그대로 합쳐진다(원본).
        let combined =
            combine_properties([(GearPropType::IncMhp, 7_i64), (GearPropType::IncMmp, 7)]);
        assert_eq!(combined, vec![(GearPropType::IncMhpIncMmp, 7)]);
    }

    /// 회귀(교차 리뷰 B1): `incAllStat`×25 합계 규칙은 25배가 **정확히** 같을 때만이다.
    #[test]
    fn combine_properties_all_stat_only_combines_exact_multiples() {
        let combined = combine_properties([
            (GearPropType::IncAllStat, 2_i64),
            (GearPropType::IncMhp, 51),
        ]);
        assert_eq!(
            combined,
            vec![(GearPropType::IncAllStat, 2), (GearPropType::IncMhp, 51)]
        );
    }

    #[test]
    fn scalar_only_upgrade_and_ability_time_limited_are_read() {
        // 회귀(교차 리뷰 B2): 스칼라 정수 노드는 자식이 없어 예전에는 0/무시였다.
        let mut node = WzNode::directory("01002000.img");
        let mut info = WzNode::directory("info");
        info.push(WzNode::int("tuc", 5));
        info.push(WzNode::int("onlyUpgrade", 1));
        info.push(WzNode::int("abilityTimeLimited", 1));
        node.push(info);
        let gear = Gear::from_node(1_002_000, &node).expect("gear");
        assert!(gear.flag(GearPropType::OnlyUpgrade), "onlyUpgrade 플래그");
        assert_eq!(gear.value(GearPropType::OnlyUpgrade), 1);
        assert_eq!(gear.max_star(), 0, "강화 불가 장비의 최대 별은 0");
        assert!(
            gear.flag(GearPropType::AbilityTimeLimited),
            "한시 속성 플래그"
        );
        let tags = gear.attribute_strings();
        assert!(
            tags.iter().any(|tag| tag.contains("기간 한정")),
            "한시 속성 문구: {tags:?}"
        );
    }

    #[test]
    fn only_upgrade_child_zero_wins_over_scalar_value() {
        // `onlyUpgrade/0`(원본 인코딩)이 있으면 그 값이 ID다.
        let mut node = WzNode::directory("01002000.img");
        let mut info = WzNode::directory("info");
        info.push(WzNode::int("tuc", 5));
        let mut only = WzNode::directory("onlyUpgrade");
        only.push(WzNode::int("0", 2_000_000));
        info.push(only);
        node.push(info);
        let gear = Gear::from_node(1_002_000, &node).expect("gear");
        assert_eq!(gear.value(GearPropType::OnlyUpgrade), 2_000_000);
        assert_eq!(gear.max_star(), 0);
    }

    /// 회귀(교차 리뷰 B3·B4): 큰 확률·속성 값에서 디버그 빌드 산술 패닉이 나지 않는다.
    #[test]
    fn extreme_values_do_not_panic() {
        let mut node = WzNode::directory("01002000.img");
        let mut info = WzNode::directory("info");
        info.push(WzNode::int("tuc", i32::MAX));
        info.push(WzNode::int("incSTR", i32::MAX));
        let mut ability = WzNode::directory("abilityTimeLimited");
        ability.push(WzNode::int("incSTR", i32::MAX));
        info.push(ability);
        node.push(info);
        let mut gear = Gear::from_node(1_002_000, &node).expect("gear");
        let mut scroll = WzNode::directory("scroll");
        scroll.push(WzNode::int("incPAD", i32::MAX));
        gear.upgrade(&scroll, 3);
        assert_eq!(gear.value(GearPropType::IncPad), i32::MAX);
        assert_eq!(gear.value(GearPropType::Tuc), i32::MAX - 3);
        let _ = gear.diff();
        // `i32::MIN`과 `i32::MAX`를 가진 속성 차이도 패닉 없이 계산된다.
        let mut standard = std::collections::BTreeMap::new();
        standard.insert(GearPropType::IncStr, i32::MIN);
        let mut props = std::collections::BTreeMap::new();
        props.insert(GearPropType::IncStr, i32::MAX);
        let _ = super::diff_props(&props, &standard);
    }

    #[test]
    fn id_from_name_requires_eight_digits() {
        assert_eq!(Gear::id_from_name("01002000.img"), Some(1_002_000));
        assert_eq!(Gear::id_from_name("1002000.img"), None);
        assert_eq!(Gear::id_from_name("info"), None);
        assert!(Gear::is_gear_name("03000000.img"));
    }

    #[test]
    fn gender_rules_follow_upstream_digit_rules() {
        let mut node = WzNode::directory("01002000.img");
        node.push(WzNode::directory("info"));
        // 모자는 code / 1000 % 10 을 그대로 쓴다(1002 → 2 = 표시 없음).
        let cap = Gear::from_node(1_002_000, &node).expect("gear");
        assert_eq!(cap.gender(), 2);
        // 1000xxx 는 0(남).
        let other = Gear::from_node(1_000_000, &node).expect("gear");
        assert_eq!(other.gender(), 0);
    }
}
