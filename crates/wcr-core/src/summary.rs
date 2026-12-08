//! 요약문 확장 (CHR-08) — 원본 `SummaryParser.cs`, `Calculator.cs`, `Common/Text/Parser.cs`.
//!
//! 두 단계로 나눈다.
//!
//! 1. **값 치환** — 스킬 설명의 `#x`, `#cooltimeMS` 같은 토큰을 그 레벨의 값으로 바꾼다.
//!    원본 `SummaryParser`는 값을 `#c…#`로 감싸 색을 입힌 문자열을 만든다.
//! 2. **마크업 해석** — `#c`(주황)·`#fc0xAARRGGBB#`(지정색)·`#k`/`#`(색 닫기)·`#@id/w/h@`(인라인
//!    이미지)·`\n`을 [`RichText`]의 줄·조각으로 푼다(원본 `Text.Parser`).
//!
//! `wcr-render`는 이 조각들을 그대로 그리므로, 스킬/세트/아이템 설명의 색이 화면과 PNG에서 같다.
//!
//! # 원본과 같은 점
//!
//! * `#c`는 `SkillSummaryOrangeTextColor`(255,204,0), `#$g`는 `SkillHighlightColor`(51,255,255),
//!   `#$x`는 `QuestBrushMap`(221,254,1).
//! * 색 스택: `#c`/`#$g`/`#$x`/`#fc…`는 밀어 넣고, `#k` 또는 `#`은 하나 닫는다. 스택이 비면
//!   기본색.
//! * `\n`은 줄바꿈, `\r`은 무시, `\c`는 무시, `\\`는 역슬래시.
//! * 값 계산은 `Calculator`의 부분집합: 숫자·`x`(레벨)·`+ - * /`·괄호·`u`(올림)·`d`(내림)·
//!   `min`·`logN`. 식 끝의 짝 없는 닫는 괄호는 원본처럼 무시한다.
//! * 값 해석에 실패한 토큰이 마크업 태그(`#c`·`#k`·`#$x`·`#fc…`)면 **원문을 남긴다** —
//!   지우면 색이 사라지고 남은 `#`이 다음 문장까지 물든다.
//! * `cooltimeMS`는 초 단위 소수 2자리, `…PerM`은 `%` 소수 1자리(옵션).
//!
//! # 원본과 다른 점(의도)
//!
//! * 값 뒤의 `%`를 **지우지 않는다**(원본은 강조 모드가 아니면 `addPercent`를 버려 `#x%`가
//!   `5`가 된다 — 문구가 어색해진다).
//! * `#[스킬ID]속성#`(다른 스킬 참조)은 참조 스킬을 찾는 함수를 넘겼을 때만 치환한다.
//!   없으면 원문을 남긴다. 값은 원본 `SkillPropertyResolver`처럼 **참조 스킬의 마스터 레벨**로
//!   계산한다(자기 참조만 지금 레벨).
//! * 인라인 이미지(`#@id/w/h@`)는 [`RichText::dropped_images`]로 세기만 한다. 글자 사이에
//!   그림을 끼우는 쪽은 [`crate::text::markup::parse_inline_with`]·[`crate::chara::tooltip::push_inline`]이다.
//! * `#t<id>#`(아이템 이름)는 [`NameResolver`]를 넘겼을 때만 치환한다.

use std::fmt::Write as _;

use crate::chara::skill::Skill;
pub use crate::text::markup::{
    GEAR_CYAN, ITEM_PRICE, InlineImage, NameResolver, NoNames, RichSpan, RichText, SCROLL_ENHANCE,
    SKILL_EXTRA, SKILL_HIGHLIGHT, SKILL_ORANGE, parse as parse_markup,
    parse_with as parse_markup_with,
};

// ---------------------------------------------------------------------------
// 값 치환 (SummaryParser)
// ---------------------------------------------------------------------------

/// 해석된 속성 값(원본 `ResolvedSkillProperty`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedProperty {
    /// 식(`level * 2` 같은 문자열).
    pub expression: String,
    /// 평가 레벨.
    pub level: i32,
}

/// 스킬 속성 원천(원본 `ISkillPropertyResolver`).
pub trait SkillPropertySource {
    /// `level`에서 속성 이름(대소문자 무시)의 식과 평가 레벨.
    ///
    /// 레벨을 함께 넘기는 이유: 원본 `TryResolve(name, skillId, skillLevel)`처럼 **요청한 레벨**의
    /// 값을 써야 한다. 예전에는 `Skill` 구현이 레벨을 1로 고정해 `&Skill`을 그대로 넘기면
    /// `_level` 인자가 무시됐다(교차 리뷰 결함).
    fn resolve(&self, level: i32, name: &str) -> Option<ResolvedProperty>;

    /// 다른 스킬의 속성(`#[스킬ID]속성` 참조 — 원본 `TryResolve(candidate, skillId, null)`).
    ///
    /// 원본 `SkillPropertyResolver.TryResolve`는 **다른 스킬** 참조를 그 스킬의 마스터 레벨로
    /// 계산한다(`target.GetCommon(target.MaxLevel)` — "어느 레벨을 쓸지 알 수 없어 항상 마스터
    /// 레벨"). 그래서 식만이 아니라 **평가 레벨**까지 돌려준다. 자기 참조는 원본처럼 지금 레벨을
    /// 쓴다(구현체가 판단한다).
    ///
    /// 기본 구현은 참조를 풀지 않는다(원문 유지).
    fn resolve_skill(&self, _level: i32, _skill_id: i32, _name: &str) -> Option<ResolvedProperty> {
        None
    }
}

impl SkillPropertySource for Skill {
    fn resolve(&self, level: i32, name: &str) -> Option<ResolvedProperty> {
        self.property(level, name)
            .map(|expression| ResolvedProperty { expression, level })
    }
}

/// 레벨을 붙인 해석기.
#[derive(Debug, Clone, Copy)]
pub struct LevelSkillSource<'a> {
    /// 스킬.
    pub skill: &'a Skill,
    /// 평가 레벨.
    pub level: i32,
}

impl SkillPropertySource for LevelSkillSource<'_> {
    fn resolve(&self, _level: i32, name: &str) -> Option<ResolvedProperty> {
        // 이 래퍼는 **들고 있는 레벨**이 정본이다(카드가 다음 레벨 문구를 볼 때 레벨이 다르다).
        self.skill
            .property(self.level, name)
            .map(|expression| ResolvedProperty {
                expression,
                level: self.level,
            })
    }
}

/// 요약문 옵션(원본 `SkillSummaryOptions`).
#[derive(Debug, Clone, Copy)]
pub struct SummaryOptions {
    /// `cooltimeMS`를 초로 바꾼다(기본 참).
    pub convert_cooltime_ms: bool,
    /// `…PerM`을 `%`로 바꾼다(기본 참).
    pub convert_per_m: bool,
    /// 계산 실패를 `NaN`으로 둔다(아니면 원문 유지).
    pub ignore_eval_error: bool,
    /// `\n`에서 색을 닫는다.
    pub end_color_on_new_line: bool,
}

impl Default for SummaryOptions {
    fn default() -> Self {
        Self {
            convert_cooltime_ms: true,
            convert_per_m: true,
            ignore_eval_error: true,
            end_color_on_new_line: false,
        }
    }
}

/// 요약문 치환 파라미터(원본 `SummaryParams`).
///
/// 원본은 `#c`·`#$g`·`#$x`와 줄바꿈을 **문자열로 바꾸는** 표를 들고 다닌다(텍스트·HTML·UI).
/// Rust 카드 IR은 색을 [`crate::text::markup`]이 해석하므로 이 표는 **원문 유지/변환 규칙**을
/// 그대로 보관하는 용도다(HTML 내보내기·텍스트 덤프가 쓴다).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SummaryParams {
    /// `\r` 대체 문자열(원본 `R`).
    pub r: Option<String>,
    /// `\n` 대체 문자열(원본 `N`).
    pub n: String,
    /// `#c` 대체(원본 `CStart`).
    pub c_start: String,
    /// 색 닫기 `#` 대체(원본 `CEnd`).
    pub c_end: String,
    /// `#$g` 대체(원본 `GStart`).
    pub g_start: String,
    /// `#$g` 닫기.
    pub g_end: String,
    /// `#$x` 대체(원본 `XStart`).
    pub x_start: String,
    /// `#$x` 닫기.
    pub x_end: String,
    /// 괄호 아이콘(원본 `BracketIcon`).
    pub bracket_icon: Option<String>,
    /// 왼쪽 화살표 아이콘.
    pub arrow_left_icon: Option<String>,
    /// 오른쪽 화살표 아이콘.
    pub arrow_right_icon: Option<String>,
}

impl SummaryParams {
    /// 원본 `SummaryParams.Default`(아이콘까지).
    #[must_use]
    pub fn default_with_icons() -> Self {
        Self {
            bracket_icon: Some(" #@0/8/9@ ".to_owned()),
            arrow_left_icon: Some("#@1/14/9@".to_owned()),
            arrow_right_icon: Some("#@2/17/9@".to_owned()),
            ..Self::text()
        }
    }

    /// 원본 `SummaryParams.Text`(마크업을 그대로 둔다).
    #[must_use]
    pub fn text() -> Self {
        Self {
            r: Some("\r".to_owned()),
            n: "\n".to_owned(),
            c_start: "#c".to_owned(),
            c_end: "#".to_owned(),
            g_start: "#$g".to_owned(),
            g_end: "#".to_owned(),
            x_start: "#$x".to_owned(),
            x_end: "#".to_owned(),
            bracket_icon: None,
            arrow_left_icon: None,
            arrow_right_icon: None,
        }
    }

    /// 원본 `SummaryParams.Html`.
    #[must_use]
    pub fn html() -> Self {
        Self {
            r: None,
            n: "<br />".to_owned(),
            c_start: "<span style=\"font-weight:bold; color:orange;\">".to_owned(),
            c_end: "</span>".to_owned(),
            g_start: "<span style=\"font-weight:bold; color:#3f0;\">".to_owned(),
            g_end: "</span>".to_owned(),
            x_start: "<span style=\"font-weight:bold; color:#ddfe01;\">".to_owned(),
            x_end: "</span>".to_owned(),
            bracket_icon: None,
            arrow_left_icon: None,
            arrow_right_icon: None,
        }
    }
}

impl Default for SummaryParams {
    fn default() -> Self {
        Self::text()
    }
}

/// 원본 `SummaryParser.GetSkillSummary(string, level, resolver, param)`.
///
/// `#속성` 토큰을 값으로 바꾸고, 값을 `#c…#`로 감싼 마크업 문자열을 돌려준다.
/// `#c`·`#fc…` 같은 태그는 그대로 남아 [`parse_markup`]이 해석한다.
#[must_use]
pub fn substitute(
    input: &str,
    level: i32,
    source: Option<&dyn SkillPropertySource>,
    options: SummaryOptions,
) -> String {
    let chars: Vec<char> = input.chars().collect();
    let mut out = String::new();
    let mut index = 0_usize;
    let mut no_close_from = usize::MAX;
    // 열려 있는 색의 수(`#c`·`#$g`·`#$x`·`#fc…`를 지나온 횟수에서 닫는 `#`을 뺀 값). 0이면 색이
    // 닫혀 있다. 열려 있으면 닫는 `#` 뒤에 영문이 와도 `#`을 지켜야 한다(`#c10%#HP 회복`).
    // 예전에는 `bool` 하나라 중첩 색(`#cA#cB#C#D`)에서 첫 `#` 뒤 상태가 닫혀 `D`가 사라졌다.
    // 폰트 태그(`#$^b`·`#$$`)는 색을 건드리지 않는다.
    let mut color_depth = 0_usize;
    while index < chars.len() {
        let ch = chars[index];
        if ch != '#' {
            out.push(ch);
            index += 1;
            continue;
        }
        // 1. 다른 스킬 참조(`#[id]prop`) — 해석기를 주지 않았으면 원문 유지.
        if let Some((end, skill_id, property)) = read_reference(&chars, index) {
            match resolve_reference(level, source, skill_id, &property, options) {
                ReferenceResolution::Value(value) => {
                    let percent = chars.get(end) == Some(&'%');
                    let _ = write!(out, "#c{value}{}#", if percent { "%" } else { "" });
                    index = end + usize::from(percent);
                    continue;
                }
                ReferenceResolution::KeepRaw => {
                    out.extend(chars[index..end].iter());
                    index = end;
                    continue;
                }
            }
        }
        // 2. 아이템 이름 태그(`#t<id>#`)는 마크업 파서가 푼다 — 원문 유지.
        if let Some(end) = item_name_tag_end(&chars, index) {
            out.extend(chars[index..end].iter());
            index = end;
            continue;
        }
        // 3. 명시적 비-c/k 태그(`#$…`·`#fc…#`)는 마크업 파서 몫 — 원문 유지.
        if let Some((end, change)) = explicit_non_ck_tag_end(&chars, index, color_depth == 0) {
            // 형식이 깨진 `#fc`(닫는 `#`이 없다)이면 `end == index + 1`이라 `#`만 지운다(원본과 같다).
            if end > index + 1 {
                out.extend(chars[index..end].iter());
            }
            match change {
                TagColor::Open => color_depth += 1,
                TagColor::Close => color_depth = color_depth.saturating_sub(1),
                // 폰트 태그·형식이 깨진 태그는 색 상태를 그대로 둔다.
                TagColor::Keep => {}
            }
            index = end;
            continue;
        }
        let token_start = index + 1;
        let token_end = property_token_end(&chars, token_start);
        if token_end == token_start {
            // 맨 `#`은 스택이 비어 있으면 `#c`처럼 열고, 열려 있으면 닫는다(원본 `Text.Parser`).
            out.push('#');
            if color_depth == 0 {
                color_depth = 1;
            } else {
                color_depth -= 1;
            }
            index += 1;
            continue;
        }
        // 4. 속성 치환을 `#c`/`#k` 판정보다 먼저 시도한다(`#cooltime#`, `#cr#%` 치환).
        //    단, 1글자 `c`/`k` 속성은 명시적 `#c`/`#k` 마크업을 이기지 않는다.
        let token: String = chars[token_start..token_end].iter().collect();
        match resolve_longest(&token, level, source, options) {
            Resolution::Value { value, matched }
                if !(matched == 1 && matches!(chars[token_start], 'c' | 'k')) =>
            {
                // 원본은 **맞은 접두까지만** 소비한다(`#x2`는 `x` 뒤의 `2`를 남긴다).
                let after = token_start + matched;
                let percent = chars.get(after) == Some(&'%');
                let _ = write!(out, "#c{value}{}#", if percent { "%" } else { "" });
                index = after + usize::from(percent);
                continue;
            }
            Resolution::EvalFailed { matched }
                if !options.ignore_eval_error
                    && !(matched == 1 && matches!(chars[token_start], 'c' | 'k')) =>
            {
                // 계산 실패를 숨기지 않기로 했으면 **원문을 남긴다**(예전에는 토큰을 지웠다).
                out.extend(chars[index..token_start + matched].iter());
                index = token_start + matched;
                continue;
            }
            _ => {}
        }
        // 전역 변수(`comboConAran` → `aranComboCon`).
        if token.eq_ignore_ascii_case("comboConAran")
            && let Some(source) = source
            && let Some(resolved) = source.resolve(level, "aranComboCon")
        {
            match evaluate(&resolved.expression, resolved.level) {
                Some(value) => {
                    let value = format_value(value, "aranComboCon", options);
                    let percent = chars.get(token_end) == Some(&'%');
                    let _ = write!(out, "#c{value}{}#", if percent { "%" } else { "" });
                    index = token_end + usize::from(percent);
                }
                None if options.ignore_eval_error => {
                    let percent = chars.get(token_end) == Some(&'%');
                    let _ = write!(out, "#cNaN{}#", if percent { "%" } else { "" });
                    index = token_end + usize::from(percent);
                }
                None => {
                    out.extend(chars[index..token_end].iter());
                    index = token_end;
                }
            }
            continue;
        }
        // 5. `#c`/`#k` 마크업 태그 판정(닫히는 `#cfoo bar#` 포함).
        if let Some((end, change)) = ck_markup_tag_end(
            &chars,
            index,
            token_end,
            level,
            source,
            options,
            &mut no_close_from,
        ) {
            out.extend(chars[index..end].iter());
            match change {
                TagColor::Open => color_depth += 1,
                TagColor::Close => color_depth = color_depth.saturating_sub(1),
                TagColor::Keep => {}
            }
            index = end;
            continue;
        }
        if color_depth > 0 {
            // 닫는 `#`이 먼저다 — 토큰은 다음 반복에서 글자로 나간다(원본 `beginC` 분기).
            out.push('#');
            color_depth -= 1;
            index += 1;
            continue;
        }
        if token.chars().all(|ch| ch.is_ascii_digit()) {
            // 해석하지 못한 숫자 토큰은 그대로 둔다(원본과 같다).
            out.push_str(&token);
        }
        index = token_end;
    }
    let mut text = out.replace('\t', "");
    // 원본 `Regex.Replace(…, @"(\\r|\\n)+$", "")` — 끝의 **이스케이프** 개행(`\r`·`\n` 두 글자)을
    // 지운다. 실제 개행 문자는 남긴다(원본도 남긴다 — 마크업이 줄바꿈으로 쓴다).
    while text.ends_with("\\r") || text.ends_with("\\n") {
        text.truncate(text.len() - 2);
    }
    text
}

enum ReferenceResolution {
    Value(String),
    KeepRaw,
}

/// `#[스킬ID]속성` 참조를 값으로 푼다. 해석기가 없으면 `KeepRaw`, 계산 실패는 `ignore_eval_error`를 따른다.
fn resolve_reference(
    level: i32,
    source: Option<&dyn SkillPropertySource>,
    skill_id: i32,
    property: &str,
    options: SummaryOptions,
) -> ReferenceResolution {
    let Some(resolved) = source.and_then(|source| source.resolve_skill(level, skill_id, property))
    else {
        return ReferenceResolution::KeepRaw;
    };
    match evaluate(&resolved.expression, resolved.level) {
        Some(value) => ReferenceResolution::Value(format_value(value, property, options)),
        None if options.ignore_eval_error => ReferenceResolution::Value("NaN".to_owned()),
        None => ReferenceResolution::KeepRaw,
    }
}

/// 글 안의 `#[스킬ID]속성` 참조 목록(중복 없음, 등장 순서).
///
/// 앱이 참조 스킬 노드를 미리 열어 해석기를 만들 때 쓴다(`wcr-core`는 다른 WZ를 열지 않는다).
#[must_use]
pub fn referenced_skills(input: &str) -> Vec<(i32, String)> {
    let chars: Vec<char> = input.chars().collect();
    let mut out: Vec<(i32, String)> = Vec::new();
    let mut index = 0_usize;
    while index < chars.len() {
        if chars[index] == '#'
            && let Some((end, skill_id, property)) = read_reference(&chars, index)
        {
            if !out
                .iter()
                .any(|(id, name)| *id == skill_id && name.eq_ignore_ascii_case(&property))
            {
                out.push((skill_id, property));
            }
            index = end;
            continue;
        }
        index += 1;
    }
    out
}

/// 속성 이름 토큰의 끝 — 영문·숫자·`_`가 이어지는 곳까지(원본 `ReadPropertyLength`).
fn property_token_end(chars: &[char], start: usize) -> usize {
    let mut end = start;
    while end < chars.len() && (chars[end].is_ascii_alphanumeric() || chars[end] == '_') {
        end += 1;
    }
    end
}

/// 속성 해석 결과.
enum Resolution {
    /// 값을 찾았다(값, 맞은 접두 길이).
    Value { value: String, matched: usize },
    /// 속성은 찾았는데 계산이 실패했다(맞은 접두 길이).
    EvalFailed { matched: usize },
    /// 속성이 아니다.
    Unknown,
}

/// 가장 긴 해석 가능한 접두의 (값, 접두 길이).
fn resolve_longest(
    token: &str,
    level: i32,
    source: Option<&dyn SkillPropertySource>,
    options: SummaryOptions,
) -> Resolution {
    let Some(source) = source else {
        return Resolution::Unknown;
    };
    for length in (1..=token.len()).rev() {
        if !token.is_char_boundary(length) {
            continue;
        }
        let candidate = &token[..length];
        if let Some(resolved) = source.resolve(level, candidate) {
            return match evaluate(&resolved.expression, resolved.level) {
                Some(value) => Resolution::Value {
                    value: format_value(value, candidate, options),
                    matched: length,
                },
                None if options.ignore_eval_error => Resolution::Value {
                    value: "NaN".to_owned(),
                    matched: length,
                },
                None => Resolution::EvalFailed { matched: length },
            };
        }
    }
    Resolution::Unknown
}

/// `#t<id>#`(아이템 이름) 태그의 끝 위치(없으면 `None`).
fn item_name_tag_end(chars: &[char], start: usize) -> Option<usize> {
    if chars.get(start) != Some(&'#') || chars.get(start + 1) != Some(&'t') {
        return None;
    }
    let mut cursor = start + 2;
    let digits_start = cursor;
    while cursor < chars.len() && chars[cursor].is_ascii_digit() {
        cursor += 1;
    }
    if cursor == digits_start || chars.get(cursor) != Some(&'#') {
        return None;
    }
    Some(cursor + 1)
}

/// `#c`/`#k` 태그가 **속성 이름의 접두**가 아닌가.
///
/// `#cooltime`·`#cr%`처럼 소문자로 이어지는 토큰은 마크업 태그가 아니라 해석에 실패한 속성
/// 이름이다. 예전에는 `#c`+`r%`로 쪼개 닫히지 않은 주황색 태그를 넣었다(교차 리뷰 결함).
fn continues_identifier(chars: &[char], index: usize) -> bool {
    matches!(chars.get(index), Some(ch) if ch.is_ascii_lowercase() || *ch == '_')
}

/// `#`(start) 뒤가 닫는 `#`/`#k`를 가진 색 구간(`#cfoo#bar`, `#cfoo bar#`)인지 판정한다.
fn has_closing_color_marker(
    chars: &[char],
    from: usize,
    token_end: usize,
    level: i32,
    source: Option<&dyn SkillPropertySource>,
    options: SummaryOptions,
    no_close_from: &mut usize,
) -> bool {
    if from >= *no_close_from {
        return false;
    }
    let mut cursor = from;
    let mut nested_depth = 0_usize;
    while cursor < chars.len() {
        if chars[cursor] != '#' {
            cursor += 1;
            continue;
        }
        if let Some((end, _, _)) = read_reference(chars, cursor) {
            cursor = end;
            continue;
        }
        if let Some(end) = item_name_tag_end(chars, cursor) {
            cursor = end;
            continue;
        }
        if let Some((end, change)) = explicit_non_ck_tag_end(chars, cursor, false) {
            match change {
                TagColor::Open => nested_depth += 1,
                TagColor::Close => nested_depth = nested_depth.saturating_sub(1),
                TagColor::Keep => {}
            }
            cursor = end;
            continue;
        }
        let next_start = cursor + 1;
        let next_end = property_token_end(chars, next_start);
        if next_end > next_start {
            let token: String = chars[next_start..next_end].iter().collect();
            let resolved_len = match resolve_longest(&token, level, source, options) {
                Resolution::Value { matched, .. } | Resolution::EvalFailed { matched }
                    if !(matched == 1 && matches!(chars[next_start], 'c' | 'k')) =>
                {
                    Some(matched)
                }
                _ => None,
            };
            if let Some(matched) = resolved_len {
                let after = next_start + matched;
                let percent = usize::from(chars.get(after) == Some(&'%'));
                cursor = after + percent;
                continue;
            }
            if token.eq_ignore_ascii_case("comboConAran")
                && source
                    .and_then(|source| source.resolve(level, "aranComboCon"))
                    .is_some()
            {
                let percent = usize::from(chars.get(next_end) == Some(&'%'));
                cursor = next_end + percent;
                continue;
            }
            if chars[next_start] == 'k' && !continues_identifier(chars, next_start + 1) {
                if nested_depth == 0 {
                    return true;
                }
                nested_depth -= 1;
                cursor = next_start + 1;
                continue;
            }
            if chars[next_start] == 'c' && !continues_identifier(chars, next_start + 1) {
                nested_depth += 1;
                cursor = next_start + 1;
                continue;
            }
            // `#cfoo#bar`처럼 토큰 직후에 오는 `#`은 닫는 `#`이다.
            if cursor == token_end && nested_depth == 0 {
                return true;
            }
            // `#nope`처럼 식별자로 이어지는 미확인 `#`은 닫는 `#`으로 보지 않고 건너뛴다.
            cursor = next_end;
            continue;
        }
        // 단독 `#` 또는 비식별자 뒤 `#`은 닫는 `#`이다.
        if nested_depth == 0 {
            return true;
        }
        nested_depth -= 1;
        cursor += 1;
    }
    *no_close_from = (*no_close_from).min(from);
    false
}

/// 마크업 태그가 색 스택에 하는 일.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TagColor {
    /// 색을 연다(`#c`·`#$g`·`#fc…#`).
    Open,
    /// 색을 닫는다(`#k`).
    Close,
    /// 색과 무관하다(`#$^b`·`#$$` 폰트 태그, 형식이 깨진 태그).
    Keep,
}

/// `#$…`·`#fc…#`처럼 `c`/`k`가 아닌 명시적 마크업 태그.
fn explicit_non_ck_tag_end(
    chars: &[char],
    start: usize,
    drop_malformed_fc_hash: bool,
) -> Option<(usize, TagColor)> {
    if chars.get(start) != Some(&'#') {
        return None;
    }
    match chars.get(start + 1)? {
        '$' if start + 2 < chars.len() => {
            // `#$^<폰트>`는 네 글자(폰트 — 색 상태 유지), 그 밖(`#$g`·`#$x`·`#$$`)은 세 글자다.
            // `#$$`는 폰트 태그고, `#$g`/`#$x`/`#$y`/`#$e`/`#$S`는 색을 연다(`markup.rs`와 같다).
            let key = chars[start + 2];
            if key == '^' && start + 3 < chars.len() {
                Some((start + 4, TagColor::Keep))
            } else if key == '$' {
                Some((start + 3, TagColor::Keep))
            } else {
                Some((start + 3, TagColor::Open))
            }
        }
        'f' if chars.get(start + 2) == Some(&'c') => {
            let mut cursor = start + 3;
            if chars.get(cursor) == Some(&'0') && chars.get(cursor + 1) == Some(&'x') {
                cursor += 2;
            }
            let hex_start = cursor;
            while cursor < chars.len()
                && cursor - hex_start < 8
                && chars[cursor].is_ascii_hexdigit()
            {
                cursor += 1;
            }
            if cursor - hex_start == 8 && chars.get(cursor) == Some(&'#') {
                Some((cursor + 1, TagColor::Open))
            } else if drop_malformed_fc_hash {
                // 형식이 아니다 — 태그로 보지 않고 원문을 지킨다.
                let limit = (start + 16).min(chars.len());
                let end = chars[start + 1..limit]
                    .iter()
                    .position(|ch| *ch == '#')
                    .map_or(start + 1, |offset| start + 1 + offset + 1);
                Some((end, TagColor::Keep))
            } else {
                None
            }
        }
        _ => None,
    }
}

/// `#c`/`#k` 마크업 태그 판정(속성 해석이 먼저 시도된 뒤 호출된다).
fn ck_markup_tag_end(
    chars: &[char],
    start: usize,
    token_end: usize,
    level: i32,
    source: Option<&dyn SkillPropertySource>,
    options: SummaryOptions,
    no_close_from: &mut usize,
) -> Option<(usize, TagColor)> {
    if chars.get(start) != Some(&'#') {
        return None;
    }
    match chars.get(start + 1)? {
        'c' if !continues_identifier(chars, start + 2)
            || has_closing_color_marker(
                chars,
                start + 2,
                token_end,
                level,
                source,
                options,
                no_close_from,
            ) =>
        {
            Some((start + 2, TagColor::Open))
        }
        'k' if !continues_identifier(chars, start + 2) => Some((start + 2, TagColor::Close)),
        _ => None,
    }
}

/// `#[스킬ID]속성`을 읽는다(끝 위치, 스킬 ID, 속성 이름).
fn read_reference(chars: &[char], start: usize) -> Option<(usize, i32, String)> {
    if chars.get(start + 1) != Some(&'[') {
        return None;
    }
    let mut cursor = start + 2;
    let id_start = cursor;
    while cursor < chars.len() && chars[cursor].is_ascii_digit() {
        cursor += 1;
    }
    if cursor == id_start || chars.get(cursor) != Some(&']') {
        return None;
    }
    let skill_id: i32 = chars[id_start..cursor]
        .iter()
        .collect::<String>()
        .parse()
        .ok()?;
    let property_start = cursor + 1;
    let mut property_end = property_start;
    while property_end < chars.len()
        && (chars[property_end].is_ascii_alphanumeric() || chars[property_end] == '_')
    {
        property_end += 1;
    }
    if property_end == property_start {
        return None;
    }
    let property: String = chars[property_start..property_end].iter().collect();
    Some((property_end, skill_id, property))
}

fn format_value(value: f64, property: &str, options: SummaryOptions) -> String {
    if options.convert_cooltime_ms && property.eq_ignore_ascii_case("cooltimeMS") {
        return format!("{:.2}", value / 1000.0);
    }
    if options.convert_per_m && property.to_ascii_lowercase().ends_with("perm") {
        return format!("{:.1}", value / 100.0);
    }
    crate::chara::value::format_float(value)
}

// ---------------------------------------------------------------------------
// 식 계산 (Calculator)
// ---------------------------------------------------------------------------

/// 식을 레벨 하나로 계산한다(원본 `Calculator.Parse(expr, level)`).
///
/// 지원: 숫자, `x`(레벨), `+ - * /`, 괄호, 단항 부호, `u`(올림), `d`(내림), `min(a,b)`, `logN(x)`.
#[must_use]
pub fn evaluate(expression: &str, level: i32) -> Option<f64> {
    let tokens = tokenize(expression)?;
    let mut parser = ExprParser {
        tokens: &tokens,
        index: 0,
        level: f64::from(level),
        depth: 0,
    };
    let value = parser.expression()?;
    // 원본은 식 끝의 **짝 없는 닫는 괄호**를 무시한다(`Calculator.Suffix`의 주석 — 스킬
    // 80003671·80003672·80003677의 식이 `…)`로 끝난다). 그대로 두면 그 스킬들이 NaN이 된다.
    while parser.peek() == Some(&Token::Close) {
        parser.index += 1;
    }
    (parser.index == tokens.len() && value.is_finite()).then_some(value)
}

/// 식 재귀 깊이 상한.
///
/// 원본 C#은 스택으로 후위식을 계산해 깊이 제한이 없다. 우리는 재귀 하강 파서라서
/// `"(".repeat(20_000)` 같은 입력이 **스택 오버플로(SIGABRT)**가 된다(교차 리뷰 재현).
/// 실제 스킬식은 깊이 10을 넘지 않으므로 64에서 끊어도 잃는 것이 없다.
const MAX_EXPR_DEPTH: usize = 64;

#[derive(Debug, Clone, PartialEq)]
enum Token {
    Number(f64),
    Ident(String),
    Plus,
    Minus,
    Star,
    Slash,
    Percent,
    Open,
    Close,
    Comma,
}

fn tokenize(expression: &str) -> Option<Vec<Token>> {
    let chars: Vec<char> = expression.chars().collect();
    let mut tokens = Vec::new();
    let mut index = 0_usize;
    while index < chars.len() {
        let ch = chars[index];
        match ch {
            ' ' | '\t' => index += 1,
            '+' => {
                tokens.push(Token::Plus);
                index += 1;
            }
            '-' => {
                tokens.push(Token::Minus);
                index += 1;
            }
            '*' => {
                tokens.push(Token::Star);
                index += 1;
            }
            '/' => {
                tokens.push(Token::Slash);
                index += 1;
            }
            '%' => {
                // 원본 Lexer는 `%`를 무시했지만, 그러면 `10 % -3`이 `10 - 3` = 7이 된다
                // (교차 리뷰 재현). 나머지 연산자로 읽는다.
                tokens.push(Token::Percent);
                index += 1;
            }
            '(' => {
                tokens.push(Token::Open);
                index += 1;
            }
            ')' => {
                tokens.push(Token::Close);
                index += 1;
            }
            ',' => {
                tokens.push(Token::Comma);
                index += 1;
            }
            '.' => return None,
            digit if digit.is_ascii_digit() => {
                let start = index;
                let mut seen_dot = false;
                while index < chars.len() {
                    let current = chars[index];
                    if current.is_ascii_digit() {
                        index += 1;
                    } else if current == '.' && !seen_dot {
                        seen_dot = true;
                        index += 1;
                    } else {
                        break;
                    }
                }
                let text: String = chars[start..index].iter().collect();
                let number: f64 = text.parse().ok()?;
                if !number.is_finite() {
                    return None;
                }
                tokens.push(Token::Number(number));
            }
            letter if letter.is_ascii_alphabetic() || letter == '_' => {
                let start = index;
                while index < chars.len()
                    && (chars[index].is_ascii_alphanumeric() || chars[index] == '_')
                {
                    index += 1;
                }
                tokens.push(Token::Ident(chars[start..index].iter().collect()));
            }
            _ => return None,
        }
    }
    Some(tokens)
}

struct ExprParser<'a> {
    tokens: &'a [Token],
    index: usize,
    level: f64,
    depth: usize,
}

impl ExprParser<'_> {
    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.index)
    }

    fn next(&mut self) -> Option<Token> {
        let token = self.tokens.get(self.index)?.clone();
        self.index += 1;
        Some(token)
    }

    /// 재귀 한 단계 들어간다(깊이 상한을 넘으면 `None`).
    fn enter(&mut self) -> Option<()> {
        self.depth += 1;
        (self.depth <= MAX_EXPR_DEPTH).then_some(())
    }

    fn leave(&mut self) {
        self.depth -= 1;
    }

    fn expression(&mut self) -> Option<f64> {
        let mut value = self.term()?;
        loop {
            match self.peek() {
                Some(Token::Plus) => {
                    self.index += 1;
                    value += self.term()?;
                }
                Some(Token::Minus) => {
                    self.index += 1;
                    value -= self.term()?;
                }
                _ => break,
            }
        }
        Some(value)
    }

    fn term(&mut self) -> Option<f64> {
        let mut value = self.unary()?;
        loop {
            match self.peek() {
                Some(Token::Star) => {
                    self.index += 1;
                    value *= self.unary()?;
                }
                Some(Token::Slash) => {
                    self.index += 1;
                    let divisor = self.unary()?;
                    if divisor == 0.0 {
                        return None;
                    }
                    value /= divisor;
                }
                Some(Token::Percent) => {
                    self.index += 1;
                    let divisor = self.unary()?;
                    if divisor == 0.0 {
                        return None;
                    }
                    value %= divisor;
                }
                _ => break,
            }
        }
        Some(value)
    }

    fn unary(&mut self) -> Option<f64> {
        self.enter()?;
        let value = match self.peek() {
            Some(Token::Minus) => {
                self.index += 1;
                Some(-self.unary()?)
            }
            Some(Token::Plus) => {
                self.index += 1;
                self.unary()
            }
            _ => self.primary(),
        };
        self.leave();
        value
    }

    fn primary(&mut self) -> Option<f64> {
        match self.next()? {
            Token::Number(value) => Some(value),
            Token::Open => {
                self.enter()?;
                let value = self.expression();
                self.leave();
                let value = value?;
                if self.next()? != Token::Close {
                    return None;
                }
                Some(value)
            }
            Token::Ident(name) => {
                let lower = name.to_ascii_lowercase();
                match lower.as_str() {
                    "x" => Some(self.level),
                    "y" | "z" | "w" => Some(0.0),
                    "u" | "d" | "min" => {
                        let args = self.arguments()?;
                        if !args.iter().all(|value| value.is_finite()) {
                            return None;
                        }
                        match (lower.as_str(), args.as_slice()) {
                            ("u", [value]) => Some(value.ceil()),
                            ("d", [value]) => Some(value.floor()),
                            ("min", [left, right]) => Some(left.min(*right)),
                            _ => None,
                        }
                    }
                    _ => {
                        let base: f64 = lower.strip_prefix("log")?.parse().ok()?;
                        // 밑이 1 이하면 원본은 `decimal` 캐스팅에서 예외가 나 **NaN**이 된다.
                        // 밑이 `inf`(`log1e309`)면 `Math.Log(x, inf)`가 0이 되어 버리므로 함께 막는다.
                        if !base.is_finite() || base <= 1.0 {
                            return None;
                        }
                        let args = self.arguments()?;
                        match args.as_slice() {
                            // `Math.Floor(Math.Log(1000, 10))`은 부동소수 오차로 2.9999999999999996이
                            // 되어 2가 된다(교차 리뷰 재현). 정확한 거듭제곱일 때만 반올림값을 쓰고,
                            // 아니면 내림한다 — 상향 epsilon은 `log2(2^40 - 1)`처럼 정수 바로 아래 값을
                            // 다음 정수로 올려 버린다(교차 리뷰 재현).
                            [value] if !value.is_finite() => None,
                            [value] if *value > 0.0 => {
                                let result = value.log(base);
                                let rounded = result.round();
                                // `powf`의 오차를 고려한 상대 허용치(≈ ulp 4개)다.
                                // `2^40 - 1`과 `2^40`의 차이(1/1.1e12)는 이 허용치보다 크다.
                                let tolerance = value.abs() * f64::EPSILON * 4.0;
                                if (base.powf(rounded) - value).abs() <= tolerance {
                                    Some(rounded)
                                } else {
                                    Some(result.floor())
                                }
                            }
                            [_] => Some(0.0),
                            _ => None,
                        }
                    }
                }
            }
            _ => None,
        }
    }

    fn arguments(&mut self) -> Option<Vec<f64>> {
        if self.next()? != Token::Open {
            return None;
        }
        self.enter()?;
        let mut args = Vec::new();
        if self.peek() == Some(&Token::Close) {
            self.index += 1;
            self.leave();
            return Some(args);
        }
        loop {
            match self.expression() {
                Some(value) => args.push(value),
                None => {
                    self.leave();
                    return None;
                }
            }
            match self.next()? {
                Token::Comma => continue,
                Token::Close => break,
                _ => {
                    self.leave();
                    return None;
                }
            }
        }
        self.leave();
        Some(args)
    }
}

#[cfg(test)]
mod tests {
    use super::{
        LevelSkillSource, NameResolver, NoNames, SKILL_ORANGE, SummaryOptions, evaluate,
        parse_markup_with, substitute,
    };
    use crate::chara::skill::Skill;
    use crate::tooltip::Color;
    use wcr_wz::WzNode;

    fn skill() -> Skill {
        let mut node = WzNode::directory("1001002");
        let mut common = WzNode::directory("common");
        common.push(WzNode::int("maxLevel", 20));
        common.push(WzNode::string("x", "x * 2"));
        common.push(WzNode::string("cooltimeMS", "1500"));
        common.push(WzNode::string("y", "x + 1"));
        node.push(common);
        Skill::from_node(1_001_002, &node)
    }

    #[test]
    fn calculator_handles_level_expressions() {
        assert_eq!(evaluate("x * 2", 3), Some(6.0));
        assert_eq!(evaluate("x + 1", 4), Some(5.0));
        assert_eq!(evaluate("min(3, x)", 5), Some(3.0));
        assert_eq!(evaluate("u(2.1)", 0), Some(3.0));
        assert_eq!(evaluate("d(2.9)", 0), Some(2.0));
        assert_eq!(evaluate("1 / 0", 0), None);
        assert_eq!(evaluate("bogus", 0), None);
    }

    #[test]
    fn substitute_replaces_tokens_and_keeps_percent() {
        let skill = skill();
        let source = LevelSkillSource {
            skill: &skill,
            level: 3,
        };
        let text = substitute(
            "#x%의 데미지, 쿨타임 #cooltimeMS초",
            3,
            Some(&source),
            SummaryOptions::default(),
        );
        assert_eq!(text, "#c6%#의 데미지, 쿨타임 #c1.50#초");
    }

    #[test]
    fn unknown_token_is_dropped_unless_numeric() {
        let skill = skill();
        let source = LevelSkillSource {
            skill: &skill,
            level: 1,
        };
        assert_eq!(
            substitute(
                "공격력 #nope 증가",
                1,
                Some(&source),
                SummaryOptions::default()
            ),
            "공격력  증가"
        );
        assert_eq!(
            substitute(
                "공격력 #123 증가",
                1,
                Some(&source),
                SummaryOptions::default()
            ),
            "공격력 123 증가"
        );
    }

    #[test]
    fn markup_color_stack_matches_upstream() {
        let rich = parse_markup_with(
            "#c주황# 흰색 #fc0xFFFF0000#빨강# 끝 #@0/10/10@",
            Color::WHITE,
            &NoNames,
        );
        let line = &rich.lines[0];
        assert_eq!(line[0].text, "주황");
        assert_eq!(line[0].color, SKILL_ORANGE);
        assert_eq!(line[1].text, " 흰색 ");
        assert_eq!(line[1].color, Color::WHITE);
        assert_eq!(line[2].text, "빨강");
        assert_eq!(line[2].color, Color::rgb(255, 0, 0));
        assert!(line[3].text.contains("끝"));
        assert_eq!(rich.dropped_images(), 1);
    }

    #[test]
    fn newlines_split_lines() {
        let rich = parse_markup_with("첫줄\n둘째\\r줄", Color::WHITE, &NoNames);
        assert_eq!(rich.plain_text(), "첫줄\n둘째줄");
    }

    #[test]
    fn item_name_tag_uses_resolver() {
        struct Names;
        impl NameResolver for Names {
            fn item_name(&self, id: i32) -> Option<String> {
                (id == 2_000_000).then(|| "빨간 포션".to_owned())
            }
        }
        let rich = parse_markup_with("#t2000000#을 사용한다", Color::WHITE, &Names);
        assert_eq!(rich.plain_text(), "빨간 포션을 사용한다");
    }

    /// 실데이터 회귀: `String.wz`의 스킬 문구 5,333건이 `#c`를 쓰고, 예전 `substitute`는 그것을
    /// 지워 색을 없애고 뒤 문장까지 물들였다.
    #[test]
    fn markup_color_tag_survives_substitution() {
        let options = SummaryOptions::default();
        // 값이 없는 태그는 그대로 남는다(짝이 맞는 문장).
        assert_eq!(
            substitute("#c공격력 증가#", 1, None, options),
            "#c공격력 증가#"
        );
        assert_eq!(substitute("a#k b", 1, None, options), "a#k b");

        let skill = skill();
        let source = LevelSkillSource {
            skill: &skill,
            level: 3,
        };
        let text = substitute("#c#x%# 증가", 3, Some(&source), options);
        assert!(text.starts_with("#c"), "색 태그가 사라졌다: {text:?}");
        // 마크업으로 풀면 강조 구간만 주황이고 뒤 문장은 기본색이어야 한다.
        let rich = parse_markup_with(&text, Color::WHITE, &NoNames);
        assert_eq!(rich.plain_text(), "6% 증가");
        let line = &rich.lines[0];
        assert_eq!(line[0].text, "6%");
        assert_eq!(line[0].color, SKILL_ORANGE);
        let tail = line.last().expect("끝 조각");
        assert_eq!(tail.color, Color::WHITE, "뒤 문장까지 물들었다: {line:?}");
    }

    #[test]
    fn fixed_color_tag_survives_substitution() {
        let text = substitute("#fc0xFFFF0000#빨강# 끝", 1, None, SummaryOptions::default());
        assert_eq!(text, "#fc0xFFFF0000#빨강# 끝");
        let rich = parse_markup_with(&text, Color::WHITE, &NoNames);
        assert_eq!(rich.lines[0][0].color, Color::rgb(255, 0, 0));
        assert_eq!(rich.plain_text(), "빨강 끝");
        // 형식이 깨진 `#fc`는 원본처럼 `#`만 사라지고 나머지가 글자로 남는다.
        assert_eq!(
            substitute("#fc0xFFFF00", 1, None, SummaryOptions::default()),
            "fc0xFFFF00"
        );
    }

    /// 원본은 가장 긴 **접두**만 값으로 바꾸고 토큰의 나머지를 글자로 남긴다(`#x2` → 값 + "2").
    #[test]
    fn resolved_prefix_keeps_the_rest_of_the_token() {
        let skill = skill();
        let source = LevelSkillSource {
            skill: &skill,
            level: 3,
        };
        assert_eq!(
            substitute("#x2", 3, Some(&source), SummaryOptions::default()),
            "#c6#2"
        );
        assert_eq!(
            substitute("#cooltimeMS0", 3, Some(&source), SummaryOptions::default()),
            "#c1.50#0"
        );
    }

    /// 원본 `Calculator`는 식 끝의 짝 없는 닫는 괄호를 무시한다(스킬 80003671·2·7).
    #[test]
    fn trailing_closing_bracket_is_ignored_but_inner_ones_are_not() {
        assert_eq!(evaluate("x * 2)", 3), Some(6.0));
        assert_eq!(evaluate("x)", 4), Some(4.0));
        assert_eq!(evaluate("1)+(2)", 0), None);
        assert_eq!(evaluate("(x + 1)", 2), Some(3.0));
        assert_eq!(evaluate("1 +)", 0), None);
        assert_eq!(evaluate(")", 0), None);
    }

    /// 밑이 1인 로그는 원본에서 `decimal` 범위를 넘어 NaN이 된다 — `inf`를 카드에 찍지 않는다.
    #[test]
    fn logarithm_with_base_one_is_nan() {
        assert_eq!(evaluate("log1(8)", 0), None);
        assert_eq!(evaluate("log0(8)", 0), None);
        assert_eq!(evaluate("log2(8)", 0), Some(3.0));
        assert_eq!(evaluate("log2(9)", 0), Some(3.0));
        assert_eq!(evaluate("log2(0)", 0), Some(0.0));
        assert_eq!(
            substitute("#x", 0, Some(&BrokenSource), SummaryOptions::default()),
            "#cNaN#"
        );
    }

    /// 원본은 끝의 **이스케이프** 개행(`\\r`·`\\n`)을 지운다. 실제 개행은 남긴다.
    #[test]
    fn trailing_escaped_newlines_are_trimmed() {
        let options = SummaryOptions::default();
        assert_eq!(
            substitute("공격력 증가\\r\\n", 1, None, options),
            "공격력 증가"
        );
        assert_eq!(
            substitute("공격력 증가\\n\\n", 1, None, options),
            "공격력 증가"
        );
        assert_eq!(substitute("공격력\n증가", 1, None, options), "공격력\n증가");
    }

    /// 계산이 실패하는 속성(`log1`)은 원본처럼 `NaN`이 된다.
    struct BrokenSource;
    impl super::SkillPropertySource for BrokenSource {
        fn resolve(&self, _level: i32, _name: &str) -> Option<super::ResolvedProperty> {
            Some(super::ResolvedProperty {
                expression: "log1(8)".to_owned(),
                level: 1,
            })
        }
    }

    /// 깊은 중첩 식은 스택을 터뜨리지 않고 `None`이 된다(예전에는 `SIGABRT`).
    #[test]
    fn deeply_nested_expression_is_rejected_instead_of_overflowing() {
        let expression = format!("{}1{}", "(".repeat(20_000), ")".repeat(20_000));
        assert_eq!(evaluate(&expression, 0), None);
        let nested = format!("{}1{}", "(".repeat(20), ")".repeat(20));
        assert_eq!(evaluate(&nested, 0), Some(1.0));
    }

    /// `log10(1000)`은 부동소수 오차 때문에 2가 되었다(교차 리뷰 재현).
    #[test]
    fn logarithm_rounds_away_float_error() {
        assert_eq!(evaluate("log10(1000)", 0), Some(3.0));
        assert_eq!(evaluate("log10(100)", 0), Some(2.0));
        assert_eq!(evaluate("log2(1024)", 0), Some(10.0));
        assert_eq!(evaluate("log2(1000)", 0), Some(9.0));
        // 정수 바로 아래 값은 반올림하지 않는다(예전 `(result + epsilon).floor()`는 40으로 올렸다).
        assert_eq!(evaluate("log2(1099511627775)", 0), Some(39.0));
        assert_eq!(evaluate("log2(1099511627776)", 1), Some(40.0));
        assert_eq!(evaluate("log10(999999999999)", 0), Some(11.0));
    }

    /// `%`는 나머지다(예전에는 무시해 `10 % -3`이 `10 - 3` = 7이 됐다).
    #[test]
    fn percent_is_a_remainder_operator() {
        assert_eq!(evaluate("10 % 3", 0), Some(1.0));
        assert_eq!(evaluate("10 % -3", 0), Some(1.0));
        assert_eq!(evaluate("x % 2", 7), Some(1.0));
        assert_eq!(evaluate("10 % 0", 0), None);
    }

    /// 밑이 `inf`인 로그(`log1e309`)도 차단한다.
    #[test]
    fn logarithm_with_infinite_base_is_nan() {
        assert_eq!(evaluate("log1e309(8)", 0), None);
    }

    /// 닫는 `#` 뒤에 영문이 와도 색 태그를 지우지 않는다.
    #[test]
    fn closing_tag_before_english_text_is_kept() {
        let options = SummaryOptions::default();
        assert_eq!(
            substitute("#c10%#HP 회복", 1, None, options),
            "#c10%#HP 회복"
        );
        assert_eq!(
            substitute("#cHello#World", 1, None, options),
            "#cHello#World"
        );
    }

    /// 색을 여는 태그(`#$g`)와 폰트 태그(`#$^b`·`#$$`)를 구분한다.
    #[test]
    fn dollar_color_tags_open_and_font_tags_keep_the_state() {
        let options = SummaryOptions::default();
        // `#$g`는 색을 연다 — 뒤의 닫는 `#`과 `HP`가 남는다.
        assert_eq!(substitute("#$g10%#HP", 1, None, options), "#$g10%#HP");
        // `#$^b`는 폰트 태그다 — 열려 있던 색을 초기화하지 않는다.
        assert_eq!(substitute("#c10%#$^b#HP", 1, None, options), "#c10%#$^b#HP");
        assert_eq!(substitute("#c10%#$$H#P", 1, None, options), "#c10%#$$H#P");
    }

    /// 중첩 색에서 첫 닫는 `#` 뒤에도 색 상태가 남아 뒤 텍스트가 사라지지 않는다.
    #[test]
    fn nested_colors_keep_the_outer_state() {
        let text = substitute(
            "#c외부#fcFFFF0000#내부#바깥#HP",
            1,
            None,
            SummaryOptions::default(),
        );
        assert_eq!(text, "#c외부#fcFFFF0000#내부#바깥#HP");
        let rich = parse_markup_with(&text, Color::WHITE, &NoNames);
        assert_eq!(rich.plain_text(), "외부내부바깥HP");
    }

    /// 닫는 `#`이 있는 소문자 색 구간(`#cfoo#bar`)은 속성 토큰이 아니라 태그다.
    #[test]
    fn lowercase_color_span_is_not_a_property_token() {
        let text = substitute("#cfoo#bar", 1, None, SummaryOptions::default());
        assert_eq!(text, "#cfoo#bar");
        let rich = parse_markup_with(&text, Color::WHITE, &NoNames);
        assert_eq!(rich.plain_text(), "foobar");
        assert_eq!(rich.lines[0][0].color, SKILL_ORANGE);
        assert_eq!(rich.lines[0][1].color, Color::WHITE);
    }

    /// 아이템 이름 태그(`#t<id>#`)는 마크업 파서가 푼다 — 값 치환이 지우지 않는다.
    #[test]
    fn item_name_tag_survives_substitution() {
        assert_eq!(
            substitute("#t2000000# 사용", 1, None, SummaryOptions::default()),
            "#t2000000# 사용"
        );
    }

    /// 스킬 속성 `c`가 `#c` 마크업을 이기지 않는다(교차 리뷰 재현).
    #[test]
    fn skill_property_c_does_not_override_color_markup() {
        let mut node = WzNode::directory("1001002");
        let mut common = WzNode::directory("common");
        common.push(WzNode::string("c", "5"));
        node.push(common);
        let skill = Skill::from_node(1_001_002, &node);
        let source = LevelSkillSource {
            skill: &skill,
            level: 1,
        };
        assert_eq!(
            substitute(
                "#c공격력 증가#",
                1,
                Some(&source),
                SummaryOptions::default()
            ),
            "#c공격력 증가#"
        );
    }

    /// 계산 실패를 숨기지 않을 때는 실패한 토큰을 **원문으로** 남긴다.
    #[test]
    fn eval_error_keeps_the_token_when_not_ignored() {
        let options = SummaryOptions {
            ignore_eval_error: false,
            ..SummaryOptions::default()
        };
        assert_eq!(
            substitute("데미지 #bad%", 1, Some(&BrokenSource), options),
            "데미지 #bad%"
        );
    }

    /// `&Skill`을 그대로 넘겨도 `_level` 인자를 따른다(예전에는 레벨 1 고정).
    #[test]
    fn skill_source_uses_the_requested_level() {
        let skill = skill();
        assert_eq!(
            substitute("#x", 4, Some(&skill), SummaryOptions::default()),
            "#c8#"
        );
        assert_eq!(
            substitute("#x", 1, Some(&skill), SummaryOptions::default()),
            "#c2#"
        );
    }

    /// 미해석 속성 접두가 마크업 태그로 쪼개져 닫히지 않은 색을 넣지 않는다.
    #[test]
    fn unresolved_c_prefixed_token_does_not_open_a_color() {
        let text = substitute("#cooltime초", 1, None, SummaryOptions::default());
        assert_eq!(text, "초");
        let text = substitute("#cr%", 1, None, SummaryOptions::default());
        assert_eq!(text, "%");
    }

    #[test]
    fn multichar_c_k_properties_substitute_and_keep_single_letter_markup_priority() {
        let mut node = WzNode::directory("1001002");
        let mut common = WzNode::directory("common");
        common.push(WzNode::string("c", "99"));
        common.push(WzNode::string("k", "88"));
        common.push(WzNode::string("cooltime", "12"));
        common.push(WzNode::string("cr", "15"));
        common.push(WzNode::string("kb", "30"));
        node.push(common);
        let skill = Skill::from_node(1_001_002, &node);
        let source = LevelSkillSource {
            skill: &skill,
            level: 1,
        };
        let options = SummaryOptions::default();

        // 1글자 c/k 속성은 명시적 마크업을 덮어쓰지 않는다.
        assert_eq!(
            substitute("#c공격력#k", 1, Some(&source), options),
            "#c공격력#k"
        );
        // 다글자 c/k 시작 속성은 정상 치환된다.
        assert_eq!(
            substitute("#c#cooltime#초#", 1, Some(&source), options),
            "#c#c12##초#"
        );
        assert_eq!(
            substitute("#cooltime초", 1, Some(&source), options),
            "#c12#초"
        );
        assert_eq!(substitute("#cr%", 1, Some(&source), options), "#c15%#");
        assert_eq!(substitute("#kb", 1, Some(&source), options), "#c30#");
    }

    #[test]
    fn lowercase_color_span_with_spaces_keeps_c_and_closes_cleanly() {
        let text = substitute("#cfoo bar# baz", 1, None, SummaryOptions::default());
        assert_eq!(text, "#cfoo bar# baz");
        let rich = parse_markup_with(&text, Color::WHITE, &NoNames);
        assert_eq!(rich.plain_text(), "foo bar baz");
        assert_eq!(rich.lines[0][0].color, SKILL_ORANGE);
        assert_eq!(rich.lines[0][1].color, Color::WHITE);
    }

    #[test]
    fn summary_and_markup_boundary_closes_before_partial_tag_words() {
        for (raw, expected_plain) in [
            ("#c10%#times", "10%times"),
            ("#c주황#@foo", "주황@foo"),
            ("#c주황#fcat", "주황fcat"),
        ] {
            let sub = substitute(raw, 1, None, SummaryOptions::default());
            assert_eq!(sub, raw);
            let rich = parse_markup_with(&sub, Color::WHITE, &NoNames);
            assert_eq!(rich.plain_text(), expected_plain);
            assert_eq!(rich.lines[0][0].color, SKILL_ORANGE);
            assert_eq!(rich.lines[0][1].color, Color::WHITE);
        }
    }

    #[test]
    fn evaluate_rejects_non_finite_and_aligns_special_tokens() {
        use super::{ResolvedProperty, SkillPropertySource};
        assert_eq!(evaluate("1e308 * 10", 0), None);
        assert_eq!(evaluate(&"9".repeat(310), 0), None);
        assert_eq!(
            evaluate(
                "log2(9999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999)",
                0
            ),
            None
        );

        struct SpecialSource;
        impl SkillPropertySource for SpecialSource {
            fn resolve(&self, _level: i32, name: &str) -> Option<ResolvedProperty> {
                if name.eq_ignore_ascii_case("aranComboCon") {
                    Some(ResolvedProperty {
                        expression: "1 / 0".to_owned(),
                        level: 1,
                    })
                } else {
                    None
                }
            }

            fn resolve_skill(
                &self,
                _level: i32,
                skill_id: i32,
                name: &str,
            ) -> Option<ResolvedProperty> {
                if skill_id == 1001002 && name == "bad" {
                    Some(ResolvedProperty {
                        expression: "1 / 0".to_owned(),
                        level: 1,
                    })
                } else if skill_id == 1001002 && name == "ok" {
                    Some(ResolvedProperty {
                        expression: "25".to_owned(),
                        level: 1,
                    })
                } else {
                    None
                }
            }
        }

        let ignore_err = SummaryOptions {
            ignore_eval_error: true,
            ..SummaryOptions::default()
        };
        let keep_err = SummaryOptions {
            ignore_eval_error: false,
            ..SummaryOptions::default()
        };
        assert_eq!(
            substitute(
                "#comboConAran% #[1001002]bad% #[1001002]ok%",
                1,
                Some(&SpecialSource),
                ignore_err
            ),
            "#cNaN%# #cNaN%# #c25%#"
        );
        assert_eq!(
            substitute(
                "#comboConAran% #[1001002]bad% #[1001002]ok%",
                1,
                Some(&SpecialSource),
                keep_err
            ),
            "#comboConAran% #[1001002]bad% #c25%#"
        );
    }
}
