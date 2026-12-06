//! EasyComparer 차이 모델 (CHR-11).
//!
//! 원본 `Comparer/EasyComparer.cs`는 비교 스트림(`WzFileComparer`)에서 **바뀐 ID만** 모아
//! (`GetGearID`·`GetSkillID`·`GetMobID` …) 그 ID의 구버전·신버전 툴팁을 나란히 그린다.
//! 툴팁 안의 하이라이트는 렌더러가 맡는다:
//!
//! * `SkillTooltipRender2.Render(doHighlight)` — `DiffSkillTags[skillID]`에 든 태그(속성 이름·
//!   동작 이름·`attackInfo/<직업>/<속성>`)를 `#$g`(초록)로 감싼다. 색은
//!   `GearGraphics.SkillHighlightColor = ARGB(51,255,255)`.
//! * `MobTooltipRenderer.Render(true, 상대 ElemAttr)` — 속성 내성표를 상대와 비교한다.
//! * `GearTooltipRender2.DrawPropDiffEx` — 요약 줄(방어·보스 데미지·방어 무시)의 `LookAhead`
//!   숫자 자리(원본은 슬라이스에서 `0`/`+ n %`).
//!
//! 여기서는 **렌더 비의존 IR**(`Gear`/`Item`/`Skill`/`Mob`/`Npc` 두 벌 → 필드 차이 목록)만 만든다.
//! 픽셀은 `wcr-render::compare`가, 화면은 `wcr-app`이 맡는다(크레이트 경계는 `verify-arch`).
//!
//! ```text
//! Gear A, Gear B --(diff_gear)--> CharaDiff --(wcr-render::compare::paint_compare)--> RGBA8
//! ```
//!
//! # 분류 규칙
//!
//! * 구버전에만 → [`ChangeKind::Removed`], 신버전에만 → [`ChangeKind::Added`].
//! * 둘 다 있고 숫자로 읽히면 → [`ChangeKind::Increased`]/[`ChangeKind::Decreased`] (델타를 남긴다).
//! * 그 밖에 값이 다르면 → [`ChangeKind::Changed`].
//! * 같은 값은 **목록에 넣지 않는다**(차이만 남긴다 — 원본도 바뀐 ID만 그린다).

use std::collections::BTreeSet;

use crate::chara::gear_prop::GearPropType;
use crate::chara::item_prop::ItemSpecType;
use crate::chara::text::{SignFlag, gear_prop_string};
use crate::chara::{Gear, Item, Mob, Npc, Skill};
use crate::summary::evaluate;

/// 비교 대상 종류.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CharaKind {
    /// 장비.
    Gear,
    /// 아이템(비장비).
    Item,
    /// 스킬.
    Skill,
    /// 몹.
    Mob,
    /// NPC.
    Npc,
}

impl CharaKind {
    /// 화면 표시 이름.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Gear => "장비",
            Self::Item => "아이템",
            Self::Skill => "스킬",
            Self::Mob => "몹",
            Self::Npc => "NPC",
        }
    }

    /// 원본 `EasyComparer`가 이 종류의 툴팁을 저장할 때 쓰는 폴더 이름.
    #[must_use]
    pub const fn folder(self) -> &'static str {
        match self {
            Self::Gear => "장비 툴팁",
            Self::Item => "아이템 툴팁",
            Self::Skill => "스킬 툴팁",
            Self::Mob => "몬스터 툴팁",
            Self::Npc => "NPC 툴팁",
        }
    }
}

/// 차이의 종류.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChangeKind {
    /// 신버전에만 있다.
    Added,
    /// 구버전에만 있다.
    Removed,
    /// 값이 커졌다.
    Increased,
    /// 값이 작아졌다.
    Decreased,
    /// 값이 바뀌었다(숫자가 아니거나 비교할 수 없다).
    Changed,
}

impl ChangeKind {
    /// 표시용 이름(골든·로그).
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Added => "추가",
            Self::Removed => "삭제",
            Self::Increased => "증가",
            Self::Decreased => "감소",
            Self::Changed => "변경",
        }
    }

    /// 목록 앞에 붙이는 한 글자 기호.
    #[must_use]
    pub const fn marker(self) -> &'static str {
        match self {
            Self::Added => "+",
            Self::Removed => "-",
            Self::Increased | Self::Decreased => "~",
            Self::Changed => "!",
        }
    }
}

/// 비교할 필드 하나(스냅샷).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Field {
    /// 안정적인 키(`incPAD`, `star`, `action` …). 골든·테스트가 이 값으로 찾는다.
    pub key: String,
    /// 사람이 읽는 이름.
    pub label: String,
    /// 값(숫자도 문자열로 보관한다 — 모델마다 타입이 다르다).
    pub value: String,
}

impl Field {
    /// 필드 하나.
    #[must_use]
    pub fn new(key: impl Into<String>, label: impl Into<String>, value: impl ToString) -> Self {
        Self {
            key: key.into(),
            label: label.into(),
            value: value.to_string(),
        }
    }
}

/// 필드 차이 하나.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FieldChange {
    /// 스냅샷의 키.
    pub key: String,
    /// 사람이 읽는 이름.
    pub label: String,
    /// 구버전 값(추가된 항목이면 `None`).
    pub old: Option<String>,
    /// 신버전 값(삭제된 항목이면 `None`).
    pub new: Option<String>,
    /// 숫자로 읽혔을 때의 차이(신 - 구).
    pub delta: Option<i64>,
    /// 차이 종류.
    pub kind: ChangeKind,
}

impl FieldChange {
    /// 한 줄 표기(`~ 공격력: 10 → 12 (+2)`).
    #[must_use]
    pub fn line(&self) -> String {
        let delta = self
            .delta
            .filter(|delta| *delta != 0)
            .map_or_else(String::new, |delta| {
                if delta > 0 {
                    format!(" (+{delta})")
                } else {
                    format!(" ({delta})")
                }
            });
        match (&self.old, &self.new) {
            (Some(old), Some(new)) => format!(
                "{} {}: {old} → {new}{delta}",
                self.kind.marker(),
                self.label
            ),
            (None, Some(new)) => format!("{} {}: {new}", self.kind.marker(), self.label),
            (Some(old), None) => format!("{} {}: {old}", self.kind.marker(), self.label),
            (None, None) => String::new(),
        }
    }
}

/// 종류별 차이 개수.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DiffCounts {
    /// 신버전에만 있다.
    pub added: usize,
    /// 구버전에만 있다.
    pub removed: usize,
    /// 커졌다.
    pub increased: usize,
    /// 작아졌다.
    pub decreased: usize,
    /// 그 밖에 바뀌었다.
    pub changed: usize,
}

impl DiffCounts {
    /// 전체 차이 수.
    #[must_use]
    pub const fn total(self) -> usize {
        self.added + self.removed + self.increased + self.decreased + self.changed
    }
}

/// 한 대상의 차이 묶음.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CharaDiff {
    /// 종류.
    pub kind: CharaKind,
    /// ID.
    pub id: i32,
    /// 이름(없으면 ID 문자열).
    pub name: String,
    /// 차이 목록(스냅샷 순서 — 구버전 순서 뒤에 신버전에만 있는 키).
    pub fields: Vec<FieldChange>,
}

impl CharaDiff {
    /// 차이 하나도 없다.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.fields.is_empty()
    }

    /// 종류별 개수.
    #[must_use]
    pub fn counts(&self) -> DiffCounts {
        let mut counts = DiffCounts::default();
        for field in &self.fields {
            match field.kind {
                ChangeKind::Added => counts.added += 1,
                ChangeKind::Removed => counts.removed += 1,
                ChangeKind::Increased => counts.increased += 1,
                ChangeKind::Decreased => counts.decreased += 1,
                ChangeKind::Changed => counts.changed += 1,
            }
        }
        counts
    }

    /// 한 줄 요약(`증가 2 · 감소 1 · 추가 0 · 삭제 0 · 변경 3`).
    #[must_use]
    pub fn summary_line(&self) -> String {
        let counts = self.counts();
        format!(
            "증가 {} · 감소 {} · 추가 {} · 삭제 {} · 변경 {}",
            counts.increased, counts.decreased, counts.added, counts.removed, counts.changed
        )
    }

    /// 키로 차이를 찾는다(테스트·UI 강조).
    #[must_use]
    pub fn find(&self, key: &str) -> Option<&FieldChange> {
        self.fields.iter().find(|field| field.key == key)
    }

    /// 골든·로그용 평문.
    #[must_use]
    pub fn plain_text(&self) -> String {
        let mut lines = vec![
            format!("[{}] {} {}", self.kind.label(), self.id, self.name),
            self.summary_line(),
        ];
        if self.fields.is_empty() {
            lines.push("(차이 없음)".to_owned());
        }
        for field in &self.fields {
            lines.push(field.line());
        }
        lines.join("\n")
    }
}

/// 두 스냅샷을 비교한다.
///
/// 구버전 순서를 따르고, 신버전에만 있는 키를 뒤에 붙인다(결정적).
#[must_use]
pub fn diff_fields(
    kind: CharaKind,
    id: i32,
    name: &str,
    old: &[Field],
    new: &[Field],
) -> CharaDiff {
    let mut fields = Vec::new();
    let mut seen: BTreeSet<&str> = BTreeSet::new();
    for old_field in old {
        seen.insert(old_field.key.as_str());
        match new.iter().find(|field| field.key == old_field.key) {
            None => fields.push(change(old_field, None)),
            Some(new_field) => {
                if old_field.value != new_field.value {
                    fields.push(change(old_field, Some(new_field)));
                }
            }
        }
    }
    for new_field in new {
        if !seen.contains(new_field.key.as_str()) {
            fields.push(change_added(new_field));
        }
    }
    CharaDiff {
        kind,
        id,
        name: name.to_owned(),
        fields,
    }
}

fn change(old: &Field, new: Option<&Field>) -> FieldChange {
    let old_value = Some(old.value.clone());
    let Some(new) = new else {
        return FieldChange {
            key: old.key.clone(),
            label: old.label.clone(),
            old: old_value,
            new: None,
            delta: None,
            kind: ChangeKind::Removed,
        };
    };
    let (delta, kind) = match (numeric(&old.value), numeric(&new.value)) {
        (Some(old_number), Some(new_number)) => {
            let delta = new_number.checked_sub(old_number);
            let kind = match new_number.cmp(&old_number) {
                std::cmp::Ordering::Greater => ChangeKind::Increased,
                std::cmp::Ordering::Less => ChangeKind::Decreased,
                std::cmp::Ordering::Equal => ChangeKind::Changed,
            };
            (delta, kind)
        }
        _ => (None, ChangeKind::Changed),
    };
    FieldChange {
        key: old.key.clone(),
        label: old.label.clone(),
        old: old_value,
        new: Some(new.value.clone()),
        delta,
        kind,
    }
}

fn change_added(new: &Field) -> FieldChange {
    FieldChange {
        key: new.key.clone(),
        label: new.label.clone(),
        old: None,
        new: Some(new.value.clone()),
        delta: None,
        kind: ChangeKind::Added,
    }
}

/// 값 문자열을 정수로 읽는다(`1,200`·`-1`·`+5`). 소수·ID 목록(`100100,100101`)·문자는 `None`.
#[must_use]
pub fn numeric(text: &str) -> Option<i64> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return None;
    }
    if !trimmed.contains(',') {
        return trimmed.parse().ok();
    }
    let (sign, digits) = if let Some(rest) = trimmed.strip_prefix('+') {
        ("", rest)
    } else if let Some(rest) = trimmed.strip_prefix('-') {
        ("-", rest)
    } else {
        ("", trimmed)
    };
    let mut parts = digits.split(',');
    let first = parts.next()?;
    if first.is_empty() || first.len() > 3 || !first.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let mut cleaned = String::with_capacity(trimmed.len());
    cleaned.push_str(sign);
    cleaned.push_str(first);
    for group in parts {
        if group.len() != 3 || !group.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        cleaned.push_str(group);
    }
    cleaned.parse().ok()
}

// ---------------------------------------------------------------------------
// 장비
// ---------------------------------------------------------------------------

/// 장비 스냅샷 필드(속성 → 등급·별·잠재 참조 …).
#[must_use]
pub fn gear_fields(gear: &Gear) -> Vec<Field> {
    let mut fields = Vec::new();
    for (prop, value) in &gear.props {
        fields.push(Field::new(
            prop.original_name(),
            gear_prop_label(*prop),
            value,
        ));
    }
    if !gear.req_spec_jobs.is_empty() {
        fields.push(Field::new(
            "reqSpecJob",
            "직업 제한",
            gear.req_spec_jobs
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join(","),
        ));
    }
    fields.push(Field::new("grade", "등급", format!("{:?}", gear.grade)));
    fields.push(Field::new("star", "스타포스", gear.star));
    fields.push(Field::new("scrollUp", "강화 횟수", gear.scroll_up));
    fields.push(Field::new("hasTuc", "업그레이드 가능", gear.has_tuc));
    fields.push(Field::new("canPotential", "잠재 가능", gear.can_potential));
    fields.push(Field::new("fixLevel", "레벨 고정", gear.fix_level));
    fields.push(Field::new(
        "limitedLabel",
        "한정 라벨",
        format!("{:?}", gear.limited_label),
    ));
    for (index, option) in gear.option_slots.iter().enumerate() {
        fields.push(Field::new(
            format!("option{index}"),
            format!("잠재 옵션 {}", index + 1),
            format!("{}@{}", option.option, option.level),
        ));
    }
    for (index, addition) in gear.additions.iter().enumerate() {
        let summary = addition
            .summary()
            .map(|lines| lines.join(" / "))
            .unwrap_or_default();
        fields.push(Field::new(
            format!("addition{index}"),
            format!("추가 속성 {}", index + 1),
            summary,
        ));
    }
    fields
}

/// 장비 두 벌의 차이.
#[must_use]
pub fn diff_gear(old: &Gear, new: &Gear, name: &str) -> CharaDiff {
    diff_fields(
        CharaKind::Gear,
        new.id,
        name,
        &gear_fields(old),
        &gear_fields(new),
    )
}

/// 속성의 사람이 읽는 이름 — `ItemStringHelper.GetGearPropString`이 만드는 문구에서 값을 뗀다.
///
/// 문구가 없는 속성(`tuc`, 잠재 계열)은 원본 이름(`incPAD` …)을 그대로 쓴다.
#[must_use]
pub fn gear_prop_label(prop: GearPropType) -> String {
    match gear_prop_string(prop, 0, SignFlag::None) {
        Some(text) => match text.split_once(" : ") {
            Some((label, _)) => label.trim().to_owned(),
            None => text.trim().to_owned(),
        },
        None => prop.original_name().to_owned(),
    }
}

// ---------------------------------------------------------------------------
// 아이템
// ---------------------------------------------------------------------------

/// 아이템 스냅샷 필드.
#[must_use]
pub fn item_fields(item: &Item) -> Vec<Field> {
    let mut fields = Vec::new();
    for (prop, value) in &item.props {
        fields.push(Field::new(
            format!("prop:{}", prop.original_name()),
            prop.original_name(),
            value,
        ));
    }
    for (spec, value) in &item.specs {
        fields.push(Field::new(
            format!("spec:{}", spec_name(*spec)),
            format!("스펙:{}", spec_name(*spec)),
            value,
        ));
    }
    if !item.recipes.is_empty() {
        fields.push(Field::new(
            "recipe",
            "레시피",
            item.recipes
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join(","),
        ));
    }
    if !item.add_tooltips.is_empty() {
        fields.push(Field::new(
            "addTooltip",
            "추가 툴팁",
            item.add_tooltips
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join(","),
        ));
    }
    fields.push(Field::new("lv", "레벨", item.level));
    fields.push(Field::new("grade", "등급", item.grade));
    for (key, label, value) in [
        ("consumableFrom", "사용 가능 기간", &item.consumable_from),
        ("endUseDate", "사용 종료일", &item.end_use_date),
        ("samplePath", "샘플 경로", &item.sample_path),
    ] {
        if let Some(value) = value {
            fields.push(Field::new(key, label, value));
        }
    }
    fields
}

/// 아이템 두 개의 차이.
#[must_use]
pub fn diff_item(old: &Item, new: &Item, name: &str) -> CharaDiff {
    diff_fields(
        CharaKind::Item,
        new.id,
        name,
        &item_fields(old),
        &item_fields(new),
    )
}

fn spec_name(spec: ItemSpecType) -> String {
    match spec {
        ItemSpecType::Recipe => "recipe".to_owned(),
        ItemSpecType::ReqSkill => "reqSkill".to_owned(),
        ItemSpecType::ReqSkillLevel => "reqSkillLevel".to_owned(),
        ItemSpecType::ReqSkillProficiency => "reqSkillProficiency".to_owned(),
        ItemSpecType::RecipeValidDay => "recipeValidDay".to_owned(),
        ItemSpecType::RecipeUseCount => "recipeUseCount".to_owned(),
        ItemSpecType::Cosmetic => "cosmetic".to_owned(),
        ItemSpecType::Morph => "morph".to_owned(),
    }
}

// ---------------------------------------------------------------------------
// 스킬
// ---------------------------------------------------------------------------

/// 스킬 스냅샷 필드(그 레벨의 값 + 범위·동작·선행 스킬·플래그).
#[must_use]
pub fn skill_fields(skill: &Skill, level: i32) -> Vec<Field> {
    let level = skill.clamp_level(level);
    let mut fields = Vec::new();
    for (key, expression) in skill.merged_common(level) {
        if key.eq_ignore_ascii_case("maxLevel") {
            continue;
        }
        let value = match evaluate(&expression, level) {
            Some(value) => crate::chara::value::format_float(value),
            None => expression,
        };
        fields.push(Field::new(key.clone(), key, value));
    }
    let mut areas: Vec<&String> = skill.lt.keys().collect();
    areas.sort();
    for key in areas {
        if let Some(right) = skill.rb.get(key) {
            let (left_x, left_y) = skill.lt[key];
            fields.push(Field::new(
                format!("area{key}"),
                format!("범위{key}"),
                format!("좌 {left_x}, 우 {}, 상 {left_y}, 하 {}", right.0, right.1),
            ));
        }
    }
    for (index, action) in skill.action.iter().enumerate() {
        fields.push(Field::new(
            format!("action{index}"),
            format!("동작 {}", index + 1),
            action,
        ));
    }
    for (skill_id, required) in &skill.req_skill {
        fields.push(Field::new(
            format!("req{skill_id}"),
            format!("선행 스킬 {skill_id}"),
            required,
        ));
    }
    for (key, label, value) in [
        ("maxLevel", "마스터 레벨", skill.max_level()),
        ("masterLevel", "마스터리북 마스터 레벨", skill.master_level),
        ("reqLevel", "필요 레벨", skill.req_level),
        ("reqAmount", "필요 양", skill.req_amount),
        ("vehicleID", "탈것 ID", skill.vehicle_id),
    ] {
        fields.push(Field::new(key, label, value));
    }
    for (key, label, value) in [
        ("combatOrders", "컴뱃오더스", skill.combat_orders),
        ("vSkill", "V 스킬", skill.v_skill),
        ("hyperStat", "하이퍼 스탯", skill.hyper_stat),
        ("invisible", "스킬창 숨김", skill.invisible),
        ("notRemoved", "버프 해제 불가", skill.not_removed),
        ("isSequenceOn", "시퀀스 등록", skill.is_sequence_on),
        ("isPetAutoBuff", "펫 자동 버프", skill.is_pet_auto_buff),
        (
            "blockInBossFieldset",
            "보스 필드셋 제한",
            skill.block_in_boss_fieldset,
        ),
    ] {
        fields.push(Field::new(key, label, value));
    }
    fields
}

/// 스킬 두 개의 차이(같은 레벨에서 비교).
#[must_use]
pub fn diff_skill(old: &Skill, new: &Skill, level: i32, name: &str) -> CharaDiff {
    diff_skill_levels(old, level, new, level, name)
}

/// 스킬 두 개의 차이(A·B 각자의 레벨에서 비교).
///
/// EasyComparer는 A·B를 따로 고정하므로, 한 문서 안 같은 스킬의 다른 레벨을 A/B로 잡으면
/// 레벨에 따른 스탯·요약 차이를 보여 줘야 한다(`SnapshotModel::Skill`의 `level`).
#[must_use]
pub fn diff_skill_levels(
    old: &Skill,
    old_level: i32,
    new: &Skill,
    new_level: i32,
    name: &str,
) -> CharaDiff {
    diff_fields(
        CharaKind::Skill,
        new.id,
        name,
        &skill_fields(old, old_level),
        &skill_fields(new, new_level),
    )
}

// ---------------------------------------------------------------------------
// 몹 / NPC
// ---------------------------------------------------------------------------

/// 몹 스냅샷 필드 — 카드가 보여 주는 순서·이름(`MobTooltipRenderer`)을 따른다.
#[must_use]
pub fn mob_fields(mob: &Mob) -> Vec<Field> {
    vec![
        Field::new("level", "레벨", mob.level),
        Field::new("hp", "HP", mob.hp_text()),
        Field::new("mp", "MP", mob.mp_text()),
        Field::new("padamage", "물리공격력", mob.padamage),
        Field::new("madamage", "마법공격력", mob.madamage),
        Field::new("pddamage", "물리방어력", mob.pddamage),
        Field::new("mddamage", "마법방어력", mob.mddamage),
        Field::new("pdrate", "물리방어율", mob.pdrate),
        Field::new("mdrate", "마법방어율", mob.mdrate),
        Field::new("acc", "명중치", mob.acc),
        Field::new("eva", "회피치", mob.eva),
        Field::new("pushed", "넉백", mob.pushed),
        Field::new("exp", "경험치", mob.exp),
        Field::new("boss", "보스", mob.boss),
        Field::new("undead", "언데드", mob.undead),
        Field::new("firstAttack", "선제공격", mob.first_attack),
        Field::new("bodyAttack", "바디어택", mob.body_attack),
        Field::new("damagedByMob", "몹 데미지 받음", mob.damaged_by_mob),
        Field::new("invincible", "무적", mob.invincible),
        Field::new("notAttack", "공격하지 않음", mob.not_attack),
        Field::new("fixedDamage", "고정 데미지", mob.fixed_damage),
        Field::new("removeAfter", "자동 소멸(초)", mob.remove_after),
        Field::new("category", "분류", mob.category),
        Field::new("elemAttr", "속성", mob.elem_attr.text_rows().join(" ")),
        Field::new("speed", "이동 속도", option_i32(mob.speed)),
        Field::new("flySpeed", "비행 속도", option_i32(mob.fly_speed)),
        Field::new("link", "링크", option_i32(mob.link)),
        Field::new(
            "revive",
            "소환",
            mob.revive
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join(","),
        ),
    ]
}

fn option_i32(value: Option<i32>) -> String {
    value.map_or_else(|| "-".to_owned(), |value| value.to_string())
}

/// 몹 두 마리의 차이.
#[must_use]
pub fn diff_mob(old: &Mob, new: &Mob, name: &str) -> CharaDiff {
    diff_fields(
        CharaKind::Mob,
        new.id,
        name,
        &mob_fields(old),
        &mob_fields(new),
    )
}

/// NPC 스냅샷 필드.
#[must_use]
pub fn npc_fields(npc: &Npc) -> Vec<Field> {
    vec![
        Field::new("shop", "상점", npc.shop),
        Field::new("link", "링크", option_i32(npc.link)),
        Field::new("component", "아바타 구성", npc.has_component),
        Field::new("illustration", "일러스트", npc.has_illustration),
        Field::new("faceCount", "일러스트 얼굴 수", npc.face_count),
        Field::new("defaultCanvas", "기본 그림", npc.has_default_canvas),
    ]
}

/// NPC 두 명의 차이.
#[must_use]
pub fn diff_npc(old: &Npc, new: &Npc, name: &str) -> CharaDiff {
    diff_fields(
        CharaKind::Npc,
        new.id,
        name,
        &npc_fields(old),
        &npc_fields(new),
    )
}

#[cfg(test)]
mod tests {
    use super::{
        ChangeKind, CharaKind, Field, diff_fields, diff_gear, diff_skill, gear_prop_label, numeric,
    };
    use crate::chara::gear::Gear;
    use crate::chara::gear_prop::GearPropType;
    use crate::chara::skill::Skill;
    use crate::chara::value::format_float;

    fn gear_with(props: &[(GearPropType, i32)]) -> Gear {
        let mut gear = Gear {
            id: 1_002_000,
            ..Gear::default()
        };
        for (prop, value) in props {
            gear.props.insert(*prop, *value);
        }
        gear
    }

    #[test]
    fn numeric_classification_and_delta() {
        assert_eq!(numeric("1,200"), Some(1200));
        assert_eq!(numeric(" -3 "), Some(-3));
        assert_eq!(numeric("+5"), Some(5));
        assert_eq!(numeric("1.5"), None);
        assert_eq!(numeric("abc"), None);
    }

    #[test]
    fn diff_fields_classifies_added_removed_increased_decreased() {
        let old = vec![
            Field::new("a", "가", 10),
            Field::new("b", "나", 20),
            Field::new("c", "다", "x"),
        ];
        let new = vec![
            Field::new("a", "가", 12),
            Field::new("c", "다", "y"),
            Field::new("d", "라", 1),
        ];
        let diff = diff_fields(CharaKind::Gear, 7, "이름", &old, &new);
        assert_eq!(diff.fields.len(), 4);
        assert_eq!(
            diff.find("a").map(|field| field.kind),
            Some(ChangeKind::Increased)
        );
        assert_eq!(diff.find("a").and_then(|field| field.delta), Some(2));
        assert_eq!(
            diff.find("b").map(|field| field.kind),
            Some(ChangeKind::Removed)
        );
        assert_eq!(
            diff.find("c").map(|field| field.kind),
            Some(ChangeKind::Changed)
        );
        assert_eq!(
            diff.find("d").map(|field| field.kind),
            Some(ChangeKind::Added)
        );
        assert_eq!(
            diff.summary_line(),
            "증가 1 · 감소 0 · 추가 1 · 삭제 1 · 변경 1"
        );
    }

    #[test]
    fn identical_snapshots_have_no_changes() {
        let old = vec![Field::new("a", "가", 1)];
        let diff = diff_fields(CharaKind::Mob, 1, "몹", &old, &old.clone());
        assert!(diff.is_empty());
        assert_eq!(
            diff.plain_text(),
            "[몹] 1 몹\n증가 0 · 감소 0 · 추가 0 · 삭제 0 · 변경 0\n(차이 없음)"
        );
    }

    #[test]
    fn score_delta_is_negative_for_decrease() {
        let old = vec![Field::new("a", "가", 20)];
        let new = vec![Field::new("a", "가", 5)];
        let diff = diff_fields(CharaKind::Gear, 1, "", &old, &new);
        let field = diff.find("a").expect("차이");
        assert_eq!(field.kind, ChangeKind::Decreased);
        assert_eq!(field.delta, Some(-15));
        assert_eq!(field.line(), "~ 가: 20 → 5 (-15)");
    }

    #[test]
    fn gear_prop_labels_come_from_the_korean_strings() {
        assert_eq!(gear_prop_label(GearPropType::IncStr), "STR");
        assert_eq!(gear_prop_label(GearPropType::IncPad), "공격력");
        // 문구가 없는 속성은 원본 이름을 쓴다.
        assert_eq!(gear_prop_label(GearPropType::Tuc), "tuc");
    }

    #[test]
    fn gear_diff_covers_props_and_extra_fields() {
        let old = gear_with(&[(GearPropType::IncPad, 100), (GearPropType::IncStr, 10)]);
        let mut new = gear_with(&[(GearPropType::IncPad, 120)]);
        new.star = 5;
        let diff = diff_gear(&old, &new, "빨간 모자");
        assert_eq!(
            diff.find("incPAD").map(|field| field.kind),
            Some(ChangeKind::Increased)
        );
        assert_eq!(
            diff.find("incSTR").map(|field| field.kind),
            Some(ChangeKind::Removed)
        );
        assert_eq!(
            diff.find("star").map(|field| field.kind),
            Some(ChangeKind::Increased)
        );
        assert_eq!(diff.find("star").and_then(|field| field.delta), Some(5));
        assert_eq!(diff.name, "빨간 모자");
        assert_eq!(diff.id, 1_002_000);
    }

    #[test]
    fn skill_diff_compares_the_level_values() {
        let mut old = Skill {
            id: 1_001_002,
            ..Skill::default()
        };
        old.common.insert("maxLevel".to_owned(), "10".to_owned());
        old.level_common.push(
            [("damage".to_owned(), "x * 10".to_owned())]
                .into_iter()
                .collect(),
        );
        let mut new = old.clone();
        new.level_common[0].insert("damage".to_owned(), "x * 12".to_owned());
        new.level_common[0].insert("attackCount".to_owned(), "2".to_owned());

        let diff = diff_skill(&old, &new, 1, "테스트 스킬");
        let damage = diff.find("damage").expect("damage 차이");
        assert_eq!(damage.old.as_deref(), Some("10"));
        assert_eq!(damage.new.as_deref(), Some("12"));
        assert_eq!(damage.kind, ChangeKind::Increased);
        assert_eq!(
            diff.find("attackCount").map(|field| field.kind),
            Some(ChangeKind::Added)
        );
        assert_eq!(format_float(36.0), "36");
    }

    #[test]
    fn summary_reference_is_kept_without_a_resolver() {
        use crate::summary::{SummaryOptions, referenced_skills, substitute};
        let text = "최대 3명 공격, #[1001002]damage% 증가";
        assert_eq!(
            substitute(text, 5, None, SummaryOptions::default()),
            "최대 3명 공격, #[1001002]damage% 증가"
        );
        assert_eq!(
            referenced_skills(text),
            vec![(1_001_002, "damage".to_owned())]
        );
    }

    #[test]
    fn summary_reference_uses_the_resolvers_evaluation_level() {
        use crate::summary::{ResolvedProperty, SkillPropertySource, SummaryOptions, substitute};

        // 원본 `SkillPropertyResolver`의 다른-스킬 분기는 참조 스킬의 마스터 레벨로 계산한다.
        struct Cross;
        impl SkillPropertySource for Cross {
            fn resolve(&self, _level: i32, _name: &str) -> Option<ResolvedProperty> {
                None
            }
            fn resolve_skill(
                &self,
                _level: i32,
                skill_id: i32,
                name: &str,
            ) -> Option<ResolvedProperty> {
                (skill_id == 1_001_002 && name.eq_ignore_ascii_case("damage")).then(|| {
                    ResolvedProperty {
                        expression: "x * 4".to_owned(),
                        level: 10,
                    }
                })
            }
        }

        let text = "#[1001002]damage 피해";
        let resolved = substitute(text, 5, Some(&Cross), SummaryOptions::default());
        // 요청 레벨(5)이 아니라 해석기가 준 레벨(10)로 계산한다.
        assert_eq!(resolved, "#c40# 피해");
    }

    #[test]
    fn numeric_rejects_comma_separated_id_lists_and_malformed_commas() {
        assert_eq!(numeric("1,200"), Some(1_200));
        assert_eq!(numeric("-1,234,567"), Some(-1_234_567));
        assert_eq!(numeric("+1,000"), Some(1_000));
        assert_eq!(numeric("1200"), Some(1_200));

        for bad in [
            "100100,100101",
            "9200001,9200002",
            "1,,200",
            ",200",
            "1,200,",
            "1+2",
        ] {
            assert_eq!(numeric(bad), None, "{bad}는 숫자가 아니다");
        }

        // 몹 소환 목록 ID 변경은 `Increased`가 아니라 `Changed`여야 한다.
        let old_mob = crate::chara::Mob {
            revive: vec![100_100, 100_101],
            ..crate::chara::Mob::default()
        };
        let new_mob = crate::chara::Mob {
            revive: vec![100_100, 100_102],
            ..crate::chara::Mob::default()
        };
        let mob_diff = super::diff_mob(&old_mob, &new_mob, "달팽이");
        let revive = mob_diff.find("revive").expect("revive diff");
        assert_eq!(revive.kind, ChangeKind::Changed);
        assert_eq!(revive.delta, None);
    }

    #[test]
    fn change_handles_i64_subtraction_overflow_without_panicking() {
        let old = vec![
            Field::new("up", "상승", i64::MIN),
            Field::new("down", "하락", i64::MAX),
            Field::new("exact_min", "최소차", i64::MAX),
        ];
        let new = vec![
            Field::new("up", "상승", 1),
            Field::new("down", "하락", -2),
            Field::new("exact_min", "최소차", -1),
        ];
        let diff = diff_fields(CharaKind::Mob, 1, "테스트", &old, &new);
        let up = diff.find("up").expect("up");
        assert_eq!(up.kind, ChangeKind::Increased);
        assert_eq!(up.delta, None);
        let down = diff.find("down").expect("down");
        assert_eq!(down.kind, ChangeKind::Decreased);
        assert_eq!(down.delta, None);
        let exact_min = diff.find("exact_min").expect("exact_min");
        assert_eq!(exact_min.kind, ChangeKind::Decreased);
        assert_eq!(exact_min.delta, Some(i64::MIN));
    }

    #[test]
    fn pre_bb_skill_diff_has_no_duplicate_max_level_and_detects_area_changes() {
        let mut old = Skill {
            id: 1_001_002,
            ..Skill::default()
        };
        old.common.insert("maxLevel".to_owned(), "20".to_owned());
        old.level_common
            .push([("x".to_owned(), "2".to_owned())].into_iter().collect());
        old.level_common
            .push([("x".to_owned(), "4".to_owned())].into_iter().collect());
        old.lt.insert("0".to_owned(), (-100, -50));
        old.rb.insert("0".to_owned(), (100, 50));

        // 동일한 Pre-BB 스킬은 차이가 전혀 없어야 한다.
        let same = diff_skill(&old, &old.clone(), 1, "테스트");
        assert!(same.is_empty(), "동일 스킬인데 차이가 생겼다: {same:?}");

        // 레벨 수(maxLevel)와 범위(lt/rb)가 바뀌면 각각 정확히 1건씩 잡힌다.
        let mut new = old.clone();
        new.level_common
            .push([("x".to_owned(), "6".to_owned())].into_iter().collect());
        new.rb.insert("0".to_owned(), (150, 80));
        let diff = diff_skill(&old, &new, 1, "테스트");
        let max_level_diffs = diff
            .fields
            .iter()
            .filter(|field| field.key.eq_ignore_ascii_case("maxLevel"))
            .count();
        assert_eq!(max_level_diffs, 1, "{diff:?}");
        let area = diff.find("area0").expect("area0 diff");
        assert_eq!(area.kind, ChangeKind::Changed);
    }
}
