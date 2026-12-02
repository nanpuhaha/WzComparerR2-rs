//! 텍스처 포맷과 크기 계산.
//!
//! 원본 `Wz_Png.cs`는 9가지 픽셀 포맷과 scale(1/16/32), 그리고 다중 페이지(517)를 다룬다.
//! 여기서는 **틀리면 바로 골든 테스트가 깨지는 부분**(비압축 크기 계산, 블록 압축 여부)만
//! 먼저 정확히 구현한다.
//!
//! # 이식 지점
//!
//! * WZ-07: `Form => (int)Format + Scale` 해석표, 픽셀 디코드(ARGB1555/4444/565, DXT3/5, BC7, R16).
//!   포맷 번호 ↔ 열거형 대응표는 원본 enum 값을 그대로 옮길 때까지 **추정으로 채우지 않는다**.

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

/// 압축 해제 후 데이터 크기(바이트).
///
/// 블록 압축 포맷은 4x4 블록 단위로 올림해 계산한다(가장자리 블록도 꽉 찬 블록으로 저장된다).
#[must_use]
pub fn uncompressed_size(width: u32, height: u32, format: PixelFormat) -> usize {
    let w = width as usize;
    let h = height as usize;

    if format.is_block_compressed() {
        let blocks = w.div_ceil(4) * h.div_ceil(4);
        // DXT3/DXT5/BC7 모두 블록당 16바이트.
        blocks * 16
    } else {
        w * h * (format.bits_per_pixel() as usize / 8)
    }
}

#[cfg(test)]
mod tests {
    use super::{PixelFormat, uncompressed_size};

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
}
