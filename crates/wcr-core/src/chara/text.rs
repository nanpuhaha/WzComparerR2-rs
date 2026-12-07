//! 한국어 문구 — 원본 `ItemStringHelper.cs` 이식 (CHR-01/CHR-10 지원).
//!
//! 툴팁의 **글자**는 여기서만 만든다. 원본은 `ItemStringHelper.GetGearPropString`(44),
//! `GetGearGradeString`(542), `GetGearTypeString`(561), `GetAttackSpeedString`(749)에 있고,
//! 여기서는 그중 Slice 1이 쓰는 부분을 **문자열 그대로** 옮겼다.
//!
//! # 미룬 것
//!
//! * `GetGearPropString22`(22주년 스타일, 167) · `ToCJKNumberExpr`(1650) — Slice 2.
//! * `GetExtraJobReqString`(781/922/961)의 무기별 긴 문장 — Slice 2. 그 전까지는
//!   [`job_requirement_text`]가 `reqJob` 비트만 요약한다(`GearTooltipRender2.DrawJobReq` 1806의
//!   비트 해석과 같다: 0=공용, -1=초보자, 그 외 `1 << (직업-1)`).

use crate::chara::gear_prop::GearPropType;
use crate::chara::gear_type::GearType;

/// 부호 표시 방식(원본 `signFlag`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SignFlag {
    /// 값이 양수일 때만 `+`(원본 기본값 0).
    #[default]
    Auto,
    /// 항상 `+`(원본 1).
    Plus,
    /// 부호 없음(원본 2).
    None,
}

impl SignFlag {
    /// 값에 붙일 부호.
    #[must_use]
    pub const fn sign(self, value: i64) -> &'static str {
        match self {
            Self::Auto => {
                if value > 0 {
                    "+"
                } else {
                    ""
                }
            }
            Self::Plus => "+",
            Self::None => "",
        }
    }
}

/// 속성 한 줄 — 원본 `ItemStringHelper.GetGearPropString`(44).
///
/// 문구가 없는 속성은 `None`(원본은 `null`).
#[must_use]
pub fn gear_prop_string(prop: GearPropType, value: i64, sign_flag: SignFlag) -> Option<String> {
    let sign = sign_flag.sign(value);
    let text = match prop {
        GearPropType::IncStr => format!("STR : {sign}{value}"),
        GearPropType::IncStRr => format!("STR : {sign}{value}%"),
        GearPropType::IncDex => format!("DEX : {sign}{value}"),
        GearPropType::IncDeXr => format!("DEX : {sign}{value}%"),
        GearPropType::IncInt => format!("INT : {sign}{value}"),
        GearPropType::IncInTr => format!("INT : {sign}{value}%"),
        GearPropType::IncLuk => format!("LUK : {sign}{value}"),
        GearPropType::IncLuKr => format!("LUK : {sign}{value}%"),
        GearPropType::IncAllStat => format!("올스탯 : {sign}{value}"),
        GearPropType::StatR => format!("올스탯 : {sign}{value}%"),
        GearPropType::IncMhp => format!("최대 HP : {sign}{value}"),
        GearPropType::IncMhPr => format!("최대 HP : {sign}{value}%"),
        GearPropType::IncMmp => format!("최대 MP : {sign}{value}"),
        GearPropType::IncMmPr => format!("최대 MP : {sign}{value}%"),
        GearPropType::IncMdf => format!("MaxDF : {sign}{value}"),
        GearPropType::IncPad | GearPropType::IncWat => format!("공격력 : {sign}{value}"),
        GearPropType::IncPaDr => format!("공격력 : {sign}{value}%"),
        GearPropType::IncMad => format!("마력 : {sign}{value}"),
        GearPropType::IncMaDr => format!("마력 : {sign}{value}%"),
        GearPropType::IncPdd => format!("방어력 : {sign}{value}"),
        GearPropType::IncPdDr => format!("방어력 : {sign}{value}%"),
        GearPropType::IncSpeed => format!("이동속도 : {sign}{value}"),
        GearPropType::IncJump => format!("점프력 : {sign}{value}"),
        GearPropType::IncCraft => format!("손재주 : {sign}{value}"),
        GearPropType::DamR | GearPropType::IncDaMr => format!("데미지 : {sign}{value}%"),
        GearPropType::IncCr | GearPropType::IncCrt => format!("크리티컬 확률 : {sign}{value}%"),
        GearPropType::IncCDr | GearPropType::IncCrd => {
            format!("크리티컬 데미지 : {sign}{value}%")
        }
        GearPropType::Knockback => format!("직접 타격시 {value}%의 확률로 넉백"),
        GearPropType::IncPvpDamage => format!("대난투 시 추가 공격력 {sign} {value}"),
        GearPropType::IncPqexPr => format!("파티퀘스트 경험치 {value}% 증가"),
        GearPropType::IncExPr => format!("추가 경험치 : {sign}{value}%"),
        GearPropType::IncBdr | GearPropType::BdR => {
            format!("보스 몬스터 공격 시 데미지 +{value}%")
        }
        GearPropType::IncImdr | GearPropType::ImdR => {
            format!("몬스터 방어율 무시 : +{value}%")
        }
        GearPropType::ReduceReq => format!("착용 레벨 감소 : - {value}"),
        GearPropType::NbdR => format!("일반 몬스터 공격 시 데미지 : +{value}%"),
        GearPropType::Only => non_zero(value, "중복 소지 불가")?,
        GearPropType::TradeBlock => non_zero(value, "교환 불가")?,
        GearPropType::EquipTradeBlock => non_zero(value, "장착 시 교환 불가")?,
        GearPropType::AccountSharable => non_zero(value, "월드 내 나의 캐릭터 간 이동만 가능")?,
        GearPropType::SharableOnce => {
            non_zero(value, "월드 내 나의 캐릭터 간 1회 이동 가능\n(이동 후 교환불가)")?
        }
        GearPropType::OnlyEquip => non_zero(value, "중복 장착 불가")?,
        GearPropType::NotExtend => non_zero(value, "유효기간 연장 불가")?,
        GearPropType::AccountSharableAfterExchange => non_zero(
            value,
            "1회 교환 가능\n(거래 후 월드 내 나의 캐릭터 간 이동만 가능)",
        )?,
        GearPropType::NoPrism => non_zero(value, "염색하기 불가")?,
        GearPropType::Mintable => non_zero(value, "민팅 가능")?,
        GearPropType::TradeAvailable => match value {
            1 => "#c카르마의 가위 또는 실버 카르마의 가위를 사용하면 1회 교환이 가능하게 할 수 있습니다.#".to_owned(),
            2 => "#c플래티넘 카르마의 가위를 사용하면 1회 교환이 가능하게 할 수 있습니다.#".to_owned(),
            _ => return Option::None,
        },
        GearPropType::AccountShareTag => match value {
            1 => "#c쉐어 네임 텍을 사용하면 월드 내 나의 캐릭터 간 1회 이동할 수 있습니다.#".to_owned(),
            _ => return Option::None,
        },
        GearPropType::NoPotential => non_zero(value, "잠재능력 설정 불가")?,
        GearPropType::FixedPotential => non_zero(value, "잠재능력 재설정 불가")?,
        GearPropType::SuperiorEqp => {
            non_zero(value, "아이템 강화 성공시 더욱 높은 효과를 받을 수 있습니다.")?
        }
        GearPropType::NActivatedSocket => non_zero(value, "#c可以镶嵌星岩#")?,
        GearPropType::JokerToSetItem => non_zero(
            value,
            "#c3개 이상 착용하고 있는 모든 세트 아이템에 포함되는 럭키 아이템! (단, 2개 이상의 럭키 아이템 착용 시 1개만 효과 적용.)#",
        )?,
        GearPropType::AbilityTimeLimited => non_zero(value, "기간 한정 능력치")?,
        GearPropType::BlockGoldHammer => non_zero(value, "황금망치 사용 불가")?,
        GearPropType::Colorvar => non_zero(value, "#c该装备可通过染色颜料来变更颜色.#")?,
        GearPropType::CantRepair => non_zero(value, "수리 불가")?,
        GearPropType::NoLookChange => non_zero(value, "훈장 신비의 모루 사용 불가")?,
        GearPropType::ReissueBan => non_zero(value, "재발급 불가")?,
        GearPropType::IncAllStatIncMhp25 => {
            format!(
                "올스탯: {sign}{value}, 최대 HP : {sign}{}",
                i128::from(value) * 25
            )
        }
        GearPropType::IncAllStatIncMhp50IncMmp50 => format!(
            "올스탯: {sign}{value}, 최대 HP / 최대 MP : {sign}{}",
            i128::from(value) * 50
        ),
        GearPropType::IncMhpIncMmp => format!("최대 HP / 최대 MP : {sign}{value}"),
        GearPropType::IncMhPrIncMmPr => format!("최대 HP / 최대 MP : {sign}{value}%"),
        GearPropType::IncPadIncMad | GearPropType::IncAd => {
            format!("공격력 / 마력 : {sign}{value}")
        }
        GearPropType::IncPddIncMdd => format!("방어력 : {sign}{value}"),
        GearPropType::IncArc => format!("ARC : {sign}{value}"),
        GearPropType::IncAut => format!("AUT : {sign}{value}"),
        GearPropType::Etuc => format!("익셉셔널 강화가 가능합니다. (최대 : {value}회)"),
        GearPropType::CuttableCount => format!("가위 사용 가능 횟수：{value}회"),
        _ => return Option::None,
    };
    Some(text)
}

fn non_zero(value: i64, text: &str) -> Option<String> {
    (value != 0).then(|| text.to_owned())
}

/// 원본 `ItemStringHelper.GetAttackSpeedString`(749).
#[must_use]
pub const fn attack_speed_string(speed: i32) -> Option<&'static str> {
    match speed {
        2 | 3 => Some("매우빠름"),
        4 | 5 => Some("빠름"),
        6 => Some("보통"),
        7 | 8 => Some("느림"),
        9 => Some("매우느림"),
        _ => None,
    }
}

/// `reqJob` 비트 → 직업 이름 목록.
///
/// 원본은 직업 아이콘을 그린다(`GearTooltipRender2.DrawJobReq` 1806). Slice 1은 같은 비트 해석을
/// 한 줄 문구로 보여 준다: 0=공용, -1=초보자, 그 외 `1 << (직업-1)`.
#[must_use]
pub fn job_requirement_text(req_job: i32) -> Option<String> {
    if req_job == 0 {
        return Some("공용".to_owned());
    }
    if req_job == -1 {
        return Some("초보자".to_owned());
    }
    const JOBS: [&str; 5] = ["전사", "마법사", "궁수", "도적", "해적"];
    let names: Vec<&str> = JOBS
        .iter()
        .enumerate()
        .filter(|(index, _)| req_job & (1 << index) != 0)
        .map(|(_, name)| *name)
        .collect();
    if names.is_empty() {
        return None;
    }
    Some(names.join(", "))
}

/// 직업 코드 → 이름(원본 `ItemStringHelper.GetJobName` 1133의 **부분 이식**).
///
/// 원본은 300여 개 코드를 나열한다. Slice 2는 클래식 5계열의 대표 코드만 옮기고, 표에 없는
/// 코드는 `None`을 돌려준다(호출자가 숫자를 그대로 보여 준다). 표를 늘릴 때는 원본의 같은
/// 줄에서 값을 복사한다(추측 금지).
#[must_use]
pub const fn job_name(job_code: i32) -> Option<&'static str> {
    match job_code {
        0 => Some("초보자"),
        100 => Some("검사"),
        110 => Some("파이터"),
        111 => Some("크루세이더"),
        112 => Some("히어로"),
        120 => Some("페이지"),
        121 => Some("나이트"),
        122 => Some("팔라딘"),
        130 => Some("스피어맨"),
        131 => Some("드래곤나이트"),
        132 => Some("다크나이트"),
        200 => Some("매지션"),
        210 => Some("위자드(불,독)"),
        211 => Some("메이지(불,독)"),
        212 => Some("아크메이지(불,독)"),
        220 => Some("위자드(얼음,번개)"),
        221 => Some("메이지(얼음,번개)"),
        222 => Some("아크메이지(얼음,번개)"),
        230 => Some("클레릭"),
        231 => Some("프리스트"),
        232 => Some("비숍"),
        300 => Some("아처"),
        310 => Some("헌터"),
        311 => Some("레인저"),
        312 => Some("보우마스터"),
        320 => Some("사수"),
        321 => Some("저격수"),
        322 => Some("신궁"),
        400 => Some("로그"),
        410 => Some("어세신"),
        411 => Some("허밋"),
        412 => Some("나이트로드"),
        420 => Some("시프"),
        421 => Some("시프마스터"),
        422 => Some("섀도어"),
        500 => Some("해적"),
        510 => Some("인파이터"),
        511 => Some("버커니어"),
        512 => Some("바이퍼"),
        520 => Some("건슬링어"),
        521 => Some("발키리"),
        522 => Some("캡틴"),
        _ => None,
    }
}

/// 장비 분류 문구 — 원본 `Gear.GetGearTypeString` + 렌더러의 접두("무기분류"/"장비분류").
#[must_use]
pub fn gear_type_text(gear_type: GearType, cash: bool) -> Option<String> {
    let label = gear_type.label()?;
    // 원본은 (int)type / 10 == 171 인 분류(성장 아이템)를 숨긴다.
    if gear_type.0 / 10 == 171 {
        return None;
    }
    let mut text = if gear_type.is_weapon() {
        format!("무기분류 : {label}")
    } else {
        format!("장비분류 : {label}")
    };
    if !cash && (gear_type.is_left_weapon() || gear_type == GearType::KATARA) {
        text.push_str(" (한손무기)");
    } else if !cash && gear_type.is_double_hand_weapon() {
        text.push_str(" (두손무기)");
    }
    Some(text)
}

#[cfg(test)]
mod tests {
    use super::{
        SignFlag, attack_speed_string, gear_prop_string, gear_type_text, job_requirement_text,
    };
    use crate::chara::gear_prop::GearPropType;
    use crate::chara::gear_type::GearType;

    #[test]
    fn stat_lines_match_upstream_text() {
        assert_eq!(
            gear_prop_string(GearPropType::IncStr, 10, SignFlag::Auto).as_deref(),
            Some("STR : +10")
        );
        assert_eq!(
            gear_prop_string(GearPropType::IncStr, -5, SignFlag::Auto).as_deref(),
            Some("STR : -5")
        );
        assert_eq!(
            gear_prop_string(GearPropType::IncStr, 0, SignFlag::Plus).as_deref(),
            Some("STR : +0")
        );
        assert_eq!(
            gear_prop_string(GearPropType::Tuc, 7, SignFlag::Auto),
            None,
            "tuc는 별도 줄(업그레이드 가능 횟수)로 그린다"
        );
    }

    #[test]
    fn flag_lines_hide_when_zero() {
        assert_eq!(
            gear_prop_string(GearPropType::TradeBlock, 1, SignFlag::Auto).as_deref(),
            Some("교환 불가")
        );
        assert_eq!(
            gear_prop_string(GearPropType::TradeBlock, 0, SignFlag::Auto),
            None
        );
        assert!(
            gear_prop_string(GearPropType::TradeAvailable, 2, SignFlag::Auto)
                .is_some_and(|text| text.contains("플래티넘"))
        );
    }

    #[test]
    fn attack_speed_and_jobs() {
        assert_eq!(attack_speed_string(4), Some("빠름"));
        assert_eq!(attack_speed_string(10), None);
        assert_eq!(job_requirement_text(0).as_deref(), Some("공용"));
        assert_eq!(job_requirement_text(-1).as_deref(), Some("초보자"));
        assert_eq!(job_requirement_text(0b101).as_deref(), Some("전사, 궁수"));
        assert_eq!(job_requirement_text(0b100000), None);
    }

    #[test]
    fn taming3_gear_has_a_category_line() {
        // 원본 `GetGearTypeString`: taming·taming2·taming3·tamingChair = "길들인 몬스터".
        assert_eq!(
            gear_type_text(GearType(199), false).as_deref(),
            Some("장비분류 : 길들인 몬스터")
        );
        assert_eq!(GearType::from_code(1_990_000), GearType(199));
    }

    #[test]
    fn gear_type_prefix_and_hands() {
        assert_eq!(
            gear_type_text(GearType::CAP, false).as_deref(),
            Some("장비분류 : 모자")
        );
        assert_eq!(
            gear_type_text(GearType::OH_SWORD, false).as_deref(),
            Some("무기분류 : 한손검 (한손무기)")
        );
        assert_eq!(
            gear_type_text(GearType::TH_SWORD, false).as_deref(),
            Some("무기분류 : 두손검 (두손무기)")
        );
    }

    #[test]
    fn composite_stat_multiplication_does_not_overflow_i64() {
        let hp25 = gear_prop_string(GearPropType::IncAllStatIncMhp25, i64::MAX, SignFlag::Auto)
            .expect("text");
        assert!(
            hp25.ends_with(&(i128::from(i64::MAX) * 25).to_string()),
            "{hp25}"
        );
        let hp50 = gear_prop_string(
            GearPropType::IncAllStatIncMhp50IncMmp50,
            i64::MIN,
            SignFlag::Auto,
        )
        .expect("text");
        assert!(
            hp50.ends_with(&(i128::from(i64::MIN) * 50).to_string()),
            "{hp50}"
        );
    }
}
