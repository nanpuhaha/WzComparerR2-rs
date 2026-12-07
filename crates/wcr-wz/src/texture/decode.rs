//! 픽셀 포맷 디코드(WZ-07): 압축 해제된 캔버스 바이트 → RGBA8.
//!
//! # 출력 규약
//!
//! * 결과는 **RGBA8**(`R,G,B,A` 순서, 행 우선, 위→아래, 행 패딩 없음)이다.
//! * WZ의 포맷 코드는 이름과 실제 바이트 순서가 다를 수 있다. 예를 들어 `ARGB8888`(2)은
//!   실제로 **BGRA** 바이트 순서이고(Bitmap `Format32bppArgb` 메모리와 같다), `ARGB4444`(1)는
//!   16비트 워드가 `GGBB AARR`처럼 두 바이트에 나뉘어 있다. 그래서 포맷별 변환은
//!   원본 `Utilities/ImageCodec.cs`의 함수를 그대로 따른다.
//! * `R16`(769)만 16비트 정밀도를 8비트로 줄인다: 원본은 64bpp(BGRA, 채널당 16비트)로
//!   펼치고 R 채널에만 값을 넣는다. 여기서는 그 값을 **상위 바이트**로 줄여 RGBA8의 R에 넣는다
//!   (G=0, B=0, A=255). 원본과의 차이는 [`DecodedPixels`] 문서에 적었다.
//! * `A8`(2304)·`DXT1`(4097)·`RGBA32Float`(4100)은 원본 `ExtractPng`에 변환 분기가 없다.
//!   WZ-07에서는 아래와 같이 **정의해서** 디코드한다(원본에는 기준 구현이 없으므로
//!   "원본과 같다"고 주장하지 않는다):
//!   - `A8`: 알파 1채널 → `(255, 255, 255, a)`(흰색 + 알파).
//!   - `DXT1`: BC1. `c0 > c1`이면 불투명 4색, 아니면 3색 + 투명 검정.
//!   - `RGBA32Float`: 채널당 f32(0.0~1.0)를 `clamp(0,1) * 255`로 반올림.
//!
//! # scale
//!
//! `scale`(원본 `ActualScale`)이 1보다 크면 데이터는 `width/scale × height/scale` 크기이고
//! 디코드 뒤 **최근접 이웃**으로 `scale`배 확대한다(원본 `ImageCodec.ScalePixels`).
//! 원본처럼 `RGB565`만 scale을 허용한다(옛 form 517).

use crate::error::{Result, WzError};
use crate::node::WzCanvas;
use crate::texture::TextureFormat;

use super::bc7;

/// 디코드된 RGBA8 텍스처 한 장 또는 다중 페이지 전체의 최대 바이트 상한(256 MiB).
pub const MAX_DECODED_BYTES: usize = 256 * 1024 * 1024;
/// 캔버스 하나에 허용하는 최대 페이지 수.
pub(crate) const MAX_CANVAS_PAGES: usize = 4096;

/// 디코드된 텍스처(RGBA8, 행 우선).
///
/// `BC7`은 원본처럼 폭·높이를 4의 배수로 잘라내므로 `width`/`height`가 캔버스와 다를 수 있다.
/// `R16`은 16비트 값을 상위 바이트로 줄여 담는다(위 모듈 문서 참고).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecodedPixels {
    /// 결과 폭.
    pub width: u32,
    /// 결과 높이.
    pub height: u32,
    /// RGBA8 픽셀(`width * height * 4`바이트).
    pub rgba8: Vec<u8>,
}

impl DecodedPixels {
    fn blank(width: u32, height: u32) -> Result<Self> {
        let len = usize::try_from(width)
            .ok()
            .and_then(|w| usize::try_from(height).ok().and_then(|h| w.checked_mul(h)))
            .and_then(|pixels| pixels.checked_mul(4))
            .ok_or_else(|| WzError::Format("텍스처 크기가 너무 크다".to_owned()))?;
        if len > MAX_DECODED_BYTES {
            return Err(WzError::Format(format!(
                "디코드 텍스처 크기가 상한({MAX_DECODED_BYTES}바이트)을 넘는다: {len}"
            )));
        }
        let mut rgba8 = Vec::new();
        rgba8
            .try_reserve_exact(len)
            .map_err(|_| WzError::Format(format!("텍스처 버퍼를 할당하지 못했다({len}바이트)")))?;
        rgba8.resize(len, 0);
        Ok(Self {
            width,
            height,
            rgba8,
        })
    }

    /// 픽셀 하나(범위 밖이면 `None`).
    #[must_use]
    pub fn pixel(&self, x: u32, y: u32) -> Option<[u8; 4]> {
        if x >= self.width || y >= self.height {
            return None;
        }
        let y = usize::try_from(y).ok()?;
        let w = usize::try_from(self.width).ok()?;
        let x = usize::try_from(x).ok()?;
        let index = y.checked_mul(w)?.checked_add(x)?.checked_mul(4)?;
        let end = index.checked_add(4)?;
        let bytes = self.rgba8.get(index..end)?;
        Some([bytes[0], bytes[1], bytes[2], bytes[3]])
    }
}

/// 압축 해제된 픽셀 바이트를 디코드한다.
///
/// `raw`는 **페이지 하나**의 비압축 바이트여야 한다(여러 페이지는 호출자가 나눠 넘긴다).
///
/// # Errors
///
/// 포맷·scale 조합이 지원 밖이거나(`Unsupported`), `raw` 길이가 기대 크기와 다르면(`Format`)
/// 실패한다.
pub fn decode(
    raw: &[u8],
    format: TextureFormat,
    width: u32,
    height: u32,
    scale: u32,
) -> Result<DecodedPixels> {
    check_scale(format, scale)?;
    let (raw_width, raw_height) = raw_dimensions(width, height, scale)?;

    let expected = format
        .uncompressed_data_size(1, raw_width, raw_height)
        .ok_or_else(|| {
            WzError::Format(format!(
                "{format:?}: {raw_width}x{raw_height} 비압축 크기를 계산할 수 없다"
            ))
        })?;
    if raw.len() != expected {
        return Err(WzError::Format(format!(
            "{format:?}: 픽셀 바이트 수가 다르다(기대 {expected}, 실제 {}) — {raw_width}x{raw_height}, scale {scale}",
            raw.len()
        )));
    }

    let decoded = match format {
        TextureFormat::Argb4444 => decode_argb4444(raw, raw_width, raw_height)?,
        TextureFormat::Argb8888 => decode_argb8888(raw, raw_width, raw_height)?,
        TextureFormat::Argb1555 => decode_argb1555(raw, raw_width, raw_height)?,
        TextureFormat::Rgb565 => decode_rgb565(raw, raw_width, raw_height)?,
        TextureFormat::Dxt1 => decode_dxt(raw, raw_width, raw_height, DxtKind::Dxt1)?,
        TextureFormat::Dxt3 => decode_dxt(raw, raw_width, raw_height, DxtKind::Dxt3)?,
        TextureFormat::Dxt5 => decode_dxt(raw, raw_width, raw_height, DxtKind::Dxt5)?,
        TextureFormat::Bc7 => decode_bc7(raw, raw_width, raw_height)?,
        TextureFormat::Rgba1010102 => decode_rgba1010102(raw, raw_width, raw_height)?,
        TextureFormat::R16 => decode_r16(raw, raw_width, raw_height)?,
        TextureFormat::A8 => decode_a8(raw, raw_width, raw_height)?,
        TextureFormat::Rgba32Float => decode_rgba32_float(raw, raw_width, raw_height)?,
    };

    if scale > 1 {
        return scale_nearest(&decoded, width, height);
    }
    Ok(decoded)
}

/// 캔버스 **한 페이지**를 디코드한다.
///
/// `raw`는 [`crate::WzImage::canvas_pixels`]가 돌려준 **모든 페이지**의 바이트이고,
/// 여기서 `page` 번째 구간을 잘라 [`decode`]에 넘긴다.
///
/// # Errors
///
/// 포맷 코드를 모르거나, 페이지 번호가 범위 밖이거나, 페이지 크기를 계산할 수 없으면 실패한다.
pub fn decode_canvas_page(raw: &[u8], canvas: &WzCanvas, page: usize) -> Result<DecodedPixels> {
    let format = TextureFormat::from_code(canvas.format).ok_or_else(|| {
        WzError::Unsupported(format!(
            "캔버스 텍스처 포맷 {}은(는) 아직 해석하지 않는다(WZ-07 코드표 밖)",
            canvas.format
        ))
    })?;
    let width = u32::try_from(canvas.width)
        .map_err(|_| WzError::Format(format!("캔버스 폭이 음수다({})", canvas.width)))?;
    let height = u32::try_from(canvas.height)
        .map_err(|_| WzError::Format(format!("캔버스 높이가 음수다({})", canvas.height)))?;
    let pages = usize::try_from(canvas.actual_pages())
        .map_err(|_| WzError::Format(format!("페이지 수가 비정상이다({})", canvas.pages)))?;
    if pages > MAX_CANVAS_PAGES {
        return Err(WzError::Format(format!(
            "페이지 수가 상한({MAX_CANVAS_PAGES})을 넘는다({pages})"
        )));
    }
    if page >= pages {
        return Err(WzError::Format(format!(
            "페이지 번호가 범위를 벗어났다({page} >= {pages})"
        )));
    }
    let scale = u32::try_from(canvas.actual_scale())
        .map_err(|_| WzError::Format(format!("배율이 비정상이다({})", canvas.scale)))?;
    let per_page = format
        .uncompressed_data_size(canvas.actual_scale(), width, height)
        .ok_or_else(|| {
            WzError::Format(format!(
                "{format:?}: {width}x{height}, scale {scale} 페이지 크기를 계산할 수 없다"
            ))
        })?;
    if per_page == 0 && pages > 1 {
        return Err(WzError::Format(format!(
            "0바이트 캔버스에 다중 페이지({pages})를 지정할 수 없다"
        )));
    }
    let start = per_page
        .checked_mul(page)
        .ok_or_else(|| WzError::Format("페이지 오프셋이 넘친다".to_owned()))?;
    let end = start
        .checked_add(per_page)
        .ok_or_else(|| WzError::Format("페이지 범위가 넘친다".to_owned()))?;
    let page_bytes = raw.get(start..end).ok_or_else(|| {
        WzError::Format(format!(
            "페이지 바이트가 모자란다({start}..{end}, 전체 {}바이트)",
            raw.len()
        ))
    })?;
    decode(page_bytes, format, width, height, scale)
}

/// 포맷별 scale 허용 범위(원본 `ExtractPng`의 `when` 조건과 같다).
fn check_scale(format: TextureFormat, scale: u32) -> Result<()> {
    let allowed = match format {
        // 옛 form 517: RGB565 + scale 16.
        TextureFormat::Rgb565 => scale == 1 || scale == 16,
        // 나머지는 배율 없음(DXT/BC7은 원본이 명시적으로 예외를 던진다).
        _ => scale == 1,
    };
    if allowed {
        return Ok(());
    }
    Err(WzError::Unsupported(format!(
        "{format:?}은(는) scale {scale}을 지원하지 않는다"
    )))
}

fn raw_dimensions(width: u32, height: u32, scale: u32) -> Result<(u32, u32)> {
    if scale <= 1 {
        return Ok((width, height));
    }
    if !width.is_multiple_of(scale) || !height.is_multiple_of(scale) {
        return Err(WzError::Format(format!(
            "{width}x{height}를 scale {scale}로 나눌 수 없다"
        )));
    }
    Ok((width / scale, height / scale))
}

fn put(out: &mut [u8], pixel_index: usize, value: [u8; 4]) {
    let at = pixel_index * 4;
    if let Some(slot) = out.get_mut(at..at + 4) {
        slot.copy_from_slice(&value);
    }
}

fn expand4(value: u8) -> u8 {
    value | (value << 4)
}

fn expand5(value: u8) -> u8 {
    (value << 3) | (value >> 2)
}

fn expand6(value: u8) -> u8 {
    (value << 2) | (value >> 4)
}

/// `ARGB4444`(1): 16비트 워드가 `GGBB AARR`로 두 바이트에 나뉜 BGRA4444.
fn decode_argb4444(raw: &[u8], width: u32, height: u32) -> Result<DecodedPixels> {
    let mut out = DecodedPixels::blank(width, height)?;
    for (index, pair) in raw.as_chunks::<2>().0.iter().enumerate() {
        // 첫 바이트 = `GGGG BBBB`, 둘째 바이트 = `AAAA RRRR`.
        let gb = pair[0];
        let ar = pair[1];
        put(
            &mut out.rgba8,
            index,
            [
                expand4(ar & 0x0f),
                expand4(gb >> 4),
                expand4(gb & 0x0f),
                expand4(ar >> 4),
            ],
        );
    }
    Ok(out)
}

/// `ARGB8888`(2): 실제 바이트 순서는 **BGRA**.
fn decode_argb8888(raw: &[u8], width: u32, height: u32) -> Result<DecodedPixels> {
    let mut out = DecodedPixels::blank(width, height)?;
    for (index, quad) in raw.as_chunks::<4>().0.iter().enumerate() {
        put(&mut out.rgba8, index, [quad[2], quad[1], quad[0], quad[3]]);
    }
    Ok(out)
}

/// `ARGB1555`(257): 16bpp `A1R5G5B5`.
fn decode_argb1555(raw: &[u8], width: u32, height: u32) -> Result<DecodedPixels> {
    let mut out = DecodedPixels::blank(width, height)?;
    for (index, pair) in raw.as_chunks::<2>().0.iter().enumerate() {
        let word = u16::from_le_bytes([pair[0], pair[1]]);
        let a = if word & 0x8000 != 0 { 255 } else { 0 };
        let r = ((word >> 10) & 0x1f) as u8;
        let g = ((word >> 5) & 0x1f) as u8;
        let b = (word & 0x1f) as u8;
        put(
            &mut out.rgba8,
            index,
            [expand5(r), expand5(g), expand5(b), a],
        );
    }
    Ok(out)
}

/// `RGB565`(513): 16bpp `R5G6B5`(불투명).
fn decode_rgb565(raw: &[u8], width: u32, height: u32) -> Result<DecodedPixels> {
    let mut out = DecodedPixels::blank(width, height)?;
    for (index, pair) in raw.as_chunks::<2>().0.iter().enumerate() {
        let word = u16::from_le_bytes([pair[0], pair[1]]);
        let r = ((word >> 11) & 0x1f) as u8;
        let g = ((word >> 5) & 0x3f) as u8;
        let b = (word & 0x1f) as u8;
        put(
            &mut out.rgba8,
            index,
            [expand5(r), expand6(g), expand5(b), 255],
        );
    }
    Ok(out)
}

/// `RGBA1010102`(2562): `rrrrrrrr rrgggggg ggggbbbb bbbbbbaa`(10:10:10:2).
fn decode_rgba1010102(raw: &[u8], width: u32, height: u32) -> Result<DecodedPixels> {
    let mut out = DecodedPixels::blank(width, height)?;
    for (index, quad) in raw.as_chunks::<4>().0.iter().enumerate() {
        let pixel = u32::from_le_bytes([quad[0], quad[1], quad[2], quad[3]]);
        let r = ((pixel & 0x3ff) >> 2) as u8;
        let g = (((pixel >> 10) & 0x3ff) >> 2) as u8;
        let b = (((pixel >> 20) & 0x3ff) >> 2) as u8;
        let a = ((pixel >> 30) & 0x03) as u8 * 85;
        put(&mut out.rgba8, index, [r, g, b, a]);
    }
    Ok(out)
}

/// `R16`(769): 채널 1개(16비트). 상위 바이트를 R에 넣는다(모듈 문서 참고).
fn decode_r16(raw: &[u8], width: u32, height: u32) -> Result<DecodedPixels> {
    let mut out = DecodedPixels::blank(width, height)?;
    for (index, pair) in raw.as_chunks::<2>().0.iter().enumerate() {
        put(&mut out.rgba8, index, [pair[1], 0, 0, 255]);
    }
    Ok(out)
}

/// `A8`(2304): 알파 1채널 → 흰색 + 알파.
fn decode_a8(raw: &[u8], width: u32, height: u32) -> Result<DecodedPixels> {
    let mut out = DecodedPixels::blank(width, height)?;
    for (index, alpha) in raw.iter().enumerate() {
        put(&mut out.rgba8, index, [255, 255, 255, *alpha]);
    }
    Ok(out)
}

/// `RGBA32Float`(4100): 채널당 f32. 0~1을 255로 늘려 반올림한다.
fn decode_rgba32_float(raw: &[u8], width: u32, height: u32) -> Result<DecodedPixels> {
    let mut out = DecodedPixels::blank(width, height)?;
    for (index, block) in raw.as_chunks::<16>().0.iter().enumerate() {
        let mut channels = [0_u8; 4];
        for (c, channel) in channels.iter_mut().enumerate() {
            let start = c * 4;
            let value = f32::from_le_bytes([
                block[start],
                block[start + 1],
                block[start + 2],
                block[start + 3],
            ]);
            let clamped = if value.is_finite() {
                value.clamp(0.0, 1.0)
            } else {
                0.0
            };
            *channel = (clamped * 255.0).round() as u8;
        }
        put(&mut out.rgba8, index, channels);
    }
    Ok(out)
}

fn scale_nearest(source: &DecodedPixels, width: u32, height: u32) -> Result<DecodedPixels> {
    if source.width == 0 || source.height == 0 {
        return DecodedPixels::blank(width, height);
    }
    let scale_x = width / source.width;
    let scale_y = height / source.height;
    if scale_x * source.width != width || scale_y * source.height != height {
        return Err(WzError::Format(format!(
            "{}x{}를 {width}x{height}로 확대할 수 없다",
            source.width, source.height
        )));
    }
    let mut out = DecodedPixels::blank(width, height)?;
    for y in 0..source.height {
        for x in 0..source.width {
            let Some(pixel) = source.pixel(x, y) else {
                continue;
            };
            for dy in 0..scale_y {
                for dx in 0..scale_x {
                    let target =
                        (y * scale_y + dy) as usize * width as usize + (x * scale_x + dx) as usize;
                    put(&mut out.rgba8, target, pixel);
                }
            }
        }
    }
    Ok(out)
}

/// DXT 계열 종류.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DxtKind {
    Dxt1,
    Dxt3,
    Dxt5,
}

/// DXT1/3/5(BC1/2/3) 4x4 블록 디코드.
///
/// 원본 `ImageCodec.DXT3ToBGRA32`/`DXT5ToBGRA32`/`ExpandColorTable`/`ExpandAlphaTable*`를
/// 옮기고, 가장자리의 4의 배수가 아닌 폭·높이는 출력 범위에서 잘라낸다.
fn decode_dxt(raw: &[u8], width: u32, height: u32, kind: DxtKind) -> Result<DecodedPixels> {
    let block_size = if kind == DxtKind::Dxt1 { 8 } else { 16 };
    let blocks_x = width.div_ceil(4) as usize;
    let blocks_y = height.div_ceil(4) as usize;
    let mut out = DecodedPixels::blank(width, height)?;

    for block_y in 0..blocks_y {
        for block_x in 0..blocks_x {
            let start = (block_y * blocks_x + block_x) * block_size;
            let Some(block) = raw.get(start..start + block_size) else {
                return Err(WzError::Format(format!(
                    "{kind:?}: 블록이 잘렸다({start}..{})",
                    start + block_size
                )));
            };

            let color_offset = if kind == DxtKind::Dxt1 { 0 } else { 8 };
            let color_table = expand_color_table(
                u16::from_le_bytes([block[color_offset], block[color_offset + 1]]),
                u16::from_le_bytes([block[color_offset + 2], block[color_offset + 3]]),
                kind == DxtKind::Dxt1,
            );
            let mut color_index = [0_usize; 16];
            expand_color_index_table(&block[color_offset + 4..color_offset + 8], &mut color_index);

            let mut alpha = [255_u8; 16];
            match kind {
                DxtKind::Dxt1 => {
                    if color_table[3][3] == 0 {
                        // 3색 모드의 인덱스 3은 투명 검정이다.
                        for (index, color) in color_index.iter().enumerate() {
                            if *color == 3 {
                                alpha[index] = 0;
                            }
                        }
                    }
                }
                DxtKind::Dxt3 => expand_alpha_table_dxt3(&block[0..8], &mut alpha),
                DxtKind::Dxt5 => {
                    let mut alpha_index = [0_usize; 16];
                    expand_alpha_index_table_dxt5(&block[2..8], &mut alpha_index);
                    let table = expand_alpha_table_dxt5(block[0], block[1]);
                    for (index, slot) in alpha.iter_mut().enumerate() {
                        *slot = table[alpha_index[index]];
                    }
                }
            }

            for (index, color) in color_index.iter().enumerate() {
                let x = block_x as u32 * 4 + (index % 4) as u32;
                let y = block_y as u32 * 4 + (index / 4) as u32;
                if x >= width || y >= height {
                    continue;
                }
                let mut pixel = color_table[*color];
                // DXT1의 투명 픽셀은 색 표에 이미 알파 0으로 들어 있다.
                if kind != DxtKind::Dxt1 {
                    pixel[3] = alpha[index];
                }
                put(
                    &mut out.rgba8,
                    y as usize * width as usize + x as usize,
                    pixel,
                );
            }
        }
    }

    Ok(out)
}

/// 원본 `ImageCodec.RGB565ToBGRA32` + `ExpandColorTable`.
///
/// `alpha_mode`가 `true`(DXT1)면 `c0 <= c1`일 때 인덱스 3을 투명 검정으로 만든다.
fn expand_color_table(c0: u16, c1: u16, alpha_mode: bool) -> [[u8; 4]; 4] {
    let to_rgba = |value: u16| -> [u8; 4] {
        let r = ((value & 0xf800) >> 11) as u8;
        let g = ((value & 0x07e0) >> 5) as u8;
        let b = (value & 0x001f) as u8;
        [expand5(r), expand6(g), expand5(b), 255]
    };
    let mut table = [[0_u8; 4]; 4];
    table[0] = to_rgba(c0);
    table[1] = to_rgba(c1);
    let first = table[0];
    let second = table[1];
    if c0 > c1 {
        for c in 0..4 {
            table[2][c] = ((u16::from(first[c]) * 2 + u16::from(second[c]) + 1) / 3) as u8;
            table[3][c] = ((u16::from(first[c]) + u16::from(second[c]) * 2 + 1) / 3) as u8;
        }
        table[2][3] = 255;
        table[3][3] = 255;
    } else {
        for c in 0..4 {
            table[2][c] = ((u16::from(first[c]) + u16::from(second[c])) / 2) as u8;
        }
        table[2][3] = 255;
        if alpha_mode {
            table[3] = [0, 0, 0, 0];
        } else {
            // DXT3/DXT5의 `else` 분기는 알파를 255로 둔다(원본 `new ColorBgra(0xff, 0, 0, 0)`).
            table[3] = [0, 0, 0, 255];
        }
    }
    table
}

fn expand_color_index_table(bytes: &[u8], table: &mut [usize; 16]) {
    for (row, byte) in bytes.iter().enumerate().take(4) {
        for column in 0..4 {
            table[row * 4 + column] = usize::from((byte >> (column * 2)) & 0x03);
        }
    }
}

fn expand_alpha_table_dxt3(bytes: &[u8], table: &mut [u8; 16]) {
    for (index, byte) in bytes.iter().enumerate().take(8) {
        table[index * 2] = expand4(byte & 0x0f);
        table[index * 2 + 1] = expand4(byte >> 4);
    }
}

fn expand_alpha_table_dxt5(a0: u8, a1: u8) -> [u8; 8] {
    let mut table = [0_u8; 8];
    table[0] = a0;
    table[1] = a1;
    if a0 > a1 {
        for (i, slot) in table.iter_mut().enumerate().skip(2) {
            let i = i as u32;
            *slot = (((8 - i) * u32::from(a0) + (i - 1) * u32::from(a1) + 3) / 7) as u8;
        }
    } else {
        for (i, slot) in table.iter_mut().enumerate().skip(2).take(4) {
            let i = i as u32;
            *slot = (((6 - i) * u32::from(a0) + (i - 1) * u32::from(a1) + 2) / 5) as u8;
        }
        table[6] = 0;
        table[7] = 255;
    }
    table
}

fn expand_alpha_index_table_dxt5(bytes: &[u8], table: &mut [usize; 16]) {
    for half in 0..2 {
        let start = half * 3;
        let flags = u32::from(bytes[start])
            | (u32::from(bytes[start + 1]) << 8)
            | (u32::from(bytes[start + 2]) << 16);
        for bit in 0..8 {
            let shift = bit * 3;
            table[half * 8 + bit] = ((flags >> shift) & 0x07) as usize;
        }
    }
}

/// BC7(BC7Decomp 스칼라 경로). 폭·높이를 4의 배수로 자른다(원본과 같다).
fn decode_bc7(raw: &[u8], width: u32, height: u32) -> Result<DecodedPixels> {
    let out_width = width & !3;
    let out_height = height & !3;
    let mut out = DecodedPixels::blank(out_width, out_height)?;
    if out_width == 0 || out_height == 0 {
        return Ok(out);
    }

    // 원본 `ImageCodec.BC7ToRGBA32`: 블록 행의 보폭은 `width * 4`바이트이고,
    // 4의 배수가 아닌 폭의 꼬리 열 블록은 풀지 않고 버린다(높이도 4의 배수로 자른다).
    let blocks_x = (width / 4) as usize;
    let block_stride = width as usize * 4;
    let mut block_pixels = [[0_u8; 4]; 16];
    for block_y in 0..(out_height / 4) as usize {
        for block_x in 0..blocks_x {
            let start = block_y * block_stride + block_x * 16;
            let Some(block) = raw.get(start..start + 16) else {
                return Err(WzError::Format(format!(
                    "BC7: 블록이 잘렸다({start}..{})",
                    start + 16
                )));
            };
            bc7::unpack_block(block, &mut block_pixels);
            for (index, pixel) in block_pixels.iter().enumerate() {
                let x = block_x as u32 * 4 + (index % 4) as u32;
                let y = block_y as u32 * 4 + (index / 4) as u32;
                if x >= out_width || y >= out_height {
                    continue;
                }
                put(
                    &mut out.rgba8,
                    y as usize * out_width as usize + x as usize,
                    *pixel,
                );
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::{DecodedPixels, decode};
    use crate::texture::TextureFormat;

    fn decode_ok(
        raw: &[u8],
        format: TextureFormat,
        width: u32,
        height: u32,
        scale: u32,
    ) -> DecodedPixels {
        match decode(raw, format, width, height, scale) {
            Ok(pixels) => pixels,
            Err(err) => panic!("디코드 실패: {err}"),
        }
    }

    #[test]
    fn argb4444_expands_nibbles() {
        // 워드: (G<<4|B) (A<<4|R) = G=1 B=2 / A=3 R=4
        let raw = [0x21, 0x34];
        let pixels = decode_ok(&raw, TextureFormat::Argb4444, 1, 1, 1);
        assert_eq!(pixels.pixel(0, 0), Some([0x44, 0x22, 0x11, 0x33]));
    }

    #[test]
    fn argb8888_swaps_bgra_to_rgba() {
        let raw = [1, 2, 3, 4]; // B G R A
        let pixels = decode_ok(&raw, TextureFormat::Argb8888, 1, 1, 1);
        assert_eq!(pixels.pixel(0, 0), Some([3, 2, 1, 4]));
    }

    #[test]
    fn argb1555_uses_top_alpha_bit() {
        // A=1 R=31 G=0 B=0
        let word = 0x8000_u16 | (31 << 10);
        let pixels = decode_ok(&word.to_le_bytes(), TextureFormat::Argb1555, 1, 1, 1);
        assert_eq!(pixels.pixel(0, 0), Some([255, 0, 0, 255]));

        let word = 31_u16 << 10;
        let pixels = decode_ok(&word.to_le_bytes(), TextureFormat::Argb1555, 1, 1, 1);
        assert_eq!(pixels.pixel(0, 0), Some([255, 0, 0, 0]));
    }

    #[test]
    fn rgb565_expands_channels() {
        let word = (0x1f_u16 << 11) | (0x3f << 5) | 0x1f;
        let pixels = decode_ok(&word.to_le_bytes(), TextureFormat::Rgb565, 1, 1, 1);
        assert_eq!(pixels.pixel(0, 0), Some([255, 255, 255, 255]));

        let word = 0x1f_u16 << 11;
        let pixels = decode_ok(&word.to_le_bytes(), TextureFormat::Rgb565, 1, 1, 1);
        assert_eq!(pixels.pixel(0, 0), Some([255, 0, 0, 255]));
    }

    #[test]
    fn rgb565_scale16_repeats_pixels() {
        let raw = [0x00, 0xf8]; // R=31 -> (255,0,0)
        let pixels = decode_ok(&raw, TextureFormat::Rgb565, 16, 16, 16);
        assert_eq!(pixels.width, 16);
        assert_eq!(pixels.height, 16);
        assert_eq!(pixels.rgba8.len(), 16 * 16 * 4);
        for y in 0..16 {
            for x in 0..16 {
                assert_eq!(pixels.pixel(x, y), Some([255, 0, 0, 255]));
            }
        }
    }

    #[test]
    fn scale_rejected_for_formats_without_scale() {
        let raw = [0_u8; 2];
        let err = decode(&raw, TextureFormat::Argb4444, 2, 2, 2).unwrap_err();
        assert!(matches!(err, crate::WzError::Unsupported(_)));

        let err = decode(&[0_u8; 64], TextureFormat::Bc7, 8, 8, 2).unwrap_err();
        assert!(matches!(err, crate::WzError::Unsupported(_)));
    }

    #[test]
    fn size_mismatch_is_reported() {
        let err = decode(&[0_u8; 3], TextureFormat::Argb8888, 1, 1, 1).unwrap_err();
        assert!(matches!(err, crate::WzError::Format(_)));
    }

    #[test]
    fn rgba1010102_drops_low_bits() {
        // R=1023 G=0 B=0 A=3
        let pixel = 1023_u32 | (3 << 30);
        let pixels = decode_ok(&pixel.to_le_bytes(), TextureFormat::Rgba1010102, 1, 1, 1);
        assert_eq!(pixels.pixel(0, 0), Some([255, 0, 0, 255]));
    }

    #[test]
    fn r16_keeps_high_byte_in_red() {
        let raw = [0x34, 0x12];
        let pixels = decode_ok(&raw, TextureFormat::R16, 1, 1, 1);
        assert_eq!(pixels.pixel(0, 0), Some([0x12, 0, 0, 255]));
    }

    #[test]
    fn a8_becomes_white_with_alpha() {
        let pixels = decode_ok(&[0x40], TextureFormat::A8, 1, 1, 1);
        assert_eq!(pixels.pixel(0, 0), Some([255, 255, 255, 0x40]));
    }

    #[test]
    fn rgba32_float_clamps_and_rounds() {
        let mut raw = Vec::new();
        for value in [0.0_f32, 0.5, 1.0, 2.0] {
            raw.extend_from_slice(&value.to_le_bytes());
        }
        let pixels = decode_ok(&raw, TextureFormat::Rgba32Float, 1, 1, 1);
        assert_eq!(pixels.pixel(0, 0), Some([0, 128, 255, 255]));
    }

    #[test]
    fn dxt3_block_matches_reference_formula() {
        // 알파: 앞 8바이트 = 니블 16개, 색: c0 = 흰색, c1 = 검정.
        let mut block = [0_u8; 16];
        block[0] = 0xE4; // alpha[0]=0x44, alpha[1]=0xEE
        block[1] = 0x21; // alpha[2]=0x11, alpha[3]=0x22
        block[8..10].copy_from_slice(&0xffff_u16.to_le_bytes());
        block[10..12].copy_from_slice(&0x0000_u16.to_le_bytes());
        // 인덱스 0(모두 c0 = 흰색).
        let pixels = decode_ok(&block, TextureFormat::Dxt3, 4, 4, 1);
        assert_eq!(pixels.pixel(0, 0), Some([255, 255, 255, 0x44]));
        assert_eq!(pixels.pixel(1, 0), Some([255, 255, 255, 0xEE]));
        assert_eq!(pixels.pixel(2, 0), Some([255, 255, 255, 0x11]));
        assert_eq!(pixels.pixel(3, 0), Some([255, 255, 255, 0x22]));
    }

    #[test]
    fn dxt5_alpha_ramp_matches_reference_formula() {
        let mut block = [0_u8; 16];
        block[0] = 255; // a0
        block[1] = 0; // a1
        // 인덱스 0..7 (16개 픽셀, 3비트씩)
        let mut flags = 0_u64;
        for index in 0..16_u64 {
            flags |= (index % 8) << (index * 3);
        }
        let bytes = flags.to_le_bytes();
        block[2..5].copy_from_slice(&bytes[0..3]);
        block[5..8].copy_from_slice(&bytes[3..6]);
        block[8..10].copy_from_slice(&0xffff_u16.to_le_bytes());
        block[10..12].copy_from_slice(&0xffff_u16.to_le_bytes());
        let pixels = decode_ok(&block, TextureFormat::Dxt5, 4, 4, 1);
        // a0=255 > a1=0 → table[0]=a0, table[1]=a1, table[i] = ((8-i)*255 + 3)/7 (i>=2)
        let expected = |i: u8| match i {
            0 => 255,
            1 => 0,
            _ => (((8 - u32::from(i)) * 255 + 3) / 7) as u8,
        };
        assert_eq!(pixels.pixel(0, 0).map(|p| p[3]), Some(expected(0)));
        assert_eq!(pixels.pixel(1, 0).map(|p| p[3]), Some(expected(1)));
        assert_eq!(pixels.pixel(3, 3).map(|p| p[3]), Some(expected(7)));
    }

    #[test]
    fn dxt1_three_color_mode_makes_index_three_transparent() {
        let mut block = [0_u8; 8];
        block[0..2].copy_from_slice(&0x0000_u16.to_le_bytes()); // c0 = 검정
        block[2..4].copy_from_slice(&0xffff_u16.to_le_bytes()); // c1 = 흰색 (c0 <= c1)
        // 인덱스 3을 (0,0)에 둔다.
        block[4] = 0b0000_0011;
        let pixels = decode_ok(&block, TextureFormat::Dxt1, 4, 4, 1);
        assert_eq!(pixels.pixel(0, 0), Some([0, 0, 0, 0]));
        assert_eq!(pixels.pixel(1, 0), Some([0, 0, 0, 255]));
    }

    #[test]
    fn dxt_block_with_partial_size_crops_edges() {
        // 2x2 캔버스: 블록 하나(4x4)를 쓰지만 출력은 2x2만 남는다.
        let mut block = [0_u8; 16];
        block[8..10].copy_from_slice(&0xffff_u16.to_le_bytes());
        block[10..12].copy_from_slice(&0x0000_u16.to_le_bytes());
        let pixels = decode_ok(&block, TextureFormat::Dxt3, 2, 2, 1);
        assert_eq!(pixels.width, 2);
        assert_eq!(pixels.height, 2);
        assert_eq!(pixels.rgba8.len(), 2 * 2 * 4);
    }

    #[test]
    fn bc7_mode6_block_decodes_endpoints() {
        // 모드 6: 첫 바이트(모드 6) + 엔드포인트 8개(7비트) + p비트 2개 + 인덱스 63비트.
        // r0=g0=b0=a0=0, r1=g1=b1=a1=127, p0=p1=1 → end0 = (1,1,1,1), end1 = (255,255,255,255).
        let mut bits = 0x40_u64; // mode 6
        // r0(7) g0(21) b0(35) a0(49)은 0, r1(14) g1(28) b1(42) a1(56)은 127.
        for position in [14_u64, 28, 42, 56] {
            bits |= 127_u64 << position;
        }
        bits |= 1_u64 << 63; // p0
        let high = 1_u64; // p1: 하위 비트, 인덱스는 모두 0.
        let mut block = [0_u8; 16];
        block[0..8].copy_from_slice(&bits.to_le_bytes());
        block[8..16].copy_from_slice(&high.to_le_bytes());

        let pixels = decode_ok(&block, TextureFormat::Bc7, 4, 4, 1);
        assert_eq!(pixels.width, 4);
        assert_eq!(pixels.height, 4);
        // 인덱스가 모두 0 → vals[0] = end0 = (1,1,1,1).
        for y in 0..4 {
            for x in 0..4 {
                assert_eq!(pixels.pixel(x, y), Some([1, 1, 1, 1]));
            }
        }
    }

    #[test]
    fn bc7_masks_tail_rows_and_columns() {
        // 폭 6, 높이 8: 출력은 4x8, 데이터는 블록 행마다 6*4 = 24바이트(1블록 + 꼬리 8바이트).
        let raw = vec![0_u8; 6 * 8];
        let pixels = decode_ok(&raw, TextureFormat::Bc7, 6, 8, 1);
        assert_eq!(pixels.width, 4);
        assert_eq!(pixels.height, 8);
        assert_eq!(pixels.rgba8.len(), 4 * 8 * 4);
    }

    #[test]
    fn bc7_every_first_byte_decodes_without_panic() {
        for first in 0..=255_u8 {
            let mut block = [0_u8; 16];
            block[0] = first;
            for (index, byte) in block.iter_mut().enumerate().skip(1) {
                *byte = (index as u8).wrapping_mul(37);
            }
            let pixels = decode_ok(&block, TextureFormat::Bc7, 4, 4, 1);
            assert_eq!(pixels.rgba8.len(), 64);
        }
    }

    #[test]
    fn decoded_pixel_checks_overflow_and_scale_nearest_enforces_byte_cap() {
        let huge = DecodedPixels {
            width: u32::MAX,
            height: u32::MAX,
            rgba8: Vec::new(),
        };
        assert_eq!(huge.pixel(u32::MAX - 1, u32::MAX - 1), None);

        // RGB565 scale=16 으로 16384x16384 요청 시 원시 픽셀은 1024x1024x2 = 2 MiB지만
        // RGBA8 출력은 1 GiB(> 256 MiB 상한)이므로 할당 전에 거부되어야 한다.
        let raw = vec![0_u8; 1024 * 1024 * 2];
        let err = decode(&raw, TextureFormat::Rgb565, 16_384, 16_384, 16).unwrap_err();
        assert!(format!("{err}").contains("상한"), "{err}");

        // 0x0 다중 페이지 및 scale == 31(actual_scale == i32::MIN) 거부 확인.
        let zero_multi = crate::node::WzCanvas {
            width: 0,
            height: 0,
            format: 2,
            scale: 0,
            pages: 2,
            unknown1: 0,
            data_offset: 0,
            data_length: 0,
        };
        assert!(super::decode_canvas_page(&[], &zero_multi, 0).is_err());

        let scale31 = crate::node::WzCanvas {
            width: 1,
            height: 1,
            format: 2,
            scale: 31,
            pages: 0,
            unknown1: 0,
            data_offset: 0,
            data_length: 0,
        };
        assert!(super::decode_canvas_page(&[0; 4], &scale31, 0).is_err());
    }
}
