//! 텍스트 마크업 파서 (CHR-09) — 원본 `Common/Text/Parser.cs`, `DocumentElements.cs`.
//!
//! 게임 문자열(`desc`, `h`, 세트 효과, 퀘스트 설명 …)에는 `#c`·`#fc0xAARRGGBB#`·`#@id/w/h@` 같은
//! 태그가 섞여 있다. 화면에 그리려면 **색 스택**을 풀어 색이 같은 글자끼리 이어 붙인 조각으로
//! 나눠야 한다. 이 모듈이 그 일을 하고, [`crate::summary`]가 값 치환 결과를 여기에 넘긴다
//! (파서는 하나만 둔다).
//!
//! # 원본과 같은 점
//!
//! * 태그: `#c`(주황) · `#$<key>`(색 표) · `#$^<폰트>`/`#$$`(폰트 스택 — 카드에는 폰트가 하나라
//!   무시) · `#fc<AARRGGBB>`/`#fc0x<AARRGGBB>`(지정색) · `#k`/`#K`/`#n`/`#l`(색 닫기) ·
//!   `#@id/width/height@`(인라인 이미지) · `#`(스택이 비면 `#c`처럼, 아니면 닫기).
//! * `\\n` 줄바꿈, `\\r` 무시, `\\\\` 역슬래시, 그 밖의 `\\x`는 그 글자를 버린다.
//! * 퀘스트 태그(원본 `QuestTooltipRenderer.ReplaceQuestString`): `#p<n>#`(NPC) · `#o<n>#`(몹) ·
//!   `#m<n>#`(맵) · `#t<n>#`(아이템) · `#q<n>#`(스킬) · `#y<n>#`(퀘스트) · `#i<n>#`/`#v<n>#`
//!   (아이템 아이콘) · `#a<n>#`(수집 진행) · `#e`/`#E`/`#b`/`#r`/`#g`(쓰지 않는 태그 — 지운다).
//!   원본은 `#p<id>#`를 `#$p{이름}#`으로 바꾸므로 이름은 **자기 태그 색**(NPC 청록·몹 분홍·
//!   맵 연두·아이템 보라)으로 그리고, 닫는 `#` 뒤 글자는 기본색으로 돌아간다. `#q`·`#y`는 이름만 넣는다.
//! * 색 표: `c`(255,204,0) · `$g`(51,255,255) · `$x`(221,254,1) · `$y`(102,255,255) ·
//!   `$S`(119,204,255). 퀘스트 색 표([`ColorScheme::Quest`])는 `$p`·`$o`·`$m`·`$t`·`$e`를 원본
//!   `QuestTooltipRenderer`의 색으로 푼다.
//!
//! # 원본과 다른 점(의도)
//!
//! * 폰트 스택(`FontID`)은 조각에 남기지 않는다 — 카드 렌더러는 폰트 하나만 쓴다.
//! * `#@id/w/h@`는 [`InlineText`]에 **자리 그대로** 남는다(글자 사이에 낀다). 이미지 표를 아는
//!   쪽이 [`crate::chara::tooltip::push_inline`]으로 그림을 붙인다.
//! * `#f<경로>#`·`#W<번호>#`·`#DL<날짜>#`처럼 WZ·리소스를 더 봐야 하는 태그는 해석하지 않고
//!   글자 그대로 남긴다(부르는 쪽이 값을 넣어 준다).

use crate::tooltip::Color;

/// 스킬 요약 강조색(원본 `SkillSummaryOrangeTextColor`).
pub const SKILL_ORANGE: Color = Color::rgb(255, 204, 0);
/// 비교 모드 강조색(원본 `SkillHighlightColor`).
pub const SKILL_HIGHLIGHT: Color = Color::rgb(51, 255, 255);
/// 직업별 추가 속성 색(원본 `QuestBrushMap`).
pub const SKILL_EXTRA: Color = Color::rgb(221, 254, 1);
/// 장비 청록(원본 `gearCyanColor`).
pub const GEAR_CYAN: Color = Color::rgb(102, 255, 255);
/// 강화(스크롤) 색(원본 `ScrollEnhancementColor`).
pub const SCROLL_ENHANCE: Color = Color::rgb(175, 173, 255);
/// 판매가 색(원본 `ItemPriceBrush`).
pub const ITEM_PRICE: Color = Color::rgb(119, 204, 255);
/// 퀘스트 기본 글자색(원본 `QuestBrushDefault` ARGB 171,181,187).
pub const QUEST_DEFAULT: Color = Color::rgb(171, 181, 187);
/// 퀘스트 NPC 이름색(원본 `QuestBrushNpc` ARGB 102,255,255).
pub const QUEST_NPC: Color = Color::rgb(102, 255, 255);
/// 퀘스트 몹 이름색(원본 `QuestBrushMob` ARGB 255,0,102).
pub const QUEST_MOB: Color = Color::rgb(255, 0, 102);
/// 퀘스트 맵 이름색(원본 `QuestBrushMap` ARGB 221,254,1).
pub const QUEST_MAP: Color = Color::rgb(221, 254, 1);
/// 퀘스트 아이템 이름색(원본 `QuestBrushItem` ARGB 204,143,255).
pub const QUEST_ITEM: Color = Color::rgb(204, 143, 255);
/// 퀘스트 종료 문구색(원본 `QuestBrushEnd` ARGB 101,117,120).
pub const QUEST_END: Color = Color::rgb(101, 117, 120);
/// 맵 배경음 문구색(원본 `MapBgmBrush` ARGB 100,237,46).
pub const MAP_BGM: Color = Color::rgb(100, 237, 46);

/// 색 표(같은 `#$<key>`라도 어느 문서의 문자열인지에 따라 색이 다르다).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ColorScheme {
    /// 장비·아이템·스킬 문자열(기본).
    #[default]
    Gear,
    /// 퀘스트 문자열(원본 `questColorTable`).
    Quest,
}

/// 색이 붙은 글자 조각.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RichSpan {
    /// 글자.
    pub text: String,
    /// 색.
    pub color: Color,
}

impl RichSpan {
    /// 조각을 만든다.
    #[must_use]
    pub fn new(text: impl Into<String>, color: Color) -> Self {
        Self {
            text: text.into(),
            color,
        }
    }
}

/// 인라인 이미지 자리(`#@id/width/height@`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InlineImage {
    /// 이미지 표 ID(원본 `ImageTable` 키).
    pub id: String,
    /// 폭(0이면 원본 크기).
    pub width: u32,
    /// 높이(0이면 원본 크기).
    pub height: u32,
}

/// 인라인 조각 — 글자 또는 이미지 자리.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InlinePiece {
    /// 글자 조각.
    Text(RichSpan),
    /// 이미지 자리.
    Image(InlineImage),
}

/// 여러 줄의 인라인 조각(이미지 자리를 글자 사이에 둔다).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct InlineText {
    /// 줄 목록(빈 줄 포함).
    pub lines: Vec<Vec<InlinePiece>>,
    /// 만난 인라인 이미지(자리 순서).
    pub images: Vec<InlineImage>,
}

impl InlineText {
    /// 이미지를 뺀 색 조각 줄들(기존 [`RichText`]와 같은 모양).
    #[must_use]
    pub fn to_rich(&self) -> RichText {
        let mut rich = RichText {
            lines: Vec::with_capacity(self.lines.len()),
            images: self.images.clone(),
        };
        for line in &self.lines {
            rich.lines.push(
                line.iter()
                    .filter_map(|piece| match piece {
                        InlinePiece::Text(span) => Some(span.clone()),
                        InlinePiece::Image(_) => None,
                    })
                    .collect(),
            );
        }
        rich
    }

    /// 평문(골든·로그용). 이미지 자리는 `[이미지 번호]`로 적는다.
    #[must_use]
    pub fn plain_text(&self) -> String {
        self.lines
            .iter()
            .map(|line| {
                line.iter()
                    .map(|piece| match piece {
                        InlinePiece::Text(span) => span.text.clone(),
                        InlinePiece::Image(image) => format!("[이미지 {}]", image.id),
                    })
                    .collect::<String>()
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// 글자가 하나도 없는가(이미지만 있는 줄은 글자가 없다).
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.lines.iter().all(|line| {
            line.iter().all(|piece| {
                matches!(piece, InlinePiece::Text(span) if span.text.is_empty())
                    || matches!(piece, InlinePiece::Image(_))
            })
        })
    }
}

/// 여러 줄의 색 조각.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RichText {
    /// 줄 목록(빈 줄 포함).
    pub lines: Vec<Vec<RichSpan>>,
    /// 만난 인라인 이미지(자리 순서).
    pub images: Vec<InlineImage>,
}

impl RichText {
    /// 평문(골든·로그용).
    #[must_use]
    pub fn plain_text(&self) -> String {
        self.lines
            .iter()
            .map(|line| {
                line.iter()
                    .map(|span| span.text.as_str())
                    .collect::<String>()
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// 글자가 하나도 없는가.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.lines
            .iter()
            .all(|line| line.iter().all(|span| span.text.is_empty()))
    }

    /// 만난 이미지 수.
    #[must_use]
    pub fn dropped_images(&self) -> usize {
        self.images.len()
    }
}

/// 이름을 푸는 해석기.
///
/// 원본 `QuestTooltipRenderer.ReplaceQuestString`이 `StringLinker`로 푸는 이름들이다. 쓰이지
/// 않는 이름은 기본 구현(`None`)이 그대로 숫자를 남긴다.
pub trait NameResolver {
    /// 아이템(또는 장비) 이름 — `#t<id>#`.
    fn item_name(&self, id: i32) -> Option<String>;
    /// NPC 이름 — `#p<id>#`.
    fn npc_name(&self, _id: i32) -> Option<String> {
        None
    }
    /// 몹 이름 — `#o<id>#`.
    fn mob_name(&self, _id: i32) -> Option<String> {
        None
    }
    /// 맵 이름 — `#m<id>#`.
    fn map_name(&self, _id: i32) -> Option<String> {
        None
    }
    /// 퀘스트 이름 — `#y<id>#`.
    fn quest_name(&self, _id: i32) -> Option<String> {
        None
    }
    /// 스킬 이름 — `#q<id>#`.
    fn skill_name(&self, _id: i32) -> Option<String> {
        None
    }
    /// `#i<id>#`/`#v<id>#`의 아이콘(이미지 표). 없으면 아이템 이름을 대신 쓴다.
    fn item_icon(&self, _id: i32) -> Option<crate::chara::tooltip::IconImage> {
        None
    }
    /// `#a<index>#`의 수집 진행(현재, 목표) — 원본은 `Check/1`의 `mob<index-1>`을 본다.
    fn quest_progress(&self, _index: i32) -> Option<(i32, i32)> {
        None
    }
}

/// 이름을 해석하지 않는 기본 구현.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoNames;

impl NameResolver for NoNames {
    fn item_name(&self, _id: i32) -> Option<String> {
        None
    }
}

/// 마크업을 줄·조각으로 푼다(원본 `Text.Parser.Parse`).
#[must_use]
pub fn parse(input: &str, default_color: Color) -> RichText {
    parse_with(input, default_color, &NoNames)
}

/// 이름 해석기를 붙인 마크업 파서.
#[must_use]
pub fn parse_with(input: &str, default_color: Color, names: &dyn NameResolver) -> RichText {
    parse_inline_with(input, default_color, names, ColorScheme::Gear).to_rich()
}

/// 인라인 이미지 자리를 남기는 마크업 파서(퀘스트 설명용).
#[must_use]
pub fn parse_inline(input: &str, default_color: Color, names: &dyn NameResolver) -> InlineText {
    parse_inline_with(input, default_color, names, ColorScheme::Gear)
}

/// 색 표까지 고르는 인라인 파서.
#[must_use]
pub fn parse_inline_with(
    input: &str,
    default_color: Color,
    names: &dyn NameResolver,
    scheme: ColorScheme,
) -> InlineText {
    let mut text = InlineText::default();
    let mut line: Vec<InlinePiece> = Vec::new();
    let mut colors = vec![default_color];
    let mut buffer = String::new();

    let mut cursor = 0_usize;
    while let Some(ch) = input[cursor..].chars().next() {
        let tag_start = cursor;
        cursor += ch.len_utf8();
        match ch {
            '\\' => {
                if let Some(escaped) = input[cursor..].chars().next() {
                    cursor += escaped.len_utf8();
                    match escaped {
                        'r' => {}
                        'n' => {
                            flush(&mut buffer, &colors, &mut line);
                            text.lines.push(std::mem::take(&mut line));
                        }
                        '\\' => buffer.push('\\'),
                        _ => {}
                    }
                }
            }
            '#' => {
                let rest = &input[cursor..];
                if rest.starts_with('c') {
                    flush(&mut buffer, &colors, &mut line);
                    colors.push(SKILL_ORANGE);
                    cursor += 1;
                } else if let Some((consumed, maybe_color)) = parse_fixed_color_tag(rest) {
                    flush(&mut buffer, &colors, &mut line);
                    if let Some(color) = maybe_color {
                        colors.push(color);
                    } else {
                        // 형식이 아니면 닫는 `#`까지 **같이** 글로 써야 그 `#`이
                        // 다음 반복에서 색을 열지 않는다(`#fcZZZZZZZZ#hi`의 `hi`가 물들었다).
                        buffer.push_str(&input[tag_start..cursor + consumed]);
                    }
                    cursor += consumed;
                } else if rest.starts_with('k')
                    || rest.starts_with('K')
                    || rest.starts_with('n')
                    || rest.starts_with('l')
                {
                    flush(&mut buffer, &colors, &mut line);
                    if colors.len() > 1 {
                        colors.pop();
                    }
                    cursor += 1;
                } else if let Some(consumed) = (scheme == ColorScheme::Quest)
                    .then(|| drop_unused_tag(rest))
                    .flatten()
                {
                    // `#e`·`#E`·`#b`·`#r`·`#g` — 원본 `ReplaceQuestString`은 글자로 남기지 않는다
                    // (장비·스킬 문자열에서는 다른 뜻일 수 있어 그대로 둔다).
                    flush(&mut buffer, &colors, &mut line);
                    cursor += consumed;
                } else if let Some((consumed, key)) = parse_dollar_tag(rest) {
                    if key == "$^" || key == "$$" {
                        cursor += consumed;
                    } else {
                        flush(&mut buffer, &colors, &mut line);
                        colors.push(color_for_key(key, default_color, scheme));
                        cursor += consumed;
                    }
                } else if let Some((consumed, spec)) = parse_inline_image_tag(rest) {
                    flush(&mut buffer, &colors, &mut line);
                    if let Some(image) = parse_image_spec(spec) {
                        line.push(InlinePiece::Image(image.clone()));
                        text.images.push(image);
                    }
                    cursor += consumed;
                } else if let Some((consumed, tag, id)) = parse_id_tag(rest) {
                    flush(&mut buffer, &colors, &mut line);
                    apply_id_tag(&mut buffer, &mut line, &mut text, names, scheme, tag, id);
                    cursor += consumed;
                } else if colors.len() == 1 {
                    flush(&mut buffer, &colors, &mut line);
                    colors.push(SKILL_ORANGE);
                } else {
                    flush(&mut buffer, &colors, &mut line);
                    colors.pop();
                }
            }
            '\r' => {}
            '\n' => {
                flush(&mut buffer, &colors, &mut line);
                text.lines.push(std::mem::take(&mut line));
            }
            other => buffer.push(other),
        }
    }
    flush(&mut buffer, &colors, &mut line);
    if !line.is_empty() || text.lines.is_empty() {
        text.lines.push(line);
    }
    text
}

/// `#p<n>#`처럼 숫자 ID와 닫는 `#`을 갖는 태그를 읽는다.
fn parse_id_tag(rest: &str) -> Option<(usize, char, i32)> {
    let mut chars = rest.chars();
    let tag = chars.next()?;
    if !matches!(tag, 'p' | 'o' | 'm' | 't' | 'q' | 'i' | 'v' | 'y' | 'a') {
        return None;
    }
    let digits: String = chars.clone().take_while(char::is_ascii_digit).collect();
    if digits.is_empty() {
        return None;
    }
    let after = chars.nth(digits.chars().count())?;
    if after != '#' {
        return None;
    }
    let id = digits.parse::<i32>().ok()?;
    Some((1 + digits.len() + 1, tag, id))
}

/// 태그를 적용한다. 부르는 쪽이 이미 `buffer`를 비운 상태로 넘긴다.
fn apply_id_tag(
    buffer: &mut String,
    line: &mut Vec<InlinePiece>,
    text: &mut InlineText,
    names: &dyn NameResolver,
    scheme: ColorScheme,
    tag: char,
    id: i32,
) {
    let resolved = match tag {
        'p' => names.npc_name(id),
        'o' => names.mob_name(id),
        'm' => names.map_name(id),
        't' => names.item_name(id),
        'q' => names.skill_name(id),
        'y' => names.quest_name(id),
        'i' | 'v' => {
            // 원본은 아이콘을 끼워 넣고 평문 모드에서만 이름을 쓴다. 아이콘이 없으면 이름을 쓴다.
            if let Some(icon) = names.item_icon(id) {
                let image = InlineImage {
                    id: format!("item:{id}"),
                    width: icon.width.max(32),
                    height: icon.height.max(32),
                };
                line.push(InlinePiece::Image(image.clone()));
                text.images.push(image);
                return;
            }
            names.item_name(id)
        }
        'a' => {
            // 원본은 `#$^b#$w<현재># / <목표>#$$`(굵게·흰색)로 쓴다. 폰트는 하나라 색만 맞춘다.
            let (current, total) = names.quest_progress(id).unwrap_or((0, 0));
            line.push(InlinePiece::Text(RichSpan::new(
                format!("{current} / {total}"),
                Color::WHITE,
            )));
            return;
        }
        _ => None,
    };
    // 원본 `ReplaceQuestString`은 `#p<id>#`를 `#$p{이름}#`으로 바꾼다 — 이름이 자기 색(NPC 청록·
    // 몹 분홍·맵 연두·아이템 보라)으로 물들고, 닫는 `#` 뒤 글자는 기본색으로 돌아온다.
    // 장비·아이템 설명의 `#t<id>#`는 이름만 그대로 넣으므로(원본 `ReplaceDescTags`) 퀘스트에서만
    // 태그 색을 쓴다.
    if scheme == ColorScheme::Quest
        && let Some(color) = match tag {
            'p' => Some(QUEST_NPC),
            'o' => Some(QUEST_MOB),
            'm' => Some(QUEST_MAP),
            't' => Some(QUEST_ITEM),
            _ => None,
        }
    {
        let name = resolved.unwrap_or_else(|| id.to_string());
        line.push(InlinePiece::Text(RichSpan::new(name, color)));
        return;
    }
    match resolved {
        Some(name) => buffer.push_str(&name),
        None => buffer.push_str(&id.to_string()),
    }
}

/// 쓰지 않는 태그(`#e`·`#E`·`#b`·`#r`·`#g`)를 읽는다(글자 없이 지운다).
fn drop_unused_tag(rest: &str) -> Option<usize> {
    let ch = rest.chars().next()?;
    matches!(ch, 'e' | 'E' | 'b' | 'r' | 'g').then_some(1)
}

fn parse_fixed_color_tag(rest: &str) -> Option<(usize, Option<Color>)> {
    let after_fc = rest.strip_prefix("fc")?;
    let (offset, tail) = if let Some(after_0x) = after_fc.strip_prefix("0x") {
        (4, after_0x)
    } else {
        (2, after_fc)
    };
    let mut chars = tail.char_indices();
    for _ in 0..8 {
        chars.next()?;
    }
    let (after_eight_byte, ninth) = chars.next()?;
    if ninth != '#' {
        return None;
    }
    let hex = &tail[..after_eight_byte];
    let consumed = offset + after_eight_byte + 1;
    Some((consumed, parse_argb(hex)))
}

fn parse_dollar_tag(rest: &str) -> Option<(usize, &str)> {
    let after_dollar = rest.strip_prefix('$')?;
    let second = after_dollar.chars().next()?;
    if second == '^' {
        let third = after_dollar[1..].chars().next()?;
        Some((2 + third.len_utf8(), "$^"))
    } else {
        let len = 1 + second.len_utf8();
        Some((len, &rest[..len]))
    }
}

fn parse_inline_image_tag(rest: &str) -> Option<(usize, &str)> {
    let after_at = rest.strip_prefix('@')?;
    let end = after_at.find('@')?;
    Some((1 + end + 1, &after_at[..end]))
}

fn flush(buffer: &mut String, colors: &[Color], line: &mut Vec<InlinePiece>) {
    if buffer.is_empty() {
        return;
    }
    let color = colors.last().copied().unwrap_or(Color::WHITE);
    match line.last_mut() {
        Some(InlinePiece::Text(last)) if last.color == color => last.text.push_str(buffer),
        _ => line.push(InlinePiece::Text(RichSpan::new(
            std::mem::take(buffer),
            color,
        ))),
    }
    buffer.clear();
}

fn parse_argb(hex: &str) -> Option<Color> {
    if hex.len() != 8 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let value = u32::from_str_radix(hex, 16).ok()?;
    Some(Color {
        a: ((value >> 24) & 0xFF) as u8,
        r: ((value >> 16) & 0xFF) as u8,
        g: ((value >> 8) & 0xFF) as u8,
        b: (value & 0xFF) as u8,
    })
}

fn color_for_key(key: &str, default_color: Color, scheme: ColorScheme) -> Color {
    match key {
        "c" => SKILL_ORANGE,
        "$g" => SKILL_HIGHLIGHT,
        "$x" => SKILL_EXTRA,
        "$y" => GEAR_CYAN,
        "$S" => ITEM_PRICE,
        "$e" => match scheme {
            ColorScheme::Gear => SCROLL_ENHANCE,
            ColorScheme::Quest => QUEST_END,
        },
        "$w" => Color::WHITE,
        "$d" => match scheme {
            ColorScheme::Gear => default_color,
            ColorScheme::Quest => QUEST_DEFAULT,
        },
        "$p" if scheme == ColorScheme::Quest => QUEST_NPC,
        "$o" if scheme == ColorScheme::Quest => QUEST_MOB,
        "$m" if scheme == ColorScheme::Quest => QUEST_MAP,
        "$t" if scheme == ColorScheme::Quest => QUEST_ITEM,
        _ => default_color,
    }
}

fn parse_image_spec(spec: &str) -> Option<InlineImage> {
    let mut parts = spec.split('/');
    let id = parts.next()?.to_owned();
    // 원본 `Parser.appendImage`는 `int.TryParse`가 실패하면 이미지를 넣지 않는다.
    id.parse::<i32>().ok()?;
    let width = parts
        .next()
        .and_then(|value| value.parse::<u32>().ok())
        .unwrap_or(0);
    let height = parts
        .next()
        .and_then(|value| value.parse::<u32>().ok())
        .unwrap_or(0);
    Some(InlineImage { id, width, height })
}

#[cfg(test)]
mod tests {
    use super::{
        ColorScheme, InlinePiece, NameResolver, NoNames, QUEST_DEFAULT, QUEST_ITEM, QUEST_MAP,
        QUEST_MOB, QUEST_NPC, SKILL_ORANGE, parse_inline_with, parse_with,
    };
    use crate::tooltip::Color;

    #[test]
    fn color_stack_matches_upstream() {
        let rich = parse_with(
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
        assert_eq!(rich.images.len(), 1);
        assert_eq!(rich.images[0].width, 10);
    }

    #[test]
    fn newlines_split_lines() {
        let rich = parse_with("첫줄\n둘째\\r줄", Color::WHITE, &NoNames);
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
        let rich = parse_with("#t2000000#을 사용한다", Color::WHITE, &Names);
        assert_eq!(rich.plain_text(), "빨간 포션을 사용한다");
    }

    #[test]
    fn unknown_tag_pops_or_pushes_like_upstream() {
        // 스택이 비어 있으면 `#`은 `#c`처럼 색을 밀어 넣는다.
        let rich = parse_with("a#b#z", Color::WHITE, &NoNames);
        let line = &rich.lines[0];
        assert_eq!(line[0].text, "a");
        assert_eq!(line[0].color, Color::WHITE);
        assert_eq!(line[1].text, "b");
        assert_eq!(line[1].color, SKILL_ORANGE);
        assert_eq!(line[2].text, "z");
        assert_eq!(line[2].color, Color::WHITE);
    }

    /// 폰트 태그 `#$^<key>`는 키 글자까지 삼킨다(예전에는 `b`가 글자로 남았다).
    #[test]
    fn font_tag_consumes_its_key() {
        let rich = parse_with("#$^b굵게#$$", Color::WHITE, &NoNames);
        assert_eq!(rich.plain_text(), "굵게");
    }

    /// 잘못된 hex는 태그가 아니다 — 9글자를 지우지 않는다.
    #[test]
    fn invalid_fixed_color_keeps_the_text() {
        let rich = parse_with("#fcZZZZZZZZ#hi", Color::WHITE, &NoNames);
        let plain = rich.plain_text();
        assert!(plain.contains("ZZZZZZZZ"), "hex가 사라졌다: {plain:?}");
        assert!(plain.ends_with("hi"), "뒤 글자가 사라졌다: {plain:?}");
        assert_eq!(
            rich.lines[0].first().map(|span| span.color),
            Some(Color::WHITE)
        );
        assert!(
            rich.lines[0].iter().all(|span| span.color == Color::WHITE),
            "뒤 글자가 물들었다: {:?}",
            rich.lines[0]
        );
    }

    /// 닫는 `@`가 없는 인라인 이미지는 이미지가 아니라 글자다.
    #[test]
    fn unclosed_inline_image_is_text() {
        let rich = parse_with("가격 #@100원", Color::WHITE, &NoNames);
        assert!(
            rich.images.is_empty(),
            "가짜 이미지가 생겼다: {:?}",
            rich.images
        );
        assert_eq!(rich.plain_text(), "가격 @100원");
    }

    #[test]
    fn closing_hash_pops_color_before_partial_tag_prefixes() {
        for (input, expected_plain, expected_tail) in [
            ("#c10%#times", "10%times", "times"),
            ("#c주황#@foo", "주황@foo", "@foo"),
            ("#c주황#fcat", "주황fcat", "fcat"),
            ("#c10%#t1234", "10%t1234", "t1234"),
            (
                "#c10%#t99999999999#tail",
                "10%t99999999999tail",
                "t99999999999",
            ),
        ] {
            let rich = parse_with(input, Color::WHITE, &NoNames);
            assert_eq!(rich.plain_text(), expected_plain, "input={input}");
            let spans = &rich.lines[0];
            assert_eq!(spans[0].color, SKILL_ORANGE, "input={input}: {spans:?}");
            let tail = spans
                .iter()
                .find(|span| span.text.contains(expected_tail))
                .expect("tail span");
            assert_eq!(
                tail.color,
                Color::WHITE,
                "닫는 '#' 뒤가 물들었다({input}): {spans:?}"
            );
        }
    }

    #[test]
    fn fixed_color_rejects_plus_sign_in_hex() {
        let rich = parse_with("#fc+1234567#hi", Color::WHITE, &NoNames);
        assert!(rich.lines[0].iter().all(|span| span.color == Color::WHITE));
        assert!(rich.plain_text().contains("+1234567"));
    }

    #[test]
    fn repeated_hashes_stay_linear_without_quadratic_oom() {
        let input = "#".repeat(100_000);
        let rich = parse_with(&input, Color::WHITE, &NoNames);
        assert_eq!(rich.plain_text(), "");
    }

    struct QuestNames;

    impl NameResolver for QuestNames {
        fn item_name(&self, id: i32) -> Option<String> {
            (id == 4_000_000).then(|| "빨간 포션".to_owned())
        }
        fn npc_name(&self, id: i32) -> Option<String> {
            (id == 9_000_000).then(|| "로저".to_owned())
        }
        fn mob_name(&self, id: i32) -> Option<String> {
            (id == 100_100).then(|| "달팽이".to_owned())
        }
        fn map_name(&self, id: i32) -> Option<String> {
            (id == 100_000_000).then(|| "헤네시스".to_owned())
        }
        fn quest_name(&self, id: i32) -> Option<String> {
            (id == 1).then(|| "첫 걸음".to_owned())
        }
        fn skill_name(&self, id: i32) -> Option<String> {
            (id == 2_000_000).then(|| "스킬".to_owned())
        }
        fn quest_progress(&self, index: i32) -> Option<(i32, i32)> {
            (index == 1).then_some((3, 5))
        }
    }

    #[test]
    fn quest_id_tags_resolve_names() {
        let text = parse_inline_with(
            "#p9000000#에게 #o100100# 5마리, #m100000000#으로",
            QUEST_DEFAULT,
            &QuestNames,
            ColorScheme::Quest,
        );
        assert_eq!(text.plain_text(), "로저에게 달팽이 5마리, 헤네시스으로");
        // 원본 `ReplaceQuestString`은 `#p<id>#`를 `#$p{이름}#`으로 바꾼다 — 이름은 자기 색,
        // 이름 뒤 글자는 기본색으로 돌아온다(퀘스트 카드에서 NPC 이름이 청록이던 이유).
        let pieces = &text.lines[0];
        let colors: Vec<(String, Color)> = pieces
            .iter()
            .map(|piece| match piece {
                InlinePiece::Text(span) => (span.text.clone(), span.color),
                InlinePiece::Image(_) => panic!("그림이 끼었다"),
            })
            .collect();
        assert_eq!(
            colors,
            vec![
                ("로저".to_owned(), QUEST_NPC),
                ("에게 ".to_owned(), QUEST_DEFAULT),
                ("달팽이".to_owned(), QUEST_MOB),
                (" 5마리, ".to_owned(), QUEST_DEFAULT),
                ("헤네시스".to_owned(), QUEST_MAP),
                ("으로".to_owned(), QUEST_DEFAULT),
            ]
        );
        // `#t`는 아이템 이름색(보라)이다.
        let text = parse_inline_with("#t4000000#", QUEST_DEFAULT, &QuestNames, ColorScheme::Quest);
        let InlinePiece::Text(span) = &text.lines[0][0] else {
            panic!("text");
        };
        assert_eq!(span.text, "빨간 포션");
        assert_eq!(span.color, QUEST_ITEM);
    }

    #[test]
    fn gear_item_tag_keeps_default_color() {
        // 장비·아이템 설명은 `ReplaceDescTags`가 이름만 넣는다(색 태그 없음).
        let rich = parse_with("#t4000000#을 사용한다", Color::WHITE, &QuestNames);
        assert_eq!(rich.plain_text(), "빨간 포션을 사용한다");
        assert!(
            rich.lines[0].iter().all(|span| span.color == Color::WHITE),
            "장비 설명의 이름이 물들었다: {:?}",
            rich.lines[0]
        );
    }

    #[test]
    fn quest_progress_and_unresolved_ids() {
        let text = parse_inline_with("#a1# / #a2#", Color::WHITE, &QuestNames, ColorScheme::Quest);
        assert_eq!(text.plain_text(), "3 / 5 / 0 / 0");
        let text = parse_inline_with("#y1#", Color::WHITE, &QuestNames, ColorScheme::Quest);
        assert_eq!(text.plain_text(), "첫 걸음");
        let text = parse_inline_with("#q2000000#", Color::WHITE, &QuestNames, ColorScheme::Quest);
        assert_eq!(text.plain_text(), "스킬");
    }

    #[test]
    fn quest_color_table_differs_from_gear() {
        let quest = parse_inline_with("$p이름", QUEST_NPC, &NoNames, ColorScheme::Quest);
        let InlinePiece::Text(span) = &quest.lines[0][0] else {
            panic!("text");
        };
        // `#$p`가 아니라 `$p`는 태그가 아니다 — 앞의 `#$`가 있어야 색이다.
        assert_eq!(span.text, "$p이름");

        let tagged = parse_inline_with("#$p이름#", QUEST_NPC, &NoNames, ColorScheme::Quest);
        let InlinePiece::Text(span) = &tagged.lines[0][0] else {
            panic!("text");
        };
        assert_eq!(span.text, "이름");
        assert_eq!(span.color, QUEST_NPC);
        let gear = parse_inline_with("#$p이름#", Color::WHITE, &NoNames, ColorScheme::Gear);
        let InlinePiece::Text(span) = &gear.lines[0][0] else {
            panic!("text");
        };
        assert_eq!(span.color, Color::WHITE, "장비 문자열의 $p는 색 표에 없다");
        // `#e`/`#g` 같은 쓰지 않는 태그는 글자로 남기지 않는다.
        let dropped = parse_inline_with("가#e나#g다", Color::WHITE, &NoNames, ColorScheme::Quest);
        assert_eq!(dropped.plain_text(), "가나다");
    }

    #[test]
    fn inline_images_keep_their_place_between_text() {
        let text = parse_inline_with(
            "아이템 #@0/32/32@ 을 받는다",
            Color::WHITE,
            &NoNames,
            ColorScheme::Quest,
        );
        assert_eq!(text.images.len(), 1);
        let pieces = &text.lines[0];
        assert!(matches!(&pieces[0], InlinePiece::Text(span) if span.text.starts_with("아이템")));
        assert!(matches!(&pieces[1], InlinePiece::Image(image) if image.id == "0"));
        assert!(matches!(&pieces[2], InlinePiece::Text(span) if span.text.starts_with(" 을")));
        assert_eq!(text.plain_text(), "아이템 [이미지 0] 을 받는다");
    }
}
