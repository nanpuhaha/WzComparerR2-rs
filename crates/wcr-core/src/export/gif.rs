//! GIF89a 인코더 (EXP-03) — 원본 `BuildInGifEncoder`(GDI+ 256색 GIF) 대체.
//!
//! # 원본과 같은 것
//!
//! * `GIF89a` 머리말, 화면 전체 크기, **전역 색상표 없음**(`0x70`), NETSCAPE2.0 무한 반복 확장.
//! * 프레임마다 그래픽 제어 확장(처분 방식 2=배경 복원, 1비트 투명)과 **로컬 색상표 256색**.
//! * 지연은 1/100초 단위(`ms / 10`, 최소 1), 2바이트 리틀엔디언.
//! * 알파는 1비트(원본 `AlphaSupportMode.OneBitAlpha`) — `alpha < 128`을 투명으로 본다.
//!
//! # 원본과 다른 점 (의도)
//!
//! * 양자화를 `ImageManipulation.OctreeQuantizer`(네이티브 DLL) 대신 **중앙값 분할**
//!   (`median cut`)로 직접 한다. 255색 이하면 원본 픽셀 색을 그대로 쓴다.
//! * 같은 입력에 같은 바이트가 나온다(색 사전·팔레트 정렬 고정).
//! * 투명 인덱스는 255로 고정한다(원본 GDI+는 팔레트 마지막 항목을 투명으로 썼다).

use std::collections::HashMap;

use super::frame::{AnimationError, AnimationFrame};

/// GIF 파일 시그니처(`GIF89a`).
pub const GIF_SIGNATURE: &[u8; 6] = b"GIF89a";
/// 투명 인덱스(팔레트 마지막).
pub const TRANSPARENT_INDEX: u8 = 255;
/// 한 프레임에서 쓸 수 있는 불투명 색 수(투명 1칸을 남긴다).
const MAX_COLORS: usize = 255;
/// GIF 지연 상한(1/100초 단위 65535 = 655,350ms).
pub const MAX_DELAY_MS: u32 = 655_350;

/// 프레임들을 GIF89a 한 파일로 인코드한다(무한 반복).
///
/// # Errors
///
/// 프레임이 없거나, 크기가 0이거나, 크기·픽셀 길이가 서로 다르거나, 지연이 상한을 넘으면
/// [`AnimationError`]를 돌려준다.
pub fn encode_gif(frames: &[AnimationFrame]) -> Result<Vec<u8>, AnimationError> {
    encode_gif_with_loops(frames, 0)
}

/// 반복 횟수를 정해 GIF를 인코드한다(0 = 무한).
///
/// # Errors
///
/// [`encode_gif`]와 같다.
pub fn encode_gif_with_loops(
    frames: &[AnimationFrame],
    loops: u16,
) -> Result<Vec<u8>, AnimationError> {
    let (width, height) = super::frame::validate(frames)?;
    let width_u16 = u16::try_from(width).map_err(|_| AnimationError::TooLarge)?;
    let height_u16 = u16::try_from(height).map_err(|_| AnimationError::TooLarge)?;

    let mut out = Vec::new();
    out.extend_from_slice(GIF_SIGNATURE);
    out.extend_from_slice(&width_u16.to_le_bytes());
    out.extend_from_slice(&height_u16.to_le_bytes());
    // 전역 색상표 없음, 색 해상도 7비트, 정렬 0, 크기 0 — 원본 `logicalScreen`.
    out.extend_from_slice(&[0x70, 0x00, 0x00]);
    // NETSCAPE2.0 무한 반복.
    out.extend_from_slice(&[
        0x21, 0xFF, 0x0B, b'N', b'E', b'T', b'S', b'C', b'A', b'P', b'E', b'2', b'.', b'0', 0x03,
        0x01,
    ]);
    out.extend_from_slice(&loops.to_le_bytes());
    out.push(0x00);

    for (index, frame) in frames.iter().enumerate() {
        let Quantized { palette, indices } = quantize(&frame.rgba);
        let delay_cs = gif_delay_cs(frame.delay_ms, index)?;
        // 그래픽 제어 확장: 처분 2(배경 복원) + 투명 사용.
        out.extend_from_slice(&[
            0x21,
            0xF9,
            0x04,
            0x09,
            (delay_cs & 0xFF) as u8,
            (delay_cs >> 8) as u8,
            TRANSPARENT_INDEX,
            0x00,
        ]);
        // 이미지 기술자: 전 화면, 로컬 색상표 256색.
        out.push(0x2C);
        out.extend_from_slice(&0_u16.to_le_bytes());
        out.extend_from_slice(&0_u16.to_le_bytes());
        out.extend_from_slice(&width_u16.to_le_bytes());
        out.extend_from_slice(&height_u16.to_le_bytes());
        out.push(0x87);
        out.extend_from_slice(&palette);
        out.push(8); // LZW 최소 코드 크기
        write_sub_blocks(&mut out, &lzw_encode(&indices));
    }

    out.push(0x3B); // 꼬리
    Ok(out)
}

/// 지연을 GIF 1/100초 단위로 바꾼다.
fn gif_delay_cs(delay_ms: u32, index: usize) -> Result<u16, AnimationError> {
    if delay_ms > MAX_DELAY_MS {
        return Err(AnimationError::DelayTooLarge { index, delay_ms });
    }
    let cs = (delay_ms + 5) / 10;
    Ok(cs.clamp(1, u16::MAX as u32) as u16)
}

/// 양자화 결과(팔레트 768바이트 + 인덱스).
struct Quantized {
    palette: Vec<u8>,
    indices: Vec<u8>,
}

fn quantize(rgba: &[u8]) -> Quantized {
    let mut histogram: HashMap<u32, u32> = HashMap::new();
    let mut has_transparent = false;
    for pixel in rgba.as_chunks::<4>().0 {
        if pixel[3] < 128 {
            has_transparent = true;
            continue;
        }
        let rgb = (u32::from(pixel[0]) << 16) | (u32::from(pixel[1]) << 8) | u32::from(pixel[2]);
        *histogram.entry(rgb).or_insert(0) += 1;
    }
    let _ = has_transparent; // 투명 인덱스는 항상 예약한다.

    let mut entries: Vec<(u32, u32)> = histogram.into_iter().collect();
    entries.sort_unstable_by_key(|(rgb, _)| *rgb);

    let colors: Vec<[u8; 3]> = if entries.len() <= MAX_COLORS {
        entries.iter().map(|(rgb, _)| rgb_to_array(*rgb)).collect()
    } else {
        median_cut(&entries, MAX_COLORS)
    };

    let mut lookup: HashMap<u32, u8> = HashMap::with_capacity(colors.len() * 2);
    let mut palette = vec![0_u8; 256 * 3];
    for (index, color) in colors.iter().enumerate() {
        palette[index * 3] = color[0];
        palette[index * 3 + 1] = color[1];
        palette[index * 3 + 2] = color[2];
        lookup.entry(rgb_u32(*color)).or_insert(index as u8);
    }

    let mut indices = Vec::with_capacity(rgba.len() / 4);
    for pixel in rgba.as_chunks::<4>().0 {
        if pixel[3] < 128 {
            indices.push(TRANSPARENT_INDEX);
            continue;
        }
        let rgb = (u32::from(pixel[0]) << 16) | (u32::from(pixel[1]) << 8) | u32::from(pixel[2]);
        let index = match lookup.get(&rgb) {
            Some(index) => *index,
            None => {
                let nearest = nearest_index(&colors, pixel[0], pixel[1], pixel[2]);
                lookup.insert(rgb, nearest);
                nearest
            }
        };
        indices.push(index);
    }
    Quantized { palette, indices }
}

fn rgb_to_array(rgb: u32) -> [u8; 3] {
    [
        ((rgb >> 16) & 0xFF) as u8,
        ((rgb >> 8) & 0xFF) as u8,
        (rgb & 0xFF) as u8,
    ]
}

fn rgb_u32(color: [u8; 3]) -> u32 {
    (u32::from(color[0]) << 16) | (u32::from(color[1]) << 8) | u32::from(color[2])
}

fn nearest_index(colors: &[[u8; 3]], r: u8, g: u8, b: u8) -> u8 {
    let mut best = 0_usize;
    let mut best_distance = u32::MAX;
    for (index, color) in colors.iter().enumerate() {
        let dr = i32::from(color[0]) - i32::from(r);
        let dg = i32::from(color[1]) - i32::from(g);
        let db = i32::from(color[2]) - i32::from(b);
        let distance = (dr * dr + dg * dg + db * db) as u32;
        if distance < best_distance {
            best_distance = distance;
            best = index;
            if distance == 0 {
                break;
            }
        }
    }
    best as u8
}

/// 중앙값 분할 양자화 — 결정적이다(정렬 키가 같으면 색 값 순).
fn median_cut(entries: &[(u32, u32)], max_colors: usize) -> Vec<[u8; 3]> {
    if entries.is_empty() {
        return Vec::new();
    }
    let mut buckets: Vec<Vec<(u32, u32)>> = vec![entries.to_vec()];
    while buckets.len() < max_colors {
        let mut best: Option<(usize, u64)> = None;
        for (index, bucket) in buckets.iter().enumerate() {
            if bucket.len() < 2 {
                continue;
            }
            let range = channel_range(bucket);
            let span = u64::from(range.0) + u64::from(range.1) + u64::from(range.2);
            if best.is_none_or(|(_, current)| span > current) {
                best = Some((index, span));
            }
        }
        let Some((index, _)) = best else {
            break;
        };
        let bucket = buckets.remove(index);
        let range = channel_range(&bucket);
        let channel = if range.0 >= range.1 && range.0 >= range.2 {
            0
        } else if range.1 >= range.2 {
            1
        } else {
            2
        };
        let mut sorted = bucket;
        sorted.sort_unstable_by_key(|(rgb, _)| channel_value(*rgb, channel));
        let total: u64 = sorted.iter().map(|(_, count)| u64::from(*count)).sum();
        let mut running = 0_u64;
        let mut split = 1_usize;
        for (position, (_, count)) in sorted.iter().enumerate() {
            running += u64::from(*count);
            if running * 2 >= total {
                split = (position + 1).clamp(1, sorted.len() - 1);
                break;
            }
        }
        let right = sorted.split_off(split);
        buckets.push(sorted);
        buckets.push(right);
    }

    let mut colors: Vec<[u8; 3]> = buckets
        .iter()
        .map(|bucket| {
            let mut sum = [0_u64; 3];
            let mut count = 0_u64;
            for (rgb, weight) in bucket {
                let color = rgb_to_array(*rgb);
                for channel in 0..3 {
                    sum[channel] += u64::from(color[channel]) * u64::from(*weight);
                }
                count += u64::from(*weight);
            }
            if let Some(count) = std::num::NonZeroU64::new(count) {
                [
                    (sum[0] / count) as u8,
                    (sum[1] / count) as u8,
                    (sum[2] / count) as u8,
                ]
            } else {
                [0, 0, 0]
            }
        })
        .collect();
    colors.sort_unstable();
    colors.dedup();
    colors.truncate(MAX_COLORS);
    colors
}

fn channel_value(rgb: u32, channel: usize) -> u8 {
    ((rgb >> (16 - channel * 8)) & 0xFF) as u8
}

fn channel_range(bucket: &[(u32, u32)]) -> (u8, u8, u8) {
    let mut min = [255_u8; 3];
    let mut max = [0_u8; 3];
    for (rgb, _) in bucket {
        for channel in 0..3 {
            let value = channel_value(*rgb, channel);
            min[channel] = min[channel].min(value);
            max[channel] = max[channel].max(value);
        }
    }
    (max[0] - min[0], max[1] - min[1], max[2] - min[2])
}

/// GIF LZW 압축(최소 코드 크기 8).
#[must_use]
pub fn lzw_encode(indices: &[u8]) -> Vec<u8> {
    const CLEAR: u16 = 256;
    const END: u16 = 257;
    let mut writer = BitWriter::default();
    let mut code_size = 9_u8;
    writer.write(u32::from(CLEAR), code_size);
    if indices.is_empty() {
        writer.write(u32::from(END), code_size);
        return writer.finish();
    }

    let mut dict: HashMap<(u16, u8), u16> = HashMap::new();
    let mut next_code = 258_u16;
    let mut prefix = u16::from(indices[0]);
    for &byte in &indices[1..] {
        let key = (prefix, byte);
        if let Some(&code) = dict.get(&key) {
            prefix = code;
            continue;
        }
        writer.write(u32::from(prefix), code_size);
        if next_code < 4096 {
            dict.insert(key, next_code);
            next_code += 1;
            // 해제기는 한 코드 뒤에 사전을 만들므로, 방출하는 코드가 새 폭을 필요로 할 때
            // (다음 코드 값이 2^bits + 1이 될 때) 폭을 키운다.
            if next_code == (1_u16 << code_size) + 1 && code_size < 12 {
                code_size += 1;
            }
        } else {
            writer.write(u32::from(CLEAR), code_size);
            dict.clear();
            next_code = 258;
            code_size = 9;
        }
        prefix = u16::from(byte);
    }
    writer.write(u32::from(prefix), code_size);
    writer.write(u32::from(END), code_size);
    writer.finish()
}

/// LSB부터 채우는 비트 작성기.
#[derive(Debug, Default)]
struct BitWriter {
    bytes: Vec<u8>,
    accumulator: u32,
    bits: u32,
}

impl BitWriter {
    fn write(&mut self, code: u32, size: u8) {
        self.accumulator |= code << self.bits;
        self.bits += u32::from(size);
        while self.bits >= 8 {
            self.bytes.push((self.accumulator & 0xFF) as u8);
            self.accumulator >>= 8;
            self.bits -= 8;
        }
    }

    fn finish(mut self) -> Vec<u8> {
        if self.bits > 0 {
            self.bytes.push((self.accumulator & 0xFF) as u8);
        }
        self.bytes
    }
}

fn write_sub_blocks(out: &mut Vec<u8>, data: &[u8]) {
    for chunk in data.chunks(255) {
        out.push(chunk.len() as u8);
        out.extend_from_slice(chunk);
    }
    out.push(0x00);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn solid(width: u32, height: u32, rgba: [u8; 4], delay_ms: u32) -> AnimationFrame {
        let mut pixels = Vec::with_capacity((width * height * 4) as usize);
        for _ in 0..width * height {
            pixels.extend_from_slice(&rgba);
        }
        AnimationFrame::new(width, height, pixels, delay_ms)
    }

    #[test]
    fn header_and_trailer_are_gif89a() {
        let frames = [solid(2, 2, [255, 0, 0, 255], 100)];
        let bytes = encode_gif(&frames).expect("gif");
        assert_eq!(&bytes[..6], GIF_SIGNATURE);
        assert_eq!(bytes[6..10], [2, 0, 2, 0]);
        assert_eq!(bytes[10..13], [0x70, 0x00, 0x00]);
        assert_eq!(*bytes.last().expect("trailer"), 0x3B);
        // NETSCAPE2.0 확장과 반복 0.
        let netscape = b"NETSCAPE2.0";
        let position = bytes
            .windows(netscape.len())
            .position(|window| window == netscape)
            .expect("netscape");
        assert_eq!(
            bytes[position + 11..position + 16],
            [0x03, 0x01, 0x00, 0x00, 0x00]
        );
    }

    #[test]
    fn frame_count_delay_and_transparency_are_written() {
        let frames = [
            solid(2, 2, [255, 0, 0, 255], 100),
            solid(2, 2, [0, 0, 255, 255], 250),
        ];
        let bytes = encode_gif(&frames).expect("gif");
        // 그래픽 제어 확장 두 번: 21 F9 04 09 delay_lo delay_hi ff 00.
        let mut positions = Vec::new();
        for index in 0..bytes.len().saturating_sub(8) {
            if bytes[index..index + 4] == [0x21, 0xF9, 0x04, 0x09] {
                positions.push(index);
            }
        }
        assert_eq!(positions.len(), 2, "{positions:?}");
        assert_eq!(bytes[positions[0] + 4..positions[0] + 8], [10, 0, 255, 0]);
        assert_eq!(bytes[positions[1] + 4..positions[1] + 8], [25, 0, 255, 0]);
    }

    #[test]
    fn lzw_round_trip_through_a_decoder() {
        let indices: Vec<u8> = (0..64).map(|value| (value % 7) as u8).collect();
        let encoded = lzw_encode(&indices);
        assert_eq!(lzw_decode(&encoded, 8), indices);

        // 사전이 꽉 차서 clear가 들어가는 긴 입력.
        let long: Vec<u8> = (0..20_000).map(|value| (value % 251) as u8).collect();
        let encoded = lzw_encode(&long);
        assert_eq!(lzw_decode(&encoded, 8), long);
    }

    #[test]
    fn quantize_keeps_exact_colors_when_few_enough() {
        let mut rgba = Vec::new();
        for color in [[255, 0, 0, 255], [0, 255, 0, 255], [0, 0, 255, 0]] {
            rgba.extend_from_slice(&color);
        }
        let quantized = quantize(&rgba);
        let palette: Vec<[u8; 3]> = quantized.palette[..6]
            .as_chunks::<3>()
            .0
            .iter()
            .map(|chunk| [chunk[0], chunk[1], chunk[2]])
            .collect();
        assert!(palette.contains(&[255, 0, 0]));
        assert!(palette.contains(&[0, 255, 0]));
        assert_eq!(quantized.indices[2], TRANSPARENT_INDEX);
        // 팔레트는 색 값 오름차순이라 초록(0x00FF00)이 0번, 빨강(0xFF0000)이 1번이다.
        assert_eq!(quantized.indices[0], 1);
        assert_eq!(quantized.indices[1], 0);
    }

    #[test]
    fn median_cut_reduces_to_limit_and_is_deterministic() {
        let mut entries = Vec::new();
        for value in 0..1000_u32 {
            entries.push((value * 7919 % 0xFFFFFF, 1 + value % 3));
        }
        entries.sort_unstable_by_key(|(rgb, _)| *rgb);
        let first = median_cut(&entries, 32);
        let second = median_cut(&entries, 32);
        assert_eq!(first, second);
        assert!(first.len() <= 32);
        assert!(!first.is_empty());
    }

    #[test]
    fn rejects_empty_and_mismatched_frames() {
        assert_eq!(encode_gif(&[]), Err(AnimationError::NoFrames));
        let a = solid(2, 2, [0, 0, 0, 255], 10);
        let b = solid(3, 2, [0, 0, 0, 255], 10);
        assert!(matches!(
            encode_gif(&[a, b]),
            Err(AnimationError::FrameSize { .. })
        ));
    }

    /// 테스트용 GIF LZW 해제기.
    fn lzw_decode(data: &[u8], min_code_size: u8) -> Vec<u8> {
        let clear = 1_u16 << min_code_size;
        let end = clear + 1;
        let mut table: Vec<Vec<u8>> = Vec::new();
        let reset = |table: &mut Vec<Vec<u8>>| {
            table.clear();
            for value in 0..clear {
                table.push(vec![value as u8]);
            }
            table.push(Vec::new()); // clear
            table.push(Vec::new()); // end
        };
        reset(&mut table);
        let mut code_size = u32::from(min_code_size) + 1;
        let mut bit = 0_usize;
        let mut out = Vec::new();
        let mut previous: Option<u16> = None;

        let read = |bit: &mut usize, size: u32| -> Option<u16> {
            let mut value = 0_u32;
            for shift in 0..size {
                let byte = data.get((*bit + shift as usize) / 8)?;
                let flag = (byte >> ((*bit + shift as usize) % 8)) & 1;
                value |= u32::from(flag) << shift;
            }
            *bit += size as usize;
            Some(value as u16)
        };

        while let Some(code) = read(&mut bit, code_size) {
            if code == clear {
                reset(&mut table);
                code_size = u32::from(min_code_size) + 1;
                previous = None;
                continue;
            }
            if code == end {
                break;
            }
            let entry = if (code as usize) < table.len() {
                table[code as usize].clone()
            } else if let Some(prev) = previous {
                let mut entry = table[prev as usize].clone();
                entry.push(table[prev as usize][0]);
                entry
            } else {
                break;
            };
            out.extend_from_slice(&entry);
            if let Some(prev) = previous {
                let mut new_entry = table[prev as usize].clone();
                new_entry.push(entry[0]);
                if table.len() < 4096 {
                    table.push(new_entry);
                    // 해제기는 한 코드 뒤에 사전을 만든다. 방출기가 새 폭을 쓰는 첫 코드를
                    // 읽기 직전(사전 길이가 2^bits가 된 뒤)에 폭을 키운다.
                    if table.len() == (1 << code_size) && code_size < 12 {
                        code_size += 1;
                    }
                }
            }
            previous = Some(code);
        }
        out
    }
}
