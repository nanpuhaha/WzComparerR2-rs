//! APNG 인코더 (EXP-03) — 원본 `BuildInApngEncoder`(libapng DLL) 대체.
//!
//! # 형식
//!
//! ```text
//! PNG 시그니처
//! IHDR  RGBA8
//! acTL  프레임 수, 반복 횟수(0 = 무한)
//! fcTL  프레임 0 (지연·처분 0·혼합 0)
//! IDAT  프레임 0 픽셀
//! fcTL  프레임 1, fdAT …  (프레임마다)
//! IEND
//! ```
//!
//! * 모든 프레임은 **전체 프레임**(구역 최적화 없음)으로 쓴다 — 원본 `OptimizeEnabled=false`와 같다.
//! * 알파는 그대로 보존한다(원본 `AlphaSupportMode.FullAlpha`).
//! * 지연은 `delay_num / delay_den`초. 65,535ms 이하는 `ms/1000`, 그보다 길면 `ms/10 / 100`으로
//!   줄여 u16 안에 넣는다(상한 655,350ms — GIF와 같다).
//! * 픽셀 압축은 PNG 인코더와 같은 zlib 저장 블록이다(EXP-02).

use wcr_wz::inflate::adler32;

use super::frame::{AnimationError, AnimationFrame};
use super::png::{PNG_SIGNATURE, zlib_stored};

/// APNG 지연 상한(ms).
pub const MAX_DELAY_MS: u32 = 655_350;

/// 프레임들을 APNG 한 파일로 인코드한다(무한 반복).
///
/// # Errors
///
/// 프레임이 없거나, 크기가 0이거나, 크기·픽셀 길이가 서로 다르거나, 지연이 상한을 넘으면
/// [`AnimationError`]를 돌려준다.
pub fn encode_apng(frames: &[AnimationFrame]) -> Result<Vec<u8>, AnimationError> {
    encode_apng_with_loops(frames, 0)
}

/// 반복 횟수를 정해 APNG를 인코드한다(0 = 무한).
///
/// # Errors
///
/// [`encode_apng`]와 같다.
pub fn encode_apng_with_loops(
    frames: &[AnimationFrame],
    loops: u32,
) -> Result<Vec<u8>, AnimationError> {
    let (width, height) = super::frame::validate(frames)?;
    if u32::try_from(frames.len()).is_err() {
        return Err(AnimationError::TooManyFrames);
    }

    let mut out = Vec::new();
    out.extend_from_slice(&PNG_SIGNATURE);

    let mut ihdr = [0_u8; 13];
    ihdr[0..4].copy_from_slice(&width.to_be_bytes());
    ihdr[4..8].copy_from_slice(&height.to_be_bytes());
    ihdr[8] = 8;
    ihdr[9] = 6;
    push(&mut out, b"IHDR", &ihdr, width, height)?;

    let mut actl = Vec::with_capacity(8);
    actl.extend_from_slice(&(frames.len() as u32).to_be_bytes());
    actl.extend_from_slice(&loops.to_be_bytes());
    push(&mut out, b"acTL", &actl, width, height)?;

    let mut sequence = 0_u32;
    for (index, frame) in frames.iter().enumerate() {
        let (num, den) = apng_delay(frame.delay_ms, index)?;
        let mut fctl = Vec::with_capacity(26);
        fctl.extend_from_slice(&sequence.to_be_bytes());
        fctl.extend_from_slice(&width.to_be_bytes());
        fctl.extend_from_slice(&height.to_be_bytes());
        fctl.extend_from_slice(&0_u32.to_be_bytes());
        fctl.extend_from_slice(&0_u32.to_be_bytes());
        fctl.extend_from_slice(&num.to_be_bytes());
        fctl.extend_from_slice(&den.to_be_bytes());
        fctl.push(0); // dispose_op: NONE
        fctl.push(0); // blend_op: SOURCE
        push(&mut out, b"fcTL", &fctl, width, height)?;
        sequence = sequence.wrapping_add(1);

        let compressed = zlib_stored(&scanlines(width, height, &frame.rgba), width, height)
            .map_err(|_| AnimationError::TooLarge)?;
        if index == 0 {
            for chunk in compressed.chunks(1024 * 1024) {
                push(&mut out, b"IDAT", chunk, width, height)?;
            }
        } else {
            let mut fdat = Vec::with_capacity(compressed.len().min(1024 * 1024) + 4);
            let chunk_size = 1024 * 1024 - 4;
            for (part, chunk) in compressed.chunks(chunk_size).enumerate() {
                fdat.clear();
                fdat.extend_from_slice(&sequence.to_be_bytes());
                fdat.extend_from_slice(chunk);
                push(&mut out, b"fdAT", &fdat, width, height)?;
                sequence = sequence.wrapping_add(1);
                let _ = part;
            }
        }
    }

    push(&mut out, b"IEND", &[], width, height)?;
    Ok(out)
}

/// 지연(ms)을 APNG 1/초 단위 두 값으로 바꾼다.
fn apng_delay(delay_ms: u32, index: usize) -> Result<(u16, u16), AnimationError> {
    if delay_ms > MAX_DELAY_MS {
        return Err(AnimationError::DelayTooLarge { index, delay_ms });
    }
    if delay_ms <= u32::from(u16::MAX) {
        Ok((delay_ms as u16, 1000))
    } else {
        Ok((((delay_ms + 5) / 10).min(u32::from(u16::MAX)) as u16, 100))
    }
}

fn scanlines(width: u32, height: u32, rgba: &[u8]) -> Vec<u8> {
    let row_bytes = width as usize * 4;
    let mut raw = Vec::with_capacity((row_bytes + 1) * height as usize);
    for row in rgba.chunks_exact(row_bytes) {
        raw.push(0);
        raw.extend_from_slice(row);
    }
    raw
}

fn push(
    out: &mut Vec<u8>,
    kind: &[u8; 4],
    data: &[u8],
    width: u32,
    height: u32,
) -> Result<(), AnimationError> {
    let length = u32::try_from(data.len()).map_err(|_| AnimationError::TooLarge)?;
    out.extend_from_slice(&length.to_be_bytes());
    out.extend_from_slice(kind);
    out.extend_from_slice(data);
    let mut crc = super::png::Crc32::new();
    crc.update(kind);
    crc.update(data);
    out.extend_from_slice(&crc.finish().to_be_bytes());
    let _ = (width, height);
    Ok(())
}

/// APNG 한 장을 읽은 결과(테스트·검증용).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApngInfo {
    /// 폭.
    pub width: u32,
    /// 높이.
    pub height: u32,
    /// 반복 횟수.
    pub loops: u32,
    /// 프레임별 (픽셀 RGBA, 지연 ms).
    pub frames: Vec<(Vec<u8>, u32)>,
}

/// APNG를 읽어 프레임·지연을 돌려준다(우리 인코더의 왕복 검증용).
///
/// # Errors
///
/// 시그니처·청크 구조·zlib 압축 해제가 깨졌으면 오류 문구를 돌려준다.
pub fn decode_apng(bytes: &[u8]) -> Result<ApngInfo, String> {
    if bytes.get(..8) != Some(PNG_SIGNATURE.as_slice()) {
        return Err("PNG 시그니처가 아니다".to_owned());
    }
    let mut position = 8_usize;
    let mut width = 0_u32;
    let mut height = 0_u32;
    let mut loops = 0_u32;
    let mut frame_count = 0_u32;
    let mut frames: Vec<(Vec<u8>, u32)> = Vec::new();
    let mut pending_delay = 0_u32;
    // 한 프레임의 zlib 스트림은 `IDAT`/`fdAT` **여러 청크**에 나뉘어 있을 수 있다(1MiB 경계).
    // 청크마다 따로 풀면 "스트림이 예상보다 일찍 끝난다"로 큰 프레임을 읽지 못한다.
    let mut pending: Option<(Vec<u8>, u32)> = None;
    while position + 12 <= bytes.len() {
        let length = u32::from_be_bytes(bytes[position..position + 4].try_into().unwrap_or([0; 4]));
        let kind = &bytes[position + 4..position + 8];
        let data_start = position + 8;
        let data_end = data_start
            .checked_add(length as usize)
            .ok_or("청크 길이가 넘친다")?;
        if data_end + 4 > bytes.len() {
            return Err("청크가 파일 끝을 넘는다".to_owned());
        }
        let data = &bytes[data_start..data_end];
        match kind {
            b"IHDR" => {
                width = u32::from_be_bytes(data[0..4].try_into().map_err(|_| "IHDR")?);
                height = u32::from_be_bytes(data[4..8].try_into().map_err(|_| "IHDR")?);
            }
            b"acTL" => {
                frame_count = u32::from_be_bytes(data[0..4].try_into().map_err(|_| "acTL")?);
                loops = u32::from_be_bytes(data[4..8].try_into().map_err(|_| "acTL")?);
            }
            b"fcTL" => {
                // 앞 프레임의 데이터는 여기서 끝난다.
                flush_frame(&mut frames, pending.take(), width, height)?;
                let num = u16::from_be_bytes(data[20..22].try_into().map_err(|_| "fcTL")?);
                let den = u16::from_be_bytes(data[22..24].try_into().map_err(|_| "fcTL")?);
                pending_delay = if den == 0 {
                    0
                } else {
                    u32::from(num) * 1000 / u32::from(den)
                };
            }
            b"IDAT" => {
                let entry = pending.get_or_insert_with(|| (Vec::new(), pending_delay));
                entry.0.extend_from_slice(data);
            }
            b"fdAT" => {
                let payload = data.get(4..).ok_or("fdAT 청크가 짧다")?;
                let entry = pending.get_or_insert_with(|| (Vec::new(), pending_delay));
                entry.0.extend_from_slice(payload);
            }
            b"IEND" => break,
            _ => {}
        }
        position = data_end + 4;
    }
    flush_frame(&mut frames, pending.take(), width, height)?;
    if frame_count as usize != frames.len() {
        return Err(format!(
            "acTL 프레임 수({frame_count})와 실제({})가 다르다",
            frames.len()
        ));
    }
    Ok(ApngInfo {
        width,
        height,
        loops,
        frames,
    })
}

/// 모아 둔 프레임 픽셀 청크(zlib)를 풀어 `frames`에 넣는다.
fn flush_frame(
    frames: &mut Vec<(Vec<u8>, u32)>,
    pending: Option<(Vec<u8>, u32)>,
    width: u32,
    height: u32,
) -> Result<(), String> {
    let Some((compressed, delay)) = pending else {
        return Ok(());
    };
    let raw = wcr_wz::inflate::decompress_zlib(&compressed).map_err(|e| e.to_string())?;
    frames.push((unfilter(&raw, width, height)?, delay));
    Ok(())
}

fn unfilter(raw: &[u8], width: u32, height: u32) -> Result<Vec<u8>, String> {
    let row = width as usize * 4;
    if raw.len() != (row + 1) * height as usize {
        return Err("스캔라인 길이가 다르다".to_owned());
    }
    let mut out = Vec::with_capacity(row * height as usize);
    for scanline in raw.chunks_exact(row + 1) {
        if scanline[0] != 0 {
            return Err("필터 0만 지원한다".to_owned());
        }
        out.extend_from_slice(&scanline[1..]);
    }
    Ok(out)
}

/// zlib 스트림의 adler32(검증용).
#[must_use]
pub fn adler_of(data: &[u8]) -> u32 {
    adler32(data)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gradient(width: u32, height: u32, shift: u8, delay_ms: u32) -> AnimationFrame {
        let mut rgba = Vec::with_capacity((width * height * 4) as usize);
        for y in 0..height {
            for x in 0..width {
                rgba.push((x as u8).wrapping_add(shift));
                rgba.push(y as u8);
                rgba.push(shift);
                rgba.push(255 - (x as u8));
            }
        }
        AnimationFrame::new(width, height, rgba, delay_ms)
    }

    #[test]
    fn round_trip_preserves_pixels_frames_and_delays() {
        let frames = vec![
            gradient(3, 2, 0, 100),
            gradient(3, 2, 40, 250),
            gradient(3, 2, 80, 16),
        ];
        let bytes = encode_apng(&frames).expect("apng");
        let info = decode_apng(&bytes).expect("decode");
        assert_eq!(info.width, 3);
        assert_eq!(info.height, 2);
        assert_eq!(info.loops, 0);
        assert_eq!(info.frames.len(), 3);
        for (index, (pixels, delay)) in info.frames.iter().enumerate() {
            assert_eq!(pixels, &frames[index].rgba, "frame {index}");
            assert_eq!(*delay, frames[index].delay_ms, "delay {index}");
        }
    }

    #[test]
    fn round_trip_survives_frames_split_across_many_chunks() {
        // 1000×1000 RGBA는 압축(저장 블록) 후 1MiB를 넘어 `IDAT`/`fdAT`이 여러 청크로 나뉜다.
        // 청크마다 따로 zlib을 풀면 여기서 실패한다(디코더는 프레임 전체를 모아서 풀어야 한다).
        let width = 1000;
        let height = 1000;
        let frames = vec![
            AnimationFrame::new(
                width,
                height,
                vec![7_u8; (width * height * 4) as usize],
                100,
            ),
            AnimationFrame::new(
                width,
                height,
                vec![9_u8; (width * height * 4) as usize],
                120,
            ),
        ];
        let bytes = encode_apng(&frames).expect("apng");
        // 실제로 여러 청크로 나뉘었는지 확인한다(안 나뉘면 이 테스트가 경계를 못 밟는다).
        let kinds = chunk_kinds(&bytes);
        assert!(
            kinds.iter().filter(|kind| *kind == "fdAT").count() >= 2,
            "fdAT이 하나뿐이다: {kinds:?}"
        );
        let info = decode_apng(&bytes).expect("decode");
        assert_eq!(info.frames.len(), 2);
        for (index, (pixels, delay)) in info.frames.iter().enumerate() {
            assert_eq!(pixels, &frames[index].rgba, "frame {index}");
            assert_eq!(*delay, frames[index].delay_ms, "delay {index}");
        }
    }

    #[test]
    fn chunk_order_matches_apng_specification() {
        let frames = vec![gradient(1, 1, 0, 10), gradient(1, 1, 9, 20)];
        let bytes = encode_apng(&frames).expect("apng");
        let kinds = chunk_kinds(&bytes);
        assert_eq!(
            kinds,
            vec!["IHDR", "acTL", "fcTL", "IDAT", "fcTL", "fdAT", "IEND"]
        );
    }

    fn chunk_kinds(bytes: &[u8]) -> Vec<String> {
        let mut kinds = Vec::new();
        let mut position = 8_usize;
        while position + 12 <= bytes.len() {
            let length =
                u32::from_be_bytes(bytes[position..position + 4].try_into().unwrap_or([0; 4]));
            let kind = std::str::from_utf8(&bytes[position + 4..position + 8])
                .unwrap_or("?")
                .to_owned();
            kinds.push(kind);
            position += 12 + length as usize;
        }
        kinds
    }

    #[test]
    fn long_delay_uses_hundredths_denominator() {
        let frames = vec![gradient(1, 1, 0, 100_000)];
        let bytes = encode_apng(&frames).expect("apng");
        let info = decode_apng(&bytes).expect("decode");
        assert_eq!(info.frames[0].1, 100_000);
    }

    #[test]
    fn rejects_oversized_delay() {
        let frames = vec![gradient(1, 1, 0, MAX_DELAY_MS + 10)];
        assert!(matches!(
            encode_apng(&frames),
            Err(AnimationError::DelayTooLarge { .. })
        ));
    }

    #[test]
    fn adler_helper_is_exposed() {
        assert_eq!(adler_of(b"abc"), 0x024d_0127);
    }
}
