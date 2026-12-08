//! 텍스트 마크업 파서 (CHR-09) — 원본 `Common/Text/Parser.cs`, `DocumentElements.cs`.
//!
//! 게임 문자열(`desc`, `h`, 세트 효과, 퀘스트 설명 …)에는 `#c`·`#fc0xAARRGGBB#`·`#@id/w/h@` 같은
//! 태그가 섞여 있다. 화면에 그리려면 **색 스택**을 풀어 색이 같은 글자끼리 이어 붙인 조각으로
//! 나눠야 한다. 이 모듈이 그 일을 하고, [`crate::summary`]가 값 치환 결과를 여기에 넘긴다
//! (파서는 하나만 둔다).
//!
//! # 원본과 같은 점
//!
//! * 태그: `#c`(장비 표는 주황, 퀘스트·월드 아카이브 표는 회색) · `#$<key>`(색 표) · `#$^<폰트>`/`#$$`(폰트 스택 — 카드에는 폰트가 하나라
//!   무시) · `#fc<AARRGGBB>`/`#fc0x<AARRGGBB>`(지정색) · `#k`(색 닫기 — 원본 `Parser.Parse`가 아는
//!   유일한 닫기 태그다. `#K`·`#n`·`#l`은 장비 문자열에서 글자다) ·
//!   `#@id/width/height@`(인라인 이미지) · `#`(스택이 비면 `#c`처럼, 아니면 닫기).
//! * `\\n` 줄바꿈, `\\r` 무시, `\\\\` 역슬래시, 그 밖의 `\\x`는 그 글자를 버린다.
//! * 장비·아이템 설명: `#t<n>#`만 이름으로 바뀌고(원본 `ReplaceDescTags`) 색은 그대로다.
//! * 퀘스트 태그(원본 `QuestTooltipRenderer.ReplaceQuestString`): `#p<n>#`(NPC) · `#o<n>#`(몹) ·
//!   `#m<n>#`(맵) · `#t<n>#`(아이템) · `#q<n>#`(스킬) · `#y<n>#`(퀘스트) · `#i<n>#`/`#v<n>#`
//!   (아이템 아이콘) · `#a<퀘스트ID><번호>#`(수집 진행) · `#eqp#`(지운다) ·
//!   `#e`/`#E`/`#b`/`#r`/`#g`(스택에만 올리고 지우며 `#k`/`#K`/`#n`/`#l`이 지운다) ·
//!   `#c<무엇이든>#`(아이템 보유량 → `0`).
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
    ///
    /// 이 문자열은 원본에서 `Parser.Parse` 전에 `QuestTooltipRenderer.ReplaceQuestString`을
    /// 거친다 — 닫는 태그·쓰지 않는 태그·`#eqp#`·`#c…#'가 그 단계에서 지워지거나 바뀐다.
    /// 그래서 이 표에서만 그 전처리를 함께 한다.
    Quest,
    /// 월드 아카이브 문구(원본 `WorldArchiveTooltipRender.RenderBase`의 색 표).
    ///
    /// `c`만 회색이고 나머지는 기본색이다. 퀘스트와 달리 `ReplaceQuestString` 전처리를
    /// 하지 않는다(`#c<수량>#`를 `0`으로 바꾸면 안 된다).
    WorldArchive,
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
    /// `#a<퀘스트ID><번호>#`의 수집 진행(현재, 목표).
    ///
    /// 원본 `ReplaceQuestString`은 태그를 `a{Quest.ID}`로 보고 나머지 숫자를 번호로 써서
    /// `Check/1`의 `mob<번호-1>`을 본다. 그래서 번호만이 아니라 **태그의 숫자 전체**를 받는다.
    fn quest_progress_tag(&self, _digits: &str) -> Option<(i32, i32)> {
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
    // 원본 `ReplaceQuestString` 1단계의 태그 스택 — 쓰지 않는 태그(`#b`·`#r`·`#g`·`#e`·`#E`)가
    // 쌓이고 닫는 태그(`#k`·`#K`·`#n`·`#l`)가 하나씩 지운다. 색 스택과 별개다.
    let mut unused_tags: usize = 0;

    let mut cursor = 0_usize;
    while let Some(ch) = input[cursor..].chars().next() {
        let tag_start = cursor;
        cursor += ch.len_utf8();
        match ch {
            '\\' => {
                // 원본은 `\`를 만나면 태그 스택을 비운다(`ReplaceQuestString` 1단계).
                unused_tags = 0;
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
                // 퀘스트 전처리(원본 `ReplaceQuestString` 1단계) — `#eqp#` 제거, 쓰지 않는 태그는
                // 스택에만 넣고 지우며, 닫는 태그는 스택에서 하나 지우고 **색은 건드리지 않는다**
                // (원본은 이 태그들을 `Parser.Parse` 전에 지운다).
                if scheme == ColorScheme::Quest {
                    if rest.starts_with("eqp#") {
                        cursor += 4;
                        continue;
                    }
                    if let Some(tag) = rest.chars().next() {
                        if matches!(tag, 'k' | 'K' | 'n' | 'l') {
                            unused_tags = unused_tags.saturating_sub(1);
                            cursor += 1;
                            continue;
                        }
                        if matches!(tag, 'b' | 'r' | 'g' | 'e' | 'E') {
                            unused_tags = unused_tags.saturating_add(1);
                            cursor += 1;
                            continue;
                        }
                    }
                    // `#c<무엇이든>#`는 아이템 보유량 자리다 — 원본 두 번째 정규식이 `0`으로 바꾼다.
                    if let Some(consumed) = parse_quest_count_tag(rest) {
                        flush(&mut buffer, &colors, &mut line);
                        buffer.push('0');
                        cursor += consumed;
                        continue;
                    }
                }
                if rest.starts_with('c') {
                    flush(&mut buffer, &colors, &mut line);
                    colors.push(color_for_key("c", default_color, scheme));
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
                } else if scheme != ColorScheme::Quest && rest.starts_with('k') {
                    // 원본 `Parser.Parse`가 아는 닫는 태그는 `#k` 하나다(`#K`·`#n`·`#l`은 글자다).
                    flush(&mut buffer, &colors, &mut line);
                    if colors.len() > 1 {
                        colors.pop();
                    }
                    cursor += 1;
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
                } else if let Some((consumed, tag, digits)) = parse_id_tag(rest, scheme) {
                    flush(&mut buffer, &colors, &mut line);
                    apply_id_tag(
                        &mut buffer,
                        &mut line,
                        &mut text,
                        names,
                        scheme,
                        tag,
                        digits,
                    );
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
///
/// 퀘스트 문자열에서만 해석한다. 장비·아이템 설명은 `#t<n>#`(원본 `ReplaceDescTags`)만
/// 이름으로 바뀌고, `#p`·`#o`·`#m`·`#q`·`#a`·`#i`·`#v`·`#y`는 원본 파서가 글자로 다룬다.
/// 원본 정규식은 태그와 숫자 사이의 공백을 허용하고 숫자를 9자리까지 본다.
fn parse_id_tag(rest: &str, scheme: ColorScheme) -> Option<(usize, char, &str)> {
    let mut chars = rest.char_indices();
    let (_, tag) = chars.next()?;
    let allowed = match scheme {
        ColorScheme::Quest => matches!(tag, 'p' | 'o' | 'm' | 't' | 'q' | 'i' | 'v' | 'y' | 'a'),
        // 원본 `ReplaceDescTags`가 아는 태그는 `#t<n>#` 하나다.
        ColorScheme::Gear | ColorScheme::WorldArchive => tag == 't',
    };
    if !allowed {
        return None;
    }
    let mut digits_start = tag.len_utf8();
    while rest[digits_start..]
        .chars()
        .next()
        .is_some_and(char::is_whitespace)
    {
        digits_start += rest[digits_start..].chars().next()?.len_utf8();
    }
    let digits_len = rest[digits_start..]
        .chars()
        .take_while(char::is_ascii_digit)
        .count()
        .min(9);
    if digits_len == 0 {
        return None;
    }
    let digits = &rest[digits_start..digits_start + digits_len];
    let after = rest[digits_start + digits_len..].chars().next()?;
    if after != '#' {
        return None;
    }
    Some((digits_start + digits_len + 1, tag, digits))
}

/// `#c<내용>#`(퀘스트 문자열의 아이템 보유량 자리)을 읽는다 — 원본은 `0`으로 바꾼다.
fn parse_quest_count_tag(rest: &str) -> Option<usize> {
    let inner = rest.strip_prefix('c')?;
    let end = inner.find('#')?;
    if end == 0 {
        // `#c#`은 원본 정규식(`#c(.+?)#`)이 잡지 않는다.
        return None;
    }
    Some(1 + end + 1)
}

/// 태그를 적용한다. 부르는 쪽이 이미 `buffer`를 비운 상태로 넘긴다.
fn apply_id_tag(
    buffer: &mut String,
    line: &mut Vec<InlinePiece>,
    text: &mut InlineText,
    names: &dyn NameResolver,
    scheme: ColorScheme,
    tag: char,
    digits: &str,
) {
    let id = digits.parse::<i32>().unwrap_or(-1);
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
            // 원본은 태그를 `a{Quest.ID}`로 보고 나머지 숫자를 수집 번호로 쓴다(`#a12341#` =
            // 퀘스트 1234의 1번). 못 풀면 `0 / 0`이다. 출력은 `#$^b#$w0# / <목표>#$$`(흰색).
            let (current, total) = names.quest_progress_tag(digits).unwrap_or((0, 0));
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
        // 원본 `Parser.Parse`는 `#c`를 `"c"` 키로 민다. 장비 표에는 `c`가 주황이고
        // (`GearGraphics.GetTextColor`), 퀘스트·월드 아카이브 표에는 회색(`QuestBrushDefault`)이다.
        "c" => match scheme {
            ColorScheme::Gear => SKILL_ORANGE,
            ColorScheme::Quest | ColorScheme::WorldArchive => QUEST_DEFAULT,
        },
        "$g" => SKILL_HIGHLIGHT,
        "$x" => SKILL_EXTRA,
        "$y" => GEAR_CYAN,
        "$S" => ITEM_PRICE,
        "$e" => match scheme {
            ColorScheme::Gear => SCROLL_ENHANCE,
            ColorScheme::Quest | ColorScheme::WorldArchive => QUEST_END,
        },
        "$w" => Color::WHITE,
        "$d" => match scheme {
            ColorScheme::Gear => default_color,
            ColorScheme::Quest | ColorScheme::WorldArchive => QUEST_DEFAULT,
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
        fn quest_progress_tag(&self, digits: &str) -> Option<(i32, i32)> {
            (digits == "12341").then_some((0, 5))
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
        // 원본은 태그를 `a{Quest.ID}`로 본다 — `#a12341#`은 퀘스트 1234의 1번이다.
        let text = parse_inline_with(
            "#a12341# 마리",
            Color::WHITE,
            &QuestNames,
            ColorScheme::Quest,
        );
        assert_eq!(text.plain_text(), "0 / 5 마리");
        // 접두가 퀘스트 ID가 아니거나 번호가 없으면 원본 두 번째 정규식대로 `0 / 0`이다.
        for input in ["#a1#", "#a99#", "#a1234#"] {
            let text = parse_inline_with(input, Color::WHITE, &QuestNames, ColorScheme::Quest);
            assert_eq!(text.plain_text(), "0 / 0", "{input}");
        }
        let text = parse_inline_with("#y1#", Color::WHITE, &QuestNames, ColorScheme::Quest);
        assert_eq!(text.plain_text(), "첫 걸음");
        let text = parse_inline_with("#q2000000#", Color::WHITE, &QuestNames, ColorScheme::Quest);
        assert_eq!(text.plain_text(), "스킬");
    }

    #[test]
    fn gear_markup_keeps_parser_only_tags() {
        // 원본 `Parser.Parse`가 아는 닫기 태그는 `#k` 하나다. `#K`·`#n`·`#l`은 글자다.
        for (input, expected) in [
            ("#c10%#next", "10%next"),
            ("#c10%#lvl", "10%lvl"),
            ("#c10%#KMS", "10%KMS"),
        ] {
            let rich = parse_with(input, Color::WHITE, &QuestNames);
            assert_eq!(rich.plain_text(), expected, "{input}");
        }
        // 퀘스트 전용 ID 태그는 장비 문자열에서 풀리지 않는다(`#t`만 풀린다).
        let rich = parse_with("#m100# / #p1# / #a1#", Color::WHITE, &QuestNames);
        assert_eq!(rich.plain_text(), "m100 / p1 / a1");
        // `#a`가 흰 조각을 직접 넣던 결함 — 뒤 글자가 기본색으로 돌아온다.
        let rich = parse_with("#c10%#a1#tail", Color::WHITE, &QuestNames);
        assert_eq!(rich.plain_text(), "10%a1tail");
        let last = rich.lines[0].last().expect("span");
        assert_eq!(last.color, SKILL_ORANGE, "원본도 `#`가 색을 다시 연다");
    }

    #[test]
    fn quest_count_tag_and_unused_tag_stack() {
        // `#c<…>#`는 아이템 보유량 자리다 — 회색 `0`이고 뒤 글자는 물들지 않는다.
        let text = parse_inline_with(
            "보유 #c4000019#개 / #eqp#완료",
            QUEST_DEFAULT,
            &QuestNames,
            ColorScheme::Quest,
        );
        assert_eq!(text.plain_text(), "보유 0개 / 완료");
        assert!(
            text.lines[0].iter().all(
                |piece| matches!(piece, InlinePiece::Text(span) if span.color == QUEST_DEFAULT)
            ),
            "수량 자리나 `#eqp#` 뒤가 물들었다: {:?}",
            text.lines[0]
        );
        // `#b…` `#k`는 스택만 지운다 — 바깥 `#$p` 색이 계속 간다(원본과 같다).
        let text = parse_inline_with(
            "#$p#b로저#k안녕#",
            QUEST_DEFAULT,
            &NoNames,
            ColorScheme::Quest,
        );
        let colors: Vec<Color> = text.lines[0]
            .iter()
            .filter_map(|piece| match piece {
                InlinePiece::Text(span) => Some(span.color),
                InlinePiece::Image(_) => None,
            })
            .collect();
        assert_eq!(colors, vec![QUEST_NPC], "같은 색 조각은 하나로 합쳐진다");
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
        // 장비 문자열에서는 `#e`·`#g`가 글자다(색 닫기는 `#k` 하나뿐이다).
        let gear_unused =
            parse_inline_with("가#e나#g다", Color::WHITE, &NoNames, ColorScheme::Gear);
        assert_eq!(gear_unused.plain_text(), "가e나g다");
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
