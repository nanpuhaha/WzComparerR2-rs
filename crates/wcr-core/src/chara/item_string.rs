//! 한국어 문구 — 원본 `WzComparerR2.Common/CharaSim/ItemStringHelper.cs`(1,924줄)의 전 표기.
//!
//! 툴팁의 **글자**는 여기서만 만든다. 원본의 `static string` 메서드 26종을 1:1로 옮겼고,
//! 이름·인자·분기 순서를 원본과 같게 두었다(추측 금지 — 표에 없는 값은 `None`).
//!
//! | 원본 | 이 모듈 |
//! |---|---|
//! | `GetGearPropString`·`GetGearPropString22` | [`gear_prop_string`]·[`gear_prop_string22`] |
//! | `GetGearPropDiffString`·`…22` | [`gear_prop_diff_string`]·[`gear_prop_diff_string22`] |
//! | `GetGearGradeString` | [`gear_grade_string`] |
//! | `GetGearTypeString`·`GetSetItemGearTypeString` | [`gear_type_string`]·[`set_item_gear_type_string`] |
//! | `GetAttackSpeedString` | [`attack_speed_string`] |
//! | `GetExtraJobReqString`(3형) | [`extra_job_req_string`]·[`extra_job_req_string_for_spec_job`]·[`extra_job_req_string_list`] |
//! | `GetAstraExtraJobReqString` | [`astra_extra_job_req_string`] |
//! | `GetItemPropString` | [`item_prop_string`] |
//! | `GetItemCoreSpecString` | [`item_core_spec_string`] |
//! | `GetSkillReqAmount` | [`skill_req_amount`] |
//! | `GetJobName`·`GetFifthJobName` | [`job_name`]·[`fifth_job_name`] |
//! | `ToCJKNumberExpr`·`ToThousandsNumberExpr` | [`to_cjk_number_expr`]·[`to_thousands_number_expr`] |
//! | `GetMobSkillName`·`GetMobCategoryName` | [`mob_skill_name`]·[`mob_category_name`] |
//! | `GetItemCategoryName` | [`item_category_name`] |
//!
//! 원본에 없는 것 하나: [`job_requirement_text`]는 `GearTooltipRender2.DrawJobReq`(1806)의 `reqJob`
//! 비트 해석을 문구로 옮긴 것이다(직업 아이콘을 그리지 않는 카드용).
//!
//! `chara::text`는 이 모듈의 재수출이다(Slice 1에서 쓰던 경로를 그대로 두기 위해).

use crate::chara::equip::AstraSubWeaponInfo;
use crate::chara::gear::GearGrade;
use crate::chara::gear_prop::GearPropType;
use crate::chara::gear_type::GearType;
use crate::chara::item::ItemType;
use crate::chara::item_prop::{ItemCoreSpecType, ItemPropType};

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

/// 22주년 스타일 두 칸 문구 — 원본 `GetGearPropString22`(167).
///
/// 원본은 길이 2의 `string[]`을 돌려주고 쓰지 않는 칸은 `null`로 둔다.
#[must_use]
pub fn gear_prop_string22(
    prop: GearPropType,
    value: i64,
    sign_flag: SignFlag,
) -> [Option<String>; 2] {
    let sign = sign_flag.sign(value);
    let mut res: [Option<String>; 2] = [None, None];
    let (label, value_text) = match prop {
        GearPropType::IncStr => ("STR", format!("{sign}{value}")),
        GearPropType::IncStRr => ("STR", format!("{sign}{value}%")),
        GearPropType::IncDex => ("DEX", format!("{sign}{value}")),
        GearPropType::IncDeXr => ("DEX", format!("{sign}{value}%")),
        GearPropType::IncInt => ("INT", format!("{sign}{value}")),
        GearPropType::IncInTr => ("INT", format!("{sign}{value}%")),
        GearPropType::IncLuk => ("LUK", format!("{sign}{value}")),
        GearPropType::IncLuKr => ("LUK", format!("{sign}{value}%")),
        GearPropType::IncAllStat => ("올스탯", format!("{sign}{value}")),
        GearPropType::StatR => ("올스탯", format!("{sign}{value}%")),
        GearPropType::IncMhp => ("최대 HP", format!("{sign}{value}")),
        GearPropType::IncMhPr => ("최대 HP", format!("{sign}{value}%")),
        GearPropType::IncMmp => ("최대 MP", format!("{sign}{value}")),
        GearPropType::IncMmPr => ("최대 MP", format!("{sign}{value}%")),
        GearPropType::IncMdf => ("최대 DF", format!("{sign}{value}")),
        GearPropType::IncPad | GearPropType::IncWat => ("공격력", format!("{sign}{value}")),
        GearPropType::IncPaDr => ("공격력", format!("{sign}{value}%")),
        GearPropType::IncMad => ("마력", format!("{sign}{value}")),
        GearPropType::IncMaDr => ("마력", format!("{sign}{value}%")),
        GearPropType::IncPdd => ("방어력", format!("{sign}{value}")),
        GearPropType::IncPdDr => ("방어력", format!("{sign}{value}%")),
        GearPropType::IncSpeed => ("이동속도", format!("{sign}{value}")),
        GearPropType::IncJump => ("점프력", format!("{sign}{value}")),
        GearPropType::IncCraft => ("손재주", format!("{sign}{value}")),
        GearPropType::DamR | GearPropType::IncDaMr => ("데미지", format!("{sign}{value}%")),
        GearPropType::IncCr | GearPropType::IncCrt => ("크리티컬 확률", format!("{sign}{value}%")),
        GearPropType::IncCDr | GearPropType::IncCrd => {
            ("크리티컬 데미지", format!("{sign}{value}%"))
        }
        GearPropType::IncExPr => ("추가 경험치", format!("{sign}{value}%")),
        GearPropType::IncBdr | GearPropType::BdR => ("보스 몬스터 데미지", format!("+{value}%")),
        GearPropType::IncImdr | GearPropType::ImdR => ("몬스터 방어율 무시", format!("+{value}%")),
        GearPropType::NbdR => ("일반 몬스터 데미지", format!("+{value}%")),
        GearPropType::IncArc => ("ARC", format!("{sign}{value}")),
        GearPropType::IncAut => ("AUT", format!("{sign}{value}")),
        GearPropType::IncChuc => ("스타포스", format!("{sign}{value}")),
        // 한 칸짜리(원본은 res[0]만 채운다).
        GearPropType::Knockback => {
            res[0] = Some(format!("직접 타격시 {value}%의 확률로 넉백"));
            return res;
        }
        GearPropType::IncPqexPr => {
            res[0] = Some(format!("파티퀘스트 경험치 {value}% 추가"));
            return res;
        }
        GearPropType::TradeBlock => {
            res[0] = non_zero(value, "#$r교환 불가#");
            return res;
        }
        GearPropType::AccountSharable => {
            res[0] = non_zero(value, "#$r월드 내 나의 캐릭터 간 이동만 가능#");
            return res;
        }
        GearPropType::SharableOnce => {
            res[0] = non_zero(
                value,
                "#$r월드 내 나의 캐릭터 간 1회 이동 가능 (이동 후 교환불가)#",
            );
            return res;
        }
        GearPropType::Only => {
            res[0] = non_zero(value, "#$r중복 소지 불가#");
            return res;
        }
        GearPropType::OnlyEquip => {
            res[0] = non_zero(value, "#$r중복 장착 불가#");
            return res;
        }
        GearPropType::EquipTradeBlock => {
            res[0] = non_zero(value, "#$r장착 시 교환 불가#");
            return res;
        }
        GearPropType::NotExtend => {
            res[0] = non_zero(value, " (연장 불가)");
            return res;
        }
        GearPropType::AccountSharableAfterExchange => {
            res[0] = non_zero(
                value,
                "#$r1회 교환 가능 (거래 후 월드 내 나의 캐릭터 간 이동만 가능)#",
            );
            return res;
        }
        GearPropType::TimeLimited => {
            res[0] = non_zero(value, "유효 기간");
            return res;
        }
        GearPropType::AbilityTimeLimited => {
            res[0] = non_zero(value, "능력치 유효 기간");
            return res;
        }
        GearPropType::NoLookChange => {
            res[0] = non_zero(value, "#$r훈장 신비의 모루 사용 불가#");
            return res;
        }
        GearPropType::ReissueBan => {
            res[0] = non_zero(value, "#$r재발급 불가#");
            return res;
        }
        GearPropType::NoPrism => {
            res[0] = non_zero(value, "#$r염색하기 불가#");
            return res;
        }
        GearPropType::Mintable => {
            res[0] = non_zero(value, "#$r민팅 가능#");
            return res;
        }
        GearPropType::TradeAvailable => {
            res[0] = match value {
                1 => Some(
                    "#$g카르마의 가위 또는 실버 카르마의 가위 사용 시 1회 교환 가능#".to_owned(),
                ),
                2 => Some("#$g플래티넘 카르마의 가위 사용 시 1회 교환 가능#".to_owned()),
                _ => None,
            };
            return res;
        }
        GearPropType::AccountShareTag => {
            res[0] = match value {
                1 => Some(
                    "#$g쉐어 네임 텍을 사용하면 월드 내 나의 캐릭터 간 1회 이동할 수 있습니다.#"
                        .to_owned(),
                ),
                _ => None,
            };
            return res;
        }
        GearPropType::SuperiorEqp => {
            res[0] = non_zero(
                value,
                "아이템 강화 성공시 더욱 높은 효과를 받을 수 있습니다.",
            );
            return res;
        }
        GearPropType::IncAllStatIncMhp25 => {
            res[0] = Some(format!(
                "올스탯  {sign}{value}, 최대 HP  {sign}{}",
                i128::from(value) * 25
            ));
            return res;
        }
        GearPropType::IncAllStatIncMhp50IncMmp50 => {
            res[0] = Some(format!(
                "올스탯  {sign}{value}, 최대 HP / 최대 MP  {sign}{}",
                i128::from(value) * 50
            ));
            return res;
        }
        GearPropType::IncMhpIncMmp => {
            res[0] = Some(format!("최대 HP / 최대 MP  {sign}{value}"));
            return res;
        }
        GearPropType::IncMhPrIncMmPr => {
            res[0] = Some(format!("최대 HP / 최대 MP  {sign}{value}%"));
            return res;
        }
        GearPropType::IncPadIncMad | GearPropType::IncAd => {
            res[0] = Some(format!("공격력 / 마력  {sign} {value}"));
            return res;
        }
        GearPropType::IncPddIncMdd => {
            res[0] = Some(format!("방어력  {sign}{value}"));
            return res;
        }
        GearPropType::Etuc => {
            res[0] = Some(format!("#$d익셉셔널 : 없음 (최대 {value}회)#"));
            return res;
        }
        GearPropType::CuttableCount => {
            res[0] = Some(format!(" #$r(가위 사용 잔여 횟수：{value} / {value})#"));
            return res;
        }
        _ => return res,
    };
    res[0] = Some(label.to_owned());
    res[1] = Some(value_text);
    res
}

/// 차이 문구 — 원본 `GetGearPropDiffString`(386).
///
/// 기준값보다 크면 `#$y…# (기준 +차이)` 꼴로 강조한다.
#[must_use]
pub fn gear_prop_diff_string(
    prop: GearPropType,
    value: i64,
    standard_value: i64,
) -> Option<String> {
    let prop_str = gear_prop_string(prop, value, SignFlag::Auto)?;
    if value > standard_value {
        // `value - standard_value`는 `(i64::MAX, i64::MIN)`에서 넘친다 — 라이브러리는 패닉하지 않는다.
        let delta = value.saturating_sub(standard_value);
        let suffix = match prop {
            GearPropType::IncStr
            | GearPropType::IncDex
            | GearPropType::IncInt
            | GearPropType::IncLuk
            | GearPropType::IncMhp
            | GearPropType::IncMmp
            | GearPropType::IncMdf
            | GearPropType::IncArc
            | GearPropType::IncAut
            | GearPropType::IncPad
            | GearPropType::IncMad
            | GearPropType::IncPdd
            | GearPropType::IncMdd
            | GearPropType::IncSpeed
            | GearPropType::IncJump => Some(format!("({standard_value} #$e+{delta}#)")),
            GearPropType::BdR
            | GearPropType::IncBdr
            | GearPropType::ImdR
            | GearPropType::IncImdr
            | GearPropType::DamR
            | GearPropType::IncDaMr
            | GearPropType::IncExPr
            | GearPropType::StatR => Some(format!("({standard_value}% #$y+{delta}%#)")),
            _ => None,
        };
        return Some(match suffix {
            Some(suffix) => format!("#$y{prop_str}# {suffix}"),
            None => prop_str,
        });
    }
    Some(prop_str)
}

/// 두 칸 차이 문구 — 원본 `GetGearPropDiffString22`(435). 셋째 칸이 차이 접미다.
#[must_use]
pub fn gear_prop_diff_string22(
    prop: GearPropType,
    value: i64,
    standard_value: i64,
) -> [Option<String>; 3] {
    let prop_str = gear_prop_string22(prop, value, SignFlag::Auto);
    let mut res = [prop_str[0].clone(), prop_str[1].clone(), None];
    if value > standard_value {
        // `value - standard_value`는 `(i64::MAX, i64::MIN)`에서 넘친다 — 라이브러리는 패닉하지 않는다.
        let delta = value.saturating_sub(standard_value);
        res[2] = match prop {
            GearPropType::IncStr
            | GearPropType::IncDex
            | GearPropType::IncInt
            | GearPropType::IncLuk
            | GearPropType::IncMhp
            | GearPropType::IncMmp
            | GearPropType::IncMdf
            | GearPropType::IncArc
            | GearPropType::IncAut
            | GearPropType::IncPad
            | GearPropType::IncMad
            | GearPropType::IncPdd
            | GearPropType::IncMdd
            | GearPropType::IncSpeed
            | GearPropType::IncJump => Some(format!("({standard_value} #$e+{delta}#)")),
            GearPropType::BdR
            | GearPropType::IncBdr
            | GearPropType::ImdR
            | GearPropType::IncImdr
            | GearPropType::DamR
            | GearPropType::IncDaMr
            | GearPropType::StatR
            | GearPropType::IncExPr => Some(format!("({standard_value}% #$e+{delta}%#)")),
            _ => None,
        };
    }
    res
}

/// 등급 문구 — 원본 `GetGearGradeString`(542).
#[must_use]
pub fn gear_grade_string(grade: GearGrade) -> Option<&'static str> {
    grade.label()
}

/// 장비 분류 문구 — 원본 `GetGearTypeString`(561).
#[must_use]
pub fn gear_type_string(gear_type: GearType) -> Option<&'static str> {
    gear_type.label()
}

/// 세트 부위 분류 문구 — 원본 `GetSetItemGearTypeString`(743).
#[must_use]
pub fn set_item_gear_type_string(gear_type: GearType) -> Option<&'static str> {
    gear_type_string(gear_type)
}

/// 공격속도 문구 — 원본 `GetAttackSpeedString`(749).
///
/// 표에 없는 값은 원본처럼 숫자를 그대로 쓴다.
#[must_use]
pub fn attack_speed_string(speed: i32) -> String {
    match speed {
        2 | 3 => "매우빠름".to_owned(),
        4 | 5 => "빠름".to_owned(),
        6 => "보통".to_owned(),
        7 | 8 => "느림".to_owned(),
        9 => "매우느림".to_owned(),
        other => other.to_string(),
    }
}

/// 무기별 추가 직업 요구 문구 — 원본 `GetExtraJobReqString(GearType, …)`(781).
///
/// `shield`·`cygnusGem`은 `reqSpecJob`이 없을 때 아스트라 보조무기 표를 먼저 본다(원본과 같은 순서).
#[must_use]
pub fn extra_job_req_string(
    gear_type: GearType,
    has_req_spec_jobs: bool,
    astra: &[AstraSubWeaponInfo],
    id: i32,
) -> Option<String> {
    let astra_text = || {
        if has_req_spec_jobs {
            return None;
        }
        astra_extra_job_req_string(astra, id)
    };
    match gear_type {
        GearType::HERO_MEDAL => Some("히어로 직업군 착용 가능".to_owned()),
        GearType::ROSARIO => Some("팔라딘 직업군 착용 가능".to_owned()),
        GearType::CHAIN => Some("다크나이트 직업군 착용 가능".to_owned()),
        GearType::BOOK1 => Some("불,독 계열 마법사 착용 가능".to_owned()),
        GearType::BOOK2 => Some("얼음,번개 계열 마법사 착용 가능".to_owned()),
        GearType::BOOK3 => Some("비숍 계열 마법사 착용 가능".to_owned()),
        GearType::BOW_MASTER_FEATHER => Some("보우마스터 직업군 착용 가능".to_owned()),
        GearType::CROSS_BOW_THIMBLE => Some("신궁 직업군 착용 가능".to_owned()),
        GearType::SHADOWER_SHEATH => Some("섀도어 직업군 착용 가능".to_owned()),
        GearType::NIGHT_LORD_POUTCH => Some("나이트로드 직업군 착용 가능".to_owned()),
        GearType::KATARA => Some("듀얼블레이드 직업군 착용 가능".to_owned()),
        GearType::VIPER_WRISTBAND => Some("바이퍼 직업군 착용 가능".to_owned()),
        GearType::CAPTAIN_SIGHT => Some("캡틴 직업군 착용 가능".to_owned()),
        GearType::CONNON_GUN_POWDER | GearType::CONNON_GUN_POWDER2 => {
            Some("캐논 슈터 직업군 착용 가능".to_owned())
        }
        GearType::BOX | GearType::BOXING_CLAW => Some("용의 전인 착용 가능".to_owned()),
        GearType::RELIC => Some("패스파인더 직업군 착용 가능".to_owned()),
        GearType::SHIELD => astra_text(),
        GearType::CYGNUS_GEM => astra_text().or(Some("시그너스 기사단 착용 가능".to_owned())),
        GearType::ARAN_PENDULUM => extra_job_req_string_for_spec_job(21),
        GearType::DRAGON_MASK
        | GearType::DRAGON_PENDANT
        | GearType::DRAGON_WINGS
        | GearType::DRAGON_TAIL
        | GearType::EVAN_PAPER => extra_job_req_string_for_spec_job(22),
        GearType::MAGIC_ARROW => extra_job_req_string_for_spec_job(23),
        GearType::CARD => extra_job_req_string_for_spec_job(24),
        GearType::FOX_PEARL => extra_job_req_string_for_spec_job(25),
        GearType::ORB | GearType::SHINING_ROD => extra_job_req_string_for_spec_job(27),
        GearType::DEMON_SHIELD => extra_job_req_string_for_spec_job(31),
        GearType::DESPERADO => Some("데몬 어벤져 착용 가능".to_owned()),
        GearType::BATTLEMAGE_BALL => Some("배틀메이지 착용 가능".to_owned()),
        GearType::WILD_HUNTER_ARROW_HEAD => Some("와일드헌터 착용 가능".to_owned()),
        GearType::MACHINE_ENGINE
        | GearType::MACHINE_ARMS
        | GearType::MACHINE_LEGS
        | GearType::MACHINE_BODY
        | GearType::MACHINE_TRANSISTORS
        | GearType::MAILIN => Some("메카닉 착용 가능".to_owned()),
        GearType::CONTROLLER | GearType::POWER_SOURCE | GearType::ENERGY_SWORD => {
            extra_job_req_string_for_spec_job(36)
        }
        GearType::GAUNTLET_BUSTER | GearType::EXPLOSIVE_PILL => {
            extra_job_req_string_for_spec_job(37)
        }
        GearType::KATANA | GearType::KODACHI | GearType::KODACHI2 => {
            Some("하야토 착용 가능".to_owned())
        }
        GearType::ONMYOU_SEN | GearType::KANNA_REIFU | GearType::FAN => {
            Some("칸나 착용 가능".to_owned())
        }
        GearType::SOUL_SHIELD => Some("미하일 착용 가능".to_owned()),
        GearType::NOVA_MARROW => extra_job_req_string_for_spec_job(61),
        GearType::WEAPON_BELT | GearType::BREATH_SHOOTER => extra_job_req_string_for_spec_job(63),
        GearType::CHAIN2 | GearType::TRANSMITTER => extra_job_req_string_for_spec_job(64),
        GearType::SOUL_BANGLE | GearType::SOUL_SHOOTER => extra_job_req_string_for_spec_job(65),
        GearType::SWORD_ZB | GearType::SWORD_ZL | GearType::HOUR_GLASS => {
            extra_job_req_string_for_spec_job(101)
        }
        GearType::WHISTLE | GearType::WHISTLE2 | GearType::MEMORIAL_STAFF => {
            extra_job_req_string_for_spec_job(172)
        }
        GearType::MAGIC_STICK => extra_job_req_string_for_spec_job(112),
        GearType::ESP_LIMITER | GearType::CHESS => extra_job_req_string_for_spec_job(142),
        GearType::MAGIC_GAUNTLET | GearType::MAGIC_WING => extra_job_req_string_for_spec_job(152),
        GearType::PATH_OF_ABYSS => extra_job_req_string_for_spec_job(155),
        GearType::HAND_FAN | GearType::FAN_TASSEL => extra_job_req_string_for_spec_job(164),
        GearType::TUNER | GearType::BRACELET => extra_job_req_string_for_spec_job(151),
        GearType::BOXING_CANNON | GearType::BOXING_SKY => extra_job_req_string_for_spec_job(175),
        GearType::ORNAMENT => extra_job_req_string_for_spec_job(162),
        GearType::CHAKRAM | GearType::HEX_SEEKER => extra_job_req_string_for_spec_job(154),
        GearType::LONG_SWORD | GearType::SACRED_JEWEL => extra_job_req_string_for_spec_job(161),
        GearType::GRAM | GearType::KEIR => extra_job_req_string_for_spec_job(181),
        GearType::CELESTIAL_LIGHT | GearType::COMPASS => extra_job_req_string_for_spec_job(182),
        GearType::CARTA | GearType::MAGIC_QUILL => extra_job_req_string_for_spec_job(192),
        _ => None,
    }
}

/// `reqSpecJob` 값 → 문구 — 원본 `GetExtraJobReqString(int specJob)`(922).
#[must_use]
pub fn extra_job_req_string_for_spec_job(spec_job: i32) -> Option<String> {
    let text = match spec_job {
        21 => "아란 착용 가능",
        22 => "에반 착용 가능",
        23 => "메르세데스 착용가능",
        24 => "팬텀 착용 가능",
        25 => "은월 착용 가능",
        27 => "루미너스 착용 가능",
        31 => "데몬 직업군 착용 가능",
        36 => "제논 착용 가능",
        37 => "블래스터 착용 가능",
        41 => "하야토 착용 가능",
        42 => "칸나 착용 가능",
        51 => "미하일 착용 가능",
        61 => "카이저 착용 가능",
        63 => "카인 착용 가능",
        64 => "카데나 착용 가능",
        65 => "엔젤릭버스터 착용 가능",
        101 => "제로 착용 가능",
        112 => "비스트테이머 착용 가능",
        142 => "키네시스 착용 가능",
        151 => "아델 착용 가능",
        152 => "일리움 착용 가능",
        154 => "칼리 착용 가능",
        155 => "아크 착용 가능",
        161 => "렌 착용 가능",
        162 => "라라 착용 가능",
        164 => "호영 착용 가능",
        172 => "린 착용 가능",
        175 => "묵현 착용 가능",
        181 => "에릴 라이트 착용 가능",
        182 => "시아 아스텔 착용 가능",
        192 => "레테 착용 가능",
        _ => return None,
    };
    Some(text.to_owned())
}

/// 직업 목록 문구 — 원본 `GetExtraJobReqString(IEnumerable<int>, bool)`(961).
#[must_use]
pub fn extra_job_req_string_list(spec_jobs: &[i32], is_msn_mode: bool) -> Option<Vec<String>> {
    let mut names: Vec<String> = Vec::new();
    if is_msn_mode {
        let joined = spec_jobs
            .iter()
            .map(|job| job.to_string())
            .collect::<Vec<_>>()
            .join(",");
        if joined == "11,12,13,14,15,51" {
            names.push("시그너스 기사단 직업군".to_owned());
        } else {
            let mut class_branch = 0_i64;
            let mut count = 0_i64;
            for job in spec_jobs {
                class_branch += i64::from(*job) / 10;
                count += 1;
            }
            // 원본은 빈 목록에서 0으로 나눠 예외가 난다. 여기서는 이름 없음으로 답한다.
            if count == 0 {
                return None;
            }
            class_branch /= count;
            match class_branch {
                0 => names.push("모험가 직업군".to_owned()),
                1 => names.push("시그너스 기사단 직업군".to_owned()),
                2 => names.push("영웅 직업군".to_owned()),
                3 => names.push("레지스탕스 직업군".to_owned()),
                4 => names.push("새벽의 진 직업군".to_owned()),
                6 => names.push("노바 직업군".to_owned()),
                15 => names.push("레프 직업군".to_owned()),
                16 => names.push("아니마 직업군".to_owned()),
                17 => names.push("강호 직업군".to_owned()),
                18 => names.push("샤인 직업군".to_owned()),
                19 => names.push("마족 직업군".to_owned()),
                _ => {}
            }
        }
    } else {
        for spec_job in spec_jobs {
            match spec_job {
                1 => {
                    names.push("히어로".to_owned());
                    names.push("팔라딘".to_owned());
                }
                2 => {
                    names.push("아크메이지(썬,콜)".to_owned());
                    names.push("아크메이지(불,독)".to_owned());
                    names.push("비숍".to_owned());
                }
                4 => names.push("섀도어".to_owned()),
                11 => names.push("소울마스터".to_owned()),
                12 => names.push("플레임위자드".to_owned()),
                22 => names.push("에반".to_owned()),
                32 => names.push("배틀메이지".to_owned()),
                172 => names.push("린".to_owned()),
                other => names.push(other.to_string()),
            }
        }
    }
    (!names.is_empty()).then_some(names)
}

/// 아스트라 보조무기 직업 요구 — 원본 `GetAstraExtraJobReqString`(1046).
///
/// 원본은 직업 이름 끝의 `(6차)` 꼴을 정규식으로 지운다.
#[must_use]
pub fn astra_extra_job_req_string(astra: &[AstraSubWeaponInfo], id: i32) -> Option<String> {
    let info = astra.iter().find(|info| info.id == id)?;
    let name = job_name(info.job)?;
    Some(format!("{} 착용 가능", strip_round_ordinal(name)))
}

/// 직업 이름 끝의 `(1차)`~`(9차)`·`(99차)`를 지운다(원본 `\s*\(\d{1,2}차\)$`).
#[must_use]
pub fn strip_round_ordinal(name: &str) -> &str {
    let trimmed = name.trim_end();
    let Some(close) = trimmed.strip_suffix(')') else {
        return trimmed;
    };
    let Some(open) = close.rfind('(') else {
        return trimmed;
    };
    let body = &close[open + 1..];
    let Some(number) = body.strip_suffix('차') else {
        return trimmed;
    };
    if number.is_empty() || number.len() > 2 || !number.bytes().all(|b| b.is_ascii_digit()) {
        return trimmed;
    }
    trimmed[..open].trim_end()
}

/// 아이템 속성 문구 — 원본 `GetItemPropString`(1063).
#[must_use]
pub fn item_prop_string(prop: ItemPropType, value: i64) -> Option<String> {
    match prop {
        ItemPropType::TradeBlock => {
            gear_prop_string(GearPropType::TradeBlock, value, SignFlag::Auto)
        }
        ItemPropType::UseTradeBlock => non_zero(value, "사용시 교환 불가"),
        ItemPropType::TradeAvailable => {
            gear_prop_string(GearPropType::TradeAvailable, value, SignFlag::Auto)
        }
        ItemPropType::Only => gear_prop_string(GearPropType::Only, value, SignFlag::Auto),
        ItemPropType::AccountSharable => {
            gear_prop_string(GearPropType::AccountSharable, value, SignFlag::Auto)
        }
        ItemPropType::SharableOnce => {
            gear_prop_string(GearPropType::SharableOnce, value, SignFlag::Auto)
        }
        ItemPropType::ExchangeableOnce => {
            non_zero(value, "1회 교환가능 (사용 또는 거래 후 교환불가)")
        }
        ItemPropType::AccountSharableAfterExchange => gear_prop_string(
            GearPropType::AccountSharableAfterExchange,
            value,
            SignFlag::Auto,
        ),
        ItemPropType::Quest => non_zero(value, "퀘스트 아이템"),
        ItemPropType::Pquest => non_zero(value, "파티 퀘스트 아이템"),
        ItemPropType::MultiPet => Some(if value == 0 {
            "일반펫 (다른 일반펫과 중복 사용불가)".to_owned()
        } else {
            "멀티펫 (다른 펫과 최대 3개 중복 사용가능)".to_owned()
        }),
        ItemPropType::Permanent => non_zero(value, "마법의 시간이 끝나지 않는 미라클 펫입니다."),
        ItemPropType::Mintable => gear_prop_string(GearPropType::Mintable, value, SignFlag::Auto),
        _ => None,
    }
}

/// 몬스터 라이프 코어 spec 문구 — 원본 `GetItemCoreSpecString`(1100).
///
/// `desc`의 받침 유무로 `으로`/`로`를 고르고, 바꿀 대상 문구 앞에 붙인다.
#[must_use]
pub fn item_core_spec_string(
    core_spec: ItemCoreSpecType,
    value: i32,
    desc: Option<&str>,
) -> Option<String> {
    let has_coda = desc
        .and_then(|desc| desc.chars().last())
        .is_some_and(|last| ('가'..='힣').contains(&last) && (last as i32 - '가' as i32) % 28 != 0);
    let particle = if has_coda { "으" } else { "" };
    let text = match core_spec {
        ItemCoreSpecType::CtrlMobLv => {
            if value == 0 {
                return None;
            }
            format!("몬스터 레벨 {value} 증가")
        }
        ItemCoreSpecType::CtrlMobHpRate => {
            if value == 0 {
                return None;
            }
            format!("몬스터 HP {value}% 증가")
        }
        ItemCoreSpecType::CtrlMobRate => {
            if value == 0 {
                return None;
            }
            format!("몬스터 개체 수 {value}% 증가")
        }
        ItemCoreSpecType::CtrlMobRateSpecial => {
            if value == 0 {
                return None;
            }
            format!("몬스터 개체 수 {value}% 추가 증가")
        }
        ItemCoreSpecType::CtrlChangeMob => format!("{}{particle}로 몬스터 이미지 변경", desc?),
        ItemCoreSpecType::CtrlChangeBgm => format!("{}{particle}로 배경 음악 변경", desc?),
        ItemCoreSpecType::CtrlChangeBackGrnd => format!("{}{particle}로 배경 이미지 변경", desc?),
        ItemCoreSpecType::CtrlPartyExp => {
            if value == 0 {
                return None;
            }
            format!("파티 경험치 {value}% 증가")
        }
        ItemCoreSpecType::CtrlPartyExpSpecial => {
            if value == 0 {
                return None;
            }
            format!("파티 경험치 {value}% 추가 증가")
        }
        ItemCoreSpecType::CtrlAddMob => {
            if value == 0 {
                return None;
            }
            format!("{}, 링크{value} 지역에 추가", desc?)
        }
        ItemCoreSpecType::CtrlDropRate => {
            if value == 0 {
                return None;
            }
            format!("드롭률 {value}% 증가")
        }
        ItemCoreSpecType::CtrlDropRateSpecial => {
            if value == 0 {
                return None;
            }
            format!("드롭률 {value}% 추가 증가")
        }
        ItemCoreSpecType::CtrlDropRateHerb => {
            if value == 0 {
                return None;
            }
            format!("약초 드롭률 {value}% 증가")
        }
        ItemCoreSpecType::CtrlDropRateMineral => {
            if value == 0 {
                return None;
            }
            format!("광물 드롭률 {value}% 증가")
        }
        ItemCoreSpecType::CtrlDropRareEquip => {
            if value == 0 {
                return None;
            }
            "장비 아이템이 미확인 상태로 드롭".to_owned()
        }
        ItemCoreSpecType::CtrlReward | ItemCoreSpecType::CtrlAddMission => desc?.to_owned(),
    };
    Some(text)
}

/// 스킬 요구량 문구 — 원본 `GetSkillReqAmount`(1133).
#[must_use]
pub fn skill_req_amount(skill_id: i32, req_amount: i32) -> String {
    let prefix = match skill_id / 10_000 {
        11_200 => "巨熊",
        11_210 => "雪豹",
        11_211 => "猛禽",
        11_212 => "猫咪",
        _ => "？？",
    };
    format!("[需要{prefix}技能点: {req_amount}]")
}

/// 직업 코드 → 이름 — 원본 `GetJobName`(1150).
#[must_use]
pub const fn job_name(job_code: i32) -> Option<&'static str> {
    Some(match job_code {
        0 => "초보자",
        100 => "검사",
        110 => "파이터",
        111 => "크루세이더",
        112 => "히어로",
        114 => "히어로(6차)",
        120 => "페이지",
        121 => "나이트",
        122 => "팔라딘",
        124 => "팔라딘(6차)",
        130 => "스피어맨",
        131 => "드래곤나이트",
        132 => "다크나이트",
        134 => "다크나이트(6차)",
        200 => "매지션",
        210 => "위자드(불,독)",
        211 => "메이지(불,독)",
        212 => "아크메이지(불,독)",
        214 => "아크메이지(불,독)(6차)",
        220 => "위자드(썬,콜)",
        221 => "메이지(썬,콜)",
        222 => "아크메이지(썬,콜)",
        224 => "아크메이지(썬,콜)(6차)",
        230 => "클레릭",
        231 => "프리스트",
        232 => "비숍",
        234 => "비숍(6차)",
        300 | 301 => "아처",
        310 => "헌터",
        311 => "레인저",
        312 => "보우마스터",
        314 => "보우마스터(6차)",
        320 => "사수",
        321 => "저격수",
        322 => "신궁",
        324 => "신궁(6차)",
        330 => "에인션트 아처",
        331 => "체이서",
        332 => "패스파인더",
        334 => "패스파인더(6차)",
        400 => "로그",
        410 => "어쌔신",
        411 => "허밋",
        412 => "나이트로드",
        414 => "나이트로드(6차)",
        420 => "시프",
        421 => "시프마스터",
        422 => "섀도어",
        424 => "섀도어(6차)",
        430 => "세미듀어러",
        431 => "듀어러",
        432 => "듀얼마스터",
        433 => "슬래셔",
        434 => "듀얼블레이더",
        436 => "듀얼블레이더(6차)",
        500 | 501 => "해적",
        510 => "인파이터",
        511 => "버커니어",
        512 => "바이퍼",
        514 => "바이퍼(6차)",
        520 => "건슬링거",
        521 => "발키리",
        522 => "캡틴",
        524 => "캡틴(6차)",
        530 => "캐논슈터",
        531 => "캐논블래스터",
        532 => "캐논마스터",
        534 => "캐논마스터(6차)",
        800 | 900 => "운영자",
        1000 => "노블레스",
        1100 => "소울마스터(1차)",
        1110 => "소울마스터(2차)",
        1111 => "소울마스터(3차)",
        1112 => "소울마스터(4차)",
        1114 => "소울마스터(6차)",
        1200 => "플레임위자드(1차)",
        1210 => "플레임위자드(2차)",
        1211 => "플레임위자드(3차)",
        1212 => "플레임위자드(4차)",
        1214 => "플레임위자드(6차)",
        1300 => "윈드브레이커(1차)",
        1310 => "윈드브레이커(2차)",
        1311 => "윈드브레이커(3차)",
        1312 => "윈드브레이커(4차)",
        1314 => "윈드브레이커(6차)",
        1400 => "나이트워커(1차)",
        1410 => "나이트워커(2차)",
        1411 => "나이트워커(3차)",
        1412 => "나이트워커(4차)",
        1414 => "나이트워커(6차)",
        1500 => "스트라이커(1차)",
        1510 => "스트라이커(2차)",
        1511 => "스트라이커(3차)",
        1512 => "스트라이커(4차)",
        1514 => "스트라이커(6차)",
        2000 => "레전드",
        2001 => "에반",
        2002 => "메르세데스",
        2003 => "팬텀",
        2004 => "루미너스",
        2005 => "은월",
        2100 => "아란(1차)",
        2110 => "아란(2차)",
        2111 => "아란(3차)",
        2112 => "아란(4차)",
        2114 => "아란(6차)",
        2200 | 2210 => "에반(1차)",
        2211..=2213 => "에반(2차)",
        2214..=2216 => "에반(3차)",
        2217 | 2218 => "에반(4차)",
        2220 => "에반(6차)",
        2300 => "메르세데스(1차)",
        2310 => "메르세데스(2차)",
        2311 => "메르세데스(3차)",
        2312 => "메르세데스(4차)",
        2314 => "메르세데스(6차)",
        2400 => "팬텀(1차)",
        2410 => "팬텀(2차)",
        2411 => "팬텀(3차)",
        2412 => "팬텀(4차)",
        2414 => "팬텀(6차)",
        2500 => "은월(1차)",
        2510 => "은월(2차)",
        2511 => "은월(3차)",
        2512 => "은월(4차)",
        2514 => "은월(6차)",
        2700 => "루미너스(1차)",
        2710 => "루미너스(2차)",
        2711 => "루미너스(3차)",
        2712 => "루미너스(4차)",
        2714 => "루미너스(6차)",
        3000 => "시티즌",
        3001 => "데몬",
        3100 => "데몬 슬레이어(1차)",
        3110 => "데몬 슬레이어(2차)",
        3111 => "데몬 슬레이어(3차)",
        3112 => "데몬 슬레이어(4차)",
        3114 => "데몬 슬레이어(6차)",
        3101 => "데몬 어벤져(1차)",
        3120 => "데몬 어벤져(2차)",
        3121 => "데몬 어벤져(3차)",
        3122 => "데몬 어벤져(4차)",
        3124 => "데몬 어벤져(6차)",
        3200 => "배틀메이지(1차)",
        3210 => "배틀메이지(2차)",
        3211 => "배틀메이지(3차)",
        3212 => "배틀메이지(4차)",
        3214 => "배틀메이지(6차)",
        3300 => "와일드헌터(1차)",
        3310 => "와일드헌터(2차)",
        3311 => "와일드헌터(3차)",
        3312 => "와일드헌터(4차)",
        3314 => "와일드헌터(6차)",
        3500 => "메카닉(1차)",
        3510 => "메카닉(2차)",
        3511 => "메카닉(3차)",
        3512 => "메카닉(4차)",
        3514 => "메카닉(6차)",
        3002 => "제논",
        3600 => "제논(1차)",
        3610 => "제논(2차)",
        3611 => "제논(3차)",
        3612 => "제논(4차)",
        3614 => "제논(6차)",
        3700 => "블래스터",
        3710 => "블래스터(2차)",
        3711 => "블래스터(3차)",
        3712 => "블래스터(4차)",
        3714 => "블래스터(6차)",
        4001 => "하야토",
        4002 => "칸나",
        4000 | 4003 | 4004 => "새벽의진",
        4100 => "하야토(1차)",
        4110 => "하야토(2차)",
        4111 => "하야토(3차)",
        4112 => "하야토(4차)",
        4114 => "하야토(6차)",
        4200 => "칸나(1차)",
        4210 => "칸나(2차)",
        4211 => "칸나(3차)",
        4212 => "칸나(4차)",
        4214 => "칸나(6차)",
        4300 => "새벽의진_궁수(1차)",
        4310 => "새벽의진_궁수(2차)",
        4311 => "새벽의진_궁수(3차)",
        4312 => "새벽의진_궁수(4차)",
        4314 => "새벽의진_궁수(6차)",
        4400 => "새벽의진_도적(1차)",
        4410 => "새벽의진_도적(2차)",
        4411 => "새벽의진_도적(3차)",
        4412 => "새벽의진_도적(4차)",
        4414 => "새벽의진_도적(6차)",
        4500 => "새벽의진_해적(1차)",
        4510 => "새벽의진_해적(2차)",
        4511 => "새벽의진_해적(3차)",
        4512 => "새벽의진_해적(4차)",
        4514 => "새벽의진_해적(6차)",
        5000 => "미하일",
        5100 => "미하일(1차)",
        5110 => "미하일(2차)",
        5111 => "미하일(3차)",
        5112 => "미하일(4차)",
        5114 => "미하일(6차)",
        6000 => "카이저",
        6001 => "엔젤릭버스터",
        6002 => "카데나",
        6003 => "카인",
        6004 => "노바",
        6100 => "카이저(1차)",
        6110 => "카이저(2차)",
        6111 => "카이저(3차)",
        6112 => "카이저(4차)",
        6114 => "카이저(6차)",
        6200 => "노바_마법사(1차)",
        6210 => "노바_마법사(2차)",
        6211 => "노바_마법사(3차)",
        6212 => "노바_마법사(4차)",
        6214 => "노바_마법사(6차)",
        6300 => "카인(1차)",
        6310 => "카인(2차)",
        6311 => "카인(3차)",
        6312 => "카인(4차)",
        6314 => "카인(6차)",
        6400 => "카데나(1차)",
        6410 => "카데나(2차)",
        6411 => "카데나(3차)",
        6412 => "카데나(4차)",
        6414 => "카데나(6차)",
        6500 => "엔젤릭버스터(1차)",
        6510 => "엔젤릭버스터(2차)",
        6511 => "엔젤릭버스터(3차)",
        6512 => "엔젤릭버스터(4차)",
        6514 => "엔젤릭버스터(6차)",
        7000 => "어빌리티",
        7100 => "유니온",
        7200 => "몬스터라이프",
        9100 => "길드",
        9200..=9204 => "전문기술",
        10000 => "제로",
        10100 => "제로(1차)",
        10110 => "제로(2차)",
        10111 => "제로(3차)",
        10112 => "제로(4차)",
        10114 => "제로(6차)",
        11000 => "비스트테이머",
        11200 => "비스트테이머(1차)",
        11210 => "비스트테이머(2차)",
        11211 => "비스트테이머(3차)",
        11212 => "비스트테이머(4차)",
        12005 | 12100 => "카마도 탄지로",
        12006 | 12200 => "사이타마",
        13000 | 13100 => "핑크빈",
        13001 | 13500 => "예티",
        14000 => "키네시스",
        14200 => "키네시스(1차)",
        14210 => "키네시스(2차)",
        14211 => "키네시스(3차)",
        14212 => "키네시스(4차)",
        14214 => "키네시스(6차)",
        15000 => "일리움",
        15001 => "아크",
        15002 => "아델",
        15003 => "칼리",
        15004 => "레프",
        15100 => "아델(1차)",
        15110 => "아델(2차)",
        15111 => "아델(3차)",
        15112 => "아델(4차)",
        15114 => "아델(6차)",
        15200 => "일리움(1차)",
        15210 => "일리움(2차)",
        15211 => "일리움(3차)",
        15212 => "일리움(4차)",
        15214 => "일리움(6차)",
        15300 => "레프_궁수(1차)",
        15310 => "레프_궁수(2차)",
        15311 => "레프_궁수(3차)",
        15312 => "레프_궁수(4차)",
        15314 => "레프_궁수(6차)",
        15400 => "칼리(1차)",
        15410 => "칼리(2차)",
        15411 => "칼리(3차)",
        15412 => "칼리(4차)",
        15414 => "칼리(6차)",
        15500 => "아크(1차)",
        15510 => "아크(2차)",
        15511 => "아크(3차)",
        15512 => "아크(4차)",
        15514 => "아크(6차)",
        16000 => "호영",
        16001 => "라라",
        16002 => "렌",
        16003 | 16004 => "아니마",
        16100 => "렌(1차)",
        16110 => "렌(2차)",
        16111 => "렌(3차)",
        16112 => "렌(4차)",
        16114 => "렌(6차)",
        16200 => "라라(1차)",
        16210 => "라라(2차)",
        16211 => "라라(3차)",
        16212 => "라라(4차)",
        16214 => "라라(6차)",
        16300 => "아니마_궁수(1차)",
        16310 => "아니마_궁수(2차)",
        16311 => "아니마_궁수(3차)",
        16312 => "아니마_궁수(4차)",
        16314 => "아니마_궁수(6차)",
        16400 => "호영(1차)",
        16410 => "호영(2차)",
        16411 => "호영(3차)",
        16412 => "호영(4차)",
        16414 => "호영(6차)",
        16500 => "아니마_해적(1차)",
        16510 => "아니마_해적(2차)",
        16511 => "아니마_해적(3차)",
        16512 => "아니마_해적(4차)",
        16514 => "아니마_해적(6차)",
        17000 => "묵현",
        17001 => "린",
        17002..=17004 => "강호",
        17100 => "강호_전사(1차)",
        17110 => "강호_전사(2차)",
        17111 => "강호_전사(3차)",
        17112 => "강호_전사(4차)",
        17114 => "강호_전사(6차)",
        17200 => "린(1차)",
        17210 => "린(2차)",
        17211 => "린(3차)",
        17212 => "린(4차)",
        17214 => "린(6차)",
        17300 => "강호_궁수(1차)",
        17310 => "강호_궁수(2차)",
        17311 => "강호_궁수(3차)",
        17312 => "강호_궁수(4차)",
        17314 => "강호_궁수(6차)",
        17400 => "강호_도적(1차)",
        17410 => "강호_도적(2차)",
        17411 => "강호_도적(3차)",
        17412 => "강호_도적(4차)",
        17414 => "강호_도적(6차)",
        17500 => "묵현(1차)",
        17510 => "묵현(2차)",
        17511 => "묵현(3차)",
        17512 => "묵현(4차)",
        17514 => "묵현(6차)",
        18000 => "시아 아스텔",
        18001..=18004 => "샤인",
        18100 => "에릴 라이트(1차)",
        18110 => "에릴 라이트(2차)",
        18111 => "에릴 라이트(3차)",
        18112 => "에릴 라이트(4차)",
        18114 => "에릴 라이트(6차)",
        18200 => "시아 아스텔(1차)",
        18210 => "시아 아스텔(2차)",
        18211 => "시아 아스텔(3차)",
        18212 => "시아 아스텔(4차)",
        18214 => "시아 아스텔(6차)",
        18300 => "아이엘(1차)",
        18310 => "아이엘(2차)",
        18311 => "아이엘(3차)",
        18312 => "아이엘(4차)",
        18314 => "아이엘(6차)",
        18400 => "샤인_도적(1차)",
        18410 => "샤인_도적(2차)",
        18411 => "샤인_도적(3차)",
        18412 => "샤인_도적(4차)",
        18414 => "샤인_도적(6차)",
        18500 => "샤인_해적(1차)",
        18510 => "샤인_해적(2차)",
        18511 => "샤인_해적(3차)",
        18512 => "샤인_해적(4차)",
        18514 => "샤인_해적(6차)",
        19000 => "레테",
        19001..=19004 => "마족",
        19200 => "레테(1차)",
        19210 => "레테(2차)",
        19211 => "레테(3차)",
        19212 => "레테(4차)",
        19214 => "레테(6차)",
        40000 => "5차",
        40001 => "5차(전사)",
        40002 => "5차(마법사)",
        40003 => "5차(궁수)",
        40004 => "5차(도적)",
        40005 => "5차(해적)",
        50000 => "6차",
        50006 => "6차(강화코어)",
        50007 => "6차(헥사스탯)",
        _ => return None,
    })
}

/// 5차 스킬의 직업 문구 — 원본 `GetFifthJobName`(1610).
#[must_use]
pub fn fifth_job_name(skill_code: i32, job_ids: &[i32]) -> String {
    let fallback = || job_name(skill_code / 10_000).unwrap_or("").to_owned();
    match job_ids.len() {
        0 => fallback(),
        1 => {
            if job_ids[0] == 0 {
                fallback()
            } else {
                let name = job_name(job_ids[0]).unwrap_or("").to_owned();
                if name.contains("(4") {
                    name.replacen("(4", "(5", 1)
                } else {
                    format!("{name}(5차)")
                }
            }
        }
        _ => {
            let mut is_same_faction = true;
            let mut faction = job_ids[0] / 1000;
            if faction == 5 {
                faction = 1;
            }
            for id in &job_ids[1..] {
                if *id == 0 {
                    continue;
                }
                is_same_faction = is_same_faction && (id / 1000 == faction);
            }
            if !is_same_faction {
                return fallback();
            }
            match faction {
                0 => "5차(모험가)".to_owned(),
                1 | 5 => "5차(시그너스 기사단)".to_owned(),
                2 => "5차(영웅)".to_owned(),
                3 => "5차(레지스탕스)".to_owned(),
                4 => "5차(새벽의 진)".to_owned(),
                6 => "5차(노바)".to_owned(),
                10 => "5차(초월자)".to_owned(),
                11 => "5차(비스트테이머)".to_owned(),
                13 => "5차(몬스터)".to_owned(),
                14 => "5차(프렌즈 월드)".to_owned(),
                15 => "5차(레프)".to_owned(),
                16 => "5차(아니마)".to_owned(),
                17 => "5차(강호)".to_owned(),
                18 => "5차(샤인)".to_owned(),
                19 => "5차(마족)".to_owned(),
                _ => fallback(),
            }
        }
    }
}

/// 한글 단위 수 표기 — 원본 `ToCJKNumberExpr`(1691).
///
/// `detailed_expr`는 자릿수 단위(십·백·천)까지 붙인다.
#[must_use]
pub fn to_cjk_number_expr(value: i64, detailed_expr: bool) -> String {
    let mut out = String::with_capacity(32);
    if value < 0 {
        out.push('-');
    }
    // 원본은 `value = -value`로 부호를 지운다. Rust에서는 `i64::MIN`이 그 자리에서 넘치므로
    // **부호 없는 크기**로 계산한다(음수·최솟값 모두 안전하다).
    let mut value = value.unsigned_abs();
    if detailed_expr {
        let small_units = ["", "십", "백", "천"];
        let big_units = ["", "만", "억", "조", "경"];
        let digits = value.to_string();
        let len = digits.chars().count();
        let mut block_has_value = false;
        let mut zero_count = 0_usize;
        for (index, ch) in digits.chars().enumerate() {
            let pos_from_right = len.saturating_sub(index + 1);
            let small_unit_index = pos_from_right % 4;
            let big_unit_index = pos_from_right / 4;
            if ch == '0' {
                zero_count += 1;
            } else {
                if (1..=3).contains(&zero_count) {
                    out.push('0');
                }
                zero_count = 0;
                out.push(ch);
                if small_unit_index > 0 {
                    out.push_str(small_units[small_unit_index]);
                }
                block_has_value = true;
            }
            if small_unit_index == 0 {
                if block_has_value && big_unit_index > 0 && big_unit_index < big_units.len() {
                    out.push_str(big_units[big_unit_index]);
                }
                block_has_value = false;
                zero_count = 0;
            }
        }
        return if out.is_empty() { "0".to_owned() } else { out };
    }
    let mut first_part = true;
    for (unit, label) in [
        (10_000_000_000_000_000_u64, "경"),
        (1_000_000_000_000_u64, "조"),
        (100_000_000_u64, "억"),
        (10_000_u64, "만"),
    ] {
        if value >= unit {
            let part = value / unit;
            if !first_part {
                out.push(' ');
            }
            out.push_str(&format!("{part}{label}"));
            value -= part * unit;
            first_part = false;
        }
    }
    if value > 0 {
        if !first_part {
            out.push(' ');
        }
        out.push_str(&value.to_string());
    }
    if out.is_empty() { "0".to_owned() } else { out }
}

/// 천 단위 수 표기 — 원본 `ToThousandsNumberExpr`(1790).
#[must_use]
pub fn to_thousands_number_expr(value: i64, is_msea: bool) -> String {
    let mut out = String::with_capacity(32);
    if value < 0 {
        out.push('-');
    }
    let mut value = value.unsigned_abs();
    if is_msea {
        let mut first_part = true;
        for (unit, label) in [
            (10_000_000_000_000_000_u64, "Q"),
            (1_000_000_000_000_u64, "T"),
            (1_000_000_000_u64, "B"),
            (1_000_000_u64, "M"),
            (1_000_u64, "K"),
        ] {
            if value >= unit {
                let part = value / unit;
                if !first_part {
                    out.push(' ');
                }
                out.push_str(&format!("{part}{label}"));
                value -= part * unit;
                first_part = false;
            }
        }
        if value > 0 {
            if !first_part {
                out.push(' ');
            }
            out.push_str(&value.to_string());
        }
    } else if value >= 1_000_000_000 {
        out.push_str(&format!("{}B", round_one(value, 1_000_000_000_u64)));
    } else if value >= 1_000_000 {
        out.push_str(&format!("{}M", round_one(value, 1_000_000_u64)));
    } else if value >= 1_000 {
        out.push_str(&format!("{}K", round_one(value, 1_000_u64)));
    } else if value > 0 {
        out.push_str(&value.to_string());
    }
    if out.is_empty() { "0".to_owned() } else { out }
}

/// `.NET` `Math.Round`의 기본(은행가 반올림)과 같게 만든다.
fn round_one(value: u64, unit: u64) -> String {
    let scaled = (value as f64) / (unit as f64);
    // `.NET` `Math.Round(x, 1)`은 `MidpointRounding.ToEven`이다(1.25 → 1.2, 1.35 → 1.4).
    // 표준 라이브러리의 `round_ties_even`이 정확한 이진 타이까지 같은 규칙이다(1e-9 오차 없음).
    let rounded = (scaled * 10.0).round_ties_even() / 10.0;
    if (rounded - rounded.round()).abs() < f64::EPSILON {
        format!("{}", rounded as i64)
    } else {
        format!("{rounded:.1}")
    }
}

/// 몹 스킬 이름 — 원본 `GetMobSkillName`(1846).
#[must_use]
pub fn mob_skill_name(id: i32) -> Option<&'static str> {
    Some(match id {
        100 => "물리 공격력 증가",
        101 => "마법 공격력 증가",
        102 => "물리 방어력 증가",
        103 => "마법 방어력 증가",
        105 => "HP 흡수",
        110 => "주변 물리 공격력 증가",
        111 => "주변 마법 공격력 증가",
        112 => "주변 물리 방어력 증가",
        113 => "주변 마법 방어력 증가",
        114 => "HP 회복",
        115 => "이동속도 증가",
        120 => "봉인",
        121 => "빗나감",
        122 => "허약",
        123 => "기절",
        124 => "저주",
        125 => "중독",
        126 => "슬로우",
        127 => "버프 해제",
        128 => "유혹",
        129 => "추방",
        131 => "범위 지속 데미지",
        132 => "혼란",
        133 => "언데드",
        134 => "물약 봉인",
        135 => "멈추지 않는",
        136 => "암흑",
        137 => "프로즌",
        138 => "잠재능력 무효",
        140 => "물리 공격 무시",
        141 => "마법 공격 무시",
        142 => "하드 스킨",
        143 => "물리 공격 반사",
        144 => "마법 공격 반사",
        145 => "공격 반사",
        146 => "무적",
        150 => "물리 공격력 증가",
        151 => "마법 공격력 증가",
        152 => "물리 방어력 증가",
        153 => "마법 방어력 증가",
        154 => "명중률 증가",
        155 => "회피율 증가",
        156 => "이동속도 증가",
        170 => "텔레포트",
        171 => "폭발",
        172 => "변이",
        173 => "에어본",
        174 => "석화",
        200 | 201 => "소환",
        _ => return None,
    })
}

/// 몹 분류 이름 — 원본 `GetMobCategoryName`(12).
#[must_use]
pub fn mob_category_name(category: i32) -> Option<&'static str> {
    Some(match category {
        0 => "无形态",
        1 => "동물형",
        2 => "식물형",
        3 => "어류형",
        4 => "파충류형",
        5 => "정령형",
        6 => "악마형",
        7 => "불사형",
        8 => "무형",
        _ => return None,
    })
}

/// 아이템 분류 이름 — 원본 `GetItemCategoryName`(1904).
#[must_use]
pub fn item_category_name(item_type: ItemType) -> Option<&'static str> {
    match item_type {
        ItemType::Consume => Some("소비"),
        ItemType::Install => Some("설치"),
        ItemType::Etc => Some("기타"),
        ItemType::Cash => Some("캐시"),
        ItemType::Pet => Some("펫"),
        ItemType::Unknown => None,
    }
}

/// `reqJob` 비트 → 직업 이름 목록.
///
/// 원본은 직업 아이콘을 그린다(`GearTooltipRender2.DrawJobReq` 1806). 카드는 같은 비트 해석을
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

/// 장비 분류 문구 — 렌더러의 접두(`"무기분류"`/`"장비분류"`)와 손 구분을 붙인다.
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
        format!("장비분류 : {label} ")
    };
    if !cash && (gear_type.is_left_weapon() || gear_type == GearType::KATARA) {
        text.push_str(" (한손무기)");
    } else if !cash && gear_type.is_double_hand_weapon() {
        text.push_str(" (두손무기)");
    }
    Some(text.trim_end().to_owned())
}

#[cfg(test)]
mod tests {
    use super::{
        SignFlag, astra_extra_job_req_string, attack_speed_string, extra_job_req_string,
        extra_job_req_string_for_spec_job, extra_job_req_string_list, fifth_job_name,
        gear_prop_diff_string, gear_prop_diff_string22, gear_prop_string, gear_prop_string22,
        gear_type_string, gear_type_text, item_category_name, item_core_spec_string,
        item_prop_string, job_name, job_requirement_text, mob_category_name, mob_skill_name,
        set_item_gear_type_string, skill_req_amount, strip_round_ordinal, to_cjk_number_expr,
        to_thousands_number_expr,
    };
    use crate::chara::equip::AstraSubWeaponInfo;
    use crate::chara::gear_prop::GearPropType;
    use crate::chara::gear_type::GearType;
    use crate::chara::item::ItemType;
    use crate::chara::item_prop::{ItemCoreSpecType, ItemPropType};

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
        assert_eq!(gear_prop_string(GearPropType::Tuc, 7, SignFlag::Auto), None);
        assert_eq!(
            gear_prop_string(GearPropType::ReduceReq, 3, SignFlag::Auto).as_deref(),
            Some("착용 레벨 감소 : - 3")
        );
        assert_eq!(
            gear_prop_string(GearPropType::CuttableCount, 2, SignFlag::Auto).as_deref(),
            Some("가위 사용 가능 횟수：2회")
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
        assert_eq!(
            gear_prop_string(GearPropType::SharableOnce, 1, SignFlag::Auto).as_deref(),
            Some("월드 내 나의 캐릭터 간 1회 이동 가능\n(이동 후 교환불가)")
        );
    }

    #[test]
    fn prop_string22_returns_two_columns() {
        let pair = gear_prop_string22(GearPropType::IncPad, 12, SignFlag::Auto);
        assert_eq!(pair[0].as_deref(), Some("공격력"));
        assert_eq!(pair[1].as_deref(), Some("+12"));
        // 한 칸짜리(넉백)는 둘째 칸이 비어 있다.
        let single = gear_prop_string22(GearPropType::Knockback, 30, SignFlag::Auto);
        assert_eq!(single[0].as_deref(), Some("직접 타격시 30%의 확률로 넉백"));
        assert_eq!(single[1], None);
        assert_eq!(
            gear_prop_string22(GearPropType::IncAllStatIncMhp25, 3, SignFlag::Auto)[0].as_deref(),
            Some("올스탯  +3, 최대 HP  +75")
        );
    }

    #[test]
    fn diff_string_marks_increase_only() {
        assert_eq!(
            gear_prop_diff_string(GearPropType::IncPad, 12, 10).as_deref(),
            Some("#$y공격력 : +12# (10 #$e+2#)")
        );
        assert_eq!(
            gear_prop_diff_string(GearPropType::IncPad, 10, 10).as_deref(),
            Some("공격력 : +10")
        );
        assert_eq!(
            gear_prop_diff_string(GearPropType::BdR, 30, 20).as_deref(),
            Some("#$y보스 몬스터 공격 시 데미지 +30%# (20% #$y+10%#)")
        );
        let diff22 = gear_prop_diff_string22(GearPropType::IncPad, 12, 10);
        assert_eq!(diff22[0].as_deref(), Some("공격력"));
        assert_eq!(diff22[2].as_deref(), Some("(10 #$e+2#)"));
    }

    #[test]
    fn attack_speed_and_jobs() {
        assert_eq!(attack_speed_string(4), "빠름");
        assert_eq!(attack_speed_string(10), "10");
        assert_eq!(job_requirement_text(0).as_deref(), Some("공용"));
        assert_eq!(job_requirement_text(-1).as_deref(), Some("초보자"));
        assert_eq!(job_requirement_text(0b101).as_deref(), Some("전사, 궁수"));
        assert_eq!(job_requirement_text(0b100000), None);
    }

    #[test]
    fn gear_type_and_set_type_strings_match() {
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
        assert_eq!(gear_type_string(GearType::SHIELD), Some("방패"));
        assert_eq!(set_item_gear_type_string(GearType::CAP), Some("모자"));
    }

    #[test]
    fn extra_job_requirements_follow_the_weapon_table() {
        let none: [AstraSubWeaponInfo; 0] = [];
        assert_eq!(
            extra_job_req_string(GearType::KATARA, false, &none, 1_340_000).as_deref(),
            Some("듀얼블레이드 직업군 착용 가능")
        );
        assert_eq!(
            extra_job_req_string(GearType::ARAN_PENDULUM, false, &none, 0).as_deref(),
            Some("아란 착용 가능")
        );
        assert_eq!(
            extra_job_req_string(GearType::OH_SWORD, false, &none, 0),
            None
        );
        assert_eq!(
            extra_job_req_string_for_spec_job(172).as_deref(),
            Some("린 착용 가능")
        );
        assert_eq!(extra_job_req_string_for_spec_job(999), None);
        // 방패는 reqSpecJob이 없을 때만 아스트라 표를 먼저 본다.
        let astra = [AstraSubWeaponInfo {
            id: 1_092_000,
            index: 0,
            job: 1112,
        }];
        assert_eq!(
            extra_job_req_string(GearType::SHIELD, false, &astra, 1_092_000).as_deref(),
            Some("소울마스터 착용 가능")
        );
        assert_eq!(
            extra_job_req_string(GearType::SHIELD, true, &astra, 1_092_000),
            None
        );
        assert_eq!(astra_extra_job_req_string(&astra, 1), None);
    }

    #[test]
    fn extra_job_lists_group_by_faction() {
        assert_eq!(
            extra_job_req_string_list(&[1], false),
            Some(vec!["히어로".to_owned(), "팔라딘".to_owned()])
        );
        assert_eq!(
            extra_job_req_string_list(&[2], false),
            Some(vec![
                "아크메이지(썬,콜)".to_owned(),
                "아크메이지(불,독)".to_owned(),
                "비숍".to_owned()
            ])
        );
        assert_eq!(
            extra_job_req_string_list(&[11, 12, 13, 14, 15, 51], true),
            Some(vec!["시그너스 기사단 직업군".to_owned()])
        );
        assert_eq!(extra_job_req_string_list(&[], false), None);
        assert_eq!(extra_job_req_string_list(&[], true), None);
    }

    #[test]
    fn ordinal_suffix_is_stripped_from_astra_jobs() {
        assert_eq!(strip_round_ordinal("소울마스터(4차)"), "소울마스터");
        assert_eq!(strip_round_ordinal("히어로(6차)"), "히어로");
        assert_eq!(strip_round_ordinal("히어로(123차)"), "히어로(123차)");
        assert_eq!(strip_round_ordinal("(4차)"), "");
    }

    #[test]
    fn item_props_and_core_specs() {
        assert_eq!(
            item_prop_string(ItemPropType::UseTradeBlock, 1).as_deref(),
            Some("사용시 교환 불가")
        );
        assert_eq!(
            item_prop_string(ItemPropType::MultiPet, 0).as_deref(),
            Some("일반펫 (다른 일반펫과 중복 사용불가)")
        );
        assert_eq!(
            item_prop_string(ItemPropType::Quest, 1).as_deref(),
            Some("퀘스트 아이템")
        );
        assert_eq!(item_prop_string(ItemPropType::Price, 1), None);
        assert_eq!(
            item_core_spec_string(ItemCoreSpecType::CtrlMobLv, 200, None).as_deref(),
            Some("몬스터 레벨 200 증가")
        );
        assert_eq!(
            item_core_spec_string(ItemCoreSpecType::CtrlMobLv, 0, None),
            None
        );
        // 받침이 있으면 `으로`, 없으면 `로`.
        assert_eq!(
            item_core_spec_string(ItemCoreSpecType::CtrlChangeMob, 0, Some("슬라임")).as_deref(),
            Some("슬라임으로 몬스터 이미지 변경")
        );
        assert_eq!(
            item_core_spec_string(ItemCoreSpecType::CtrlChangeBgm, 0, Some("헤네시스")).as_deref(),
            Some("헤네시스로 배경 음악 변경")
        );
    }

    #[test]
    fn job_names_cover_fifth_and_sixth_jobs() {
        assert_eq!(job_name(112), Some("히어로"));
        assert_eq!(job_name(1112), Some("소울마스터(4차)"));
        assert_eq!(job_name(232), Some("비숍"));
        assert_eq!(job_name(40000), Some("5차"));
        assert_eq!(job_name(123_456), None);
        assert_eq!(fifth_job_name(1_120_000, &[]), "히어로");
        assert_eq!(fifth_job_name(1_120_000, &[0]), "히어로");
        assert_eq!(fifth_job_name(1_120_000, &[1112]), "소울마스터(5차)");
        assert_eq!(fifth_job_name(1_120_000, &[112, 122]), "5차(모험가)");
        assert_eq!(fifth_job_name(1_120_000, &[112, 1112]), "히어로");
    }

    #[test]
    fn cjk_number_matches_unit_boundaries() {
        assert_eq!(to_cjk_number_expr(0, false), "0");
        assert_eq!(to_cjk_number_expr(9_999, false), "9999");
        assert_eq!(to_cjk_number_expr(10_000, false), "1만");
        assert_eq!(to_cjk_number_expr(12_345, false), "1만 2345");
        assert_eq!(to_cjk_number_expr(123_456_789, false), "1억 2345만 6789");
        assert_eq!(to_cjk_number_expr(-12_345, false), "-1만 2345");
        assert_eq!(to_cjk_number_expr(1_0000_0000_0000_0000, false), "1경");
        assert_eq!(to_cjk_number_expr(1_234, true), "1천2백3십4");
        assert_eq!(to_cjk_number_expr(1_0001, true), "1만01");
    }

    #[test]
    fn thousands_number_matches_rounding() {
        assert_eq!(to_thousands_number_expr(0, false), "0");
        assert_eq!(to_thousands_number_expr(999, false), "999");
        assert_eq!(to_thousands_number_expr(1_500, false), "1.5K");
        assert_eq!(to_thousands_number_expr(2_000, false), "2K");
        assert_eq!(to_thousands_number_expr(1_250_000, false), "1.2M");
        assert_eq!(to_thousands_number_expr(-1_500, false), "-1.5K");
        assert_eq!(to_thousands_number_expr(1_234_567, true), "1M 234K 567");
    }

    #[test]
    fn extreme_values_do_not_panic() {
        // `i64::MIN`은 `-value`가 넘치는 유일한 입력이다 — 부호만 남기고 크기로 계산한다.
        assert_eq!(
            to_cjk_number_expr(i64::MIN, false),
            "-922경 3372조 368억 5477만 5808"
        );
        assert_eq!(to_cjk_number_expr(i64::MIN, true).chars().next(), Some('-'));
        assert!(
            to_cjk_number_expr(i64::MIN, true).starts_with("-9백2십2경3천3백7십2조"),
            "{}",
            to_cjk_number_expr(i64::MIN, true)
        );
        assert_eq!(to_thousands_number_expr(i64::MIN, false), "-9223372036.9B");
        assert!(
            to_thousands_number_expr(i64::MIN, true).starts_with("-922Q "),
            "{}",
            to_thousands_number_expr(i64::MIN, true)
        );
    }

    #[test]
    fn gear_prop_diff_saturates_instead_of_panicking() {
        // `(i64::MAX, i64::MIN)`이면 부호 있는 뻴셈이 넘진다.
        let diff = gear_prop_diff_string(GearPropType::IncStr, 1, i64::MIN).expect("diff");
        assert!(
            diff.contains(&i64::MAX.to_string()),
            "차이를 최대값으로 포화해야 한다: {diff}"
        );
        let diff22 = gear_prop_diff_string22(GearPropType::IncStr, 1, i64::MIN);
        assert!(
            diff22[2]
                .as_deref()
                .is_some_and(|text| text.contains(&i64::MAX.to_string())),
            "{diff22:?}"
        );
    }

    #[test]
    fn mob_and_item_category_names() {
        assert_eq!(mob_category_name(1), Some("동물형"));
        assert_eq!(mob_category_name(9), None);
        assert_eq!(item_category_name(ItemType::Consume), Some("소비"));
        assert_eq!(item_category_name(ItemType::Unknown), None);
        assert_eq!(mob_skill_name(120), Some("봉인"));
        assert_eq!(mob_skill_name(999), None);
        assert_eq!(skill_req_amount(112_000_000, 3), "[需要巨熊技能点: 3]");
        assert_eq!(skill_req_amount(113_000_000, 3), "[需要？？技能点: 3]");
    }
}
