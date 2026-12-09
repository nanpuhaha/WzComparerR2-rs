//! 비교 패널 페인터 (CHR-11) — `CharaDiff` → RGBA8.
//!
//! 원본 `EasyComparer`는 바뀐 ID의 **구·신 툴팁을 나란히** 그리면서, 스킬·몹 렌더러가
//! 바뀐 부분을 색으로 표시했다(`SkillTooltipRender2`의 `#$g`, `MobTooltipRenderer`의 속성 비교).
//! 이식에서는 두 카드를 그대로 붙이는 대신, 차이 하나를 **한 장의 패널 카드**로 그린다 —
//! 같은 정보를 훨씬 좁게 보여 주고, 픽셀 골든이 색·줄 순서를 고정할 수 있다(ADR 0013).
//!
//! 색은 원본 `GearGraphics` 상수다:
//!
//! | 차이 | 색 | 근거 |
//! |---|---|---|
//! | 증가 | `ARGB(51,255,255)` | `SkillHighlightColor`(스킬 속성 변경) |
//! | 감소 | `ARGB(255,0,102)` | `BlockRedBrush`(요구 미충족) |
//! | 추가 | `ARGB(204,255,0)` | `GreenBrush2`(새 항목) |
//! | 삭제 | `ARGB(153,153,153)` | `GrayColor2`(사라진 항목) |
//! | 변경 | `ARGB(255,170,0)` | `OrangeBrush2` |
//!
//! 결정적 CPU 렌더라 `--no-default-features`에서도 돈다(글자는 [`GlyphSource`] 주입).

use wcr_core::compare::{ChangeKind, CharaDiff};
use wcr_core::tooltip::Color;

use crate::tooltip::{GlyphSource, Rgba8Image};

/// 패널 폭(툴팁 카드 261px보다 조금 넓다 — `old → new`를 한 줄에 담는다).
pub const COMPARE_WIDTH: u32 = 320;
/// 줄 높이.
pub const ROW_HEIGHT: u32 = 14;
/// 제목 줄 높이.
pub const TITLE_HEIGHT: u32 = 20;
/// 왼쪽 여백.
pub const PADDING_X: i32 = 8;
/// 차이 색 막대 폭.
pub const MARKER_WIDTH: u32 = 3;

/// 증가(원본 `SkillHighlightColor`).
pub const INCREASE: Color = Color::rgb(51, 255, 255);
/// 감소(원본 `BlockRedBrush`).
pub const DECREASE: Color = Color::rgb(255, 0, 102);
/// 추가(원본 `GreenBrush2`).
pub const ADDED: Color = Color::rgb(204, 255, 0);
/// 삭제(원본 `GrayColor2`).
pub const REMOVED: Color = Color::rgb(153, 153, 153);
/// 변경(원본 `OrangeBrush2`).
pub const CHANGED: Color = Color::rgb(255, 170, 0);
/// 배경(툴팁 카드와 같은 남색 — 알파는 불투명으로 편다).
const BACKGROUND: Color = Color::rgb(0, 51, 85);
/// 테두리.
const BORDER: Color = Color::rgb(120, 170, 210);
/// 제목.
const TITLE: Color = Color::WHITE;
/// 요약 줄.
const SUMMARY: Color = Color::rgb(200, 200, 200);

/// 차이 종류의 색.
#[must_use]
pub const fn change_color(kind: ChangeKind) -> Color {
    match kind {
        ChangeKind::Increased => INCREASE,
        ChangeKind::Decreased => DECREASE,
        ChangeKind::Added => ADDED,
        ChangeKind::Removed => REMOVED,
        ChangeKind::Changed => CHANGED,
    }
}

/// 페인트 옵션.
#[derive(Debug, Clone, Copy)]
pub struct CompareOptions {
    /// 글자 크기.
    pub font_size: f32,
    /// 제목 글자 크기.
    pub title_size: f32,
    /// 폭(px).
    pub width: u32,
    /// 그릴 최대 차이 줄 수(나머지는 `…외 n건`).
    pub max_rows: usize,
}

impl Default for CompareOptions {
    fn default() -> Self {
        Self {
            font_size: 10.0,
            title_size: 12.0,
            width: COMPARE_WIDTH,
            max_rows: 40,
        }
    }
}

/// 패널 최대 폭(px).
const MAX_COMPARE_WIDTH: u32 = 4096;

/// 차이 패널을 그린다.
#[must_use]
pub fn paint_compare(
    diff: &CharaDiff,
    glyphs: &dyn GlyphSource,
    options: &CompareOptions,
) -> Rgba8Image {
    let width = options.width.clamp(64, MAX_COMPARE_WIDTH);
    let shown = diff.fields.len().min(options.max_rows);
    let extra = diff.fields.len().saturating_sub(shown);
    let rows = shown.saturating_add(usize::from(extra > 0));
    let rows_height = u32::try_from(rows)
        .unwrap_or(u32::MAX)
        .saturating_mul(ROW_HEIGHT);
    let height = 8_u32
        .saturating_add(TITLE_HEIGHT)
        .saturating_add(ROW_HEIGHT)
        .saturating_add(rows_height)
        .saturating_add(8);
    let height = height.min((Rgba8Image::MAX_PIXELS / width as usize).max(1) as u32);
    let mut image = Rgba8Image::new(width, height);
    image.fill_rect(
        0,
        0,
        width,
        height,
        Color {
            a: 255,
            ..BACKGROUND
        },
    );
    stroke(&mut image, BORDER);

    let mut y = 6_i32;
    let title = format!("[{}] {} {}", diff.kind.label(), diff.id, diff.name);
    glyphs.draw(
        &mut image,
        PADDING_X,
        y,
        &clip(glyphs, &title, options.title_size, width),
        options.title_size,
        TITLE,
    );
    y = y.saturating_add(TITLE_HEIGHT as i32);
    glyphs.draw(
        &mut image,
        PADDING_X,
        y,
        &clip(glyphs, &diff.summary_line(), options.font_size, width),
        options.font_size,
        SUMMARY,
    );
    y = y.saturating_add(ROW_HEIGHT as i32);

    for field in diff.fields.iter().take(shown) {
        if y >= height as i32 {
            break;
        }
        let color = change_color(field.kind);
        image.fill_rect(2, y.saturating_add(2), MARKER_WIDTH, ROW_HEIGHT - 4, color);
        let text = field.line();
        glyphs.draw(
            &mut image,
            PADDING_X,
            y,
            &clip(glyphs, &text, options.font_size, width),
            options.font_size,
            color,
        );
        y = y.saturating_add(ROW_HEIGHT as i32);
    }
    if extra > 0 && y < height as i32 {
        let text = format!("…외 {extra}건");
        glyphs.draw(
            &mut image,
            PADDING_X,
            y,
            &clip(glyphs, &text, options.font_size, width),
            options.font_size,
            SUMMARY,
        );
    }
    image
}

fn stroke(image: &mut Rgba8Image, color: Color) {
    let width = image.width;
    let height = image.height;
    if width == 0 || height == 0 {
        return;
    }
    image.fill_rect(0, 0, width, 1, color);
    if height > 1 {
        image.fill_rect(0, height as i32 - 1, width, 1, color);
    }
    if height > 2 {
        image.fill_rect(0, 1, 1, height - 2, color);
        if width > 1 {
            image.fill_rect(width as i32 - 1, 1, 1, height - 2, color);
        }
    }
}

/// 폭을 넘는 글자는 자른다(카드 페인터와 같은 규칙 — `..`).
fn clip(glyphs: &dyn GlyphSource, text: &str, size: f32, width: u32) -> String {
    let max = (width as f32 - PADDING_X as f32 * 2.0).max(0.0);
    let total = glyphs.measure(text, size);
    if total.is_finite() && total <= max {
        return text.to_owned();
    }
    let ellipsis = "..";
    let ellipsis_width = glyphs.measure(ellipsis, size);
    if max <= 0.0 || !ellipsis_width.is_finite() || max < ellipsis_width {
        return String::new();
    }
    let budget = (max - ellipsis_width).max(0.0);
    let mut clipped = String::new();
    let mut used = 0.0_f32;
    for ch in text.chars() {
        let mut buffer = [0_u8; 4];
        let piece = ch.encode_utf8(&mut buffer);
        let piece_width = glyphs.measure(piece, size);
        if !piece_width.is_finite() || used + piece_width > budget {
            break;
        }
        clipped.push(ch);
        used += piece_width;
    }
    clipped.push_str(ellipsis);
    clipped
}

/// 두 카드를 좌우로 붙인다(원본 `EasyComparer.SaveTooltip`의 "구 | 신" 합성).
///
/// 배경(카드 사이 `gap`과 카드의 빈 곳)은 투명하다. 원본은 왼쪽이 구버전·오른쪽이 신버전이다.
/// 카드의 반투명 픽셀은 아래 배경에 **알파 블렌딩**해서 덮어쓴다(불투명 배경에 구멍이 생기지 않게).
#[must_use]
pub fn paint_side_by_side(left: &Rgba8Image, right: &Rgba8Image, gap: u32) -> Rgba8Image {
    let width = left.width.saturating_add(gap).saturating_add(right.width);
    let height = left.height.max(right.height);
    let max_width = (Rgba8Image::MAX_PIXELS / height.max(1) as usize).max(1) as u32;
    if width == 0 || height == 0 || width > max_width {
        return Rgba8Image::new(width.min(max_width).max(1), height.max(1));
    }
    // `Rgba8Image::new`는 투명(0,0,0,0)으로 채운다.
    let mut image = Rgba8Image::new(width, height);
    copy_into(&mut image, left, 0);
    copy_into(&mut image, right, left.width.saturating_add(gap));
    image
}

/// `source`를 `target`의 (`offset_x`, 0)에 알파 블렌딩(소스 오버)으로 합성한다.
fn copy_into(target: &mut Rgba8Image, source: &Rgba8Image, offset_x: u32) {
    for y in 0..source.height.min(target.height) {
        for x in 0..source.width {
            let target_x = offset_x.saturating_add(x);
            if target_x >= target.width {
                continue;
            }
            let from = ((y * source.width + x) * 4) as usize;
            let to = ((y * target.width + target_x) * 4) as usize;
            let alpha = u32::from(source.pixels[from + 3]);
            if alpha == 0 {
                continue;
            }
            if alpha == 255 {
                target.pixels[to..to + 4].copy_from_slice(&source.pixels[from..from + 4]);
                continue;
            }
            let destination_alpha = u32::from(target.pixels[to + 3]);
            let out_alpha = alpha + destination_alpha * (255 - alpha) / 255;
            for channel in 0..3 {
                let source_value = u32::from(source.pixels[from + channel]);
                let destination_value = u32::from(target.pixels[to + channel]);
                let value = (source_value * alpha
                    + destination_value * destination_alpha * (255 - alpha) / 255)
                    / out_alpha.max(1);
                target.pixels[to + channel] = value.min(255) as u8;
            }
            target.pixels[to + 3] = out_alpha.min(255) as u8;
        }
    }
}

#[cfg(test)]
mod tests {
    use wcr_core::compare::{CharaKind, Field, diff_fields};

    use super::{ADDED, CompareOptions, DECREASE, INCREASE, change_color, paint_compare};
    use crate::tooltip::StubGlyphSource;

    fn diff() -> wcr_core::compare::CharaDiff {
        let old = vec![
            Field::new("pad", "공격력", 10),
            Field::new("str", "STR", 5),
            Field::new("hp", "최대 HP", 100),
        ];
        let new = vec![
            Field::new("pad", "공격력", 12),
            Field::new("str", "STR", 3),
            Field::new("def", "방어력", 7),
            Field::new("speed", "이동속도", 4),
        ];
        diff_fields(CharaKind::Gear, 1_002_000, "빨간 모자", &old, &new)
    }

    #[test]
    fn paints_every_change_kind_with_its_color() {
        let diff = diff();
        let image = paint_compare(&diff, &StubGlyphSource, &CompareOptions::default());
        assert!(image.width > 0 && image.height > 0);
        assert_eq!(
            image.pixels.len(),
            image.width as usize * image.height as usize * 4
        );

        // 첫 차이(증가)의 색 막대는 x=2에 있다(y=6 제목 + 20 + 14 다음 줄부터).
        let first = image.pixel(2, 6 + 20 + 14 + 2).expect("막대 픽셀");
        assert_eq!(first[..3], [INCREASE.r, INCREASE.g, INCREASE.b]);

        // 종류별 색이 서로 다르다(하이라이트가 구분된다).
        assert_ne!(
            change_color(wcr_core::compare::ChangeKind::Increased),
            DECREASE
        );
        assert_ne!(
            change_color(wcr_core::compare::ChangeKind::Added),
            change_color(wcr_core::compare::ChangeKind::Increased)
        );
        assert_eq!(change_color(wcr_core::compare::ChangeKind::Added), ADDED);
    }

    #[test]
    fn honors_max_rows_and_reports_the_rest() {
        let diff = diff();
        let options = CompareOptions {
            max_rows: 1,
            ..CompareOptions::default()
        };
        let small = paint_compare(&diff, &StubGlyphSource, &options);
        let full = paint_compare(&diff, &StubGlyphSource, &CompareOptions::default());
        assert!(small.height < full.height);
    }

    #[test]
    fn side_by_side_keeps_a_transparent_background_and_blends_half_alpha() {
        use crate::tooltip::Rgba8Image;

        let mut left = Rgba8Image::new(1, 1);
        left.pixels.copy_from_slice(&[10, 20, 30, 128]);
        let mut right = Rgba8Image::new(1, 1);
        right.pixels.copy_from_slice(&[200, 100, 0, 255]);
        let image = super::paint_side_by_side(&left, &right, 1);
        assert_eq!((image.width, image.height), (3, 1));
        // 반투명 카드 픽셀은 그대로(배경이 투명해서 블렌딩 결과가 같다).
        assert_eq!(image.pixel(0, 0), Some([10, 20, 30, 128]));
        // 카드 사이 간격과 빈 곳은 투명하다(불투명 배경으로 구멍을 내지 않는다).
        assert_eq!(image.pixel(1, 0), Some([0, 0, 0, 0]));
        assert_eq!(image.pixel(2, 0), Some([200, 100, 0, 255]));
    }

    #[test]
    fn empty_diff_still_paints_a_panel() {
        let empty = diff_fields(CharaKind::Npc, 1, "NPC", &[], &[]);
        let image = paint_compare(
            &empty,
            &StubGlyphSource,
            &CompareOptions {
                width: 0,
                ..CompareOptions::default()
            },
        );
        assert!(image.width >= 64);
        assert!(image.height > 0);
    }

    #[test]
    fn huge_width_and_zero_max_rows_do_not_overflow_and_clip_is_bounded() {
        let diff = diff();
        let options = CompareOptions {
            width: 0x8000_0000,
            max_rows: 0,
            ..CompareOptions::default()
        };
        let image = paint_compare(&diff, &StubGlyphSource, &options);
        assert_eq!(image.width, super::MAX_COMPARE_WIDTH);
        assert_eq!(image.height, 8 + 20 + 14 + 14 + 8);

        assert!(
            !super::paint_side_by_side(&image, &image, 4)
                .pixels
                .is_empty()
        );
        // `..`조차 들어가지 않는 폭이면 빈 문자열을 돌려주어야 한다.
        assert_eq!(super::clip(&StubGlyphSource, "abcdef", 50.0, 20), "");
        assert!(super::clip(&StubGlyphSource, &"x".repeat(20_000), 10.0, 200).ends_with(".."));
    }
}
