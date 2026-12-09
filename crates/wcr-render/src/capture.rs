//! ANI-04 — 애니메이션 합성·녹화 (원본 `Common/Controls/AnimationRecoder.cs`,
//! `AnimationControl.cs`의 캡처).
//!
//! 원본은 `AnimationRecoder`가 RenderTarget에 프레임을 그리고 `GetPngTexture`\
//! `GetGifTexture`로 PNG/GIF/APNG를 만든다. 여기서는 GPU 없이 **RGBA8 버퍼**로 같은 일을
//! 한다(헤드리스 CI에서 골든을 만들 수 있다).
//!
//! * [`compose`] — 디코드된 층(`Layer`)들을 한 장에 합친다(원본 `MergeFrameTextures`·
//!   `AnimationGraphics.Draw`). 프레임 `blend`는 가산 혼합이다(원본 `BlendState.Additive`).
//! * [`capture_animation`] — 프레임 애니메이션을 GIF/APNG 타임라인(`GetGifTimeLine`)대로
//!   샘플링해 [`AnimationFrame`] 목록을 만든다.
//! * [`capture_multi`] / [`capture_merged`] — 멀티프레임·오버레이 재생을 같은 방식으로.
//! * [`capture_png_sequence`] — PNG 프레임 시퀀스(원본 "PNG로 저장"의 프레임별 저장).
//! * [`gif_alpha_mix`] — GIF는 1비트 알파라 반투명 가장자리가 검게 남는다. 원본
//!   `PngEffect.AlphaMixEnabled`처럼 섞을 색을 준다.
//!
//! 자르기·출력 크기는 원본 `AnimationClipOptions`의 뜻을 따른다: 자르기 사각형은 합성
//! 이미지 좌표(합집합 기준 `0,0`), 출력 크기는 최근접 확대·축소다.

use wcr_core::AnimationFrame;
use wcr_core::anim::frames::{Frame, FrameAnimationData, FrameAnimator, KeyFrame, gif_timeline};
use wcr_core::anim::multi::{MultiFrameAnimationData, MultiFrameAnimator};
use wcr_core::anim::overlay::MergedAnimation;

use crate::map::{blend, blend_additive};
use crate::tooltip::Rgba8Image;

/// 합성 이미지의 픽셀 상한(`Rgba8Image`와 같다 — 약 64 MiB).
pub const MAX_CAPTURE_PIXELS: usize = Rgba8Image::MAX_PIXELS;

/// 합성·녹화 오류.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CaptureError {
    /// 프레임이 없다.
    NoFrames,
    /// 프레임 그림을 디코드하지 못했다.
    Decode {
        /// 프레임 번호.
        index: usize,
        /// 이유.
        message: String,
    },
    /// 합성 크기가 0이거나 상한을 넘는다.
    Size {
        /// 폭.
        width: i64,
        /// 높이.
        height: i64,
    },
    /// PNG 인코딩 실패.
    Png(String),
}

impl std::fmt::Display for CaptureError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoFrames => write!(formatter, "프레임이 없다"),
            Self::Decode { index, message } => {
                write!(formatter, "{index}번 프레임을 디코드하지 못했다: {message}")
            }
            Self::Size { width, height } => {
                write!(formatter, "합성 크기가 잘못됐다({width}×{height})")
            }
            Self::Png(message) => write!(formatter, "PNG 인코딩 실패: {message}"),
        }
    }
}

impl std::error::Error for CaptureError {}

/// 합성할 층 하나(그림 + 기준점 + 알파 + 혼합).
#[derive(Debug, Clone, Copy)]
pub struct Layer<'a> {
    /// 디코드된 프레임 그림.
    pub image: &'a Rgba8Image,
    /// 기준점 — 그림의 이 점이 좌표계 원점에 온다(원본 `Frame.Origin`).
    pub origin: (i32, i32),
    /// 이 층에 곱할 알파(0~255).
    pub alpha: u8,
    /// 가산 혼합(원본 `Frame.Blend`).
    pub additive: bool,
}

/// 합성 옵션 — 원본 `AnimationClipOptions` + 배경.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ComposeOptions {
    /// 합성 좌표계의 고정 사각형 `(left, top, right, bottom)`.
    ///
    /// 없으면 층들의 합집합을 쓴다. 녹화는 **모든 프레임의 합집합**을 넣어 프레임 크기를
    /// 고정한다(원본 `AnimationRecoder`가 RenderTarget 크기를 한 번 정하고 계속 그리는 것과 같다).
    pub bounds: Option<(i64, i64, i64, i64)>,
    /// 자를 사각형(합성 이미지 좌표, 합집합 기준). 없으면 전부.
    pub crop: Option<(i64, i64, i64, i64)>,
    /// 출력 크기. 없으면 자른 크기 그대로.
    pub output_size: Option<(u32, u32)>,
    /// 바탕색(먼저 채운다). 알파 0이면 투명.
    pub background: [u8; 4],
}

/// 층들을 한 장에 합성한다.
///
/// 기준점이 음수여도 되도록 합집합의 왼쪽 위를 `0,0`으로 옮긴다(원본 `rec.Begin(bounds)`).
/// 층이 하나도 없거나 합성 크기가 0·상한 초과면 오류.
///
/// # Errors
///
/// [`CaptureError::Size`] — 합집합 크기가 0이거나 상한 초과.
pub fn compose(layers: &[Layer<'_>], options: &ComposeOptions) -> Result<Rgba8Image, CaptureError> {
    let (left, top, right, bottom) = match options.bounds {
        Some(bounds) => bounds,
        None => bounds(layers)?,
    };
    let width = right.saturating_sub(left);
    let height = bottom.saturating_sub(top);
    let pixels = u64::try_from(width)
        .ok()
        .zip(u64::try_from(height).ok())
        .and_then(|(width, height)| width.checked_mul(height));
    let Some(pixels) = pixels else {
        return Err(CaptureError::Size { width, height });
    };
    if pixels == 0 || pixels > MAX_CAPTURE_PIXELS as u64 {
        return Err(CaptureError::Size { width, height });
    }
    let width_u32 = u32::try_from(width).map_err(|_| CaptureError::Size { width, height })?;
    let height_u32 = u32::try_from(height).map_err(|_| CaptureError::Size { width, height })?;
    let mut target = Rgba8Image::new(width_u32, height_u32);
    if target.pixels.len() != width_u32 as usize * height_u32 as usize * 4 {
        return Err(CaptureError::Size { width, height });
    }
    if options.background[3] > 0 {
        for pixel in target.pixels.as_chunks_mut::<4>().0 {
            pixel.copy_from_slice(&options.background);
        }
    }

    for layer in layers {
        let offset_x = i64::from(layer.origin.0).saturating_neg() - left;
        let offset_y = i64::from(layer.origin.1).saturating_neg() - top;
        draw(&mut target, layer, offset_x, offset_y);
    }
    let cropped = crop(&target, options.crop);
    match options.output_size {
        Some((width, height)) => Ok(scale_nearest(&cropped, width, height)),
        None => Ok(cropped),
    }
}

/// 모든 층의 사각형을 감싸는 `(left, top, right, bottom)`.
fn bounds(layers: &[Layer<'_>]) -> Result<(i64, i64, i64, i64), CaptureError> {
    let mut iter = layers.iter();
    let first = iter.next().ok_or(CaptureError::NoFrames)?;
    let rect = layer_rect(first);
    let (mut left, mut top, mut right, mut bottom) = rect;
    for layer in iter {
        let (layer_left, layer_top, layer_right, layer_bottom) = layer_rect(layer);
        left = left.min(layer_left);
        top = top.min(layer_top);
        right = right.max(layer_right);
        bottom = bottom.max(layer_bottom);
    }
    if right <= left || bottom <= top {
        return Err(CaptureError::Size {
            width: right.saturating_sub(left),
            height: bottom.saturating_sub(top),
        });
    }
    Ok((left, top, right, bottom))
}

/// 오버레이 두 애니메이션을 모두 감싸는 사각형.
fn merge_bounds(base: &[Frame], add: &[Frame], shift: (i32, i32)) -> Option<(i64, i64, i64, i64)> {
    let base_bounds = frames_bounds(base.iter(), (0, 0));
    let add_bounds = frames_bounds(add.iter(), shift);
    match (base_bounds, add_bounds) {
        (Some(base), Some(add)) => Some((
            base.0.min(add.0),
            base.1.min(add.1),
            base.2.max(add.2),
            base.3.max(add.3),
        )),
        (Some(bounds), None) | (None, Some(bounds)) => Some(bounds),
        (None, None) => None,
    }
}

/// 프레임들의 사각형을 모두 감싸는 `(left, top, right, bottom)`.
fn frames_bounds<'a>(
    frames: impl IntoIterator<Item = &'a Frame>,
    shift: (i32, i32),
) -> Option<(i64, i64, i64, i64)> {
    let mut iter = frames.into_iter();
    let first = iter.next()?.rect();
    let (mut left, mut top) = (
        i64::from(first.left).saturating_sub(i64::from(shift.0)),
        i64::from(first.top).saturating_sub(i64::from(shift.1)),
    );
    let (mut right, mut bottom) = (
        first.right_i64().saturating_sub(i64::from(shift.0)),
        first.bottom_i64().saturating_sub(i64::from(shift.1)),
    );
    for frame in iter {
        let rect = frame.rect();
        left = left.min(i64::from(rect.left).saturating_sub(i64::from(shift.0)));
        top = top.min(i64::from(rect.top).saturating_sub(i64::from(shift.1)));
        right = right.max(rect.right_i64().saturating_sub(i64::from(shift.0)));
        bottom = bottom.max(rect.bottom_i64().saturating_sub(i64::from(shift.1)));
    }
    (right > left && bottom > top).then_some((left, top, right, bottom))
}

fn layer_rect(layer: &Layer<'_>) -> (i64, i64, i64, i64) {
    let left = i64::from(layer.origin.0).saturating_neg();
    let top = i64::from(layer.origin.1).saturating_neg();
    (
        left,
        top,
        left.saturating_add(i64::from(layer.image.width)),
        top.saturating_add(i64::from(layer.image.height)),
    )
}

/// 한 층을 `(offset_x, offset_y)`에 그린다(소스 오버 또는 가산).
fn draw(target: &mut Rgba8Image, layer: &Layer<'_>, offset_x: i64, offset_y: i64) {
    if layer.alpha == 0
        || layer.image.pixels.len() != layer.image.width as usize * layer.image.height as usize * 4
    {
        return;
    }
    let target_width = i64::from(target.width);
    let target_height = i64::from(target.height);
    for y in 0..i64::from(layer.image.height) {
        let ty = offset_y.saturating_add(y);
        if ty < 0 || ty >= target_height {
            continue;
        }
        for x in 0..i64::from(layer.image.width) {
            let tx = offset_x.saturating_add(x);
            if tx < 0 || tx >= target_width {
                continue;
            }
            let source_index = ((y as usize) * layer.image.width as usize + (x as usize)) * 4;
            let Some(source) = layer.image.pixels.get(source_index..source_index + 4) else {
                continue;
            };
            let source = [source[0], source[1], source[2], source[3]];
            if source[3] == 0 {
                continue;
            }
            let target_index = ((ty as usize) * target.width as usize + (tx as usize)) * 4;
            let Some(destination) = target.pixels.get(target_index..target_index + 4) else {
                continue;
            };
            let destination = [
                destination[0],
                destination[1],
                destination[2],
                destination[3],
            ];
            let mixed = if layer.additive {
                blend_additive(destination, source, layer.alpha)
            } else {
                blend(destination, source, layer.alpha)
            };
            if let Some(mixed) = mixed
                && let Some(slot) = target.pixels.get_mut(target_index..target_index + 4)
            {
                slot.copy_from_slice(&mixed);
            }
        }
    }
}

/// 자르기(경계 밖은 투명). 좌표는 입력 이미지 기준이다.
fn crop(image: &Rgba8Image, crop: Option<(i64, i64, i64, i64)>) -> Rgba8Image {
    let Some((left, top, right, bottom)) = crop else {
        return image.clone();
    };
    let left = left.max(0);
    let top = top.max(0);
    let right = right.min(i64::from(image.width));
    let bottom = bottom.min(i64::from(image.height));
    let width = right.saturating_sub(left);
    let height = bottom.saturating_sub(top);
    if width <= 0 || height <= 0 {
        return Rgba8Image::new(0, 0);
    }
    let (Ok(width_u32), Ok(height_u32)) = (u32::try_from(width), u32::try_from(height)) else {
        return Rgba8Image::new(0, 0);
    };
    let mut out = Rgba8Image::new(width_u32, height_u32);
    if out.pixels.is_empty() {
        return out;
    }
    for y in 0..height as usize {
        let source_row = (top as usize + y) * image.width as usize + left as usize;
        let source = &image.pixels[source_row * 4..(source_row + width as usize) * 4];
        let target_row = y * width as usize;
        out.pixels[target_row * 4..(target_row + width as usize) * 4].copy_from_slice(source);
    }
    out
}

/// 최근접 이웃으로 확대·축소한다(원본 `RenderTarget` 축소와 같은 계열 — 픽셀 아트 보존).
fn scale_nearest(image: &Rgba8Image, width: u32, height: u32) -> Rgba8Image {
    if width == 0 || height == 0 {
        return Rgba8Image::new(0, 0);
    }
    if image.width == 0 || image.height == 0 {
        return Rgba8Image::new(width, height);
    }
    let mut out = Rgba8Image::new(width, height);
    if out.pixels.is_empty() {
        return out;
    }
    for y in 0..height {
        let source_y = u64::from(y) * u64::from(image.height) / u64::from(height);
        let source_y = u32::try_from(source_y.min(u64::from(image.height - 1))).unwrap_or(0);
        for x in 0..width {
            let source_x = u64::from(x) * u64::from(image.width) / u64::from(width);
            let source_x = u32::try_from(source_x.min(u64::from(image.width - 1))).unwrap_or(0);
            let source = (source_y as usize * image.width as usize + source_x as usize) * 4;
            let target = (y as usize * width as usize + x as usize) * 4;
            if let (Some(pixel), Some(slot)) = (
                image.pixels.get(source..source + 4),
                out.pixels.get_mut(target..target + 4),
            ) {
                slot.copy_from_slice(pixel);
            }
        }
    }
    out
}

/// 프레임 그림을 디코드하는 함수 — 프레임 번호를 받는다(앱이 `WzImage`로 한다).
pub type FrameDecoder<'a> = &'a mut dyn FnMut(usize) -> Option<Rgba8Image>;

/// 한 시점의 프레임을 합성한다(뷰어 미리보기).
#[must_use]
pub fn compose_at(
    data: &FrameAnimationData,
    animator: &FrameAnimator,
    decode: FrameDecoder<'_>,
    options: &ComposeOptions,
) -> Option<Rgba8Image> {
    let cursor = animator.cursor(data)?;
    let frame = data.frames().get(cursor.index)?;
    let image = decode(cursor.index)?;
    let layer = Layer {
        image: &image,
        origin: frame.origin,
        alpha: cursor.alpha,
        additive: frame.blend,
    };
    compose(&[layer], options).ok()
}

/// GIF/APNG 캡처 타임라인으로 프레임 애니메이션을 녹화한다.
///
/// `key_frames`는 `data.key_frames()`이고, `preferred_delay`·`max_frame_delay`는 원본
/// `GetGifTimeLine` 인자다. 각 출력 프레임의 지연은 [`gif_timeline`] 결과를 그대로 쓴다.
///
/// # Errors
///
/// 프레임이 없거나, 그림을 디코드하지 못하거나, 합성 크기가 잘못되면.
pub fn capture_animation(
    data: &FrameAnimationData,
    decode: FrameDecoder<'_>,
    preferred_delay: u32,
    max_frame_delay: Option<u32>,
    options: &ComposeOptions,
) -> Result<Vec<AnimationFrame>, CaptureError> {
    if data.is_empty() {
        return Err(CaptureError::NoFrames);
    }
    let timeline = gif_timeline(&data.key_frames(), preferred_delay, max_frame_delay);
    let options = &ComposeOptions {
        bounds: frames_bounds(data.frames(), (0, 0)),
        ..*options
    };
    let mut animator = FrameAnimator::new(data);
    let mut out = Vec::with_capacity(timeline.len());
    for delay in timeline {
        let cursor = animator.cursor(data).ok_or(CaptureError::NoFrames)?;
        let frame = data
            .frames()
            .get(cursor.index)
            .ok_or(CaptureError::NoFrames)?;
        let image = decode(cursor.index).ok_or_else(|| CaptureError::Decode {
            index: cursor.index,
            message: "프레임 캔버스를 디코드하지 못했다".to_owned(),
        })?;
        let layer = Layer {
            image: &image,
            origin: frame.origin,
            alpha: cursor.alpha,
            additive: frame.blend,
        };
        let composed = compose(&[layer], options)?;
        out.push(AnimationFrame::new(
            composed.width,
            composed.height,
            composed.pixels,
            delay.max(1),
        ));
        animator.advance(u64::from(delay.max(1)));
    }
    if out.is_empty() {
        return Err(CaptureError::NoFrames);
    }
    Ok(out)
}

/// 멀티프레임 애니메이션을 녹화한다(고른 애니메이션의 프레임 지연 그대로).
///
/// # Errors
///
/// 고른 애니메이션이 없거나 그림·크기가 잘못되면.
pub fn capture_multi(
    data: &MultiFrameAnimationData,
    animator: &MultiFrameAnimator,
    decode: FrameDecoder<'_>,
    preferred_delay: u32,
    max_frame_delay: Option<u32>,
    options: &ComposeOptions,
) -> Result<Vec<AnimationFrame>, CaptureError> {
    let frames: &[Frame] = animator
        .selected()
        .and_then(|index| data.frames_at(index))
        .ok_or(CaptureError::NoFrames)?;
    let key_frames: Vec<KeyFrame> = frames
        .iter()
        .map(|frame| KeyFrame {
            length: frame.delay_ms(),
            animated: frame.a0 != frame.a1,
        })
        .collect();
    let timeline = gif_timeline(&key_frames, preferred_delay, max_frame_delay);
    let options = &ComposeOptions {
        bounds: frames_bounds(frames.iter(), (0, 0)),
        ..*options
    };
    let mut cursor_animator = MultiFrameAnimator::new(data);
    if let Some(index) = animator.selected() {
        cursor_animator.select(data, Some(index));
    }
    let mut out = Vec::with_capacity(timeline.len());
    for delay in timeline {
        let cursor = cursor_animator.cursor(data).ok_or(CaptureError::NoFrames)?;
        let frame = frames.get(cursor.index).ok_or(CaptureError::NoFrames)?;
        let image = decode(cursor.index).ok_or_else(|| CaptureError::Decode {
            index: cursor.index,
            message: "프레임 캔버스를 디코드하지 못했다".to_owned(),
        })?;
        let layer = Layer {
            image: &image,
            origin: frame.origin,
            alpha: cursor.alpha,
            additive: frame.blend,
        };
        let composed = compose(&[layer], options)?;
        out.push(AnimationFrame::new(
            composed.width,
            composed.height,
            composed.pixels,
            delay.max(1),
        ));
        cursor_animator.advance(u64::from(delay.max(1)));
    }
    if out.is_empty() {
        return Err(CaptureError::NoFrames);
    }
    Ok(out)
}

/// 오버레이(두 애니메이션 중첩)를 녹화한다.
///
/// `base_decode`/`add_decode`는 각 애니메이션의 프레임을 디코드한다.
///
/// # Errors
///
/// 계획이 비었거나 그림·크기가 잘못되면.
pub fn capture_merged(
    merged: &MergedAnimation,
    base: &FrameAnimationData,
    add: &FrameAnimationData,
    base_decode: FrameDecoder<'_>,
    add_decode: FrameDecoder<'_>,
    options: &ComposeOptions,
) -> Result<Vec<AnimationFrame>, CaptureError> {
    if merged.is_empty() {
        return Err(CaptureError::NoFrames);
    }
    let mut out = Vec::with_capacity(merged.len());
    let shift = merged.shift();
    // 합성 전까지 해석한 층(그림·기준점·알파·혼합).
    struct DecodedLayer {
        image: Rgba8Image,
        origin: (i32, i32),
        alpha: u8,
        additive: bool,
    }
    let options = &ComposeOptions {
        bounds: merge_bounds(base.frames(), add.frames(), shift),
        ..*options
    };
    for (index, plan) in merged.frames().iter().enumerate() {
        let mut layers: Vec<DecodedLayer> = Vec::new();
        if let Some(base_index) = plan.base
            && let Some(frame) = base.frames().get(base_index)
        {
            let image = base_decode(base_index).ok_or_else(|| CaptureError::Decode {
                index,
                message: "base 프레임을 디코드하지 못했다".to_owned(),
            })?;
            layers.push(DecodedLayer {
                image,
                origin: frame.origin,
                alpha: 255,
                additive: frame.blend,
            });
        }
        if let Some(add_index) = plan.add
            && let Some(frame) = add.frames().get(add_index)
        {
            let image = add_decode(add_index).ok_or_else(|| CaptureError::Decode {
                index,
                message: "add 프레임을 디코드하지 못했다".to_owned(),
            })?;
            let alpha = plane_alpha(plan.add_alpha);
            layers.push(DecodedLayer {
                image,
                origin: (
                    frame.origin.0.saturating_sub(shift.0),
                    frame.origin.1.saturating_sub(shift.1),
                ),
                alpha,
                additive: frame.blend || merged.additive(),
            });
        }
        let layer_refs: Vec<Layer<'_>> = layers
            .iter()
            .map(|layer| Layer {
                image: &layer.image,
                origin: layer.origin,
                alpha: layer.alpha,
                additive: layer.additive,
            })
            .collect();
        let composed = compose(&layer_refs, options)?;
        out.push(AnimationFrame::new(
            composed.width,
            composed.height,
            composed.pixels,
            plan.delay.max(1),
        ));
    }
    if out.is_empty() {
        return Err(CaptureError::NoFrames);
    }
    Ok(out)
}

/// 알파 퍼센트(0~100)를 0~255로.
fn plane_alpha(percent: u8) -> u8 {
    let percent = u32::from(percent.min(100));
    u8::try_from((percent * 255 + 50) / 100).unwrap_or(255)
}

/// PNG 프레임 시퀀스(원본 \"PNG로 저장\"의 프레임별 저장).
///
/// 파일 이름은 `이름_000.png`, `이름_001.png`, … 이다.
///
/// # Errors
///
/// 프레임이 없거나 PNG 인코딩이 실패하면.
pub fn capture_png_sequence(
    frames: &[AnimationFrame],
    prefix: &str,
) -> Result<Vec<(String, Vec<u8>)>, CaptureError> {
    if frames.is_empty() {
        return Err(CaptureError::NoFrames);
    }
    let mut out = Vec::with_capacity(frames.len());
    for (index, frame) in frames.iter().enumerate() {
        let bytes = wcr_core::encode_rgba8(frame.width, frame.height, &frame.rgba)
            .map_err(|error| CaptureError::Png(error.to_string()))?;
        out.push((format!("{prefix}_{index:03}.png"), bytes));
    }
    Ok(out)
}

/// GIF용 알파 섞기(원본 `GetGifTexture`의 `AlphaMixEnabled`).
///
/// GIF는 알파가 1비트라 반투명 픽셀이 그대로 오면 색이 검게 남는다. 원본은 반투명 픽셀을
/// `mix_color`와 섞고 `min_alpha` 미만은 투명으로 버린다.
pub fn gif_alpha_mix(frames: &mut [AnimationFrame], mix_color: [u8; 3], min_alpha: u8) {
    for frame in frames {
        for pixel in frame.rgba.as_chunks_mut::<4>().0 {
            let alpha = pixel[3];
            if alpha < min_alpha {
                pixel.copy_from_slice(&[mix_color[0], mix_color[1], mix_color[2], 0]);
                continue;
            }
            if alpha == 0 || alpha == 255 {
                continue;
            }
            let coverage = u32::from(alpha);
            for channel in 0..3 {
                let source = u32::from(pixel[channel]) * coverage;
                let mixed = u32::from(mix_color[channel]) * (255 - coverage);
                pixel[channel] = u8::try_from((source + mixed) / 255).unwrap_or(0);
            }
            pixel[3] = 255;
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;

    fn solid(width: u32, height: u32, color: [u8; 4]) -> Rgba8Image {
        let mut image = Rgba8Image::new(width, height);
        for pixel in image.pixels.as_chunks_mut::<4>().0 {
            pixel.copy_from_slice(&color);
        }
        image
    }

    #[test]
    fn compose_places_layers_by_origin() {
        let left = solid(2, 2, [255, 0, 0, 255]);
        let right = solid(2, 2, [0, 0, 255, 255]);
        // 왼쪽 층은 (0,0)이 원점 → (-2,-2)..(0,0), 오른쪽은 (2,2) 원점 → (0,0)..(2,2).
        let layers = [
            Layer {
                image: &left,
                origin: (2, 2),
                alpha: 255,
                additive: false,
            },
            Layer {
                image: &right,
                origin: (0, 0),
                alpha: 255,
                additive: false,
            },
        ];
        let composed = compose(&layers, &ComposeOptions::default()).unwrap();
        assert_eq!((composed.width, composed.height), (4, 4));
        assert_eq!(composed.pixel(0, 0), Some([255, 0, 0, 255]));
        assert_eq!(composed.pixel(3, 3), Some([0, 0, 255, 255]));
        assert_eq!(composed.pixel(0, 3), Some([0, 0, 0, 0]), "겹치지 않는 빈칸");
    }

    #[test]
    fn compose_blends_alpha_and_additive() {
        let red = solid(1, 1, [255, 0, 0, 255]);
        let half = solid(1, 1, [0, 0, 255, 128]);
        let layers = [
            Layer {
                image: &red,
                origin: (1, 1),
                alpha: 255,
                additive: false,
            },
            Layer {
                image: &half,
                origin: (1, 1),
                alpha: 255,
                additive: false,
            },
        ];
        let composed = compose(&layers, &ComposeOptions::default()).unwrap();
        let pixel = composed.pixel(0, 0).unwrap();
        assert_eq!(pixel[3], 255);
        assert!(
            pixel[0] > 100 && pixel[2] > 100,
            "두 색이 섞인다: {pixel:?}"
        );

        let additive = [
            Layer {
                image: &red,
                origin: (1, 1),
                alpha: 255,
                additive: false,
            },
            Layer {
                image: &solid(1, 1, [0, 0, 255, 255]),
                origin: (1, 1),
                alpha: 255,
                additive: true,
            },
        ];
        let composed = compose(&additive, &ComposeOptions::default()).unwrap();
        let pixel = composed.pixel(0, 0).unwrap();
        assert!(pixel[2] > 0 && pixel[0] > 0, "가산 혼합: {pixel:?}");
    }

    #[test]
    fn compose_crops_and_scales() {
        let image = solid(4, 4, [10, 20, 30, 255]);
        let layers = [Layer {
            image: &image,
            origin: (0, 0),
            alpha: 255,
            additive: false,
        }];
        let composed = compose(
            &layers,
            &ComposeOptions {
                bounds: None,
                crop: Some((1, 1, 3, 3)),
                output_size: Some((4, 2)),
                background: [0, 0, 0, 0],
            },
        )
        .unwrap();
        assert_eq!((composed.width, composed.height), (4, 2));
        assert_eq!(composed.pixel(0, 0), Some([10, 20, 30, 255]));
        // 자르기 밖은 나오지 않는다.
        let outside = compose(
            &layers,
            &ComposeOptions {
                crop: Some((10, 10, 12, 12)),
                ..ComposeOptions::default()
            },
        )
        .unwrap();
        assert_eq!((outside.width, outside.height), (0, 0));
    }

    #[test]
    fn background_fills_transparent_area() {
        let white = solid(1, 1, [255, 255, 255, 255]);
        let far = solid(1, 1, [255, 0, 0, 255]);
        let layers = [
            Layer {
                image: &white,
                origin: (0, 0),
                alpha: 255,
                additive: false,
            },
            Layer {
                image: &far,
                origin: (3, 3),
                alpha: 255,
                additive: false,
            },
        ];
        let composed = compose(
            &layers,
            &ComposeOptions {
                background: [0, 0, 0, 255],
                ..ComposeOptions::default()
            },
        )
        .unwrap();
        assert_eq!((composed.width, composed.height), (4, 4));
        assert_eq!(composed.pixel(3, 3), Some([255, 255, 255, 255]));
        assert_eq!(composed.pixel(0, 0), Some([255, 0, 0, 255]));
        assert_eq!(composed.pixel(1, 1), Some([0, 0, 0, 255]), "빈칸은 바탕색");
    }

    #[test]
    fn empty_layers_are_an_error() {
        assert_eq!(
            compose(&[], &ComposeOptions::default()),
            Err(CaptureError::NoFrames)
        );
    }

    #[test]
    fn gif_mix_drops_low_alpha_and_blends() {
        let mut frames = vec![AnimationFrame::new(
            2,
            1,
            vec![255, 255, 255, 10, 0, 0, 255, 255],
            100,
        )];
        gif_alpha_mix(&mut frames, [0, 0, 0], 32);
        assert_eq!(&frames[0].rgba[0..4], &[0, 0, 0, 0], "낮은 알파는 투명");
        assert_eq!(&frames[0].rgba[4..8], &[0, 0, 255, 255], "불투명은 그대로");
    }
}
