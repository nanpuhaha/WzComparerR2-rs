//! 텍스트 마크업 파서 (CHR-09) — 원본 `Common/Text/Parser.cs`, `DocumentElements.cs`.
//!
//! 게임 문자열(`desc`, `h`, 세트 효과 …)에는 `#c`·`#fc0xAARRGGBB#`·`#@id/w/h@` 같은 태그가 섞여
//! 있다. 화면에 그리려면 **색 스택**을 풀어 색이 같은 글자끼리 이어 붙인 조각으로 나눠야 한다.
//! 이 모듈이 그 일을 하고, [`crate::summary`]가 값 치환 결과를 여기에 넘긴다(파서는 하나만 둔다).
//!
//! # 원본과 같은 점
//!
//! * 태그: `#c`(주황) · `#$<key>`(색 표) · `#$^<폰트>`/`#$$`(폰트 스택 — 카드에는 폰트가 없어 무시) ·
//!   `#fc<AARRGGBB>`/`#fc0x<AARRGGBB>`(지정색) · `#k`(색 닫기) · `#@id/width/height@`(인라인 이미지) ·
//!   `#t<id>#`(아이템 이름) · `#`(스택이 비면 `#c`처럼, 아니면 닫기).
//! * `\n` 줄바꿈, `\r` 무시, `\\` 역슬래시, 그 밖의 `\x`는 그 글자를 버린다.
//! * 색 표: `c`(255,204,0) · `$g`(51,255,255) · `$x`(221,254,1) · `$y`(102,255,255) ·
//!   `$e`(175,173,255) · `$S`(119,204,255).
//!
//! # 원본과 다른 점(의도)
//!
//! * 폰트 스택(`FontID`)은 조각에 남기지 않는다 — 카드 렌더러는 폰트 하나만 쓴다.
//! * 인라인 이미지는 [`RichText::images`]에 **자리 정보만** 모으고 그리지는 않는다(퀘스트 렌더러,
//!   Slice 3).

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

    /// 버린 이미지 수(진단용 — `images.len()`과 같다).
    #[must_use]
    pub fn dropped_images(&self) -> usize {
        self.images.len()
    }
}

/// `#t<id>#`(아이템 이름) 해석기.
pub trait NameResolver {
    /// 아이템(또는 장비) 이름.
    fn item_name(&self, id: i32) -> Option<String>;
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
    let mut rich = RichText::default();
    let mut line: Vec<RichSpan> = Vec::new();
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
                            rich.lines.push(std::mem::take(&mut line));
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
                } else if rest.starts_with('k') {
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
                        colors.push(color_for_key(key, default_color));
                        cursor += consumed;
                    }
                } else if let Some((consumed, spec)) = parse_inline_image_tag(rest) {
                    flush(&mut buffer, &colors, &mut line);
                    if let Some(image) = parse_image_spec(spec) {
                        rich.images.push(image);
                    }
                    cursor += consumed;
                } else if let Some((consumed, id)) = parse_item_name_tag(rest) {
                    flush(&mut buffer, &colors, &mut line);
                    if let Some(name) = names.item_name(id) {
                        buffer.push_str(&name);
                    } else {
                        buffer.push_str(&id.to_string());
                    }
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
                rich.lines.push(std::mem::take(&mut line));
            }
            other => buffer.push(other),
        }
    }
    flush(&mut buffer, &colors, &mut line);
    if !line.is_empty() || rich.lines.is_empty() {
        rich.lines.push(line);
    }
    rich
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

fn parse_item_name_tag(rest: &str) -> Option<(usize, i32)> {
    let after_t = rest.strip_prefix('t')?;
    let digit_len = after_t.bytes().take_while(u8::is_ascii_digit).count();
    if digit_len == 0 {
        return None;
    }
    if after_t.as_bytes().get(digit_len) != Some(&b'#') {
        return None;
    }
    let id = after_t[..digit_len].parse::<i32>().ok()?;
    Some((1 + digit_len + 1, id))
}

fn flush(buffer: &mut String, colors: &[Color], line: &mut Vec<RichSpan>) {
    if buffer.is_empty() {
        return;
    }
    let color = colors.last().copied().unwrap_or(Color::WHITE);
    match line.last_mut() {
        Some(last) if last.color == color => last.text.push_str(buffer),
        _ => line.push(RichSpan::new(std::mem::take(buffer), color)),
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

fn color_for_key(key: &str, default_color: Color) -> Color {
    match key {
        "c" => SKILL_ORANGE,
        "$g" => SKILL_HIGHLIGHT,
        "$x" => SKILL_EXTRA,
        "$y" => GEAR_CYAN,
        "$e" => SCROLL_ENHANCE,
        "$S" => ITEM_PRICE,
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
    use super::{NameResolver, NoNames, SKILL_ORANGE, parse_with};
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
        // 잘못된 태그의 닫는 `#`이 색을 열면 `hi`가 주황이 된다.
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
}
