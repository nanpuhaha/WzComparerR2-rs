//! 툴팁 카드 → RGBA8 소프트웨어 페인터 (CHR-10 1차).
//!
//! `wcr-core::chara::tooltip::TooltipCard`를 픽셀로 그린다. GPU를 쓰지 않으므로 헤드리스 CI에서
//! 결정적이고, 같은 결과를 화면(egui 텍스처)과 PNG 내보내기가 함께 쓴다(ADR 0013).
//!
//! # 글자는 `GlyphSource`가 그린다
//!
//! 폰트 래스터라이저를 트레이트로 두면 (a) 테스트가 스텁으로 픽셀을 검사하고, (b) 실제 앱은
//! 시스템 한글 폰트를 [`AbGlyphSource`]로 감싸 쓴다. 폰트 파일은 저장소에 넣지 않는다.
//!
//! # 원본과 맞춘 것
//!
//! * 폭 261px, 좌우 여백 13px, 이름 23px·일반 줄 15px, 구분선 1px, 아이콘 영역 94px.
//! * 배경은 `ARGB(204,0,51,85)`(반투명 남색), 테두리 1px.
//! * 요구치는 아이콘 오른쪽(97px)에 2열 3행(원본 `DrawGearReq` 위치).

use wcr_core::chara::GearGrade;
use wcr_core::chara::tooltip::{
    CARD_BACKGROUND, CARD_BACKGROUND_ALPHA, CARD_WIDTH, CardBlock, HERO_HEIGHT, LINE_HEIGHT,
    MUTED_COLOR, ORANGE_BRIGHT, PADDING_X, ReqStats, TITLE_HEIGHT, TooltipCard,
};
use wcr_core::tooltip::{Color, TextMeasure};

/// 테두리 색(원본 프레임 텍스처 대신 쓰는 근사값 — ADR 0013 D5).
const BORDER: Color = Color::rgb(120, 170, 210);
/// 구분선 색.
const DIVIDER: Color = Color::rgb(80, 110, 140);
/// 요구치가 0일 때(원본 `NumberType.Disabled` 계열).
const REQ_DISABLED: Color = Color::rgb(120, 120, 120);
/// 요구 라벨 색.
const REQ_LABEL: Color = Color::rgb(200, 200, 200);

/// 카드 최대 폭(px). 적대적 `width = u32::MAX`로 인한 패닉·CPU DoS를 막는다.
const MAX_CARD_WIDTH: u32 = 4096;
/// 글리프 크기 상한(px).
const MAX_GLYPH_SIZE: f32 = 512.0;

/// RGBA8 이미지.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rgba8Image {
    /// 폭.
    pub width: u32,
    /// 높이.
    pub height: u32,
    /// RGBA8 픽셀(행 우선, 길이 = width*height*4).
    pub pixels: Vec<u8>,
}

impl Rgba8Image {
    /// 이미지 한 장의 픽셀 수 상한(약 64 MiB).
    ///
    /// `enlarge_nearest(u32::MAX)` 같은 입력이 **할당 오버플로**로 패닉하지 않도록 막는다.
    pub const MAX_PIXELS: usize = 16 * 1024 * 1024;

    /// 투명 이미지.
    ///
    /// 크기가 넘치거나 상한을 넘으면 **폭·높이를 0으로 맞추고** 버퍼를 비운다. 폭·높이만 남기고
    /// 버퍼를 비우면 `width * height * 4`와 `pixels.len()`이 어긋나, `egui`의
    /// `ColorImage::from_rgba_unmultiplied`가 내부 `assert_eq!`로 패닉한다(교차 리뷰 재현).
    ///
    /// 그리기는 범위 검사를 하므로 0×0 이미지에 그려도 조용히 건너뛴다(`to_png()`는 실패를
    /// 돌려준다).
    #[must_use]
    pub fn new(width: u32, height: u32) -> Self {
        let length = (width as usize)
            .checked_mul(height as usize)
            .and_then(|pixels| pixels.checked_mul(4))
            .filter(|length| *length <= Self::MAX_PIXELS * 4)
            .unwrap_or(0);
        if length == 0 {
            return Self {
                width: 0,
                height: 0,
                pixels: Vec::new(),
            };
        }
        Self {
            width,
            height,
            pixels: vec![0; length],
        }
    }

    /// 픽셀 하나(범위 밖이면 `None`).
    #[must_use]
    pub fn pixel(&self, x: u32, y: u32) -> Option<[u8; 4]> {
        if x >= self.width || y >= self.height {
            return None;
        }
        let index = (y as usize * self.width as usize + x as usize) * 4;
        self.pixels
            .get(index..index + 4)
            .and_then(|slice| <[u8; 4]>::try_from(slice).ok())
    }

    /// PNG로 인코드한다(EXP-02 인코더 재사용).
    ///
    /// # Errors
    ///
    /// 크기가 0이거나 픽셀 길이가 맞지 않으면 [`wcr_core::PngError`].
    pub fn to_png(&self) -> Result<Vec<u8>, wcr_core::PngError> {
        wcr_core::encode_rgba8(self.width, self.height, &self.pixels)
    }

    /// 스트레이트 알파 Porter-Duff 합성(`to_png`/`copy_from`/`map.rs`와 동일한 규칙).
    fn blend(&mut self, x: i32, y: i32, color: Color, coverage: f32) {
        if x < 0 || y < 0 || x >= self.width as i32 || y >= self.height as i32 {
            return;
        }
        if !coverage.is_finite() || coverage <= 0.0 {
            return;
        }
        let sa = (f32::from(color.a) * coverage.clamp(0.0, 1.0)).round() as u32;
        if sa == 0 {
            return;
        }
        let index = (y as usize * self.width as usize + x as usize) * 4;
        let Some(pixel) = self.pixels.get_mut(index..index + 4) else {
            return;
        };
        let da = u32::from(pixel[3]);
        let inv = 255 - sa;
        let out_a = (sa + da * inv / 255).min(255);
        if out_a == 0 {
            pixel.copy_from_slice(&[0, 0, 0, 0]);
            return;
        }
        let src = [u32::from(color.r), u32::from(color.g), u32::from(color.b)];
        for (channel, slot) in pixel[..3].iter_mut().enumerate() {
            let dst = u32::from(*slot);
            let numerator = src[channel] * sa + dst * da * inv / 255;
            *slot = ((numerator + out_a / 2) / out_a).min(255) as u8;
        }
        pixel[3] = out_a as u8;
    }

    /// 단색 사각형(알파 합성, 뷰포트 클리핑).
    pub fn fill_rect(&mut self, x: i32, y: i32, width: u32, height: u32, color: Color) {
        if self.width == 0 || self.height == 0 {
            return;
        }
        let x0 = i64::from(x).max(0);
        let y0 = i64::from(y).max(0);
        let x1 = (i64::from(x) + i64::from(width)).min(i64::from(self.width));
        let y1 = (i64::from(y) + i64::from(height)).min(i64::from(self.height));
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        for py in y0..y1 {
            for px in x0..x1 {
                self.blend(px as i32, py as i32, color, 1.0);
            }
        }
    }

    /// 투명·반투명 사각형을 덮어쓴다(배경).
    fn fill_rect_over(&mut self, x: i32, y: i32, width: u32, height: u32, color: Color) {
        self.fill_rect(x, y, width, height, color);
    }

    /// 다른 이미지를 `(x, y)`에 그대로 복사한다(알파 합성, 스케일 없음).
    pub fn copy_from(&mut self, source: &Self, x: i32, y: i32) {
        if self.width == 0 || self.height == 0 || source.width == 0 || source.height == 0 {
            return;
        }
        let dst_x0 = i64::from(x).max(0);
        let dst_y0 = i64::from(y).max(0);
        let dst_x1 = (i64::from(x) + i64::from(source.width)).min(i64::from(self.width));
        let dst_y1 = (i64::from(y) + i64::from(source.height)).min(i64::from(self.height));
        if dst_x0 >= dst_x1 || dst_y0 >= dst_y1 {
            return;
        }
        for dst_y in dst_y0..dst_y1 {
            let sy = (dst_y - i64::from(y)) as u32;
            for dst_x in dst_x0..dst_x1 {
                let sx = (dst_x - i64::from(x)) as u32;
                let Some([r, g, b, a]) = source.pixel(sx, sy) else {
                    continue;
                };
                if a == 0 {
                    continue;
                }
                self.blend(
                    dst_x as i32,
                    dst_y as i32,
                    Color { r, g, b, a: 255 },
                    f32::from(a) / 255.0,
                );
            }
        }
    }

    /// 픽셀을 `factor`배로 늘린다 — 원본 `GearGraphics.EnlargeBitmap`(2배)의 일반화.
    ///
    /// 보간하지 않고 같은 픽셀을 복제한다(픽셀 아트가 뭉개지지 않는다).
    /// 크기가 넘치거나 상한을 넘으면 **원본을 그대로** 돌려준다(패닉 대신).
    #[must_use]
    pub fn enlarge_nearest(&self, factor: u32) -> Self {
        let factor = factor.max(1);
        let Some(width) = self.width.checked_mul(factor) else {
            return self.clone();
        };
        let Some(height) = self.height.checked_mul(factor) else {
            return self.clone();
        };
        let pixels = (width as usize)
            .checked_mul(height as usize)
            .filter(|pixels| *pixels <= Self::MAX_PIXELS);
        if pixels.is_none() {
            return self.clone();
        }
        let mut out = Self::new(width, height);
        for y in 0..self.height {
            for x in 0..self.width {
                let index = (y as usize * self.width as usize + x as usize) * 4;
                let Some(pixel) = self.pixels.get(index..index + 4) else {
                    continue;
                };
                for dy in 0..factor {
                    for dx in 0..factor {
                        let target = ((y as usize * factor as usize + dy as usize)
                            * width as usize
                            + x as usize * factor as usize
                            + dx as usize)
                            * 4;
                        if let Some(slot) = out.pixels.get_mut(target..target + 4) {
                            slot.copy_from_slice(pixel);
                        }
                    }
                }
            }
        }
        out
    }

    fn stroke_rect(&mut self, x: i32, y: i32, width: u32, height: u32, color: Color) {
        if self.width == 0 || self.height == 0 || width == 0 || height == 0 {
            return;
        }
        let x0 = i64::from(x);
        let y0 = i64::from(y);
        let x1 = x0 + i64::from(width) - 1;
        let y1 = y0 + i64::from(height) - 1;
        let min_x = x0.max(0);
        let max_x = x1.min(i64::from(self.width) - 1);
        let min_y = (y0 + 1).max(0);
        let max_y = (y1 - 1).min(i64::from(self.height) - 1);
        if min_x <= max_x {
            if y0 >= 0 && y0 < i64::from(self.height) {
                for px in min_x..=max_x {
                    self.blend(px as i32, y0 as i32, color, 1.0);
                }
            }
            if y1 != y0 && y1 >= 0 && y1 < i64::from(self.height) {
                for px in min_x..=max_x {
                    self.blend(px as i32, y1 as i32, color, 1.0);
                }
            }
        }
        if min_y <= max_y {
            if x0 >= 0 && x0 < i64::from(self.width) {
                for py in min_y..=max_y {
                    self.blend(x0 as i32, py as i32, color, 1.0);
                }
            }
            if x1 != x0 && x1 >= 0 && x1 < i64::from(self.width) {
                for py in min_y..=max_y {
                    self.blend(x1 as i32, py as i32, color, 1.0);
                }
            }
        }
    }
}

/// 글자 측정·그리기 인터페이스.
pub trait GlyphSource {
    /// 문자열 폭(px).
    fn measure(&self, text: &str, size: f32) -> f32;
    /// 한 줄 높이(px).
    fn line_height(&self, size: f32) -> f32;
    /// `(x, y)`를 **줄의 왼쪽 위**로 보고 그린다.
    fn draw(&self, target: &mut Rgba8Image, x: i32, y: i32, text: &str, size: f32, color: Color);
}

impl TextMeasure for &dyn GlyphSource {
    fn width(&self, text: &str, size: f32) -> f32 {
        (*self).measure(text, size)
    }
}

/// 카드 테두리 모양(`CharaSimResource` 프레임 텍스처 대신 쓰는 절차적 근사).
///
/// 원본은 등급별 테두리 텍스처(`GearItemBorderPen*`)와 9-slice 프레임을 쓴다. 텍스처는
/// `CharaSimResource`(별도 저장소)에 있어 저장소에 넣을 수 없으므로, 색·두께·모서리 강조를
/// 코드로 그린다. 등급 색은 원본 펜 값과 같다.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FrameStyle {
    /// 바깥 테두리.
    pub border: Color,
    /// 안쪽 테두리(1px 안쪽, 밝게).
    pub inner: Color,
    /// 배경(알파 포함).
    pub background: Color,
    /// 모서리 강조를 그리는가.
    pub corners: bool,
}

impl FrameStyle {
    /// 장비 등급별 테두리(원본 `GearItemBorderPen*`).
    #[must_use]
    pub fn for_grade(grade: GearGrade) -> Self {
        let border = match grade {
            GearGrade::C => Color::rgb(255, 0, 102),
            GearGrade::B => Color::rgb(102, 255, 255),
            GearGrade::A => Color::rgb(153, 102, 255),
            GearGrade::S => Color::rgb(255, 205, 0),
            GearGrade::Ss => Color::rgb(204, 255, 0),
            GearGrade::Special => Color::rgb(187, 187, 187),
        };
        Self {
            border,
            ..Self::default()
        }
    }
}

impl Default for FrameStyle {
    fn default() -> Self {
        Self {
            border: BORDER,
            inner: Color::rgb(190, 220, 245),
            background: Color {
                a: CARD_BACKGROUND_ALPHA,
                ..CARD_BACKGROUND
            },
            corners: true,
        }
    }
}

/// 페인트 옵션.
#[derive(Debug, Clone, Copy)]
pub struct PaintOptions {
    /// 일반 글자 크기.
    pub font_size: f32,
    /// 이름 글자 크기.
    pub title_size: f32,
    /// 카드 폭(원본 261).
    pub width: u32,
    /// 테두리·배경.
    pub frame: FrameStyle,
}

impl Default for PaintOptions {
    fn default() -> Self {
        Self {
            font_size: 11.0,
            title_size: 14.0,
            width: CARD_WIDTH,
            frame: FrameStyle::default(),
        }
    }
}

/// 카드 한 장을 그린다.
#[must_use]
pub fn paint_card(
    card: &TooltipCard,
    glyphs: &dyn GlyphSource,
    options: &PaintOptions,
) -> Rgba8Image {
    let width = if card.width == 0 {
        options.width
    } else {
        card.width
    };
    // 폭 0이면 `to_png()`가 실패하는 0×N 이미지가 나온다(교차 리뷰 재현). 최소 1px, 상한 4096px.
    let width = width.clamp(1, MAX_CARD_WIDTH);

    // 1패스: 줄 목록을 한 번만 만들어 높이 계산과 그리기가 함께 쓴다(예전에는 블록마다 4번 접었다).
    let lines: Vec<Vec<Vec<(String, Color)>>> = card
        .blocks
        .iter()
        .map(|block| block_lines(block, glyphs, options, width))
        .collect();
    let mut height: u32 = 9; // 위 여백
    for (block, block_lines) in card.blocks.iter().zip(&lines) {
        height = height.saturating_add(block_height(block, block_lines, glyphs, options, width));
    }
    height = height.saturating_add(9); // 아래 여백
    height = height.clamp(20, 200_000);
    // 폭×높이가 픽셀 상한을 넘으면 이미지가 0×0이 되어 버린다(그리기·PNG 저장 모두 불가).
    // 높이를 상한 안으로 줄여 **유효한 이미지**를 낸다(`MAX_PIXELS / width`는 1 이상).
    height = height.min((Rgba8Image::MAX_PIXELS / width as usize).max(1) as u32);

    let mut image = Rgba8Image::new(width, height);
    image.fill_rect_over(0, 0, width, height, options.frame.background);
    // 바깥 테두리 → 안쪽 밝은 테두리 → 모서리 강조(원본 프레임 텍스처의 3겹 근사).
    image.stroke_rect(0, 0, width, height, options.frame.border);
    if width > 2 && height > 2 {
        image.stroke_rect(1, 1, width - 2, height - 2, options.frame.inner);
    }
    if options.frame.corners && width > 4 && height > 4 {
        for (x, y) in [
            (1_i32, 1_i32),
            (width as i32 - 2, 1),
            (1, height as i32 - 2),
            (width as i32 - 2, height as i32 - 2),
        ] {
            image.fill_rect(x, y, 1, 1, options.frame.border);
        }
    }

    // 2패스: 그리기.
    let mut y: i32 = 9;
    for (block, block_lines) in card.blocks.iter().zip(&lines) {
        if y >= height as i32 {
            break;
        }
        let h = block_height(block, block_lines, glyphs, options, width);
        paint_block(&mut image, block, block_lines, y, width, glyphs, options);
        y = y.saturating_add(i32::try_from(h).unwrap_or(i32::MAX));
    }
    image
}

/// 카드 안쪽 폭(패딩 제외).
fn inner_width(width: u32) -> f32 {
    width.saturating_sub(PADDING_X * 2).max(1) as f32
}

/// px 길이(음수·비유한 값이 섮여도 랩어라운드 없이 픽셀 정수로).
fn px(value: u32) -> i32 {
    i32::try_from(value).unwrap_or(i32::MAX)
}

/// 픽셀 좌표(비유한·범위 밖 값은 0 또는 최대값으로).
fn px_of_f32(value: f32) -> i32 {
    if !value.is_finite() {
        return 0;
    }
    value.clamp(0.0, i32::MAX as f32) as i32
}

/// 글자 앞진폭을 다음 글자 위치로 쓰는 값 — 음수·비유한 값은 움직이지 않는다(원본은 항상 전진).
fn advance_px(advance: f32) -> i32 {
    if !advance.is_finite() || advance <= 0.0 {
        return 0;
    }
    px_of_f32(advance.ceil())
}

/// 한 블록의 줄 목록(색 유지). 원본처럼 폭을 넘으면 낱말 단위로 접는다.
fn block_lines(
    block: &CardBlock,
    glyphs: &dyn GlyphSource,
    options: &PaintOptions,
    width: u32,
) -> Vec<Vec<(String, Color)>> {
    let max = inner_width(width);
    match block {
        CardBlock::Title { text, color } => {
            wrap_spans(&[(text.clone(), *color)], glyphs, options.title_size, max)
        }
        CardBlock::Centered { text, color }
        | CardBlock::Line { text, color }
        | CardBlock::Section { text, color } => {
            wrap_spans(&[(text.clone(), *color)], glyphs, options.font_size, max)
        }
        CardBlock::Row { .. } => {
            // 두 칸 줄은 접지 않는다(부위 이름은 짧다). 넘치면 그리기에서 자른다.
            vec![Vec::new()]
        }
        CardBlock::Spans { spans } => wrap_spans(spans, glyphs, options.font_size, max),
        CardBlock::Job { text } => wrap_spans(
            &[(text.clone(), MUTED_COLOR)],
            glyphs,
            options.font_size,
            max,
        ),
        // 인라인 줄은 글자·그림을 섞어 배치하므로 [`layout_inline`]이 따로 계산한다.
        _ => Vec::new(),
    }
}

fn effective_line_height(glyphs: &dyn GlyphSource, size: f32) -> u32 {
    let glyph_h = glyphs.line_height(size);
    let extra = if glyph_h.is_finite() && glyph_h > 0.0 {
        glyph_h.ceil().min(MAX_GLYPH_SIZE) as u32
    } else {
        0
    };
    LINE_HEIGHT.max(extra)
}

fn text_block_height(lines: usize, line_h: u32) -> u32 {
    u32::try_from(lines.max(1))
        .unwrap_or(u32::MAX)
        .saturating_mul(line_h)
}

fn block_height(
    block: &CardBlock,
    lines: &[Vec<(String, Color)>],
    glyphs: &dyn GlyphSource,
    options: &PaintOptions,
    width: u32,
) -> u32 {
    match block {
        CardBlock::Title { .. } => {
            let line_h = effective_line_height(glyphs, options.title_size);
            TITLE_HEIGHT.max(text_block_height(lines.len(), line_h).saturating_add(8))
        }
        CardBlock::Centered { .. }
        | CardBlock::Line { .. }
        | CardBlock::Spans { .. }
        | CardBlock::Section { .. }
        | CardBlock::Job { .. } => {
            let line_h = effective_line_height(glyphs, options.font_size);
            text_block_height(lines.len(), line_h)
        }
        CardBlock::Row { .. } => effective_line_height(glyphs, options.font_size),
        CardBlock::Portrait {
            image,
            max_width,
            max_height,
        } => portrait_draw_size(image.as_ref(), *max_width, *max_height, width)
            .1
            .saturating_add(8),
        CardBlock::Divider => 1,
        CardBlock::Spacer { height } => *height,
        // `total = u32::MAX`에서 `* 18`이 넘쳐 패닉하던 것을 막는다(교차 리뷰 재현).
        // 그리기 루프도 유한해야 하므로 그릴 수 있는 별 수를 120개(8줄)로 묶는다.
        CardBlock::Stars { total, .. } => (*total).min(120).div_ceil(15).max(1).saturating_mul(18),
        CardBlock::Hero { .. } => HERO_HEIGHT,
        CardBlock::InlineLine { spans } => layout_inline(spans, glyphs, options, width).height,
    }
}

fn paint_block(
    image: &mut Rgba8Image,
    block: &CardBlock,
    lines: &[Vec<(String, Color)>],
    y: i32,
    width: u32,
    glyphs: &dyn GlyphSource,
    options: &PaintOptions,
) {
    match block {
        CardBlock::Title { .. }
        | CardBlock::Centered { .. }
        | CardBlock::Line { .. }
        | CardBlock::Spans { .. }
        | CardBlock::Section { .. }
        | CardBlock::Job { .. } => {
            let centered = matches!(block, CardBlock::Title { .. } | CardBlock::Centered { .. });
            let size = if matches!(block, CardBlock::Title { .. }) {
                options.title_size
            } else {
                options.font_size
            };
            let line_h = effective_line_height(glyphs, size);
            let total_h = i32::try_from(block_height(block, lines, glyphs, options, width))
                .unwrap_or(i32::MAX);
            let lines_count = i32::try_from(lines.len().max(1)).unwrap_or(i32::MAX);
            let text_h = total_h.min(lines_count.saturating_mul(line_h as i32));
            let glyph_h = glyphs.line_height(size);
            let v_pad = if glyph_h.is_finite() {
                ((line_h as f32 - glyph_h) / 2.0).round().max(0.0) as i32
            } else {
                0
            };
            let mut line_top = y
                .saturating_add(((total_h - text_h) / 2).max(0))
                .saturating_add(v_pad);
            for spans in lines {
                if line_top >= image.height as i32 {
                    break;
                }
                let total: f32 = spans
                    .iter()
                    .map(|(text, _)| glyphs.measure(text, size))
                    .sum();
                let mut x = if centered && total.is_finite() {
                    ((width as f32 - total) / 2.0).max(2.0) as i32
                } else {
                    PADDING_X as i32
                };
                for (text, color) in spans {
                    glyphs.draw(image, x, line_top, text, size, *color);
                    let advance = glyphs.measure(text, size);
                    if advance.is_finite() && advance > 0.0 {
                        x = x.saturating_add(advance.ceil() as i32);
                    }
                }
                line_top = line_top.saturating_add(line_h as i32);
            }
        }
        CardBlock::Row { left, right } => {
            let size = options.font_size;
            let line_h = effective_line_height(glyphs, size);
            let glyph_h = glyphs.line_height(size);
            let v_pad = if glyph_h.is_finite() {
                ((line_h as f32 - glyph_h) / 2.0).round().max(0.0) as i32
            } else {
                0
            };
            let top = y.saturating_add(v_pad);
            let max = inner_width(width);
            let raw_right_width: f32 = right
                .iter()
                .map(|(text, _)| glyphs.measure(text, size))
                .sum();
            // 오른쪽 칸이 카드보다 넓으면 카드 안으로 줄인다(예전에는 오른쪽 테두리를 덮었다).
            let right_owned;
            let right: &[(String, Color)] = if raw_right_width > max {
                right_owned = compact_spans(right, glyphs, size, max);
                &right_owned
            } else {
                right
            };
            let right_width: f32 = right
                .iter()
                .map(|(text, _)| glyphs.measure(text, size))
                .sum();
            let right_x =
                (width as f32 - PADDING_X as f32 - right_width).max(PADDING_X as f32) as i32;
            // 왼쪽 칸은 오른쪽 칸을 **침범하지 않는다** — 원본 `SetItemTooltipRender`은
            // `Compact`(끝에 `..`)로 잘라 오른쪽 칸 앞에 갖다 놓는다.
            let available = (right_x - PADDING_X as i32 - 4).max(0) as f32;
            let left = compact_spans(left, glyphs, size, available);
            let mut x = PADDING_X as i32;
            for (text, color) in &left {
                glyphs.draw(image, x, top, text, size, *color);
                let advance = glyphs.measure(text, size);
                if advance.is_finite() && advance > 0.0 {
                    x = x.saturating_add(advance.ceil() as i32);
                }
            }
            let mut right_x = right_x;
            for (text, color) in right {
                glyphs.draw(image, right_x, top, text, size, *color);
                let advance = glyphs.measure(text, size);
                if advance.is_finite() && advance > 0.0 {
                    right_x = right_x.saturating_add(advance.ceil() as i32);
                }
            }
        }
        CardBlock::Portrait {
            image: portrait,
            max_width,
            max_height,
        } => {
            if let Some(icon) = portrait
                && !icon.is_empty()
            {
                let (draw_width, draw_height) =
                    portrait_draw_size(Some(icon), *max_width, *max_height, width);
                let x = PADDING_X as i32
                    + ((inner_width(width) as u32).saturating_sub(draw_width) / 2) as i32;
                blit_icon(image, icon, x, y.saturating_add(4), draw_width, draw_height);
            }
        }
        CardBlock::Divider => {
            let end_x = (width as i32).saturating_sub(PADDING_X as i32);
            for x in (PADDING_X as i32..end_x).step_by(2) {
                image.fill_rect(x, y, 1, 1, DIVIDER);
            }
        }
        CardBlock::Spacer { .. } => {}
        CardBlock::Stars { filled, total } => {
            let size = options.font_size;
            let mut row_top = y;
            // 별은 최대 30개(2줄)지만, 적대 입력(`u32::MAX`)에서도 유한하게 그린다.
            let mut remaining = (*total).min(120);
            let mut index = 0;
            while remaining > 0 && row_top < image.height as i32 {
                let count = remaining.min(15);
                let mut x = PADDING_X as i32;
                for slot in 0..count {
                    let text = if index + slot < *filled { "★" } else { "☆" };
                    glyphs.draw(image, x, row_top, text, size, ORANGE_BRIGHT);
                    x = x.saturating_add(12);
                }
                remaining -= count;
                index += count;
                row_top = row_top.saturating_add(18);
            }
        }
        CardBlock::Hero { icon, req } => {
            if let Some(icon) = icon
                && !icon.is_empty()
            {
                let max_side = 68_u32;
                let (draw_width, draw_height) = portrait_size(Some(icon), max_side, max_side);
                blit_icon(
                    image,
                    icon,
                    PADDING_X as i32,
                    y.saturating_add(8),
                    draw_width,
                    draw_height,
                );
            }
            draw_req(image, req, 97, y.saturating_add(56), glyphs, options);
        }
        CardBlock::InlineLine { spans } => {
            let layout = layout_inline(spans, glyphs, options, width);
            let size = options.font_size;
            let line_h = effective_line_height(glyphs, size);
            let glyph_h = glyphs.line_height(size);
            let mut line_top = y;
            for line in &layout.lines {
                // 원본 `DrawString`는 인라인 그림에 `ImageVerticalAlignment.Center`를 쓴다 —
                // 그림이 줄을 늘렸으면 그 줄의 글자도 세로 가운데에 놓는다.
                let line_height = px(line.height);
                let glyph_height = if glyph_h.is_finite() {
                    px_of_f32(glyph_h)
                } else {
                    px(line_h)
                };
                let v_pad = if line_height > glyph_height {
                    (line_height.saturating_sub(glyph_height)) / 2
                } else {
                    0
                };
                let mut x = PADDING_X as i32;
                for item in &line.items {
                    match item {
                        InlineItem::Text {
                            text,
                            color,
                            advance,
                        } => {
                            glyphs.draw(
                                image,
                                x,
                                line_top.saturating_add(v_pad),
                                text,
                                size,
                                *color,
                            );
                            x = x.saturating_add(advance_px(*advance));
                        }
                        InlineItem::Image {
                            image: icon,
                            width: draw_width,
                            height: draw_height,
                        } => {
                            let top = line_top
                                .saturating_add(line_height.saturating_sub(px(*draw_height)) / 2);
                            blit_icon(image, icon, x, top, *draw_width, *draw_height);
                            x = x.saturating_add(px(*draw_width).saturating_add(2));
                        }
                    }
                }
                line_top = line_top.saturating_add(line_height);
            }
        }
    }
}

/// 인라인 한 줄에 놓인 것.
enum InlineItem {
    /// 글자 조각과 그 앞진폭(px).
    Text {
        /// 글자.
        text: String,
        /// 색.
        color: Color,
        /// 앞진폭(px).
        advance: f32,
    },
    /// 그림.
    Image {
        /// 그림.
        image: wcr_core::chara::tooltip::IconImage,
        /// 그릴 폭.
        width: u32,
        /// 그릴 높이.
        height: u32,
    },
}

/// 인라인 줄의 배치 결과.
struct InlineLayout {
    /// 시각적 줄들.
    lines: Vec<InlineVisualLine>,
    /// 전체 높이(px).
    height: u32,
}

/// 인라인 한 줄.
struct InlineVisualLine {
    /// 놓인 것들.
    items: Vec<InlineItem>,
    /// 줄 높이(px).
    height: u32,
}

/// 인라인 글자·그림을 폭에 맞춰 접는다(원본 `GearGraphics.DrawString`의 인라인 이미지 처리).
///
/// 글자는 **글자 단위**로 접고(한글·CJK), 그림은 쪼개지 않는다. 그림이 줄 높이보다 크면 그 줄이
/// 높아진다(원본도 아이콘 32px만큼 줄이 늘어난다).
fn layout_inline(
    spans: &[wcr_core::chara::tooltip::TooltipSpan],
    glyphs: &dyn GlyphSource,
    options: &PaintOptions,
    width: u32,
) -> InlineLayout {
    use wcr_core::chara::tooltip::TooltipSpan;

    let max = inner_width(width);
    let size = options.font_size;
    let line_h = effective_line_height(glyphs, size);
    let mut lines: Vec<InlineVisualLine> = Vec::new();
    let mut current = InlineVisualLine {
        items: Vec::new(),
        height: line_h,
    };
    let mut x = 0.0_f32;

    let new_line =
        |lines: &mut Vec<InlineVisualLine>, current: &mut InlineVisualLine, x: &mut f32| {
            lines.push(std::mem::replace(
                current,
                InlineVisualLine {
                    items: Vec::new(),
                    height: line_h,
                },
            ));
            *x = 0.0;
        };

    for span in spans {
        match span {
            TooltipSpan::Text { text, color } => {
                let mut buffer = String::new();
                for ch in text.chars() {
                    if ch == '\n' {
                        if !buffer.is_empty() {
                            let advance = glyphs.measure(&buffer, size);
                            current.items.push(InlineItem::Text {
                                text: std::mem::take(&mut buffer),
                                color: *color,
                                advance,
                            });
                            x += advance.max(0.0);
                        }
                        new_line(&mut lines, &mut current, &mut x);
                        continue;
                    }
                    let mut candidate = buffer.clone();
                    candidate.push(ch);
                    let advance = glyphs.measure(&candidate, size);
                    // 새 span의 첫 글자도 줄 끝에서 줄바꾸기한다(앞 span이 줄을 다 쳐운 경우
                    // `buffer`가 비어 있다). 원본 `DrawString`도 그렇게 접는다.
                    if advance.is_finite() && x + advance > max && (!buffer.is_empty() || x > 0.0) {
                        if !buffer.is_empty() {
                            let advance = glyphs.measure(&buffer, size);
                            current.items.push(InlineItem::Text {
                                text: std::mem::take(&mut buffer),
                                color: *color,
                                advance,
                            });
                        }
                        new_line(&mut lines, &mut current, &mut x);
                        // 줄 첫머리의 공백은 버린다(원본 `DrawString`도 그렇게 접는다).
                        if ch == ' ' {
                            continue;
                        }
                    }
                    buffer.push(ch);
                }
                if !buffer.is_empty() {
                    let advance = glyphs.measure(&buffer, size);
                    current.items.push(InlineItem::Text {
                        text: buffer,
                        color: *color,
                        advance,
                    });
                    x += advance.max(0.0);
                }
            }
            TooltipSpan::Image {
                image,
                width: requested_width,
                height: requested_height,
            } => {
                if image.is_empty() {
                    continue;
                }
                let (draw_width, draw_height) =
                    inline_image_size(image, *requested_width, *requested_height, max);
                if draw_width == 0 || draw_height == 0 {
                    continue;
                }
                if x > 0.0 && x + draw_width as f32 > max {
                    new_line(&mut lines, &mut current, &mut x);
                }
                current.height = current.height.max(draw_height);
                current.items.push(InlineItem::Image {
                    image: image.clone(),
                    width: draw_width,
                    height: draw_height,
                });
                x += draw_width as f32 + 2.0;
            }
        }
    }
    lines.push(current);
    let height = lines
        .iter()
        .fold(0_u32, |sum, line| sum.saturating_add(line.height));
    InlineLayout { lines, height }
}

/// 인라인 그림의 그리기 크기(요청 상자 안, 원본 크기 이하, 카드 폭·높이 이하).
///
/// 높이에도 상한을 둔다. `#@id@`처럼 요청 높이가 0이면 원본 높이에 배율을 곱하는데,
/// 세로로 긴 그림·큰 배율 입력이 수만 px 이미지를 만들면 안 된다(카드 픽셀 폭발).
const MAX_INLINE_IMAGE_HEIGHT: u32 = 240;

fn inline_image_size(
    image: &wcr_core::chara::tooltip::IconImage,
    requested_width: u32,
    requested_height: u32,
    max_width: f32,
) -> (u32, u32) {
    let scale = image.scale.max(1);
    let natural_w = image.width.saturating_mul(scale).max(1);
    let natural_h = image.height.saturating_mul(scale).max(1);
    let box_w = if requested_width == 0 {
        natural_w
    } else {
        requested_width
    };
    let box_h = if requested_height == 0 {
        natural_h
    } else {
        requested_height
    };
    let limit_w = box_w.min(max_width.max(1.0) as u32).max(1);
    let limit_h = box_h.clamp(1, MAX_INLINE_IMAGE_HEIGHT);
    let factor = (limit_w as f64 / natural_w as f64)
        .min(limit_h as f64 / natural_h as f64)
        .min(1.0);
    (
        ((natural_w as f64 * factor) as u32).max(1),
        ((natural_h as f64 * factor) as u32).max(1),
    )
}

/// 초상 그림의 카드 폭 제한을 반영한 그리기 크기(1패스 높이와 2패스 그리기가 함께 쓴다).
fn portrait_draw_size(
    image: Option<&wcr_core::chara::tooltip::IconImage>,
    max_width: u32,
    max_height: u32,
    card_width: u32,
) -> (u32, u32) {
    let inner_max = inner_width(card_width).max(1.0) as u32;
    portrait_size(image, max_width.min(inner_max), max_height)
}

/// 초상 그림의 그리기 크기(비율 유지, 최대 상자 안).
fn portrait_size(
    image: Option<&wcr_core::chara::tooltip::IconImage>,
    max_width: u32,
    max_height: u32,
) -> (u32, u32) {
    let Some(image) = image else {
        return (0, 0);
    };
    if image.is_empty() || max_width == 0 || max_height == 0 {
        return (0, 0);
    }
    let scale = image.scale.max(1);
    let width = image.width.saturating_mul(scale);
    let height = image.height.saturating_mul(scale);
    let factor = (max_width as f64 / width as f64).min(max_height as f64 / height as f64);
    let factor = factor.min(1.0);
    (
        ((width as f64 * factor) as u32).max(1),
        ((height as f64 * factor) as u32).max(1),
    )
}

/// 색 조각들을 폭에 맞춰 접는다(낱말 경계, `\n`은 강제 줄바꿈, `\r`·제어 문자 정제).
fn wrap_spans(
    spans: &[(String, Color)],
    glyphs: &dyn GlyphSource,
    size: f32,
    max_width: f32,
) -> Vec<Vec<(String, Color)>> {
    let max_width = if max_width.is_finite() {
        max_width.max(1.0)
    } else {
        1.0
    };
    let mut lines: Vec<Vec<(String, Color)>> = Vec::new();
    let mut line: Vec<(String, Color)> = Vec::new();
    let mut width = 0.0_f32;

    for (text, color) in spans {
        let clean = sanitize_span_text(text);
        for (paragraph_index, paragraph) in clean.split('\n').enumerate() {
            if paragraph_index > 0 {
                lines.push(std::mem::take(&mut line));
                width = 0.0;
            }
            if paragraph.is_empty() {
                continue;
            }
            for (word_index, word) in paragraph.split(' ').enumerate() {
                let space = if word_index == 0 {
                    0.0
                } else {
                    glyphs.measure(" ", size)
                };
                let word_width = glyphs.measure(word, size);
                if width + space + word_width > max_width && !line.is_empty() {
                    lines.push(std::mem::take(&mut line));
                    width = 0.0;
                } else if space > 0.0 {
                    push_char(&mut line, ' ', *color);
                    width += space;
                }
                if word.is_empty() {
                    continue;
                }
                if word_width > max_width && width == 0.0 {
                    // 낱말 하나가 카드 폭을 넘는다. 한글·한자(CJK)는 글자 사이에서 접는다
                    // (원본 GDI+ `TextRenderer`도 그렇게 접는다). 글자 단위로 넘기지 않으면
                    // 줄 끝에서 잘려 나간다.
                    for ch in word.chars() {
                        let mut buffer = [0_u8; 4];
                        let piece = ch.encode_utf8(&mut buffer);
                        let piece_width = glyphs.measure(piece, size);
                        if width + piece_width > max_width && !line.is_empty() {
                            lines.push(std::mem::take(&mut line));
                            width = 0.0;
                        }
                        push_char(&mut line, ch, *color);
                        width += piece_width;
                    }
                    continue;
                }
                line.push((word.to_owned(), *color));
                width += word_width;
            }
        }
    }
    if !line.is_empty() {
        lines.push(line);
    }
    if lines.is_empty() {
        lines.push(Vec::new());
    }
    lines
}

fn sanitize_span_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        if ch == '\n' {
            out.push('\n');
        } else if ch == '\t' {
            out.push(' ');
        } else if !ch.is_control() {
            out.push(ch);
        }
    }
    out
}

fn push_char(line: &mut Vec<(String, Color)>, ch: char, color: Color) {
    match line.last_mut() {
        Some((text, last_color)) if *last_color == color => text.push(ch),
        _ => {
            let mut buffer = [0_u8; 4];
            let piece = ch.encode_utf8(&mut buffer);
            line.push((piece.to_owned(), color));
        }
    }
}

/// 왼쪽 칸을 `max_width`에 맞게 줄인다 — 원본 GDI+ `Compact`처럼 끝에 `..`을 붙인다.
///
/// 두 칸 줄(Row)은 접지 않으므로, 이름이 길면 오른쪽 분류 칸과 겹쳐 둘 다 읽을 수 없게 된다.
fn compact_spans(
    spans: &[(String, Color)],
    glyphs: &dyn GlyphSource,
    size: f32,
    max_width: f32,
) -> Vec<(String, Color)> {
    const ELLIPSIS: &str = "..";
    let total: f32 = spans
        .iter()
        .map(|(text, _)| glyphs.measure(text, size))
        .sum();
    // 1) 폭 안에 들어가면 그대로 그린다. `..`보다 좁은 칸이라도 **들어가는 글자는 지우지 않는다**
    //    (예전에는 이 검사를 먼저 해 `..`보다 좁은 정상 텍스트까지 비웠다 — 교차 리뷰 재현).
    if total <= max_width {
        return spans.to_vec();
    }
    // 2) 잘라야 하는데 `..`조차 안 들어가면 아무것도 그리지 않는다 — `..`만 그리면 오른쪽 칸과
    //    겹쳤다.
    if max_width <= 0.0 || max_width < glyphs.measure(ELLIPSIS, size) {
        return Vec::new();
    }
    let budget = (max_width - glyphs.measure(ELLIPSIS, size)).max(0.0);
    let mut out: Vec<(String, Color)> = Vec::new();
    let mut used = 0.0_f32;
    'spans: for (text, color) in spans {
        let mut piece = String::new();
        for ch in text.chars() {
            let mut buffer = [0_u8; 4];
            let glyph = ch.encode_utf8(&mut buffer);
            let width = glyphs.measure(glyph, size);
            if used + width > budget {
                if !piece.is_empty() {
                    out.push((piece, *color));
                }
                break 'spans;
            }
            piece.push(ch);
            used += width;
        }
        out.push((piece, *color));
    }
    match out.last_mut() {
        Some(last) => last.0.push_str(ELLIPSIS),
        None => out.push((ELLIPSIS.to_owned(), MUTED_COLOR)),
    }
    out
}

fn blit_icon(
    image: &mut Rgba8Image,
    icon: &wcr_core::chara::tooltip::IconImage,
    x: i32,
    y: i32,
    draw_width: u32,
    draw_height: u32,
) {
    for dy in 0..draw_height {
        for dx in 0..draw_width {
            let sx = (dx as u64 * u64::from(icon.width) / u64::from(draw_width.max(1))) as u32;
            let sy = (dy as u64 * u64::from(icon.height) / u64::from(draw_height.max(1))) as u32;
            let index = (sy as usize * icon.width as usize + sx as usize) * 4;
            let Some(pixel) = icon.rgba.get(index..index + 4) else {
                continue;
            };
            let alpha = f32::from(pixel[3]) / 255.0;
            if alpha <= 0.0 {
                continue;
            }
            image.blend(
                x + dx as i32,
                y + dy as i32,
                Color {
                    r: pixel[0],
                    g: pixel[1],
                    b: pixel[2],
                    a: 255,
                },
                alpha,
            );
        }
    }
}

fn draw_req(
    image: &mut Rgba8Image,
    req: &ReqStats,
    x: i32,
    y: i32,
    glyphs: &dyn GlyphSource,
    options: &PaintOptions,
) {
    let size = options.font_size;
    let line = |offset: i32| y.saturating_add(offset);
    let level = req.level.saturating_sub(req.reduce);
    let mut draw = |dx: i32, dy: i32, text: &str, color: Color| {
        glyphs.draw(image, x.saturating_add(dx), line(dy), text, size, color);
    };
    draw(0, 0, "Lv.", REQ_LABEL);
    draw(22, 0, &level.max(0).to_string(), req_color(level > 0));
    if req.pop != 0 {
        draw(62, 0, "인기도", REQ_LABEL);
        draw(104, 0, &req.pop.to_string(), ORANGE_BRIGHT);
    }
    draw(0, 15, "STR", REQ_LABEL);
    draw(28, 15, &req.str_.to_string(), req_color(req.str_ != 0));
    draw(62, 15, "LUK", REQ_LABEL);
    draw(90, 15, &req.luk.to_string(), req_color(req.luk != 0));
    draw(0, 27, "DEX", REQ_LABEL);
    draw(28, 27, &req.dex.to_string(), req_color(req.dex != 0));
    draw(62, 27, "INT", REQ_LABEL);
    draw(90, 27, &req.int.to_string(), req_color(req.int != 0));
}

fn req_color(enabled: bool) -> Color {
    if enabled { ORANGE_BRIGHT } else { REQ_DISABLED }
}

/// `ab_glyph` 기반 글리프 소스(앱에서 시스템 한글 폰트를 감싼다).
#[derive(Debug, Clone)]
pub struct AbGlyphSource {
    font: std::sync::Arc<ab_glyph::FontVec>,
}

impl AbGlyphSource {
    /// 폰트 파일 바이트로 만든다(단일 폰트 또는 첫 글꼴).
    ///
    /// # Errors
    ///
    /// 지원하지 않는 폰트 형식이면 오류 문자열.
    pub fn from_bytes(bytes: Vec<u8>) -> Result<Self, String> {
        Self::from_bytes_and_index(bytes, 0)
    }

    /// 폰트 파일 바이트와 TTC 컬렉션 인덱스로 만든다.
    ///
    /// # Errors
    ///
    /// 지원하지 않는 폰트 형식이거나 인덱스가 범위를 벗어나면 오류 문자열.
    pub fn from_bytes_and_index(bytes: Vec<u8>, index: u32) -> Result<Self, String> {
        ab_glyph::FontVec::try_from_vec_and_index(bytes, index)
            .map(|font| Self {
                font: std::sync::Arc::new(font),
            })
            .map_err(|error| format!("폰트를 읽을 수 없다: {error}"))
    }
}

fn sanitize_glyph_size(size: f32) -> Option<f32> {
    if !size.is_finite() || size <= 0.0 {
        return None;
    }
    Some(size.min(MAX_GLYPH_SIZE))
}

impl GlyphSource for AbGlyphSource {
    fn measure(&self, text: &str, size: f32) -> f32 {
        use ab_glyph::{Font, ScaleFont};
        let Some(size) = sanitize_glyph_size(size) else {
            return 0.0;
        };
        let scaled = self.font.as_scaled(size);
        text.chars()
            .filter(|ch| !ch.is_control())
            .map(|ch| {
                let adv = scaled.h_advance(self.font.glyph_id(ch));
                if adv.is_finite() && adv > 0.0 {
                    adv
                } else {
                    0.0
                }
            })
            .sum()
    }

    fn line_height(&self, size: f32) -> f32 {
        use ab_glyph::{Font, ScaleFont};
        let Some(size) = sanitize_glyph_size(size) else {
            return 0.0;
        };
        let scaled = self.font.as_scaled(size);
        let h = scaled.ascent() - scaled.descent();
        if h.is_finite() && h > 0.0 { h } else { 0.0 }
    }

    fn draw(&self, target: &mut Rgba8Image, x: i32, y: i32, text: &str, size: f32, color: Color) {
        use ab_glyph::{Font, ScaleFont};
        let Some(size) = sanitize_glyph_size(size) else {
            return;
        };
        let scaled = self.font.as_scaled(size);
        let baseline = y as f32 + scaled.ascent();
        if !baseline.is_finite() {
            return;
        }
        let mut caret = x as f32;
        for ch in text.chars() {
            if ch.is_control() {
                continue;
            }
            let id = self.font.glyph_id(ch);
            let glyph = id.with_scale_and_position(size, ab_glyph::point(caret, baseline));
            if let Some(outlined) = self.font.outline_glyph(glyph) {
                let bounds = outlined.px_bounds();
                if bounds.min.x.is_finite() && bounds.min.y.is_finite() {
                    let min_x = bounds.min.x as i32;
                    let min_y = bounds.min.y as i32;
                    outlined.draw(|gx, gy, coverage| {
                        target.blend(
                            min_x.saturating_add(gx as i32),
                            min_y.saturating_add(gy as i32),
                            color,
                            coverage,
                        );
                    });
                }
            }
            let adv = scaled.h_advance(id);
            if adv.is_finite() && adv > 0.0 {
                caret += adv;
            }
        }
    }
}

/// 테스트용 스텁: 글자 하나를 `size*0.6 × size` 사각형으로 그린다.
///
/// 폰트 파일 없이 레이아웃·픽셀을 검사하기 위한 것이다.
#[derive(Debug, Clone, Copy, Default)]
pub struct StubGlyphSource;

impl GlyphSource for StubGlyphSource {
    fn measure(&self, text: &str, size: f32) -> f32 {
        let Some(size) = sanitize_glyph_size(size) else {
            return 0.0;
        };
        text.chars().filter(|ch| !ch.is_control()).count() as f32 * size * 0.6
    }

    fn line_height(&self, size: f32) -> f32 {
        sanitize_glyph_size(size).unwrap_or(0.0)
    }

    fn draw(&self, target: &mut Rgba8Image, x: i32, y: i32, text: &str, size: f32, color: Color) {
        let Some(size) = sanitize_glyph_size(size) else {
            return;
        };
        let mut caret = x as f32;
        let width = (size * 0.6).max(1.0) as u32;
        let height = size.max(1.0) as u32;
        for ch in text.chars() {
            if ch.is_control() {
                continue;
            }
            target.fill_rect(caret.round() as i32, y, width, height, color);
            caret += size * 0.6;
        }
    }
}

#[cfg(test)]
mod tests {
    use wcr_core::chara::tooltip::{CARD_WIDTH, CardBlock, IconImage, ReqStats, TooltipCard};
    use wcr_core::tooltip::Document;

    use super::{
        AbGlyphSource, GlyphSource, PaintOptions, Rgba8Image, StubGlyphSource, paint_card,
    };

    fn card() -> TooltipCard {
        let mut card = TooltipCard::new();
        card.blocks.push(CardBlock::Title {
            text: "빨간 모자".to_owned(),
            color: wcr_core::tooltip::Color::WHITE,
        });
        card.blocks.push(CardBlock::Divider);
        card.blocks.push(CardBlock::Hero {
            icon: None,
            req: ReqStats {
                level: 10,
                str_: 20,
                ..ReqStats::default()
            },
        });
        card.blocks.push(CardBlock::Line {
            text: "STR : +3".to_owned(),
            color: wcr_core::tooltip::Color::WHITE,
        });
        card
    }

    #[test]
    fn paints_card_with_background_and_lines() {
        let image = paint_card(&card(), &StubGlyphSource, &PaintOptions::default());
        assert_eq!(image.width, CARD_WIDTH);
        assert!(image.height > 150);
        // 배경은 반투명 남색(0,51,85,204) 스트레이트 알파이고 가장자리는 테두리 색.
        let background = image.pixel(5, 5).expect("pixel");
        assert_eq!(
            background,
            [0, 51, 85, 204],
            "스트레이트 알파 배경: {background:?}"
        );
        assert!(
            background[2] > background[0],
            "파랑이 빨강보다 진하다: {background:?}"
        );
        let corner = image.pixel(0, 0).expect("corner");
        assert!(corner[3] > 0, "테두리가 그려진다");
    }

    #[test]
    fn title_text_is_painted() {
        let image = paint_card(&card(), &StubGlyphSource, &PaintOptions::default());
        // 이름 줄(9..32)에 흰 픽셀이 있어야 한다.
        let mut white = 0;
        for y in 9..32 {
            for x in 0..CARD_WIDTH {
                if let Some([r, g, b, a]) = image.pixel(x, y)
                    && a > 200
                    && r > 200
                    && g > 200
                    && b > 200
                {
                    white += 1;
                }
            }
        }
        assert!(white > 20, "흰 글자가 그려져야 한다: {white}");
    }

    #[test]
    fn icon_is_blitted_into_hero() {
        let mut card = TooltipCard::new();
        card.blocks.push(CardBlock::Hero {
            icon: Some(IconImage {
                width: 2,
                height: 2,
                scale: 1,
                rgba: [255, 0, 0, 255].repeat(4),
                alt: "빨간 네모".to_owned(),
            }),
            req: ReqStats::default(),
        });
        let image = paint_card(&card, &StubGlyphSource, &PaintOptions::default());
        // 위 여백 9 + Hero 시작. 아이콘은 Hero의 (13, +8)에 놓인다.
        let pixel = image.pixel(13, 9 + 8).expect("pixel");
        assert!(pixel[0] > 200 && pixel[1] < 60, "아이콘 빨강: {pixel:?}");
    }

    /// 인라인 줄은 글자와 그림을 섞어 그리고, 그림이 큰 줄은 줄 높이가 늘어난다.
    #[test]
    fn inline_line_paints_text_and_images_together() {
        use wcr_core::chara::tooltip::TooltipSpan;
        let mut card = TooltipCard::new();
        card.blocks.push(CardBlock::InlineLine {
            spans: vec![
                TooltipSpan::text("아이콘", wcr_core::tooltip::Color::WHITE),
                TooltipSpan::Image {
                    image: IconImage {
                        width: 20,
                        height: 20,
                        scale: 1,
                        rgba: [0, 255, 0, 255].repeat(400),
                        alt: "초록 네모".to_owned(),
                    },
                    width: 32,
                    height: 32,
                },
                TooltipSpan::text("뒤 글자", wcr_core::tooltip::Color::WHITE),
            ],
        });
        let image = paint_card(&card, &StubGlyphSource, &PaintOptions::default());
        // 20px 그림이 든 줄은 15px보다 높다(위 9 + 20 + 아래 9).
        assert_eq!(image.height, 38, "그림만큼 줄이 늘어나지 않았다");
        // 그림은 줄 첫머리 글자(6글자×6.6≈39.6px) 뒤, 세로 가운데에 놓인다.
        let mut green = 0;
        for y in 0..image.height {
            for x in 0..image.width {
                if let Some([r, g, b, a]) = image.pixel(x, y)
                    && a > 200
                    && g > 200
                    && r < 60
                    && b < 60
                {
                    green += 1;
                }
            }
        }
        assert_eq!(green, 20 * 20, "20×20 초록 그림이 그려져야 한다: {green}");
    }

    /// 인라인 글자도 카드 폭을 넘으면 접힌다.
    #[test]
    fn inline_line_wraps_long_text() {
        use wcr_core::chara::tooltip::TooltipSpan;
        let mut card = TooltipCard::new();
        card.blocks.push(CardBlock::InlineLine {
            spans: vec![TooltipSpan::text(
                "가".repeat(40),
                wcr_core::tooltip::Color::WHITE,
            )],
        });
        let image = paint_card(&card, &StubGlyphSource, &PaintOptions::default());
        assert_eq!(image.height, 9 + 2 * 15 + 9);
    }

    /// 앞 span이 줄을 다 채운 뒤 새 span이 시작해도 첫 글자가 줄바꾸기된다(오른쪽 여백 침범 금지).
    #[test]
    fn inline_new_span_wraps_at_the_right_edge() {
        use wcr_core::chara::tooltip::TooltipSpan;
        let mut card = TooltipCard::new();
        card.blocks.push(CardBlock::InlineLine {
            spans: vec![
                TooltipSpan::text("a".repeat(35), wcr_core::tooltip::Color::WHITE),
                TooltipSpan::text("Z", wcr_core::tooltip::Color::rgb(255, 0, 0)),
            ],
        });
        let image = paint_card(&card, &StubGlyphSource, &PaintOptions::default());
        assert_eq!(image.height, 9 + 2 * 15 + 9, "줄을 바꾸지 않았다");
        let mut stray = 0;
        for y in 0..image.height {
            for x in (image.width.saturating_sub(13))..image.width {
                if let Some([r, _, _, a]) = image.pixel(x, y)
                    && a > 200
                    && r > 200
                {
                    stray += 1;
                }
            }
        }
        assert_eq!(stray, 0, "오른쪽 여백으로 글자가 샜다");
    }

    /// 인라인 그림 높이에 상한이 있다 — 큰 배율·세로로 긴 그림이 수만 px 카드를 만들면 안 된다.
    #[test]
    fn inline_image_height_is_capped() {
        use wcr_core::chara::tooltip::TooltipSpan;
        let mut card = TooltipCard::new();
        card.blocks.push(CardBlock::InlineLine {
            spans: vec![TooltipSpan::Image {
                image: IconImage {
                    width: 1,
                    height: 500,
                    scale: 100,
                    rgba: [0, 255, 0, 255].repeat(500),
                    alt: "세로로 긴 그림".to_owned(),
                },
                width: 0,
                height: 0,
            }],
        });
        let image = paint_card(&card, &StubGlyphSource, &PaintOptions::default());
        assert!(
            image.height < 400,
            "인라인 그림이 카드를 터뜨렸다: {}x{}",
            image.width,
            image.height
        );
        assert!(image.pixels.len() < 1_000_000, "{}", image.pixels.len());
    }

    /// 음수·비유한 앞진폭을 주는 글리프 원천에서도 캐럿이 왼쪽으로 후퇴하지 않는다.
    #[test]
    fn negative_advance_keeps_the_caret_moving_right() {
        use std::cell::RefCell;

        use wcr_core::chara::tooltip::TooltipSpan;

        struct NegativeAdvance(RefCell<Vec<i32>>);

        impl GlyphSource for NegativeAdvance {
            fn measure(&self, _text: &str, _size: f32) -> f32 {
                -10.0
            }
            fn line_height(&self, size: f32) -> f32 {
                size
            }
            fn draw(
                &self,
                target: &mut Rgba8Image,
                x: i32,
                y: i32,
                _text: &str,
                _size: f32,
                color: wcr_core::tooltip::Color,
            ) {
                self.0.borrow_mut().push(x);
                target.fill_rect(x, y, 2, 2, color);
            }
        }

        let glyphs = NegativeAdvance(RefCell::new(Vec::new()));
        let mut card = TooltipCard::new();
        card.blocks.push(CardBlock::InlineLine {
            spans: vec![
                TooltipSpan::text("A", wcr_core::tooltip::Color::WHITE),
                TooltipSpan::text("B", wcr_core::tooltip::Color::WHITE),
            ],
        });
        let _ = paint_card(&card, &glyphs, &PaintOptions::default());
        let draws = glyphs.0.borrow().clone();
        assert_eq!(draws.len(), 2, "{draws:?}");
        assert!(
            draws[1] >= draws[0] && draws[0] >= 13,
            "두 번째 span이 왼쪽으로 후퇴했다: {draws:?}"
        );
    }

    #[test]
    fn empty_card_has_minimum_size() {
        let image = paint_card(
            &TooltipCard::new(),
            &StubGlyphSource,
            &PaintOptions::default(),
        );
        assert_eq!(image.width, CARD_WIDTH);
        assert!(image.height >= 20);
    }

    #[test]
    fn rgba_image_exposes_pixels_and_png() {
        let image = Rgba8Image::new(2, 2);
        assert_eq!(image.pixel(1, 1), Some([0, 0, 0, 0]));
        assert_eq!(image.pixel(2, 0), None);
        let png = image.to_png().expect("png");
        assert_eq!(&png[..8], &wcr_core::export::PNG_SIGNATURE);
    }

    #[test]
    fn long_unbroken_cjk_text_wraps_inside_the_card() {
        // 스텁은 글자당 6.6px: 40자 = 264px > 안쪽 폭 235px. 한글 설명에는 띄어쓰기 없이
        // 긴 낱말이 흔하고, CJK는 글자 사이에서 접어야 한다(원본 GDI+도 그렇게 접는다).
        let mut card = TooltipCard::new();
        card.blocks.push(CardBlock::Line {
            text: "가".repeat(40),
            color: wcr_core::tooltip::Color::WHITE,
        });
        let image = paint_card(&card, &StubGlyphSource, &PaintOptions::default());
        assert_eq!(
            image.height,
            9 + 2 * 15 + 9,
            "카드 폭을 넘는 낱말이 한 줄로 그려져 오른쪽에서 잘렸다"
        );
        // 오른쪽 여백에는 글자가 닿지 않는다(넘쳐서 잘려 나가지 않는다).
        let right = image.pixel(CARD_WIDTH - 3, 9 + 7).expect("pixel");
        assert!(
            !(right[0] > 200 && right[1] > 200 && right[2] > 200),
            "오른쪽 여백까지 글자가 넘쳤다: {right:?}"
        );
    }

    #[test]
    fn two_column_row_truncates_the_left_name_instead_of_overlapping() {
        use wcr_core::chara::tooltip::CardBlock;
        // 왼쪽 이름이 카드 폭을 넘게 길어도 오른쪽 분류를 침범하지 않는다(원본 `Compact`).
        let mut card = TooltipCard::new();
        card.blocks.push(CardBlock::Row {
            left: vec![(
                "아주아주아주긴세트부위아이템이름입니다정말로깁니다".repeat(2),
                wcr_core::tooltip::Color::rgb(255, 0, 0),
            )],
            right: vec![(
                "(모자)".to_owned(),
                wcr_core::tooltip::Color::rgb(0, 0, 255),
            )],
        });
        let image = paint_card(&card, &StubGlyphSource, &PaintOptions::default());
        let mut blue_min = u32::MAX;
        let mut red_max = 0_u32;
        for y in 0..image.height {
            for x in 0..image.width {
                let Some([r, g, b, a]) = image.pixel(x, y) else {
                    continue;
                };
                if a < 200 {
                    continue;
                }
                if b > 200 && r < 60 && g < 60 {
                    blue_min = blue_min.min(x);
                }
                if r > 200 && g < 60 && b < 60 {
                    red_max = red_max.max(x);
                }
            }
        }
        assert!(blue_min < u32::MAX, "오른쪽 분류가 그려지지 않았다");
        assert!(red_max > 0, "왼쪽 이름이 그려지지 않았다");
        assert!(
            red_max + 2 <= blue_min,
            "이름이 분류 칸을 침범했다: 왼쪽 끝 {red_max}, 오른쪽 시작 {blue_min}"
        );
    }

    #[test]
    fn stub_glyph_measure_is_deterministic() {
        let stub = StubGlyphSource;
        assert!((stub.measure("abc", 10.0) - 18.0).abs() < f32::EPSILON);
        assert!((stub.line_height(12.0) - 12.0).abs() < f32::EPSILON);
    }

    #[test]
    fn ab_glyph_rejects_garbage() {
        assert!(AbGlyphSource::from_bytes(vec![0, 1, 2, 3]).is_err());
        assert!(AbGlyphSource::from_bytes_and_index(vec![0, 1, 2, 3], 1).is_err());
    }

    #[test]
    fn enlarge_nearest_duplicates_pixels() {
        let mut image = Rgba8Image::new(2, 1);
        image.fill_rect(0, 0, 1, 1, wcr_core::tooltip::Color::rgb(255, 0, 0));
        image.fill_rect(1, 0, 1, 1, wcr_core::tooltip::Color::rgb(0, 0, 255));
        let doubled = image.enlarge_nearest(2);
        assert_eq!((doubled.width, doubled.height), (4, 2));
        assert_eq!(doubled.pixel(0, 0), image.pixel(0, 0));
        assert_eq!(doubled.pixel(1, 1), image.pixel(0, 0));
        assert_eq!(doubled.pixel(2, 0), image.pixel(1, 0));
        assert_eq!(doubled.pixel(3, 1), image.pixel(1, 0));
    }

    #[test]
    fn grade_frame_colors_follow_upstream_pens() {
        use super::FrameStyle;
        use wcr_core::chara::GearGrade;
        assert_eq!(
            FrameStyle::for_grade(GearGrade::Ss).border,
            wcr_core::tooltip::Color::rgb(204, 255, 0)
        );
        assert_eq!(
            FrameStyle::for_grade(GearGrade::S).border,
            wcr_core::tooltip::Color::rgb(255, 205, 0)
        );
    }

    #[test]
    fn section_row_and_portrait_blocks_are_painted() {
        use wcr_core::chara::tooltip::{CardBlock, IconImage};
        let mut card = TooltipCard::new();
        card.blocks.push(CardBlock::Section {
            text: "3세트효과".to_owned(),
            color: wcr_core::tooltip::Color::rgb(204, 255, 0),
        });
        card.blocks.push(CardBlock::Row {
            left: vec![("빨간 모자".to_owned(), wcr_core::tooltip::Color::WHITE)],
            right: vec![("(모자)".to_owned(), wcr_core::tooltip::Color::WHITE)],
        });
        card.blocks.push(CardBlock::Portrait {
            image: Some(IconImage {
                width: 2,
                height: 2,
                scale: 1,
                rgba: [0, 255, 0, 255].repeat(4),
                alt: "초상".to_owned(),
            }),
            max_width: 40,
            max_height: 40,
        });
        let image = paint_card(&card, &StubGlyphSource, &PaintOptions::default());
        assert!(image.height > 9 + 15 + 15, "카드 높이 {}", image.height);
        // 초상 픽셀이 가운데 근처에 있다.
        let mut green = 0;
        for y in 0..image.height {
            for x in 0..image.width {
                if let Some([r, g, b, a]) = image.pixel(x, y)
                    && a > 200
                    && g > 200
                    && r < 60
                    && b < 60
                {
                    green += 1;
                }
            }
        }
        assert!(green >= 4, "초상이 그려지지 않았다: {green}");
    }

    #[test]
    fn plain_document_still_works() {
        // 기존 IR(`Document`)이 이 모듈과 독립임을 확인한다.
        let mut doc = Document::new();
        doc.push_text("hello", wcr_core::tooltip::Color::WHITE);
        assert_eq!(doc.plain_text(), "hello");
    }

    /// `enlarge_nearest(u32::MAX)`가 곱셈 오버플로로 패닉하지 않는다(교차 리뷰 재현).
    #[test]
    fn huge_enlargement_factor_falls_back_to_the_original() {
        let mut image = Rgba8Image::new(2, 2);
        image.fill_rect(0, 0, 1, 1, wcr_core::tooltip::Color::rgb(255, 0, 0));
        let enlarged = image.enlarge_nearest(u32::MAX);
        assert_eq!((enlarged.width, enlarged.height), (2, 2));
        assert_eq!(enlarged.pixel(0, 0), image.pixel(0, 0));
    }

    /// `PaintOptions { width: 0 }`도 1px 이상을 내고 PNG 인코드가 된다(교차 리뷰 재현).
    #[test]
    fn zero_width_option_still_yields_an_encodable_image() {
        let options = PaintOptions {
            width: 0,
            ..PaintOptions::default()
        };
        let image = paint_card(&TooltipCard::new(), &StubGlyphSource, &options);
        assert!(image.width >= 1);
        assert!(image.to_png().is_ok());
    }

    /// 넓은 세로 그림이 카드 테두리를 덮지 않는다.
    #[test]
    fn wide_portrait_is_clamped_inside_the_card() {
        use wcr_core::chara::tooltip::IconImage;
        let mut card = TooltipCard::new();
        card.blocks.push(CardBlock::Portrait {
            image: Some(IconImage {
                width: 250,
                height: 250,
                scale: 1,
                // 선언한 크기만큼 **전부** 채운다. 픽셀 3개만 넣으면 폭 클램프를 지워도
                // 테스트가 통과한다(교차 리뷰 지적).
                rgba: [255, 0, 0, 255].repeat(250 * 250),
                alt: "넓은 초상".to_owned(),
            }),
            max_width: 250,
            max_height: 250,
        });
        let image = paint_card(&card, &StubGlyphSource, &PaintOptions::default());
        // 오른쪽 테두리(마지막 2열)는 테두리 색이어야 한다.
        let mut red_on_border = 0;
        for y in 0..image.height {
            for x in [image.width - 2, image.width - 1] {
                if let Some([r, g, b, _]) = image.pixel(x, y)
                    && r > 200
                    && g < 60
                    && b < 60
                {
                    red_on_border += 1;
                }
            }
        }
        assert_eq!(red_on_border, 0, "초상이 오른쪽 테두리를 덮었다");
    }

    /// 픽셀 상한을 넘는 카드도 폭·높이와 버퍼가 맞는 유효한 이미지여야 한다.
    ///
    /// 예전에는 폭·높이만 남기고 버퍼를 비워 `egui::ColorImage::from_rgba_unmultiplied`가
    /// 길이 `assert_eq!`로 패닉할 수 있었다(높이 상한 200,000 × 폭 261 = 52.2M > 16M).
    #[test]
    fn oversized_card_is_clamped_to_a_consistent_image() {
        let mut card = TooltipCard::new();
        card.blocks.push(CardBlock::Spacer { height: u32::MAX });
        let image = paint_card(&card, &StubGlyphSource, &PaintOptions::default());
        assert!(image.width >= 1 && image.height >= 1);
        assert_eq!(
            image.pixels.len(),
            image.width as usize * image.height as usize * 4,
            "폭·높이와 픽셀 길이가 다르다"
        );
        assert!(
            image.width as usize * image.height as usize <= Rgba8Image::MAX_PIXELS,
            "픽셀 상한을 넘었다"
        );
        // 상한을 넘기는 크기 요청은 **버퍼를 비운 채로** 폭·높이를 내지 않는다.
        let empty = Rgba8Image::new(1_000_000, 1_000_000);
        assert_eq!((empty.width, empty.height), (0, 0));
        assert!(empty.pixels.is_empty());
    }

    /// `CartBlock::Stars`의 총 별 수가 `u32::MAX`여도 넘치지 않는다.
    #[test]
    fn huge_star_count_does_not_overflow() {
        let mut card = TooltipCard::new();
        card.blocks.push(CardBlock::Stars {
            filled: 0,
            total: u32::MAX,
        });
        let image = paint_card(&card, &StubGlyphSource, &PaintOptions::default());
        assert!(image.width >= 1);
    }

    /// 오른쪽 칸이 폭을 다 차지할 때 왼쪽 칸이 `..`를 그려 겹치지 않는다.
    #[test]
    fn left_column_is_skipped_when_the_right_column_fills_the_row() {
        let mut card = TooltipCard::new();
        let wide = "오른쪽칸".repeat(40);
        card.blocks.push(CardBlock::Row {
            left: vec![("왼쪽".to_owned(), wcr_core::tooltip::Color::rgb(255, 0, 0))],
            right: vec![(wide, wcr_core::tooltip::Color::rgb(0, 0, 255))],
        });
        let image = paint_card(&card, &StubGlyphSource, &PaintOptions::default());
        let mut red = 0;
        for y in 0..image.height {
            for x in 0..image.width {
                if let Some([r, g, b, a]) = image.pixel(x, y)
                    && a > 200
                    && r > 200
                    && g < 60
                    && b < 60
                {
                    red += 1;
                }
            }
        }
        assert_eq!(red, 0, "왼쪽 칸이 오른쪽 칸과 겹쳤다");
    }

    #[test]
    fn spacer_i32_max_and_extreme_width_and_req_reduce_do_not_overflow_or_hang() {
        let mut card = TooltipCard::new();
        card.width = 0x8000_0000;
        card.blocks.push(CardBlock::Spacer {
            height: i32::MAX as u32,
        });
        card.blocks.push(CardBlock::Hero {
            icon: None,
            req: ReqStats {
                level: i32::MIN,
                reduce: 1,
                ..ReqStats::default()
            },
        });
        card.blocks.push(CardBlock::Divider);
        let options = PaintOptions {
            width: 0x8000_0000,
            ..PaintOptions::default()
        };
        let image = paint_card(&card, &StubGlyphSource, &options);
        assert_eq!(image.width, super::MAX_CARD_WIDTH);
        assert!(image.height >= 20);
        assert_eq!(
            image.pixels.len(),
            image.width as usize * image.height as usize * 4
        );
    }

    #[test]
    fn explicit_card_width_is_not_truncated_by_paint_options() {
        let mut card = TooltipCard::new();
        card.width = 320;
        let image = paint_card(&card, &StubGlyphSource, &PaintOptions::default());
        assert_eq!(image.width, 320);

        let zero_opt = PaintOptions {
            width: 0,
            ..PaintOptions::default()
        };
        let image2 = paint_card(&card, &StubGlyphSource, &zero_opt);
        assert_eq!(image2.width, 320);
    }

    #[test]
    fn straight_alpha_blend_and_copy_from_remain_consistent() {
        let mut dst = Rgba8Image::new(2, 2);
        dst.fill_rect(
            0,
            0,
            2,
            2,
            wcr_core::tooltip::Color {
                r: 0,
                g: 51,
                b: 85,
                a: 204,
            },
        );
        assert_eq!(dst.pixel(0, 0), Some([0, 51, 85, 204]));

        let mut overlay = Rgba8Image::new(1, 1);
        overlay.fill_rect(
            0,
            0,
            1,
            1,
            wcr_core::tooltip::Color {
                r: 200,
                g: 100,
                b: 0,
                a: 128,
            },
        );
        assert_eq!(overlay.pixel(0, 0), Some([200, 100, 0, 128]));

        let mut out = Rgba8Image::new(2, 2);
        out.copy_from(&overlay, 0, 0);
        assert_eq!(out.pixel(0, 0), Some([200, 100, 0, 128]));
    }

    #[test]
    fn wrap_spans_strips_crlf_and_ignores_empty_leading_span() {
        let mut card = TooltipCard::new();
        card.blocks.push(CardBlock::Spans {
            spans: vec![
                (String::new(), wcr_core::tooltip::Color::WHITE),
                ("가".repeat(40), wcr_core::tooltip::Color::WHITE),
            ],
        });
        let image = paint_card(&card, &StubGlyphSource, &PaintOptions::default());
        assert_eq!(
            image.height,
            9 + 2 * 15 + 9,
            "선행 빈 span이 빈 줄을 만들었다"
        );

        let wrapped = super::wrap_spans(
            &[("첫줄\r\n둘째\r".to_owned(), wcr_core::tooltip::Color::WHITE)],
            &StubGlyphSource,
            11.0,
            200.0,
        );
        assert_eq!(wrapped.len(), 2);
        assert_eq!(wrapped[0][0].0, "첫줄");
        assert_eq!(wrapped[1][0].0, "둘째");
    }

    #[test]
    fn hero_keeps_aspect_ratio_portrait_matches_height_and_large_font_scales_line_height() {
        // 100×50 아이콘은 68×34로 축소되어야 한다(68×50 찌그러짐 금지).
        let mut card = TooltipCard::new();
        card.blocks.push(CardBlock::Hero {
            icon: Some(IconImage {
                width: 100,
                height: 50,
                scale: 1,
                rgba: [255, 0, 0, 255].repeat(100 * 50),
                alt: "넓은 아이콘".to_owned(),
            }),
            req: ReqStats::default(),
        });
        let image = paint_card(&card, &StubGlyphSource, &PaintOptions::default());
        // y=9+8=17부터 높이 34px(y=17..51)은 빨강, y=52는 배경이어야 한다.
        assert_eq!(image.pixel(13, 17 + 33).unwrap()[0], 255);
        assert!(image.pixel(13, 17 + 40).unwrap()[0] < 60);

        // 넓은 Portrait(250×250)의 높이는 실제 그려진 높이(235+8)로 맞춰져야 한다.
        let mut p_card = TooltipCard::new();
        p_card.blocks.push(CardBlock::Portrait {
            image: Some(IconImage {
                width: 250,
                height: 250,
                scale: 1,
                rgba: [0, 255, 0, 255].repeat(250 * 250),
                alt: "정사각".to_owned(),
            }),
            max_width: 250,
            max_height: 250,
        });
        let p_image = paint_card(&p_card, &StubGlyphSource, &PaintOptions::default());
        assert_eq!(p_image.height, 9 + 235 + 8 + 9);

        // 큰 폰트 크기(28px)는 줄 높이를 키워 겹치지 않게 한다.
        let mut big_card = TooltipCard::new();
        big_card.blocks.push(CardBlock::Line {
            text: "첫줄\n둘째".to_owned(),
            color: wcr_core::tooltip::Color::WHITE,
        });
        let big_opts = PaintOptions {
            font_size: 28.0,
            ..PaintOptions::default()
        };
        let big_image = paint_card(&big_card, &StubGlyphSource, &big_opts);
        assert_eq!(big_image.height, 9 + 2 * 28 + 9);

        // NaN / 음수 / 0 글리프 크기도 안전하게 0을 돌려준다.
        assert_eq!(StubGlyphSource.measure("abc", f32::NAN), 0.0);
        assert_eq!(StubGlyphSource.measure("abc", -5.0), 0.0);
        assert_eq!(StubGlyphSource.line_height(0.0), 0.0);
    }
}
