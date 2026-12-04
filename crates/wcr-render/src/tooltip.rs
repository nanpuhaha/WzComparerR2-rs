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

/// 이미지 한 변 최대 크기(과도한 할당·오버플로 방지).
const MAX_IMAGE_SIDE: u32 = 4096;
/// 이미지 총 픽셀 상한(64 MiB RGBA8).
const MAX_IMAGE_PIXELS: usize = 4096 * 4096;
/// `enlarge_nearest` 배율 상한.
const MAX_ENLARGE_FACTOR: u32 = 64;
/// 툴팁 카드 최대 높이.
const MAX_CARD_HEIGHT: u32 = 8192;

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
    /// 투명 이미지(비정상 크기는 안전 상한으로 클램프한다).
    #[must_use]
    pub fn new(width: u32, height: u32) -> Self {
        let width = width.min(MAX_IMAGE_SIDE);
        let mut height = height.min(MAX_IMAGE_SIDE);
        if width > 0 {
            let max_height = (MAX_IMAGE_PIXELS / width as usize) as u32;
            height = height.min(max_height);
        }
        let byte_len = (width as usize)
            .saturating_mul(height as usize)
            .saturating_mul(4);
        Self {
            width,
            height,
            pixels: vec![0; byte_len],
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

    /// 스트레이트(비프리멀티플라이드) 알파 Porter-Duff over 합성.
    fn blend(&mut self, x: i32, y: i32, color: Color, coverage: f32) {
        if x < 0 || y < 0 || x >= self.width as i32 || y >= self.height as i32 {
            return;
        }
        let src_a = (f32::from(color.a) * coverage.clamp(0.0, 1.0)).round() as u32;
        if src_a == 0 {
            return;
        }
        let index = (y as usize * self.width as usize + x as usize) * 4;
        let Some(pixel) = self.pixels.get_mut(index..index + 4) else {
            return;
        };
        let dst_a = u32::from(pixel[3]);
        if src_a == 255 || dst_a == 0 {
            pixel[0] = color.r;
            pixel[1] = color.g;
            pixel[2] = color.b;
            pixel[3] = src_a as u8;
            return;
        }
        let inv_src_a = 255 - src_a;
        let src_weight = src_a * 255;
        let dst_weight = dst_a * inv_src_a;
        let out_a_num = src_weight + dst_weight;
        if out_a_num == 0 {
            return;
        }
        let src = [u32::from(color.r), u32::from(color.g), u32::from(color.b)];
        for channel in 0..3 {
            let dst = u32::from(pixel[channel]);
            pixel[channel] =
                ((src[channel] * src_weight + dst * dst_weight + out_a_num / 2) / out_a_num) as u8;
        }
        pixel[3] = ((out_a_num + 127) / 255) as u8;
    }

    /// 단색 사각형(알파 합성).
    pub fn fill_rect(&mut self, x: i32, y: i32, width: u32, height: u32, color: Color) {
        if width == 0 || height == 0 {
            return;
        }
        let x0 = x.max(0);
        let y0 = y.max(0);
        let x1 = x
            .saturating_add(i32::try_from(width).unwrap_or(i32::MAX))
            .min(self.width as i32);
        let y1 = y
            .saturating_add(i32::try_from(height).unwrap_or(i32::MAX))
            .min(self.height as i32);
        for py in y0..y1 {
            for px in x0..x1 {
                self.blend(px, py, color, 1.0);
            }
        }
    }

    /// 투명·반투명 사각형을 덮어쓴다(배경).
    fn fill_rect_over(&mut self, x: i32, y: i32, width: u32, height: u32, color: Color) {
        self.fill_rect(x, y, width, height, color);
    }

    /// 다른 이미지를 `(x, y)`에 그대로 복사한다(알파 합성, 스케일 없음).
    pub fn copy_from(&mut self, source: &Self, x: i32, y: i32) {
        for sy in 0..source.height {
            for sx in 0..source.width {
                let Some([r, g, b, a]) = source.pixel(sx, sy) else {
                    continue;
                };
                if a == 0 {
                    continue;
                }
                self.blend(
                    x.saturating_add(i32::try_from(sx).unwrap_or(i32::MAX)),
                    y.saturating_add(i32::try_from(sy).unwrap_or(i32::MAX)),
                    Color { r, g, b, a: 255 },
                    f32::from(a) / 255.0,
                );
            }
        }
    }

    /// 픽셀을 `factor`배로 늘린다 — 원본 `GearGraphics.EnlargeBitmap`(2배)의 일반화.
    ///
    /// 보간하지 않고 같은 픽셀을 복제한다(픽셀 아트가 뭉개지지 않는다).
    #[must_use]
    pub fn enlarge_nearest(&self, factor: u32) -> Self {
        if self.width == 0 || self.height == 0 {
            return Self::new(0, 0);
        }
        let max_w_factor = (MAX_IMAGE_SIDE / self.width).max(1);
        let max_h_factor = (MAX_IMAGE_SIDE / self.height).max(1);
        let factor = factor.clamp(1, MAX_ENLARGE_FACTOR.min(max_w_factor).min(max_h_factor));
        let width = self.width.saturating_mul(factor);
        let height = self.height.saturating_mul(factor);
        let mut out = Self::new(width, height);
        for y in 0..self.height {
            for x in 0..self.width {
                let index = (y as usize * self.width as usize + x as usize) * 4;
                let Some(pixel) = self.pixels.get(index..index + 4) else {
                    continue;
                };
                for dy in 0..factor {
                    let out_y = y as usize * factor as usize + dy as usize;
                    if out_y >= out.height as usize {
                        continue;
                    }
                    for dx in 0..factor {
                        let out_x = x as usize * factor as usize + dx as usize;
                        if out_x >= out.width as usize {
                            continue;
                        }
                        let target = (out_y * out.width as usize + out_x) * 4;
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
        if width == 0 || height == 0 || self.width == 0 || self.height == 0 {
            return;
        }
        let right = x
            .saturating_add(i32::try_from(width).unwrap_or(i32::MAX))
            .saturating_sub(1);
        let bottom = y
            .saturating_add(i32::try_from(height).unwrap_or(i32::MAX))
            .saturating_sub(1);
        let x0 = x.max(0);
        let x1 = right.min(self.width as i32 - 1);
        for px in x0..=x1 {
            self.blend(px, y, color, 1.0);
            if bottom != y {
                self.blend(px, bottom, color, 1.0);
            }
        }
        let y0 = y.saturating_add(1).max(0);
        let y1 = bottom.saturating_sub(1).min(self.height as i32 - 1);
        for py in y0..=y1 {
            self.blend(x, py, color, 1.0);
            if right != x {
                self.blend(right, py, color, 1.0);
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

impl PaintOptions {
    /// 카드 메타데이터(장비 등급 테두리 등)에 맞춘 기본 옵션.
    #[must_use]
    pub fn for_card(card: &TooltipCard) -> Self {
        let frame = card.grade.map(FrameStyle::for_grade).unwrap_or_default();
        Self {
            frame,
            ..Self::default()
        }
    }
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

struct PreparedBlock {
    lines: Vec<Vec<(String, Color)>>,
    height: u32,
}

/// 카드 한 장을 그린다.
#[must_use]
pub fn paint_card(
    card: &TooltipCard,
    glyphs: &dyn GlyphSource,
    options: &PaintOptions,
) -> Rgba8Image {
    let card_width = if card.width == 0 {
        CARD_WIDTH
    } else {
        card.width
    };
    let option_width = if options.width == 0 {
        CARD_WIDTH
    } else {
        options.width
    };
    let width = option_width.min(card_width).clamp(1, MAX_IMAGE_SIDE);

    let frame = if options.frame == FrameStyle::default() {
        card.grade
            .map(FrameStyle::for_grade)
            .unwrap_or(options.frame)
    } else {
        options.frame
    };

    // 1패스: 줄 접기와 높이 계산을 한 번만 수행한다.
    let mut prepared = Vec::with_capacity(card.blocks.len());
    let mut height: u32 = 9; // 위 여백
    for block in &card.blocks {
        let lines = block_lines(block, glyphs, options, width);
        let block_h = prepared_block_height(block, lines.len(), width);
        height = height.saturating_add(block_h);
        prepared.push(PreparedBlock {
            lines,
            height: block_h,
        });
    }
    height = height.saturating_add(9).clamp(20, MAX_CARD_HEIGHT);

    let mut image = Rgba8Image::new(width, height);
    let draw_w = image.width;
    let draw_h = image.height;
    image.fill_rect_over(0, 0, draw_w, draw_h, frame.background);
    // 바깥 테두리 → 안쪽 밝은 테두리 → 모서리 강조(원본 프레임 텍스처의 3겹 근사).
    image.stroke_rect(0, 0, draw_w, draw_h, frame.border);
    if draw_w > 2 && draw_h > 2 {
        image.stroke_rect(1, 1, draw_w - 2, draw_h - 2, frame.inner);
    }
    if frame.corners && draw_w > 4 && draw_h > 4 {
        for (x, y) in [
            (1_i32, 1_i32),
            (draw_w as i32 - 2, 1),
            (1, draw_h as i32 - 2),
            (draw_w as i32 - 2, draw_h as i32 - 2),
        ] {
            image.fill_rect(x, y, 1, 1, frame.border);
        }
    }

    // 2패스: 미리 계산한 줄·높이로 그린다.
    let mut y: i32 = 9;
    let max_y = image.height as i32;
    for (block, prep) in card.blocks.iter().zip(&prepared) {
        if y >= max_y {
            break;
        }
        paint_block(&mut image, block, prep, y, draw_w, glyphs, options);
        y = y.saturating_add(i32::try_from(prep.height).unwrap_or(i32::MAX));
    }
    image
}

/// 카드 안쪽 폭(패딩 제외).
fn inner_width(width: u32) -> f32 {
    width.saturating_sub(PADDING_X * 2).max(1) as f32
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
        _ => Vec::new(),
    }
}

fn text_block_height(lines: usize) -> u32 {
    let count = u32::try_from(lines.max(1)).unwrap_or(u32::MAX);
    count.saturating_mul(LINE_HEIGHT)
}

fn clamped_portrait_size(
    image: Option<&wcr_core::chara::tooltip::IconImage>,
    max_width: u32,
    max_height: u32,
    card_width: u32,
) -> (u32, u32) {
    let safe_w = max_width.min(inner_width(card_width) as u32);
    let safe_h = max_height.min(MAX_CARD_HEIGHT.saturating_sub(32));
    portrait_size(image, safe_w, safe_h)
}

fn prepared_block_height(block: &CardBlock, lines_len: usize, width: u32) -> u32 {
    match block {
        CardBlock::Title { .. } => TITLE_HEIGHT.max(text_block_height(lines_len).saturating_add(8)),
        CardBlock::Centered { .. }
        | CardBlock::Line { .. }
        | CardBlock::Spans { .. }
        | CardBlock::Section { .. }
        | CardBlock::Job { .. } => text_block_height(lines_len),
        CardBlock::Row { .. } => LINE_HEIGHT,
        CardBlock::Portrait {
            image,
            max_width,
            max_height,
        } => clamped_portrait_size(image.as_ref(), *max_width, *max_height, width)
            .1
            .saturating_add(8),
        CardBlock::Divider => 1,
        CardBlock::Spacer { height } => (*height).min(MAX_CARD_HEIGHT),
        CardBlock::Stars { total, .. } => total.div_ceil(15).max(1).saturating_mul(18),
        CardBlock::Hero { .. } => HERO_HEIGHT,
    }
}

fn paint_block(
    image: &mut Rgba8Image,
    block: &CardBlock,
    prepared: &PreparedBlock,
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
            let total_h = i32::try_from(prepared.height).unwrap_or(i32::MAX);
            let lines_h =
                i32::try_from(text_block_height(prepared.lines.len())).unwrap_or(i32::MAX);
            let text_h = total_h.min(lines_h);
            let mut line_top = y
                .saturating_add(((total_h - text_h) / 2).max(0))
                .saturating_add(
                    ((LINE_HEIGHT as f32 - glyphs.line_height(size)) / 2.0)
                        .round()
                        .max(0.0) as i32,
                );
            for spans in &prepared.lines {
                if line_top >= image.height as i32 {
                    break;
                }
                let total: f32 = spans
                    .iter()
                    .map(|(text, _)| glyphs.measure(text, size))
                    .sum();
                let mut x = if centered {
                    ((width as f32 - total) / 2.0).max(2.0) as i32
                } else {
                    PADDING_X as i32
                };
                for (text, color) in spans {
                    glyphs.draw(image, x, line_top, text, size, *color);
                    x = x.saturating_add(glyphs.measure(text, size).ceil() as i32);
                }
                line_top = line_top.saturating_add(LINE_HEIGHT as i32);
            }
        }
        CardBlock::Row { left, right } => {
            let size = options.font_size;
            let top = y.saturating_add(
                ((LINE_HEIGHT as f32 - glyphs.line_height(size)) / 2.0)
                    .round()
                    .max(0.0) as i32,
            );
            let right = compact_spans(right, glyphs, size, inner_width(width));
            let right_width: f32 = right
                .iter()
                .map(|(text, _)| glyphs.measure(text, size))
                .sum();
            let right_x =
                (width as f32 - PADDING_X as f32 - right_width).max(PADDING_X as f32) as i32;
            // 왼쪽 칸은 오른쪽 칸을 침범하지 않는다 — 원본 `SetItemTooltipRender`은
            // `Compact`(끝에 `..`)로 잘라 오른쪽 칸 앞에 갖다 놓는다.
            let available = (right_x - PADDING_X as i32 - 4).max(0) as f32;
            let left = compact_spans(left, glyphs, size, available);
            let mut x = PADDING_X as i32;
            for (text, color) in &left {
                glyphs.draw(image, x, top, text, size, *color);
                x = x.saturating_add(glyphs.measure(text, size).ceil() as i32);
            }
            let mut right_x = right_x;
            for (text, color) in &right {
                glyphs.draw(image, right_x, top, text, size, *color);
                right_x = right_x.saturating_add(glyphs.measure(text, size).ceil() as i32);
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
                    clamped_portrait_size(Some(icon), *max_width, *max_height, width);
                let x = PADDING_X as i32
                    + ((inner_width(width) as u32).saturating_sub(draw_width) / 2) as i32;
                blit_icon(image, icon, x, y.saturating_add(4), draw_width, draw_height);
            }
        }
        CardBlock::Divider => {
            let end = (width as i32 - PADDING_X as i32).max(PADDING_X as i32);
            for x in (PADDING_X as i32..end).step_by(2) {
                image.fill_rect(x, y, 1, 1, DIVIDER);
            }
        }
        CardBlock::Spacer { .. } => {}
        CardBlock::Stars { filled, total } => {
            let size = options.font_size;
            let mut row_top = y;
            let mut remaining = *total;
            let mut index = 0_u32;
            while remaining > 0 && row_top < image.height as i32 {
                let count = remaining.min(15);
                let mut x = PADDING_X as i32;
                for slot in 0..count {
                    let text = if index.saturating_add(slot) < *filled {
                        "★"
                    } else {
                        "☆"
                    };
                    glyphs.draw(image, x, row_top, text, size, ORANGE_BRIGHT);
                    x = x.saturating_add(12);
                }
                remaining -= count;
                index = index.saturating_add(count);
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
    }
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
    let scale = f64::from(image.scale.max(1));
    let width = f64::from(image.width) * scale;
    let height = f64::from(image.height) * scale;
    let factor = (f64::from(max_width) / width)
        .min(f64::from(max_height) / height)
        .min(1.0);
    (
        ((width * factor).round() as u32).clamp(1, max_width),
        ((height * factor).round() as u32).clamp(1, max_height),
    )
}

/// 색 조각들을 폭에 맞춰 접는다(낱말 경계, `\n`은 강제 줄바꿈).
fn wrap_spans(
    spans: &[(String, Color)],
    glyphs: &dyn GlyphSource,
    size: f32,
    max_width: f32,
) -> Vec<Vec<(String, Color)>> {
    let mut lines: Vec<Vec<(String, Color)>> = Vec::new();
    let mut line: Vec<(String, Color)> = Vec::new();
    let mut width = 0.0_f32;

    for (text, color) in spans {
        for (paragraph_index, paragraph) in text.split('\n').enumerate() {
            if paragraph_index > 0 && !line.is_empty() {
                lines.push(std::mem::take(&mut line));
                width = 0.0;
            }
            if paragraph.is_empty() {
                line.push((String::new(), *color));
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
                } else if space > 0.0
                    && let Some(last) = line.last_mut()
                {
                    last.0.push(' ');
                    width += space;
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

/// 칸을 `max_width`에 맞게 줄인다 — 원본 GDI+ `Compact`처럼 끝에 `..`을 붙인다.
///
/// 두 칸 줄(Row)은 접지 않으므로, 이름이 길면 오른쪽 분류 칸과 겹쳐 둘 다 읽을 수 없게 된다.
fn compact_spans(
    spans: &[(String, Color)],
    glyphs: &dyn GlyphSource,
    size: f32,
    max_width: f32,
) -> Vec<(String, Color)> {
    const ELLIPSIS: &str = "..";
    if max_width <= 0.0 || spans.is_empty() {
        return Vec::new();
    }
    let total: f32 = spans
        .iter()
        .map(|(text, _)| glyphs.measure(text, size))
        .sum();
    if total <= max_width {
        return spans.to_vec();
    }
    let ellipsis_width = glyphs.measure(ELLIPSIS, size);
    if max_width < ellipsis_width {
        return Vec::new();
    }
    let budget = max_width - ellipsis_width;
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
        if !piece.is_empty() {
            out.push((piece, *color));
        }
    }
    match out.last_mut() {
        Some(last) => last.0.push_str(ELLIPSIS),
        None => {
            let color = spans
                .iter()
                .find(|(text, _)| !text.is_empty())
                .map_or(MUTED_COLOR, |(_, color)| *color);
            out.push((ELLIPSIS.to_owned(), color));
        }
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
                x.saturating_add(i32::try_from(dx).unwrap_or(i32::MAX)),
                y.saturating_add(i32::try_from(dy).unwrap_or(i32::MAX)),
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
    let line = |offset: i32| y + offset;
    let level = req.level - req.reduce;
    let mut draw = |dx: i32, dy: i32, text: &str, color: Color| {
        glyphs.draw(image, x + dx, line(dy), text, size, color);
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
#[derive(Debug)]
pub struct AbGlyphSource {
    font: ab_glyph::FontVec,
}

impl AbGlyphSource {
    /// 폰트 파일 바이트로 만든다.
    ///
    /// # Errors
    ///
    /// 지원하지 않는 폰트 형식이면 오류 문자열.
    pub fn from_bytes(bytes: Vec<u8>) -> Result<Self, String> {
        ab_glyph::FontVec::try_from_vec(bytes)
            .map(|font| Self { font })
            .map_err(|error| format!("폰트를 읽을 수 없다: {error}"))
    }
}

impl GlyphSource for AbGlyphSource {
    fn measure(&self, text: &str, size: f32) -> f32 {
        use ab_glyph::{Font, ScaleFont};
        let scaled = self.font.as_scaled(size);
        text.chars()
            .map(|ch| scaled.h_advance(self.font.glyph_id(ch)))
            .sum()
    }

    fn line_height(&self, size: f32) -> f32 {
        use ab_glyph::{Font, ScaleFont};
        let scaled = self.font.as_scaled(size);
        scaled.ascent() - scaled.descent()
    }

    fn draw(&self, target: &mut Rgba8Image, x: i32, y: i32, text: &str, size: f32, color: Color) {
        use ab_glyph::{Font, ScaleFont};
        let scaled = self.font.as_scaled(size);
        let baseline = y as f32 + scaled.ascent();
        let mut caret = x as f32;
        for ch in text.chars() {
            let id = self.font.glyph_id(ch);
            let glyph = id.with_scale_and_position(size, ab_glyph::point(caret, baseline));
            if let Some(outlined) = self.font.outline_glyph(glyph) {
                let bounds = outlined.px_bounds();
                outlined.draw(|gx, gy, coverage| {
                    target.blend(
                        bounds.min.x as i32 + gx as i32,
                        bounds.min.y as i32 + gy as i32,
                        color,
                        coverage,
                    );
                });
            }
            caret += scaled.h_advance(id);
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
        text.chars().count() as f32 * size * 0.6
    }

    fn line_height(&self, size: f32) -> f32 {
        size
    }

    fn draw(&self, target: &mut Rgba8Image, x: i32, y: i32, text: &str, size: f32, color: Color) {
        let mut caret = x as f32;
        let width = (size * 0.6).max(1.0) as u32;
        for _ in text.chars() {
            target.fill_rect(caret.round() as i32, y, width, size.max(1.0) as u32, color);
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
        // 배경은 반투명 남색(0,51,85) 계열이고 가장자리는 테두리 색.
        let background = image.pixel(5, 5).expect("pixel");
        assert!(background[3] > 0);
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

    #[test]
    fn straight_alpha_background_is_not_double_premultiplied() {
        let image = paint_card(
            &TooltipCard::new(),
            &StubGlyphSource,
            &PaintOptions::default(),
        );
        // 배경은 스트레이트 RGBA(0, 51, 85, 204)로 유지되어야 한다.
        assert_eq!(image.pixel(5, 5), Some([0, 51, 85, 204]));
    }

    #[test]
    fn zero_option_width_and_extreme_block_sizes_do_not_panic() {
        let mut card = TooltipCard::new();
        card.blocks.push(CardBlock::Spacer { height: u32::MAX });
        card.blocks.push(CardBlock::Stars {
            filled: u32::MAX,
            total: u32::MAX,
        });
        card.blocks.push(CardBlock::Portrait {
            image: Some(IconImage {
                width: 4,
                height: 2,
                scale: u32::MAX,
                rgba: [0, 255, 0, 255].repeat(8),
                alt: "극단".to_owned(),
            }),
            max_width: u32::MAX,
            max_height: u32::MAX,
        });

        let options = PaintOptions {
            width: 0,
            ..PaintOptions::default()
        };
        let image = paint_card(&card, &StubGlyphSource, &options);
        assert!(image.width > 0 && image.height > 0);
        assert!(image.to_png().is_ok());

        let tiny = Rgba8Image::new(2, 2);
        let enlarged = tiny.enlarge_nearest(u32::MAX);
        assert!(enlarged.width > 0 && enlarged.height > 0);
        assert_eq!(
            enlarged.pixels.len(),
            enlarged.width as usize * enlarged.height as usize * 4
        );
    }

    #[test]
    fn row_full_width_right_does_not_overlap_or_overwrite_border() {
        let mut card = TooltipCard::new();
        card.blocks.push(CardBlock::Row {
            left: vec![(
                "왼쪽이름".to_owned(),
                wcr_core::tooltip::Color::rgb(255, 0, 0),
            )],
            right: vec![(
                "오른쪽긴분류문자열".repeat(8),
                wcr_core::tooltip::Color::rgb(0, 0, 255),
            )],
        });
        let options = PaintOptions::default();
        let image = paint_card(&card, &StubGlyphSource, &options);
        // 오른쪽 테두리가 덮어쓰이지 않는다.
        let border = options.frame.border;
        assert_eq!(
            image.pixel(image.width - 1, 14),
            Some([border.r, border.g, border.b, border.a])
        );
        // 공간이 없을 때 왼쪽 ".."이 오른쪽 텍스트 위에 겹쳐 그려지지 않는다.
        for y in 0..image.height {
            for x in 0..image.width {
                let Some([r, g, b, a]) = image.pixel(x, y) else {
                    continue;
                };
                assert!(
                    !(a > 200 && r > 200 && g < 60 && b < 60),
                    "공간이 없는 왼쪽 칸이 ({x}, {y})에 그려졌다"
                );
            }
        }
    }

    #[test]
    fn wide_portrait_respects_card_border_and_aspect_ratio() {
        let mut card = TooltipCard::new();
        card.blocks.push(CardBlock::Portrait {
            image: Some(IconImage {
                width: 400,
                height: 40,
                scale: 1,
                rgba: [0, 255, 0, 255].repeat(400 * 40),
                alt: "넓은초상".to_owned(),
            }),
            max_width: 400,
            max_height: 200,
        });
        let options = PaintOptions::default();
        let image = paint_card(&card, &StubGlyphSource, &options);
        let border = options.frame.border;
        assert_eq!(
            image.pixel(image.width - 1, 20),
            Some([border.r, border.g, border.b, border.a]),
            "넓은 초상이 오른쪽 테두리를 덮어썼다"
        );
        assert_eq!(
            image.pixel(0, 20),
            Some([border.r, border.g, border.b, border.a]),
            "넓은 초상이 왼쪽 테두리를 덮어썼다"
        );
    }

    #[test]
    fn card_grade_applies_frame_border_automatically() {
        use wcr_core::chara::GearGrade;
        let mut card = TooltipCard::new();
        card.grade = Some(GearGrade::S);
        let expected = super::FrameStyle::for_grade(GearGrade::S).border;

        let by_default = paint_card(&card, &StubGlyphSource, &PaintOptions::default());
        assert_eq!(
            by_default.pixel(0, 0),
            Some([expected.r, expected.g, expected.b, expected.a])
        );

        let by_for_card = paint_card(&card, &StubGlyphSource, &PaintOptions::for_card(&card));
        assert_eq!(
            by_for_card.pixel(0, 0),
            Some([expected.r, expected.g, expected.b, expected.a])
        );
    }

    #[test]
    fn hero_large_nonsquare_icon_preserves_aspect_ratio() {
        let mut card = TooltipCard::new();
        card.blocks.push(CardBlock::Hero {
            icon: Some(IconImage {
                width: 100,
                height: 20,
                scale: 1,
                rgba: [255, 0, 0, 255].repeat(2000),
                alt: "긴아이콘".to_owned(),
            }),
            req: ReqStats::default(),
        });
        let image = paint_card(&card, &StubGlyphSource, &PaintOptions::default());
        // 100x20 -> 68x14로 비율 유지. y = 9 + 8 + 20 지점은 아이콘 아래여야 한다.
        let below = image.pixel(13, 9 + 8 + 20).expect("pixel");
        assert!(
            !(below[0] > 200 && below[1] < 60 && below[2] < 60),
            "비율이 찌그러져 세로로 20px 이상 그려졌다: {below:?}"
        );
    }
}
