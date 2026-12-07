//! 텍스처 포맷과 크기 계산.
//!
//! 원본 `Wz_Png.cs`는 12가지 픽셀 포맷과 scale(1/16), 그리고 다중 페이지(517)를 다룬다.
//! 이 모듈은 (a) 포맷 코드표·비압축 크기 계산(틀리면 바로 골든이 깨지는 부분)과
//! (b) [`decode`]의 픽셀 변환을 함께 담는다.
//!
//! # 이식 범위
//!
//! * 포맷 코드표(`Wz_TextureFormat`)와 비압축 크기식, scale 나눗셈, BC7 꼬리 행 마스킹.
//! * 픽셀 디코드(WZ-07): [`decode`]가 압축 해제된 바이트를 RGBA8로 바꾼다.
//!   ARGB1555/4444/8888, RGB565(+scale), DXT1/3/5, BC7, RGBA1010102, R16, A8, RGBA32Float.
//!   포맷 번호 ↔ 열거형 대응표는 원본 enum 값을 그대로 옮겼다(**추정으로 채우지 않는다**).

mod bc7;
mod bc7_tables;
pub mod decode;

/// 픽셀 포맷.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PixelFormat {
    /// ARGB4444.
    Argb4444,
    /// ARGB8888.
    Argb8888,
    /// ARGB1555.
    Argb1555,
    /// RGB565.
    Rgb565,
    /// DXT3(BC2).
    Dxt3,
    /// DXT5(BC3).
    Dxt5,
    /// RGBA1010102.
    Rgba1010102,
    /// BC7.
    Bc7,
    /// R16(단일 채널).
    R16,
}

impl PixelFormat {
    /// 픽셀당 비트 수. 블록 압축 포맷은 `0`(픽셀 단위 개념이 없다).
    #[must_use]
    pub const fn bits_per_pixel(self) -> u32 {
        match self {
            Self::Argb4444 | Self::Argb1555 | Self::Rgb565 | Self::R16 => 16,
            Self::Argb8888 | Self::Rgba1010102 => 32,
            Self::Dxt3 | Self::Dxt5 | Self::Bc7 => 0,
        }
    }

    /// 4x4 블록 압축 포맷인가.
    #[must_use]
    pub const fn is_block_compressed(self) -> bool {
        matches!(self, Self::Dxt3 | Self::Dxt5 | Self::Bc7)
    }
}

/// 압축 해제 후 데이터 크기(바이트, 4x4 블록 정렬 할당 기준).
///
/// 블록 압축 포맷은 4x4 블록 단위로 올림해 계산한다(가장자리 블록도 꽉 찬 블록으로 저장된다).
/// WZ 와이어 페이로드의 BC7(`h & !3` 꼬리 행 절삭, 1x1 → 0바이트)과 달리 여기서는 GPU 4x4
/// 블록 단위 버퍼 크기를 계산하므로 1x1 `PixelFormat::Bc7`은 16바이트다(와이어 크기는
/// [`TextureFormat::uncompressed_data_size`] 참고). 오버플로 시 `usize::MAX`로 포화한다.
#[must_use]
pub fn uncompressed_size(width: u32, height: u32, format: PixelFormat) -> usize {
    checked_uncompressed_size(width, height, format).unwrap_or(usize::MAX)
}

fn checked_uncompressed_size(width: u32, height: u32, format: PixelFormat) -> Option<usize> {
    let w = usize::try_from(width).ok()?;
    let h = usize::try_from(height).ok()?;

    if format.is_block_compressed() {
        // DXT3/DXT5/BC7 모두 블록당 16바이트.
        w.div_ceil(4).checked_mul(h.div_ceil(4))?.checked_mul(16)
    } else {
        let bytes_per_pixel = usize::try_from(format.bits_per_pixel() / 8).ok()?;
        w.checked_mul(h)?.checked_mul(bytes_per_pixel)
    }
}

/// 원본 `Wz_Png.Wz_TextureFormat` 값 대응.
///
/// 포맷 번호는 `Wz_Png.cs`의 enum 값을 그대로 옮겼다(추정 없음). `Form`(옛 필드)은
/// `(int)Format + Scale`이므로, 포맷과 배율을 **분리해서** 해석해야 한다.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextureFormat {
    /// 1 — ARGB4444.
    Argb4444,
    /// 2 — ARGB8888(실제로는 BGRA 바이트 순서).
    Argb8888,
    /// 257 — ARGB1555.
    Argb1555,
    /// 513 — RGB565.
    Rgb565,
    /// 769 — R16(KMST1197).
    R16,
    /// 1026 — DXT3.
    Dxt3,
    /// 2050 — DXT5.
    Dxt5,
    /// 2304 — A8(KMST1186).
    A8,
    /// 2562 — RGBA1010102.
    Rgba1010102,
    /// 4097 — DXT1.
    Dxt1,
    /// 4098 — BC7.
    Bc7,
    /// 4100 — RGBA32F.
    Rgba32Float,
}

impl TextureFormat {
    /// 원본 enum 값에서 해석한다. 모르는 값이면 `None`.
    #[must_use]
    pub const fn from_code(code: i32) -> Option<Self> {
        match code {
            1 => Some(Self::Argb4444),
            2 => Some(Self::Argb8888),
            257 => Some(Self::Argb1555),
            513 => Some(Self::Rgb565),
            769 => Some(Self::R16),
            1026 => Some(Self::Dxt3),
            2050 => Some(Self::Dxt5),
            2304 => Some(Self::A8),
            2562 => Some(Self::Rgba1010102),
            4097 => Some(Self::Dxt1),
            4098 => Some(Self::Bc7),
            4100 => Some(Self::Rgba32Float),
            _ => None,
        }
    }

    /// 4x4 블록 압축 포맷인가.
    #[must_use]
    pub const fn is_block_compressed(self) -> bool {
        matches!(self, Self::Dxt1 | Self::Dxt3 | Self::Dxt5 | Self::Bc7)
    }

    /// 원본 `Wz_Png.GetUncompressedDataSize(format, scale, width, height)`.
    ///
    /// `scale > 1`이면 폭·높이를 배율로 나눈 뒤 계산한다(나누어떨어지지 않으면 `None`).
    ///
    /// # 반환
    ///
    /// 페이지 **하나**의 비압축 크기(바이트).
    /// `scale <= 0`(예: `canvas.scale == 31`로 `actual_scale() == i32::MIN`이 된 경우)은 `None`이다.
    #[must_use]
    pub fn uncompressed_data_size(self, scale: i32, width: u32, height: u32) -> Option<usize> {
        if scale <= 0 {
            return None;
        }
        let (width, height) = if scale > 1 {
            let scale = u32::try_from(scale).ok()?;
            if !width.is_multiple_of(scale) || !height.is_multiple_of(scale) {
                return None;
            }
            (width / scale, height / scale)
        } else {
            (width, height)
        };

        let w = usize::try_from(width).ok()?;
        let h = usize::try_from(height).ok()?;
        match self {
            Self::Argb4444 | Self::Argb1555 | Self::Rgb565 | Self::R16 => {
                w.checked_mul(h)?.checked_mul(2)
            }
            Self::Argb8888 | Self::Rgba1010102 => w.checked_mul(h)?.checked_mul(4),
            Self::A8 => w.checked_mul(h),
            Self::Rgba32Float => w.checked_mul(h)?.checked_mul(16),
            Self::Dxt1 => w.div_ceil(4).checked_mul(h.div_ceil(4))?.checked_mul(8),
            Self::Dxt3 | Self::Dxt5 => w.div_ceil(4).checked_mul(h.div_ceil(4))?.checked_mul(16),
            // TMST v1272: BC7은 폭·높이가 4의 배수가 아닐 수 있고, 꼬리 행은 버려진다.
            Self::Bc7 => w.checked_mul(h & !3),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{PixelFormat, TextureFormat, uncompressed_size};

    #[test]
    fn format_codes_match_upstream_enum() {
        assert_eq!(TextureFormat::from_code(1), Some(TextureFormat::Argb4444));
        assert_eq!(TextureFormat::from_code(2), Some(TextureFormat::Argb8888));
        assert_eq!(TextureFormat::from_code(257), Some(TextureFormat::Argb1555));
        assert_eq!(TextureFormat::from_code(513), Some(TextureFormat::Rgb565));
        assert_eq!(TextureFormat::from_code(1026), Some(TextureFormat::Dxt3));
        assert_eq!(TextureFormat::from_code(2050), Some(TextureFormat::Dxt5));
        assert_eq!(
            TextureFormat::from_code(2562),
            Some(TextureFormat::Rgba1010102)
        );
        assert_eq!(TextureFormat::from_code(4098), Some(TextureFormat::Bc7));
        assert_eq!(TextureFormat::from_code(3), None);
    }

    #[test]
    fn upstream_sizes_mask_bc7_tail_rows() {
        let bc7 = TextureFormat::Bc7;
        assert_eq!(bc7.uncompressed_data_size(1, 8, 8), Some(8 * 8));
        // 높이가 4의 배수가 아니면 꼬리 행을 버린다.
        assert_eq!(bc7.uncompressed_data_size(1, 8, 6), Some(8 * 4));
        assert_eq!(
            TextureFormat::Dxt5.uncompressed_data_size(1, 5, 5),
            Some(2 * 2 * 16)
        );
        assert_eq!(TextureFormat::A8.uncompressed_data_size(1, 10, 3), Some(30));
    }

    #[test]
    fn scale_divides_dimensions_like_upstream() {
        let argb = TextureFormat::Argb8888;
        assert_eq!(argb.uncompressed_data_size(16, 32, 32), Some(2 * 2 * 4));
        assert_eq!(argb.uncompressed_data_size(1, 3, 4), Some(48));
        // 나누어떨어지지 않으면 원본은 예외를 던진다 → 여기서는 None.
        assert_eq!(argb.uncompressed_data_size(16, 30, 32), None);
    }

    #[test]
    fn raw_formats_use_pixel_count() {
        assert_eq!(uncompressed_size(64, 64, PixelFormat::Argb8888), 16_384);
        assert_eq!(uncompressed_size(64, 64, PixelFormat::Argb4444), 8_192);
        assert_eq!(uncompressed_size(3, 5, PixelFormat::Rgb565), 30);
        assert_eq!(uncompressed_size(0, 0, PixelFormat::Argb8888), 0);
    }

    #[test]
    fn block_formats_round_up_to_4x4() {
        assert_eq!(uncompressed_size(64, 64, PixelFormat::Dxt5), 4_096);
        // 65x65 -> ceil(65/4)=17 블록 -> 17*17*16
        assert_eq!(uncompressed_size(65, 65, PixelFormat::Dxt5), 4_624);
        assert_eq!(uncompressed_size(1, 1, PixelFormat::Bc7), 16);
        assert_eq!(uncompressed_size(4, 8, PixelFormat::Dxt3), 32);
    }

    #[test]
    fn format_flags() {
        assert!(PixelFormat::Bc7.is_block_compressed());
        assert!(!PixelFormat::Rgba1010102.is_block_compressed());
        assert_eq!(PixelFormat::Rgba1010102.bits_per_pixel(), 32);
        assert_eq!(PixelFormat::Bc7.bits_per_pixel(), 0);
    }

    #[test]
    fn non_positive_scale_and_overflow_are_handled_safely() {
        // scale == 0 이나 i32::MIN(canvas.scale == 31)은 scale=1로 오인하면 안 된다.
        assert_eq!(
            TextureFormat::Argb8888.uncompressed_data_size(0, 4, 4),
            None
        );
        assert_eq!(
            TextureFormat::Argb8888.uncompressed_data_size(i32::MIN, 4, 4),
            None
        );
        // u32::MAX 치수에서도 패닉 없이 포화된다.
        assert_eq!(
            uncompressed_size(u32::MAX, u32::MAX, PixelFormat::Argb8888),
            usize::MAX
        );
        assert_eq!(
            uncompressed_size(u32::MAX, u32::MAX, PixelFormat::Bc7),
            usize::MAX
        );
    }
}
