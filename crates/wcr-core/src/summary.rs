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
//!   없으면 원문을 남긴다.
//! * 인라인 이미지(`#@id/w/h@`)는 [`RichText::dropped_images`]로 세기만 하고 넣지 않는다
//!   (퀘스트 보상 아이콘은 Slice 3의 퀘스트 렌더러 몫).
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
    /// 속성 이름(대소문자 무시)의 식과 평가 레벨.
    fn resolve(&self, name: &str) -> Option<ResolvedProperty>;

    /// 명시 레벨로 속성을 찾는다(기본 구현은 [`Self::resolve`]에 위임).
    fn resolve_at(&self, name: &str, _level: i32) -> Option<ResolvedProperty> {
        self.resolve(name)
    }
}

impl SkillPropertySource for Skill {
    fn resolve(&self, name: &str) -> Option<ResolvedProperty> {
        self.resolve_at(name, 1)
    }

    fn resolve_at(&self, name: &str, level: i32) -> Option<ResolvedProperty> {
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
    fn resolve(&self, name: &str) -> Option<ResolvedProperty> {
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

/// 원본 `SummaryParser.GetSkillSummary(string, level, resolver, param)`.
///
/// `#속성` 토큰을 값으로 바꾸고, 값을 `#c…#`로 감싼 마크업 문자열을 돌려준다.
/// `#c`·`#fc…`·`#k`·`#t…#`·`#@…@` 같은 태그는 그대로 남아 [`parse_markup`]이 해석한다.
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
    let mut color_depth = 0_usize;
    while index < chars.len() {
        let ch = chars[index];
        if ch != '#' {
            out.push(ch);
            index += 1;
            continue;
        }
        // 1. 다른 스킬 참조(`#[id]prop`) — 원문 유지.
        if let Some((end, skill_id, property)) = read_reference(&chars, index) {
            let _ = (skill_id, property);
            out.extend(chars[index..end].iter());
            index = end;
            continue;
        }
        // 2. 명확한 마크업 태그(`#fc…#`, `#t<id>#`, `#@…@`, `#$<ch>`).
        if let Some((end, delta)) = explicit_markup_tag(&chars, index) {
            if end > index + 1 {
                out.extend(chars[index..end].iter());
            }
            color_depth = color_depth.saturating_add_signed(delta);
            index = end;
            continue;
        }
        let token_start = index + 1;
        let mut token_end = token_start;
        while token_end < chars.len()
            && (chars[token_end].is_ascii_alphanumeric() || chars[token_end] == '_')
        {
            token_end += 1;
        }
        if token_end == token_start {
            // 단독 `#`(색 닫기 또는 열기).
            out.push(ch);
            color_depth = if color_depth > 0 { color_depth - 1 } else { 1 };
            index += 1;
            continue;
        }
        let token: String = chars[token_start..token_end].iter().collect();

        // 3. `#k` 닫기 태그(단독 토큰일 때만 — `#knockback` 같은 속성을 자르지 않는다).
        if token == "k" && source.and_then(|s| s.resolve_at("k", level)).is_none() {
            out.push_str("#k");
            color_depth = color_depth.saturating_sub(1);
            index = token_end;
            continue;
        }

        // 4. `#c` 색 열기 태그 vs 속성 이름(`#c공격력#`, `#c10%#`, `#cMP 100#`, `#cooltime`).
        //    두 글자 이상 속성(`cooltime`, `cr` 등)이 먼저 맞으면 속성 치환을 우선하고,
        //    그렇지 않을 때 `#c` + (비ASCII/대문자/숫자/`#`) + 뒤에 닫는 `#`이 있으면 색 태그다.
        let is_c_color_shape = token == "c"
            || (token.starts_with('c')
                && chars
                    .get(token_start + 1)
                    .is_some_and(|next| next.is_ascii_uppercase() || next.is_ascii_digit()));
        if is_c_color_shape {
            let multi_char_prop = if token.len() >= 2 {
                resolve_longest(&token, level, source, options, 2)
            } else {
                ResolveOutcome::Missing
            };
            match multi_char_prop {
                ResolveOutcome::Value(value, matched) => {
                    let after = token_start + matched;
                    let percent = chars.get(after) == Some(&'%');
                    let _ = write!(out, "#c{value}{}#", if percent { "%" } else { "" });
                    index = after + usize::from(percent);
                    continue;
                }
                ResolveOutcome::KeepRaw(matched) => {
                    let after = token_start + matched;
                    out.extend(chars[index..after].iter());
                    index = after;
                    continue;
                }
                ResolveOutcome::Missing => {
                    let has_closing_hash = chars[index + 2..].contains(&'#');
                    let has_prop_c = source.and_then(|s| s.resolve_at("c", level)).is_some();
                    if has_closing_hash || !has_prop_c {
                        out.push_str("#c");
                        color_depth += 1;
                        index += 2;
                        continue;
                    }
                }
            }
        }

        // 5. 속성 토큰 치환(가장 긴 접두 우선).
        match resolve_longest(&token, level, source, options, 1) {
            ResolveOutcome::Value(value, matched) => {
                let after = token_start + matched;
                let percent = chars.get(after) == Some(&'%');
                let _ = write!(out, "#c{value}{}#", if percent { "%" } else { "" });
                index = after + usize::from(percent);
                continue;
            }
            ResolveOutcome::KeepRaw(matched) => {
                let after = token_start + matched;
                out.extend(chars[index..after].iter());
                index = after;
                continue;
            }
            ResolveOutcome::Missing => {}
        }

        // 6. 전역 변수(`comboConAran` → `aranComboCon`).
        if token.eq_ignore_ascii_case("comboConAran")
            && let Some(source) = source
            && let Some(resolved) = source.resolve_at("aranComboCon", level)
        {
            let value = evaluate(&resolved.expression, resolved.level).map_or_else(
                || format!("[{token}]"),
                |value| format_value(value, "aranComboCon", options),
            );
            let _ = write!(out, "#c{value}#");
            index = token_end;
            continue;
        }

        // 7. 열린 색 태그가 있고 속성이 아니면 `#`은 색 닫기다(`#c10%#HP 회복`, `#cHello#World`).
        if color_depth > 0 {
            out.push('#');
            color_depth -= 1;
            index += 1;
            continue;
        }

        // 8. 해석하지 못한 숫자 토큰은 그대로 둔다(원본과 같다). 그 밖의 미해석 속성은 비운다.
        if token.chars().all(|ch| ch.is_ascii_digit()) {
            out.push_str(&token);
        }
        index = token_end;
    }
    let mut text = out.replace('\t', "");
    // 원본 `Regex.Replace(…, @"(\\r|\\n)+$", "")` — 끝의 **이스케이프** 개행(`\r`·`\n` 두 글자)을
    // 지우되, `\\n`(역슬래시 자체가 이스케이프된 뒤의 `n`)은 건드리지 않는다.
    while ends_with_escaped_newline(&text) {
        text.truncate(text.len() - 2);
    }
    text
}

fn ends_with_escaped_newline(text: &str) -> bool {
    let bytes = text.as_bytes();
    let len = bytes.len();
    if len < 2 || !matches!(bytes[len - 1], b'r' | b'n') {
        return false;
    }
    let mut slashes = 0_usize;
    let mut cursor = len - 1;
    while cursor > 0 && bytes[cursor - 1] == b'\\' {
        slashes += 1;
        cursor -= 1;
    }
    slashes % 2 == 1
}

enum ResolveOutcome {
    Value(String, usize),
    KeepRaw(usize),
    Missing,
}

/// 가장 긴 해석 가능한 접두의 결과.
fn resolve_longest(
    token: &str,
    level: i32,
    source: Option<&dyn SkillPropertySource>,
    options: SummaryOptions,
    min_len: usize,
) -> ResolveOutcome {
    let Some(source) = source else {
        return ResolveOutcome::Missing;
    };
    for length in (min_len..=token.len()).rev() {
        if !token.is_char_boundary(length) {
            continue;
        }
        let candidate = &token[..length];
        if let Some(resolved) = source.resolve_at(candidate, level) {
            return match evaluate(&resolved.expression, resolved.level) {
                Some(value) => {
                    ResolveOutcome::Value(format_value(value, candidate, options), length)
                }
                None if options.ignore_eval_error => {
                    ResolveOutcome::Value("NaN".to_owned(), length)
                }
                None => ResolveOutcome::KeepRaw(length),
            };
        }
    }
    ResolveOutcome::Missing
}

/// `#`(start)부터 시작하는 명확한 마크업 태그의 `(끝 위치, 색 스택 변화량)`.
///
/// `#fc(0x)AARRGGBB#`, `#t<id>#`, `#@…@`, `#$<ch>`를 처리한다. 형식이 깨진 `#fc`는
/// `#`만 소비하고 나머지(`fc…`)를 글자로 남긴다(원본 `else idx++`).
fn explicit_markup_tag(chars: &[char], start: usize) -> Option<(usize, isize)> {
    if chars.get(start) != Some(&'#') {
        return None;
    }
    match chars.get(start + 1)? {
        '$' => {
            let key = *chars.get(start + 2)?;
            if key == '^' {
                let end = (start + 4).min(chars.len());
                Some((end, 0))
            } else if key == '$' {
                Some((start + 3, 0))
            } else {
                Some((start + 3, 1))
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
                Some((cursor + 1, 1))
            } else {
                // 형식이 아니다 — `#`만 소비한다(원본과 같다).
                Some((start + 1, 0))
            }
        }
        't' => {
            let mut cursor = start + 2;
            while cursor < chars.len() && chars[cursor].is_ascii_digit() {
                cursor += 1;
            }
            if cursor > start + 2 && chars.get(cursor) == Some(&'#') {
                Some((cursor + 1, 0))
            } else {
                None
            }
        }
        '@' => {
            let mut cursor = start + 2;
            while cursor < chars.len() {
                if chars[cursor] == '@' {
                    return Some((cursor + 1, 0));
                }
                cursor += 1;
            }
            None
        }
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

/// 식 중첩 깊이 상한(악의적/깨진 식에서 스택 오버플로 방지).
const MAX_EXPR_DEPTH: usize = 128;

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
    if !value.is_finite() {
        return None;
    }
    // 원본은 식 끝의 **짝 없는 닫는 괄호**를 무시한다(`Calculator.Suffix`의 주석 — 스킬
    // 80003671·80003672·80003677의 식이 `…)`로 끝난다). 그대로 두면 그 스킬들이 NaN이 된다.
    while parser.peek() == Some(&Token::Close) {
        parser.index += 1;
    }
    (parser.index == tokens.len()).then_some(value)
}

#[derive(Debug, Clone, PartialEq)]
enum Token {
    Number(f64),
    Ident(String),
    Plus,
    Minus,
    Star,
    Slash,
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
                let parsed: f64 = text.parse().ok()?;
                if !parsed.is_finite() {
                    return None;
                }
                tokens.push(Token::Number(parsed));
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
    fn enter(&mut self) -> Option<()> {
        if self.depth >= MAX_EXPR_DEPTH {
            return None;
        }
        self.depth += 1;
        Some(())
    }

    fn leave(&mut self) {
        self.depth = self.depth.saturating_sub(1);
    }

    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.index)
    }

    fn next(&mut self) -> Option<Token> {
        let token = self.tokens.get(self.index)?.clone();
        self.index += 1;
        Some(token)
    }

    fn expression(&mut self) -> Option<f64> {
        self.enter()?;
        let result = (|| {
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
        })();
        self.leave();
        result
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
                _ => break,
            }
        }
        Some(value)
    }

    fn unary(&mut self) -> Option<f64> {
        let mut negate = false;
        loop {
            match self.peek() {
                Some(Token::Minus) => {
                    self.index += 1;
                    negate = !negate;
                }
                Some(Token::Plus) => {
                    self.index += 1;
                }
                _ => break,
            }
        }
        let value = self.primary()?;
        Some(if negate { -value } else { value })
    }

    fn primary(&mut self) -> Option<f64> {
        match self.next()? {
            Token::Number(value) => Some(value),
            Token::Open => {
                let value = self.expression()?;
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
                        match (lower.as_str(), args.as_slice()) {
                            ("u", [value]) => Some(value.ceil()),
                            ("d", [value]) => Some(value.floor()),
                            ("min", [left, right]) => Some(left.min(*right)),
                            _ => None,
                        }
                    }
                    _ => {
                        let base: f64 = lower.strip_prefix("log")?.parse().ok()?;
                        // 밑이 1 이하거나 유한하지 않으면 NaN(원본 decimal 예외).
                        if !base.is_finite() || base <= 1.0 {
                            return None;
                        }
                        let args = self.arguments()?;
                        match args.as_slice() {
                            [value] if *value > 0.0 => {
                                let raw = value.log(base);
                                // `1000.0_f64.log(10.0) == 2.9999999999999996` 오차 보정.
                                let rounded = raw.round();
                                if (raw - rounded).abs() < 1e-12 {
                                    Some(rounded)
                                } else {
                                    Some(raw.floor())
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
        let mut args = Vec::new();
        if self.peek() == Some(&Token::Close) {
            self.index += 1;
            return Some(args);
        }
        loop {
            args.push(self.expression()?);
            match self.next()? {
                Token::Comma => continue,
                Token::Close => return Some(args),
                _ => return None,
            }
        }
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
        fn resolve(&self, _name: &str) -> Option<super::ResolvedProperty> {
            Some(super::ResolvedProperty {
                expression: "log1(8)".to_owned(),
                level: 1,
            })
        }
    }

    #[test]
    fn closing_hash_before_ascii_and_markup_tags_survive_substitution() {
        let options = SummaryOptions::default();
        assert_eq!(
            substitute("#c10%#HP 회복", 1, None, options),
            "#c10%#HP 회복"
        );
        assert_eq!(
            substitute("#cHello#World", 1, None, options),
            "#cHello#World"
        );
        assert_eq!(
            substitute("#t2000000# 사용", 1, None, options),
            "#t2000000# 사용"
        );
        assert_eq!(substitute("#$g강조# 끝", 1, None, options), "#$g강조# 끝");
        // 미해석 `#cr%`는 `#c` 색 태그로 쪼개지지 않고 빈 값으로 제거된다.
        assert_eq!(
            substitute("공격력 #cr% 증가", 1, None, options),
            "공격력 % 증가"
        );
        // 끝이 `\\n`(역슬래시 이스케이프 뒤 문자 n)이면 지우지 않는다.
        assert_eq!(substitute("path\\\\n", 1, None, options), "path\\\\n");
    }

    #[test]
    fn property_c_does_not_corrupt_c_color_tags_and_level_arg_works() {
        let mut node = WzNode::directory("1001002");
        let mut common = WzNode::directory("common");
        common.push(WzNode::string("c", "5"));
        common.push(WzNode::string("x", "x * 2"));
        common.push(WzNode::string("bad", "1 / 0"));
        node.push(common);
        let sk = Skill::from_node(1_001_002, &node);
        let source = LevelSkillSource {
            skill: &sk,
            level: 3,
        };
        let options = SummaryOptions::default();
        // 닫는 `#`이 있는 `#c…#`는 색 태그다.
        assert_eq!(
            substitute("#c공격력 증가#", 3, Some(&source), options),
            "#c공격력 증가#"
        );
        // 닫는 `#`이 없는 `#c`는 속성 `c`로 치환된다.
        assert_eq!(
            substitute("최대 #c회 공격", 3, Some(&source), options),
            "최대 #c5#회 공격"
        );
        // `Skill`을 직접 넘겨도 `level` 인자가 적용된다.
        assert_eq!(substitute("#x", 5, Some(&sk), options), "#c10#");
        // `ignore_eval_error: false`면 원문을 유지한다.
        assert_eq!(
            substitute(
                "데미지 #bad%",
                3,
                Some(&source),
                SummaryOptions {
                    ignore_eval_error: false,
                    ..options
                }
            ),
            "데미지 #bad%"
        );
    }

    #[test]
    fn evaluate_bounds_depth_precision_and_invalid_tokens() {
        let deep_parens = format!("{}1{}", "(".repeat(20_000), ")".repeat(20_000));
        assert_eq!(evaluate(&deep_parens, 1), None);
        let deep_unary = format!("{}1", "-".repeat(100_000));
        assert_eq!(evaluate(&deep_unary, 1), Some(1.0));
        assert_eq!(evaluate("log10(1000)", 0), Some(3.0));
        assert_eq!(evaluate("log3(243)", 0), Some(5.0));
        assert_eq!(evaluate("log1e309(8)", 0), None);
        assert_eq!(evaluate("10 % -3", 0), None);
        assert_eq!(evaluate(&"9".repeat(400), 0), None);
    }
}
