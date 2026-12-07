//! zlib/DEFLATE 해제(RFC 1951 · RFC 1950).
//!
//! `wcr-wz`는 **의존성이 없어야 한다**(`AGENTS.md` §1, `cargo xtask verify-arch`).
//! 그래서 `flate2`를 쓰지 않고 인플레이터를 직접 구현한다. WZ의 `Canvas` 픽셀 블록이
//! zlib 스트림이라 이 모듈이 필요하다(`Wz_Png.UnsafeOpenRead`).
//!
//! # 원본 대조
//!
//! * `Wz_Png.cs` `UnsafeOpenRead` — 캔버스 데이터의 첫 바이트를 건너뛴 뒤 2바이트가
//!   zlib 헤더인지 보고 `DeflateStream`을 건다. 헤더가 아니면 `ChunkedEncryptedInputStream`
//!   (청크 단위 XOR 복호)을 거쳐 같은 인플레이터로 들어간다.
//! * `.NET`의 `DeflateStream`은 zlib 트레일러(adler32)를 검사하지 않고, **입력이 끝나면
//!   지금까지 만든 바이트를 그대로 돌려준다**(예외를 던지지 않는다). 실제 WZ 캔버스에는
//!   마지막 블록/트레일러가 생략된 스트림이 흔하다(1x1 투명 캔버스가 그렇다). 그래서 해제는
//!   두 가지 모드를 둔다.
//!   - [`inflate`]/[`decompress_zlib`] — 끝까지 읽혀야 성공(스트림 자체 검증용).
//!   - [`inflate_partial`]/[`decompress_zlib_partial`] — 입력이 끝나면 거기서 멈추고
//!     `complete=false`를 돌려준다(캔버스 픽셀처럼 **필요한 크기**를 따로 검증하는 경로).
//!
//! # 방어
//!
//! 손상·악의적 입력이 메모리를 고갈시키지 않도록 출력 상한을 반드시 받는다.
//! 상한을 넘으면 조용히 자르지 않고 [`WzError::Format`]으로 실패한다.

use std::sync::OnceLock;

use crate::error::{Result, WzError};

/// 한 번에 만들 수 있는 출력의 기본 상한(256 MiB).
pub const DEFAULT_OUTPUT_LIMIT: usize = 256 * 1024 * 1024;

/// 내부 흐름 오류. `Truncated`는 "입력이 끝났다"는 뜻으로, 부분 해제 모드에서만 정상 종료로 본다.
#[derive(Debug)]
enum Failure {
    /// 입력이 예상보다 일찍 끝났다.
    Truncated,
    /// 규격을 벗어난 데이터.
    Format(String),
}

type Flow<T> = std::result::Result<T, Failure>;

impl Failure {
    fn format(message: impl Into<String>) -> Self {
        Self::Format(message.into())
    }

    fn into_error(self) -> WzError {
        match self {
            Self::Truncated => WzError::Format("DEFLATE 스트림이 예상보다 일찍 끝났다".to_owned()),
            Self::Format(message) => WzError::Format(message),
        }
    }
}

/// zlib 스트림 헤더인지 판별한다(원본 `Wz_Png.UnsafeOpenRead`의 조건).
#[must_use]
pub fn is_zlib_header(header: &[u8]) -> bool {
    if header.len() < 2 {
        return false;
    }
    let cmf = header[0];
    let flg = header[1];
    (cmf & 0x0F) == 8
        && (cmf >> 4) <= 7
        && (flg & 0x20) == 0
        && (u32::from(cmf) * 256 + u32::from(flg)) % 31 == 0
}

/// adler32(테스트·검증용).
#[must_use]
pub fn adler32(data: &[u8]) -> u32 {
    const MOD: u32 = 65_521;
    let mut a: u32 = 1;
    let mut b: u32 = 0;
    for byte in data {
        a = (a + u32::from(*byte)) % MOD;
        b = (b + a) % MOD;
    }
    (b << 16) | a
}

/// zlib 스트림(2바이트 헤더 + DEFLATE)을 끝까지 해제한다.
///
/// # Errors
///
/// 헤더가 zlib이 아니거나, 스트림이 잘렸거나, 상한을 넘으면 실패한다.
pub fn decompress_zlib(input: &[u8]) -> Result<Vec<u8>> {
    decompress_zlib_limited(input, DEFAULT_OUTPUT_LIMIT)
}

/// 상한을 지정해 zlib 스트림을 끝까지 해제한다.
///
/// # Errors
///
/// [`decompress_zlib`]와 같다.
pub fn decompress_zlib_limited(input: &[u8], limit: usize) -> Result<Vec<u8>> {
    let (output, complete) = decompress_zlib_partial(input, limit)?;
    if !complete {
        return Err(Failure::Truncated.into_error());
    }
    Ok(output)
}

/// zlib 스트림을 해제하되, 입력이 끝나면 거기서 멈춘다.
///
/// 반환값의 `bool`은 "마지막 블록까지 읽었다"는 뜻이다. 실제 WZ 캔버스는 이 값이 `false`여도
/// 필요한 픽셀 바이트를 이미 만들었을 수 있으므로, 호출자가 기대 크기로 검증한다.
///
/// # Errors
///
/// 헤더가 zlib이 아니거나, 블록·허프만 코드가 규격을 벗어나거나, 상한을 넘으면 실패한다.
pub fn decompress_zlib_partial(input: &[u8], limit: usize) -> Result<(Vec<u8>, bool)> {
    if !is_zlib_header(input) {
        return Err(WzError::Format(format!(
            "zlib 헤더가 아니다: {}",
            hex_prefix(input, 2)
        )));
    }
    let mut output = Vec::new();
    let complete = inflate_partial(&input[2..], &mut output, limit)?;
    Ok((output, complete))
}

/// DEFLATE 비트 스트림을 끝까지 해제해 `output`에 덧붙인다.
///
/// # Errors
///
/// 블록 헤더·허프만 코드·길이/거리 참조가 규격을 벗어나거나 입력이 잘리면 실패한다.
pub fn inflate(input: &[u8], output: &mut Vec<u8>, limit: usize) -> Result<()> {
    let complete = inflate_partial(input, output, limit)?;
    if !complete {
        return Err(Failure::Truncated.into_error());
    }
    Ok(())
}

/// DEFLATE 비트 스트림을 해제하되, 입력이 끝나면 거기서 멈춘다.
///
/// # Errors
///
/// [`inflate`]와 같다(단, 입력 고갈은 오류가 아니다).
pub fn inflate_partial(input: &[u8], output: &mut Vec<u8>, limit: usize) -> Result<bool> {
    match inflate_flow(input, output, limit) {
        Ok(complete) => Ok(complete),
        Err(Failure::Truncated) => {
            // 부분 해제: 지금까지 만든 바이트는 유효하다.
            Ok(false)
        }
        Err(other) => Err(other.into_error()),
    }
}

fn inflate_flow(input: &[u8], output: &mut Vec<u8>, limit: usize) -> Flow<bool> {
    let mut reader = BitReader::new(input);
    loop {
        let final_block = reader.bits(1)? == 1;
        let block_type = reader.bits(2)?;
        match block_type {
            0 => read_stored_block(&mut reader, output, limit)?,
            1 => {
                let (lit, dist) = fixed_tables()?;
                read_compressed_block(&mut reader, output, limit, lit, dist)?;
            }
            2 => {
                let (lit, dist) = read_dynamic_tables(&mut reader)?;
                read_compressed_block(&mut reader, output, limit, &lit, &dist)?;
            }
            other => {
                return Err(Failure::format(format!(
                    "DEFLATE 블록 타입이 잘못됐다: {other}"
                )));
            }
        }
        if final_block {
            return Ok(true);
        }
    }
}

fn hex_prefix(data: &[u8], count: usize) -> String {
    data.iter()
        .take(count)
        .map(|byte| format!("{byte:02x}"))
        .collect::<Vec<_>>()
        .join("")
}

/// LSB 우선 비트 리더.
#[derive(Debug)]
struct BitReader<'a> {
    data: &'a [u8],
    byte: usize,
    bit: u32,
}

impl<'a> BitReader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self {
            data,
            byte: 0,
            bit: 0,
        }
    }

    fn bits(&mut self, count: u32) -> Flow<u32> {
        if count == 0 {
            return Ok(0);
        }
        if count > 24 {
            return Err(Failure::format(format!(
                "DEFLATE 비트 요청이 너무 크다: {count}"
            )));
        }
        let mut value = 0_u32;
        for index in 0..count {
            let byte = *self.data.get(self.byte).ok_or(Failure::Truncated)?;
            let bit = (u32::from(byte) >> self.bit) & 1;
            value |= bit << index;
            self.bit += 1;
            if self.bit == 8 {
                self.bit = 0;
                self.byte += 1;
            }
        }
        Ok(value)
    }

    fn align_to_byte(&mut self) {
        if self.bit != 0 {
            self.bit = 0;
            self.byte += 1;
        }
    }

    fn read_bytes(&mut self, count: usize) -> Flow<&'a [u8]> {
        self.align_to_byte();
        let end = self
            .byte
            .checked_add(count)
            .ok_or_else(|| Failure::format("DEFLATE 길이가 넘친다"))?;
        let slice = self.data.get(self.byte..end).ok_or(Failure::Truncated)?;
        self.byte = end;
        Ok(slice)
    }
}

fn read_stored_block(reader: &mut BitReader<'_>, output: &mut Vec<u8>, limit: usize) -> Flow<()> {
    let header = reader.read_bytes(4)?;
    let len = u16::from_le_bytes([header[0], header[1]]);
    let nlen = u16::from_le_bytes([header[2], header[3]]);
    if len != !nlen {
        return Err(Failure::format(
            "DEFLATE 저장 블록의 LEN/NLEN이 맞지 않는다",
        ));
    }
    let data = reader.read_bytes(usize::from(len))?;
    push_output(output, data, limit)
}

fn push_output(output: &mut Vec<u8>, data: &[u8], limit: usize) -> Flow<()> {
    if output.len().saturating_add(data.len()) > limit {
        return Err(Failure::format(format!(
            "zlib 해제 결과가 상한({limit}바이트)을 넘는다"
        )));
    }
    output.extend_from_slice(data);
    Ok(())
}

/// 표준 허프만 코드(`puff.c`의 방식). 길이별 개수 + 기호 배열.
#[derive(Debug)]
struct Huffman {
    counts: [u16; 16],
    symbols: Vec<u16>,
}

impl Huffman {
    fn from_lengths(lengths: &[u8]) -> Flow<Self> {
        let mut counts = [0_u16; 16];
        for length in lengths {
            if *length > 15 {
                return Err(Failure::format(format!(
                    "허프만 코드 길이가 15를 넘는다: {length}"
                )));
            }
            counts[usize::from(*length)] += 1;
        }
        if counts[0] as usize == lengths.len() {
            // 모든 기호가 미사용: 빈 코드(사용하면 오류).
            return Ok(Self {
                counts,
                symbols: Vec::new(),
            });
        }

        // RFC 1951 §3.2.2: Kraft 부등식(Σ 2^-l <= 1) 초과(과할당 코드) 거부.
        let mut left: i32 = 1;
        for &count in &counts[1..] {
            left <<= 1;
            left -= i32::from(count);
            if left < 0 {
                return Err(Failure::format("허프만 코드 길이가 Kraft 부등식을 넘는다"));
            }
        }

        let mut offsets = [0_u16; 16];
        for index in 1..15 {
            offsets[index + 1] = offsets[index] + counts[index];
        }
        let active_count = usize::from(offsets[15] + counts[15]);
        let mut symbols = vec![0_u16; active_count];
        for (symbol, length) in lengths.iter().enumerate() {
            if *length == 0 {
                continue;
            }
            let slot = usize::from(offsets[usize::from(*length)]);
            let target = symbols
                .get_mut(slot)
                .ok_or_else(|| Failure::format("허프만 기호 표가 넘친다"))?;
            *target =
                u16::try_from(symbol).map_err(|_| Failure::format("허프만 기호가 u16을 넘는다"))?;
            offsets[usize::from(*length)] += 1;
        }
        Ok(Self { counts, symbols })
    }

    fn decode(&self, reader: &mut BitReader<'_>) -> Flow<u16> {
        let mut code: i32 = 0;
        let mut first: i32 = 0;
        let mut index: i32 = 0;
        for length in 1..=15_usize {
            let bit = i32::try_from(reader.bits(1)?)
                .map_err(|_| Failure::format("비트 값이 범위를 벗어났다"))?;
            code |= bit;
            let count = i32::from(self.counts[length]);
            if code - first < count {
                let slot = usize::try_from(index + (code - first))
                    .map_err(|_| Failure::format("허프만 슬롯이 음수다"))?;
                return self
                    .symbols
                    .get(slot)
                    .copied()
                    .ok_or_else(|| Failure::format("허프만 기호가 표 밖이다"));
            }
            index += count;
            first = (first + count) << 1;
            code <<= 1;
        }
        Err(Failure::format("허프만 코드를 해독하지 못했다"))
    }
}

fn fixed_tables() -> Flow<&'static (Huffman, Huffman)> {
    static CACHE: OnceLock<std::result::Result<(Huffman, Huffman), String>> = OnceLock::new();
    let cached = CACHE.get_or_init(|| {
        let mut lit_lengths = [0_u8; 288];
        for (symbol, length) in lit_lengths.iter_mut().enumerate() {
            *length = match symbol {
                0..=143 => 8,
                144..=255 => 9,
                256..=279 => 7,
                _ => 8,
            };
        }
        let dist_lengths = [5_u8; 32];
        let lit = Huffman::from_lengths(&lit_lengths).map_err(|err| format!("{err:?}"))?;
        let dist = Huffman::from_lengths(&dist_lengths).map_err(|err| format!("{err:?}"))?;
        Ok((lit, dist))
    });
    match cached {
        Ok(tables) => Ok(tables),
        Err(msg) => Err(Failure::format(msg.clone())),
    }
}

/// 코드 길이 부호 순서(RFC 1951 §3.2.7).
const CODE_LENGTH_ORDER: [usize; 19] = [
    16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15,
];

/// 길이 코드 257~285의 기본값·추가 비트.
const LENGTH_BASE: [u16; 29] = [
    3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131,
    163, 195, 227, 258,
];
const LENGTH_EXTRA: [u8; 29] = [
    0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0,
];
/// 거리 코드 0~29의 기본값·추가 비트.
const DIST_BASE: [u32; 30] = [
    1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537,
    2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577,
];
const DIST_EXTRA: [u8; 30] = [
    0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13,
    13,
];

fn read_dynamic_tables(reader: &mut BitReader<'_>) -> Flow<(Huffman, Huffman)> {
    let lit_count =
        usize::try_from(reader.bits(5)?).map_err(|_| Failure::format("HLIT 범위 오류"))? + 257;
    let dist_count =
        usize::try_from(reader.bits(5)?).map_err(|_| Failure::format("HDIST 범위 오류"))? + 1;
    let code_count =
        usize::try_from(reader.bits(4)?).map_err(|_| Failure::format("HCLEN 범위 오류"))? + 4;
    if lit_count > 286 || dist_count > 32 {
        return Err(Failure::format(format!(
            "동적 허프만 표 크기가 범위를 넘는다: lit={lit_count}, dist={dist_count}"
        )));
    }

    let mut code_lengths = [0_u8; 19];
    for slot in CODE_LENGTH_ORDER.iter().take(code_count) {
        code_lengths[*slot] =
            u8::try_from(reader.bits(3)?).map_err(|_| Failure::format("코드 길이 비트 오류"))?;
    }
    let code_table = Huffman::from_lengths(&code_lengths)?;

    let mut lengths = vec![0_u8; lit_count + dist_count];
    let mut index = 0;
    while index < lengths.len() {
        let symbol = code_table.decode(reader)?;
        match symbol {
            0..=15 => {
                lengths[index] =
                    u8::try_from(symbol).map_err(|_| Failure::format("코드 길이가 u8을 넘는다"))?;
                index += 1;
            }
            16 => {
                if index == 0 {
                    return Err(Failure::format(
                        "동적 허프만 코드 길이의 첫 항목에 반복 부호(16)가 나왔다",
                    ));
                }
                let previous = lengths[index - 1];
                let repeat = 3 + usize::try_from(reader.bits(2)?)
                    .map_err(|_| Failure::format("반복 길이 오류"))?;
                fill(&mut lengths, index, repeat, previous)?;
                index += repeat;
            }
            17 => {
                let repeat = 3 + usize::try_from(reader.bits(3)?)
                    .map_err(|_| Failure::format("반복 길이 오류"))?;
                fill(&mut lengths, index, repeat, 0)?;
                index += repeat;
            }
            18 => {
                let repeat = 11
                    + usize::try_from(reader.bits(7)?)
                        .map_err(|_| Failure::format("반복 길이 오류"))?;
                fill(&mut lengths, index, repeat, 0)?;
                index += repeat;
            }
            other => {
                return Err(Failure::format(format!(
                    "코드 길이 부호가 잘못됐다: {other}"
                )));
            }
        }
    }

    let (lit_lengths, dist_lengths) = lengths.split_at(lit_count);
    Ok((
        Huffman::from_lengths(lit_lengths)?,
        Huffman::from_lengths(dist_lengths)?,
    ))
}

fn fill(lengths: &mut [u8], start: usize, count: usize, value: u8) -> Flow<()> {
    let end = start
        .checked_add(count)
        .ok_or_else(|| Failure::format("코드 길이 반복이 넘친다"))?;
    let slice = lengths
        .get_mut(start..end)
        .ok_or_else(|| Failure::format("코드 길이 반복이 표를 넘는다"))?;
    slice.fill(value);
    Ok(())
}

fn read_compressed_block(
    reader: &mut BitReader<'_>,
    output: &mut Vec<u8>,
    limit: usize,
    lit: &Huffman,
    dist: &Huffman,
) -> Flow<()> {
    loop {
        let symbol = lit.decode(reader)?;
        match symbol {
            0..=255 => {
                if output.len() >= limit {
                    return Err(Failure::format(format!(
                        "zlib 해제 결과가 상한({limit}바이트)을 넘는다"
                    )));
                }
                output.push(
                    u8::try_from(symbol).map_err(|_| Failure::format("리터럴이 u8을 넘는다"))?,
                );
            }
            256 => return Ok(()),
            257..=285 => {
                let index = usize::from(symbol - 257);
                let base = *LENGTH_BASE
                    .get(index)
                    .ok_or_else(|| Failure::format(format!("길이 코드가 범위 밖이다: {symbol}")))?;
                let extra = *LENGTH_EXTRA.get(index).ok_or_else(|| {
                    Failure::format(format!("길이 추가 비트가 범위 밖이다: {symbol}"))
                })?;
                let length = usize::from(base)
                    + usize::try_from(reader.bits(u32::from(extra))?)
                        .map_err(|_| Failure::format("길이 값 오류"))?;

                let dist_symbol = dist.decode(reader)?;
                let dist_index = usize::from(dist_symbol);
                let dist_base = *DIST_BASE.get(dist_index).ok_or_else(|| {
                    Failure::format(format!("거리 코드가 범위 밖이다: {dist_symbol}"))
                })?;
                let dist_extra = *DIST_EXTRA.get(dist_index).ok_or_else(|| {
                    Failure::format(format!("거리 추가 비트가 범위 밖이다: {dist_symbol}"))
                })?;
                let distance = usize::try_from(dist_base)
                    .map_err(|_| Failure::format("거리 값 오류"))?
                    + usize::try_from(reader.bits(u32::from(dist_extra))?)
                        .map_err(|_| Failure::format("거리 값 오류"))?;

                if distance == 0 || distance > output.len() {
                    return Err(Failure::format(format!(
                        "DEFLATE 거리 참조가 출력 범위를 벗어났다: {distance} (출력 {}바이트)",
                        output.len()
                    )));
                }
                if output.len().saturating_add(length) > limit {
                    return Err(Failure::format(format!(
                        "zlib 해제 결과가 상한({limit}바이트)을 넘는다"
                    )));
                }
                let start = output.len() - distance;
                for offset in 0..length {
                    let source = start + offset;
                    // distance <= output.len() 이므로 항상 존재한다. 그럼에도 인덱스로 확인한다.
                    let byte = *output
                        .get(source)
                        .ok_or_else(|| Failure::format("DEFLATE 복사 원본이 범위 밖이다"))?;
                    output.push(byte);
                }
            }
            other => {
                return Err(Failure::format(format!(
                    "리터럴/길이 부호가 범위를 벗어났다: {other}"
                )));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{adler32, decompress_zlib, decompress_zlib_partial, inflate, is_zlib_header};

    /// Python `zlib.compress(b"WzComparerR2-rs inflate check", 9)` 결과.
    const SAMPLE: &[u8] = &[
        0x78, 0xda, 0x0b, 0xaf, 0x72, 0xce, 0xcf, 0x2d, 0x48, 0x2c, 0x4a, 0x2d, 0x0a, 0x32, 0xd2,
        0x2d, 0x2a, 0x56, 0xc8, 0xcc, 0x4b, 0xcb, 0x49, 0x2c, 0x49, 0x55, 0x48, 0xce, 0x48, 0x4d,
        0xce, 0x06, 0x00, 0xa2, 0x46, 0x0a, 0xc2,
    ];
    /// Python `zlib.compress(반복 문자열 + 0..40, 9)` 결과(동적 허프만).
    const DYNAMIC: &[u8] = &[
        0x78, 0xda, 0xf3, 0x4d, 0x2c, 0xc8, 0x49, 0x0d, 0x2e, 0xc9, 0x2f, 0xaa, 0x54, 0x08, 0x8f,
        0x52, 0xc8, 0xcc, 0x4d, 0x4c, 0x4f, 0x55, 0x28, 0x48, 0x2c, 0x2a, 0x4e, 0x2d, 0x52, 0x48,
        0xcf, 0xcf, 0x49, 0x49, 0xcd, 0x53, 0x48, 0xcb, 0xac, 0x28, 0x29, 0x2d, 0x4a, 0xd5, 0x53,
        0xf0, 0x1d, 0x55, 0x4a, 0xbc, 0x52, 0x06, 0x46, 0x26, 0x66, 0x16, 0x56, 0x36, 0x76, 0x0e,
        0x4e, 0x2e, 0x6e, 0x1e, 0x5e, 0x3e, 0x7e, 0x01, 0x41, 0x21, 0x61, 0x11, 0x51, 0x31, 0x71,
        0x09, 0x49, 0x29, 0x69, 0x19, 0x59, 0x39, 0x79, 0x05, 0x45, 0x25, 0x65, 0x15, 0x55, 0x35,
        0x75, 0x00, 0xde, 0x80, 0x81, 0x05,
    ];

    #[test]
    fn decodes_zlib_stream() {
        let out = decompress_zlib(SAMPLE).expect("inflate");
        assert_eq!(out, b"WzComparerR2-rs inflate check");
    }

    #[test]
    fn decodes_dynamic_huffman_stream() {
        let out = decompress_zlib(DYNAMIC).expect("inflate dynamic");
        let mut expected = Vec::new();
        for _ in 0..8 {
            expected.extend_from_slice(b"MapleStory WZ image parser golden fixture. ");
        }
        expected.extend(0..40_u8);
        assert_eq!(out, expected);
        assert_eq!(adler32(&out), 0xDE80_8105);
    }

    #[test]
    fn adler_matches_known_value() {
        assert_eq!(adler32(b"Wikipedia"), 0x11E6_0398);
        assert_eq!(adler32(b"hello"), 0x062C_0215);
    }

    #[test]
    fn header_detection_matches_zlib_rules() {
        assert!(is_zlib_header(SAMPLE));
        assert!(!is_zlib_header(&[0x00, 0x00]));
        assert!(!is_zlib_header(&[0x78]));
        // CM != 8
        assert!(!is_zlib_header(&[0x71, 0x9c]));
    }

    #[test]
    fn stored_block_roundtrip() {
        // Python: zlib.compressobj(level=0) 결과(저장 블록).
        let stored = [
            0x78, 0x01, 0x01, 0x05, 0x00, 0xfa, 0xff, b'h', b'e', b'l', b'l', b'o', 0x06, 0x2c,
            0x02, 0x15,
        ];
        let out = decompress_zlib(&stored).expect("stored");
        assert_eq!(out, b"hello");
    }

    #[test]
    fn rejects_truncated_stream_in_strict_mode() {
        let err = decompress_zlib(&SAMPLE[..12]).unwrap_err();
        assert!(format!("{err}").contains("일찍 끝났다"), "{err}");
    }

    /// 실제 WZ의 1x1 투명 캔버스처럼 마지막 블록 없이 끝나는 스트림.
    #[test]
    fn partial_mode_accepts_missing_final_block() {
        // 78 9c 62 60 00 00 — 고정 허프만 블록 하나(비최종) 뒤에 끝난다.
        let stream = [0x78_u8, 0x9c, 0x62, 0x60, 0x00, 0x00];
        let (out, complete) = decompress_zlib_partial(&stream, 16).expect("partial");
        assert_eq!(out, vec![0_u8, 0x00]);
        assert!(!complete);

        let err = decompress_zlib(&stream).unwrap_err();
        assert!(format!("{err}").contains("일찍 끝났다"));
    }

    #[test]
    fn rejects_non_zlib_input() {
        let err = decompress_zlib(b"not zlib at all").unwrap_err();
        assert!(format!("{err}").contains("zlib"));
    }

    #[test]
    fn rejects_output_over_limit() {
        let mut output = Vec::new();
        let err = inflate(&SAMPLE[2..], &mut output, 4).unwrap_err();
        assert!(format!("{err}").contains("상한"), "{err}");
    }

    #[test]
    fn rejects_invalid_block_type() {
        // BFINAL=1, BTYPE=11(예약) → 블록 타입 오류.
        let mut output = Vec::new();
        let err = inflate(&[0x07], &mut output, 16).unwrap_err();
        assert!(format!("{err}").contains("블록 타입"), "{err}");
    }

    fn push_bits(bits: &mut Vec<u8>, bit_pos: &mut u8, val: u32, count: u32) {
        for i in 0..count {
            let bit = ((val >> i) & 1) as u8;
            if *bit_pos == 0 {
                bits.push(0);
            }
            let last = bits.len() - 1;
            bits[last] |= bit << *bit_pos;
            *bit_pos = (*bit_pos + 1) % 8;
        }
    }

    #[test]
    fn rejects_oversubscribed_huffman_table_via_kraft_check() {
        // 길이 1짜리 코드 3개([1, 1, 1]) → Kraft 합 1.5 > 1.0 → 거부.
        let err = super::Huffman::from_lengths(&[1, 1, 1]).unwrap_err();
        assert!(format!("{err:?}").contains("Kraft"), "{err:?}");
    }

    #[test]
    fn dynamic_block_allows_hdist_32_and_rejects_code_16_at_index_zero() {
        // 1) HDIST=31 (dist_count=32, RFC 1951 최대값) 허용 확인:
        //    code_lengths: symbol 0 = 1bit (0), symbol 1 = 1bit (1) -> HCLEN=0은 안됨,
        //    ORDER = [16,17,18,0,8,7,9,...]: len=19개 다 쓰기 대신 index 0..4(16,17,18,0)만:
        //    symbol 18(반복 0, 7비트 11..138)과 symbol 1(1), symbol 0(0)? 더 간단히:
        //    코드 길이 표에 symbol 1(len 2), symbol 18(len 1, bit 0), symbol 0(len 2)
        //    -> HCLEN=14 (18개 슬롯: 16..=1): 16=0, 17=0, 18=1, 0=2, 나머지=0, 1=2
        //    Kraft: 2^-1 + 2^-2 + 2^-2 = 1.
        //    코드 할당(canonical): len1 -> sym 18 (code 0); len2 -> sym 0 (code 10b), sym 1 (code 11b).
        //    lit(257개): 앞 256개는 0 (sym 18로 138개 + sym 18로 118개), sym 256 = len 1 (sym 1)!
        //    dist(32개, HDIST=31): 모두 0 (sym 18로 32개).
        //    본문: sym 256 (bit 0) -> 빈 출력 정상 종료!
        let mut bytes = Vec::new();
        let mut bp = 0_u8;
        push_bits(&mut bytes, &mut bp, 1, 1); // BFINAL=1
        push_bits(&mut bytes, &mut bp, 2, 2); // BTYPE=2 (dynamic)
        push_bits(&mut bytes, &mut bp, 0, 5); // HLIT=0 -> 257
        push_bits(&mut bytes, &mut bp, 31, 5); // HDIST=31 -> 32!
        push_bits(&mut bytes, &mut bp, 14, 4); // HCLEN=14 -> 18 slots (16,17,18,0,8,7,9,6,10,5,11,4,12,3,13,2,14,1)
        for slot in 0..18 {
            let len = match slot {
                2 => 1,  // sym 18
                3 => 2,  // sym 0
                17 => 2, // sym 1
                _ => 0,
            };
            push_bits(&mut bytes, &mut bp, len, 3);
        }
        // canonical codes (MSB-first in bitstream, but Huffman::decode reads 1 bit at a time MSB first):
        // sym 18 -> 0 (1 bit: 0)
        // sym 0  -> 10 (2 bits: 1, then 0 -> LSB-first value 0b01)
        // sym 1  -> 11 (2 bits: 1, then 1 -> LSB-first value 0b11)
        // lit[0..138] = 0: sym 18 (0) + extra 7 bits (138-11 = 127)
        push_bits(&mut bytes, &mut bp, 0, 1);
        push_bits(&mut bytes, &mut bp, 127, 7);
        // lit[138..256] = 0 (118개): sym 18 (0) + extra 7 bits (118-11 = 107)
        push_bits(&mut bytes, &mut bp, 0, 1);
        push_bits(&mut bytes, &mut bp, 107, 7);
        // lit[256] = 1: sym 1 (bits: 1, 1)
        push_bits(&mut bytes, &mut bp, 0b11, 2);
        // dist[0..32] = 0: sym 18 (0) + extra 7 bits (32-11 = 21)
        push_bits(&mut bytes, &mut bp, 0, 1);
        push_bits(&mut bytes, &mut bp, 21, 7);
        // compressed block: EOB (sym 256, len 1, code 0)
        push_bits(&mut bytes, &mut bp, 0, 1);

        let mut output = Vec::new();
        inflate(&bytes, &mut output, 1024).expect("HDIST=31 should succeed");
        assert!(output.is_empty());

        // 2) index == 0 에서 code 16 (반복 부호) 거부 확인:
        //    sym 16 = code 0 (len 1), sym 18 = code 1 (len 1) -> HCLEN=0 (4 slots: 16,17,18,0).
        let mut bad = Vec::new();
        let mut bp2 = 0_u8;
        push_bits(&mut bad, &mut bp2, 1, 1); // BFINAL=1
        push_bits(&mut bad, &mut bp2, 2, 2); // BTYPE=2
        push_bits(&mut bad, &mut bp2, 0, 5); // HLIT=0
        push_bits(&mut bad, &mut bp2, 0, 5); // HDIST=0
        push_bits(&mut bad, &mut bp2, 0, 4); // HCLEN=0 (4 slots: 16,17,18,0)
        push_bits(&mut bad, &mut bp2, 1, 3); // slot 16 -> len 1 (code 0)
        push_bits(&mut bad, &mut bp2, 0, 3); // slot 17 -> 0
        push_bits(&mut bad, &mut bp2, 1, 3); // slot 18 -> len 1 (code 1)
        push_bits(&mut bad, &mut bp2, 0, 3); // slot 0  -> 0
        push_bits(&mut bad, &mut bp2, 0, 1); // index 0 에서 sym 16!
        push_bits(&mut bad, &mut bp2, 0, 2); // extra 2 bits
        let mut out2 = Vec::new();
        let err = inflate(&bad, &mut out2, 1024).unwrap_err();
        assert!(format!("{err}").contains("반복 부호(16)"), "{err}");
    }
}
