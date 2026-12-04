//! 장비 모델 (CHR-01).
//!
//! 원본 `WzComparerR2.Common/CharaSim/Gear.cs`의 `Gear.CreateFromNode`(1126) 중
//! **`info` 노드 파싱** 부분을 옮겼다. `icon`/`option`(잠재)/`addition`(플레임)/`level`(성장)은
//! 이미지·다른 WZ(`Item/ItemOption.img`)가 필요하므로 Slice 2로 미루고, 카드에 바로 쓰는
//! 속성·등급·요구치·잠재 가능 여부·스타 최대치까지 채운다.
//!
//! # 원본과 같은 점
//!
//! * `info` 자식 이름을 [`GearPropType::from_name`]으로 파싱한다(대소문자 무시, 숫자 이름 제외).
//! * `tuc`가 있으면 `has_tuc`/`can_potential`, `fixedGrade`는 [`GearGrade`] 매핑, `reqJob`/`reqLevel`/
//!   `reqSTR`/`reqDEX`/`reqINT`/`reqLUK`는 없으면 0으로 채운다.
//! * `demonShield`는 `incMMP`를 `incMDF`로 옮긴다(원본 1494 부근).
//!
//! # 원본과 다른 점(의도)
//!
//! * `findNode`(다른 WZ 조회)를 받지 않는다 — `wcr-core`는 열린 문서 밖을 모른다. 카탈로그 조회가
//!   필요한 `CuttableCount` 보정·아이콘 대체는 앱/Slice 2에서 한다.
//! * `Star`/`ScrollUp`/`Hammer`는 로더가 채우는 값이라 0으로 둔다.

use std::collections::BTreeMap;

use wcr_wz::{WzNode, WzValue};

use crate::chara::addition::Addition;
use crate::chara::gear_prop::GearPropType;
use crate::chara::gear_type::GearType;
use crate::chara::potential::OptionRef;
use crate::chara::text::{SignFlag, gear_prop_string};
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
#[derive(Debug, Clone, Default, PartialEq, Eq)]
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
                name if name.starts_with("specificTarget") => {}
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

    /// 최대 스타 수 — 원본 `Gear.GetMaxStar`(starData 표).
    ///
    /// `아스트라 보조무기`/`제네시스`/`데스티니` 표는 Slice 2에서 옮긴다(그때까지 0).
    #[must_use]
    pub fn max_star(&self) -> i32 {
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
}

/// 원본 `Gear.starData`(156).
const STAR_DATA: [[i32; 3]; 7] = [
    [0, 5, 3],
    [95, 8, 5],
    [108, 10, 8],
    [118, 15, 10],
    [128, 20, 12],
    [138, 25, 15],
    [160, 30, 20],
];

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
    match &node.value {
        WzValue::Int(value) => Some(*value),
        WzValue::Short(value) => Some(i32::from(*value)),
        WzValue::UInt(value) => i32::try_from(*value).ok(),
        WzValue::Long(value) => i32::try_from(*value).ok(),
        WzValue::Bool(value) => Some(i32::from(*value)),
        _ => None,
    }
}

fn read_string(node: &WzNode) -> Option<String> {
    match &node.value {
        WzValue::String(value) => Some(value.clone()),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use wcr_wz::WzNode;

    use super::{Gear, GearGrade};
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
