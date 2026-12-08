//! PNG 인코딩 (EXP-02).
//!
//! # 왜 크레이트를 더하지 않는가
//!
//! 원본 `WzComparerR2`는 GDI+ `Bitmap.Save(..., ImageFormat.Png)`으로 캔버스를 PNG로
//! 저장한다(`MainForm` "PNG, 오디오 파일 출력"). Rust 쪽에서 `png`/`image` 크레이트를
//! 들이면 의존성과 빌드 비용이 늘고, `wcr-core`의 "의존성은 `wcr-wz` 하나" 경계도 깨진다.
//!
//! 필요한 것은 **우리가 만든 RGBA8 버퍼 하나를 유효한 PNG로 쓰는 일**뿐이고, 그 형식은
//! 작다. 그래서 여기서 직접 인코드한다(ADR 0009):
//!
//! * 모든 스캔라인은 필터 타입 0(없음) — 픽셀 아트는 행 단위 예측 이득이 거의 없다.
//! * zlib 스트림은 **저장(stored) 블록**만 쓴다 — 압축 라이브러리가 필요 없다. 파일은
//!   커지지만(약 +0.1%), 브라우저·뷰어·GDI+가 모두 읽는 표준 PNG다.
//! * CRC32·adler32는 직접 계산한다(둘 다 몇 줄이다).
//!
//! # 골든
//!
//! `golden/export/rgba8_4x4.png`가 같은 입력(4×4 그라데이션)의 바이트 골든이다.
//! 인코더 출력이 조용히 바뀌면 `cargo xtask verify-golden`이 잡는다.

use std::fmt;

use wcr_wz::inflate::adler32;

/// PNG 파일 시그니처(8바이트).
pub const PNG_SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];

/// zlib 저장 블록 하나에 넣을 수 있는 최대 바이트(2바이트 길이 필드).
const STORED_BLOCK_MAX: usize = 65_535;
/// IDAT 청크 하나에 담는 최대 바이트(1 MiB — PNG 청크 길이 `<= i32::MAX` 준수).
const IDAT_CHUNK_MAX: usize = 1024 * 1024;

/// PNG 인코딩 오류.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum PngError {
    /// 폭이나 높이가 0이다(PNG는 0 픽셀 이미지를 허용하지 않는다).
    EmptySize {
        /// 요청한 폭.
        width: u32,
        /// 요청한 높이.
        height: u32,
    },
    /// 픽셀 버퍼 길이가 `width * height * 4`와 다르다.
    PixelLength {
        /// 기대한 바이트 수.
        expected: usize,
        /// 실제 바이트 수.
        actual: usize,
    },
    /// 크기가 `usize`/`u32` 범위를 넘는다.
    TooLarge {
        /// 요청한 폭.
        width: u32,
        /// 요청한 높이.
        height: u32,
    },
}

impl fmt::Display for PngError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptySize { width, height } => {
                write!(formatter, "PNG 크기가 0이다({width}×{height})")
            }
            Self::PixelLength { expected, actual } => write!(
                formatter,
                "픽셀 버퍼 길이가 맞지 않는다(기대 {expected}바이트, 실제 {actual}바이트)"
            ),
            Self::TooLarge { width, height } => {
                write!(formatter, "PNG 크기가 너무 크다({width}×{height})")
            }
        }
    }
}

impl std::error::Error for PngError {}

/// RGBA8 픽셀 버퍼를 PNG 파일 바이트로 인코드한다.
///
/// # Errors
///
/// 크기가 0이거나, 버퍼 길이가 `width * height * 4`와 다르거나, 크기 계산이 넘치면
/// [`PngError`]를 돌려준다.
pub fn encode_rgba8(width: u32, height: u32, rgba: &[u8]) -> Result<Vec<u8>, PngError> {
    if width == 0 || height == 0 {
        return Err(PngError::EmptySize { width, height });
    }
    if i32::try_from(width).is_err() || i32::try_from(height).is_err() {
        return Err(PngError::TooLarge { width, height });
    }

    let row_bytes = (width as usize)
        .checked_mul(4)
        .ok_or(PngError::TooLarge { width, height })?;
    let expected = row_bytes
        .checked_mul(height as usize)
        .ok_or(PngError::TooLarge { width, height })?;
    if rgba.len() != expected {
        return Err(PngError::PixelLength {
            expected,
            actual: rgba.len(),
        });
    }

    // 스캔라인: 필터 타입 1바이트 + RGBA 4바이트 × 폭.
    let stride = row_bytes
        .checked_add(1)
        .ok_or(PngError::TooLarge { width, height })?;
    let raw_len = stride
        .checked_mul(height as usize)
        .ok_or(PngError::TooLarge { width, height })?;
    let mut raw = Vec::with_capacity(raw_len);
    for row in rgba.chunks_exact(row_bytes) {
        raw.push(0); // 필터 없음
        raw.extend_from_slice(row);
    }

    let compressed = zlib_stored(&raw, width, height)?;
    let idat_chunks = compressed.len().div_ceil(IDAT_CHUNK_MAX).max(1);
    let idat_overhead = idat_chunks
        .checked_mul(12)
        .and_then(|bytes| bytes.checked_add(64))
        .ok_or(PngError::TooLarge { width, height })?;
    let total_cap = compressed
        .len()
        .checked_add(idat_overhead)
        .ok_or(PngError::TooLarge { width, height })?;
    let mut out = Vec::with_capacity(total_cap);
    out.extend_from_slice(&PNG_SIGNATURE);

    let mut ihdr = [0_u8; 13];
    ihdr[0..4].copy_from_slice(&width.to_be_bytes());
    ihdr[4..8].copy_from_slice(&height.to_be_bytes());
    ihdr[8] = 8; // bit depth
    ihdr[9] = 6; // color type: truecolor + alpha
    ihdr[10] = 0; // compression: deflate
    ihdr[11] = 0; // filter method: adaptive
    ihdr[12] = 0; // interlace: none
    push_chunk(&mut out, b"IHDR", &ihdr, width, height)?;

    for chunk in compressed.chunks(IDAT_CHUNK_MAX) {
        push_chunk(&mut out, b"IDAT", chunk, width, height)?;
    }
    push_chunk(&mut out, b"IEND", &[], width, height)?;

    Ok(out)
}

/// zlib 스트림(저장 블록만). 헤더 `0x78 0x01`은 "deflate, 32K 창"을 뜻한다.
pub(crate) fn zlib_stored(data: &[u8], width: u32, height: u32) -> Result<Vec<u8>, PngError> {
    let blocks = if data.is_empty() {
        1
    } else {
        data.len().div_ceil(STORED_BLOCK_MAX)
    };
    let cap = blocks
        .checked_mul(5)
        .and_then(|bytes| bytes.checked_add(6))
        .and_then(|bytes| data.len().checked_add(bytes))
        .ok_or(PngError::TooLarge { width, height })?;
    let mut out = Vec::with_capacity(cap);
    out.push(0x78);
    out.push(0x01);

    if data.is_empty() {
        // 빈 입력: 마지막 블록 하나(길이 0).
        out.extend_from_slice(&[0x01, 0x00, 0x00, 0xFF, 0xFF]);
    } else {
        for (index, block) in data.chunks(STORED_BLOCK_MAX).enumerate() {
            let last = index + 1 == blocks;
            out.push(u8::from(last)); // BFINAL(1비트) + BTYPE=00, 나머지는 0 패딩
            let length = block.len() as u16;
            out.extend_from_slice(&length.to_le_bytes());
            out.extend_from_slice(&(!length).to_le_bytes());
            out.extend_from_slice(block);
        }
    }

    out.extend_from_slice(&adler32(data).to_be_bytes());
    Ok(out)
}

/// 청크 하나(길이 → 타입 → 데이터 → CRC32)를 붙인다.
pub(crate) fn push_chunk(
    out: &mut Vec<u8>,
    kind: &[u8; 4],
    data: &[u8],
    width: u32,
    height: u32,
) -> Result<(), PngError> {
    let length = i32::try_from(data.len()).map_err(|_| PngError::TooLarge { width, height })?;
    let length_u32 = u32::try_from(length).map_err(|_| PngError::TooLarge { width, height })?;
    out.extend_from_slice(&length_u32.to_be_bytes());
    out.extend_from_slice(kind);
    out.extend_from_slice(data);
    let mut crc = Crc32::new();
    crc.update(kind);
    crc.update(data);
    out.extend_from_slice(&crc.finish().to_be_bytes());
    Ok(())
}

/// CRC-32(IEEE 802.3, PNG 청크용). 다항식 0xEDB88320의 반사 구현.
#[derive(Debug, Clone)]
pub struct Crc32 {
    value: u32,
}

impl Default for Crc32 {
    fn default() -> Self {
        Self::new()
    }
}

impl Crc32 {
    /// 초기 상태(`0xFFFF_FFFF`).
    #[must_use]
    pub const fn new() -> Self {
        Self { value: 0xFFFF_FFFF }
    }

    /// 바이트를 이어서 계산한다.
    pub fn update(&mut self, data: &[u8]) {
        for byte in data {
            let index = ((self.value ^ u32::from(*byte)) & 0xFF) as usize;
            self.value = CRC_TABLE[index] ^ (self.value >> 8);
        }
    }

    /// 최종 값(비트 반전).
    #[must_use]
    pub const fn finish(self) -> u32 {
        !self.value
    }
}

/// CRC32 조회표(컴파일 시점 계산 — 런타임 초기화도, `unsafe`도 없다).
const CRC_TABLE: [u32; 256] = make_crc_table();

const fn make_crc_table() -> [u32; 256] {
    let mut table = [0_u32; 256];
    let mut index = 0;
    while index < 256 {
        let mut value = index as u32;
        let mut bit = 0;
        while bit < 8 {
            value = if value & 1 == 1 {
                0xEDB8_8320 ^ (value >> 1)
            } else {
                value >> 1
            };
            bit += 1;
        }
        table[index] = value;
        index += 1;
    }
    table
}

#[cfg(test)]
mod tests {
    use super::{PNG_SIGNATURE, PngError, encode_rgba8};
    use wcr_wz::inflate::decompress_zlib;

    /// PNG를 (타입, 데이터) 청크 목록으로 나눈다. CRC도 함께 검증한다.
    fn chunks(bytes: &[u8]) -> Vec<(String, Vec<u8>)> {
        assert_eq!(&bytes[..8], &PNG_SIGNATURE, "PNG 시그니처");
        let mut offset = 8;
        let mut out = Vec::new();
        while offset < bytes.len() {
            let length =
                u32::from_be_bytes(bytes[offset..offset + 4].try_into().expect("길이")) as usize;
            let kind = String::from_utf8(bytes[offset + 4..offset + 8].to_vec()).expect("타입");
            let data = bytes[offset + 8..offset + 8 + length].to_vec();
            let expected_crc = u32::from_be_bytes(
                bytes[offset + 8 + length..offset + 12 + length]
                    .try_into()
                    .expect("crc"),
            );
            let mut crc = super::Crc32::new();
            crc.update(&bytes[offset + 4..offset + 8 + length]);
            assert_eq!(crc.finish(), expected_crc, "{kind} 청크 CRC");
            out.push((kind, data));
            offset += 12 + length;
        }
        out
    }

    /// IDAT를 풀어 (필터 바이트가 붙은) 스캔라인을 돌려준다.
    fn inflate_idat(bytes: &[u8]) -> Vec<u8> {
        let mut idat = Vec::new();
        for (kind, data) in chunks(bytes) {
            if kind == "IDAT" {
                idat.extend_from_slice(&data);
            }
        }
        decompress_zlib(&idat).expect("IDAT zlib 해제")
    }

    #[test]
    fn encodes_1x1_pixel_as_valid_png() {
        let png = encode_rgba8(1, 1, &[255, 0, 0, 255]).expect("인코드");
        let chunks = chunks(&png);

        let kinds: Vec<&str> = chunks.iter().map(|(kind, _)| kind.as_str()).collect();
        assert_eq!(kinds, vec!["IHDR", "IDAT", "IEND"]);

        let ihdr = &chunks[0].1;
        assert_eq!(u32::from_be_bytes(ihdr[0..4].try_into().expect("폭")), 1);
        assert_eq!(u32::from_be_bytes(ihdr[4..8].try_into().expect("높이")), 1);
        assert_eq!(ihdr[8], 8, "bit depth");
        assert_eq!(ihdr[9], 6, "RGBA");

        assert_eq!(inflate_idat(&png), vec![0, 255, 0, 0, 255]);
    }

    #[test]
    fn encodes_multiple_rows_with_filter_bytes() {
        let pixels: Vec<u8> = (0..8_u8).collect();
        let png = encode_rgba8(2, 1, &pixels).expect("인코드");
        assert_eq!(
            inflate_idat(&png),
            vec![0, 0, 1, 2, 3, 4, 5, 6, 7],
            "필터 0 + 두 픽셀"
        );

        let pixels: Vec<u8> = (0..16_u8).collect();
        let png = encode_rgba8(2, 2, &pixels).expect("인코드");
        let raw = inflate_idat(&png);
        assert_eq!(raw.len(), 2 * (1 + 8));
        assert_eq!(raw[0], 0);
        assert_eq!(raw[9], 0);
    }

    #[test]
    fn large_images_use_several_stored_blocks() {
        // 200×200 RGBA = 160,000바이트 → 스캔라인 160,200바이트 → 저장 블록 3개.
        let pixels = vec![0x40_u8; 200 * 200 * 4];
        let png = encode_rgba8(200, 200, &pixels).expect("인코드");
        let raw = inflate_idat(&png);
        assert_eq!(raw.len(), 200 * (1 + 800));
        assert!(raw.iter().all(|byte| *byte == 0x40 || *byte == 0));
    }

    #[test]
    fn rejects_wrong_pixel_length() {
        assert_eq!(
            encode_rgba8(2, 2, &[0; 15]).expect_err("길이 불일치"),
            PngError::PixelLength {
                expected: 16,
                actual: 15
            }
        );
    }

    #[test]
    fn rejects_zero_size_and_absurd_size() {
        assert_eq!(
            encode_rgba8(0, 4, &[]).expect_err("폭 0"),
            PngError::EmptySize {
                width: 0,
                height: 4
            }
        );
        // 64비트에서는 크기 계산이 넘치지 않고 "버퍼 길이 불일치"로, 32비트에서는 넘침으로 끝난다.
        // 어느 쪽이든 **할당 전에** 거부한다.
        let error = encode_rgba8(u32::MAX, 1, &[]).expect_err("거대 크기");
        assert!(
            matches!(
                error,
                PngError::TooLarge { .. } | PngError::PixelLength { .. }
            ),
            "{error:?}"
        );
    }

    #[test]
    fn golden_bytes_match_committed_png() {
        // `golden/export/rgba8_4x4.png`는 이 입력의 인코더 출력 그대로다.
        let mut pixels = Vec::with_capacity(4 * 4 * 4);
        for y in 0..4_u8 {
            for x in 0..4_u8 {
                pixels.extend_from_slice(&[x * 64, y * 64, 0x80, 0xFF]);
            }
        }
        let png = encode_rgba8(4, 4, &pixels).expect("인코드");
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../golden/export/rgba8_4x4.png");
        let golden = std::fs::read(&path).expect("골든 PNG 읽기");
        assert_eq!(png, golden, "{}", path.display());
    }

    #[test]
    fn rejects_dimensions_above_png_i32_max() {
        let too_wide = (i32::MAX as u32) + 1;
        assert_eq!(
            encode_rgba8(too_wide, 1, &[]).expect_err("폭 초과"),
            PngError::TooLarge {
                width: too_wide,
                height: 1
            }
        );
        assert_eq!(
            encode_rgba8(1, too_wide, &[]).expect_err("높이 초과"),
            PngError::TooLarge {
                width: 1,
                height: too_wide
            }
        );
    }

    #[test]
    fn splits_large_payload_into_multiple_idat_chunks() {
        // 600×600 RGBA = 1,440,000B (> 1 MiB) -> 2개 이상의 IDAT 청크로 분할된다.
        let pixels = vec![0x2A_u8; 600 * 600 * 4];
        let png = encode_rgba8(600, 600, &pixels).expect("인코드");
        let parsed = chunks(&png);
        let idat_chunks: Vec<&[u8]> = parsed
            .iter()
            .filter(|(kind, _)| kind == "IDAT")
            .map(|(_, data)| data.as_slice())
            .collect();
        assert!(
            idat_chunks.len() >= 2,
            "IDAT가 분할되지 않았다: {}",
            idat_chunks.len()
        );
        for chunk in &idat_chunks {
            assert!(chunk.len() <= super::IDAT_CHUNK_MAX);
        }
        let raw = inflate_idat(&png);
        assert_eq!(raw.len(), 600 * (1 + 600 * 4));
    }
}
