//! MCV 동영상 헤더 판독(WZ-09).
//!
//! `Canvas#Video` 노드의 데이터는 `MCV0` 서명으로 시작하는 작은 컨테이너다. 이 모듈은 그
//! **헤더와 프레임 표**만 읽어, 프레임마다 VP8/VP9 비트스트림(과 선택적 알파 플레인)이 데이터
//! 블록 안 어디에 있는지, 언제 보여야 하는지를 돌려준다. 디코드(libvpx)는 하지 않는다.
//!
//! # 원본 대조
//!
//! `WzComparerR2.WzLib/Wz_Video.cs`의 `ReadVideoFileHeader()`와 `Mcv_Types.cs`를 그대로 옮겼다.
//! 기준은 seotbeo 포크다 — Kagamia 원본에 없는 **플래그 비트 8**(이름 없음) 처리가 있다:
//! 타임라인 표 뒤에 `count: i32`와 `i32` × `count`가 오고, 원본은 읽고 버린다(데이터 시작이
//! 그만큼 뒤로 밀린다).
//!
//! | 오프셋 | 크기 | 내용 |
//! |---|---|---|
//! | 0 | 4 | 서명 `MCV0` |
//! | 4 | 2 | (건너뜀) |
//! | 6 | 2 | 헤더 길이(`u16`) — 프레임 표가 여기서 시작한다 |
//! | 8 | 4 | FourCC `^ 0xA5A5A5A5` |
//! | 12 | 2 | 폭(`u16`) |
//! | 14 | 2 | 높이(`u16`) |
//! | 16 | 4 | 프레임 수(`i32`) |
//! | 20 | 1 | [`McvDataFlags`] |
//! | 21 | 3 | (건너뜀) |
//! | 24 | 8 | 지연 단위(나노초, `i64`) |
//! | 32 | 4 | 기본 지연(단위 수, `i32`) |
//!
//! 헤더 길이 위치부터 다음 표가 차례로 온다(플래그가 없으면 그 표는 없다).
//!
//! 1. 프레임마다 `(offset: i32, count: i32)` — 항상.
//! 2. 알파 맵 `(offset: i32, count: i32)` — `AlphaMap`.
//! 3. 지연 `i32` × 지연 단위 — `PerFrameDelay`(없으면 모든 프레임이 기본 지연).
//! 4. 시작 시각 `i64` × 지연 단위 — `PerFrameTimeline`(없으면 지연 누적).
//! 5. `count: i32` + `i32` × `count` — 비트 8(seotbeo, 의미 미상. 건너뛴다).
//!
//! 표가 끝난 위치가 데이터 시작이고, 프레임 오프셋은 거기에 더한다. 알파 오프셋은 원본처럼
//! `count > 0 && offset > -1`일 때만 더한다.
//!
//! # 원본과 다른 점(의도)
//!
//! * 오프셋은 img 안 절대 위치가 아니라 **MCV 블록 시작 기준**이다(원본은 `Offset`을 빼서
//!   같은 값을 만든다 — `dataStartPosition = s.Position - this.Offset`).
//! * 원본은 손상된 값에서 `long` 곱이 조용히 넘치거나 거대한 배열을 만든다. 여기서는 넘침·
//!   음수 프레임 수·남은 바이트보다 큰 표를 [`WzError::Format`]으로 돌려준다.
//! * 서명이 다르면 원본은 `Exception`을 던진다 — 여기서도 [`WzError::Format`]이다.

use std::ops::Range;

use crate::error::{Result, WzError};
use crate::image::WzImage;
use crate::node::WzVideo;

/// MCV 서명.
pub const MCV_SIGNATURE: [u8; 4] = *b"MCV0";

/// 고정 헤더 필드가 차지하는 바이트 수(기본 지연까지).
pub const MCV_FIXED_HEADER_LEN: usize = 36;

/// FourCC 필드를 감추는 XOR 마스크(원본 `br.ReadUInt32() ^ 0xa5a5a5a5`).
pub const MCV_FOURCC_MASK: u32 = 0xA5A5_A5A5;

/// 프레임 표 한 줄의 최소 크기(오프셋 + 길이).
const FRAME_ENTRY_LEN: usize = 8;

/// 플래그가 켠 표를 모두 더한 프레임 하나의 표 크기(바이트).
fn table_bytes_per_frame(flags: McvDataFlags) -> usize {
    let mut size = FRAME_ENTRY_LEN;
    if flags.contains(McvDataFlags::ALPHA_MAP) {
        size += 8;
    }
    if flags.contains(McvDataFlags::PER_FRAME_DELAY) {
        size += 4;
    }
    if flags.contains(McvDataFlags::PER_FRAME_TIMELINE) {
        size += 8;
    }
    size
}

/// MCV 데이터 플래그(원본 `McvDataFlags`, `[Flags]` 열거형).
///
/// 원본처럼 알 수 없는 비트도 그대로 들고 있다.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct McvDataFlags(pub u8);

impl McvDataFlags {
    /// 플래그 없음(`Default`).
    pub const DEFAULT: Self = Self(0);
    /// 프레임마다 알파 플레인 비트스트림이 있다.
    pub const ALPHA_MAP: Self = Self(1);
    /// 프레임마다 지연 값이 있다.
    pub const PER_FRAME_DELAY: Self = Self(2);
    /// 프레임마다 시작 시각이 있다.
    pub const PER_FRAME_TIMELINE: Self = Self(4);
    /// 이름 없는 비트 8(seotbeo `(int)dataFlag & 8`) — 타임라인 뒤에 건너뛸 `i32` 목록이 있다.
    pub const EXTRA_TABLE_8: Self = Self(8);

    /// `other`의 비트가 모두 켜져 있는가.
    #[must_use]
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }

    /// 원본 `Enum.ToString()`처럼 켜진 이름을 `, `로 잇는다(없으면 `Default`).
    ///
    /// 이름 없는 비트가 남으면 원본은 숫자만 찍지만, 여기서는 이름 뒤에 `0x..`로 덧붙인다.
    #[must_use]
    pub fn describe(self) -> String {
        let mut parts = Vec::new();
        for (flag, name) in [
            (Self::ALPHA_MAP, "AlphaMap"),
            (Self::PER_FRAME_DELAY, "PerFrameDelay"),
            (Self::PER_FRAME_TIMELINE, "PerFrameTimeline"),
            (Self::EXTRA_TABLE_8, "0x08"),
        ] {
            if self.contains(flag) {
                parts.push(name.to_owned());
            }
        }
        let unknown = self.0 & !0b1111;
        if unknown != 0 {
            parts.push(format!("0x{unknown:02x}"));
        }
        if parts.is_empty() {
            "Default".to_owned()
        } else {
            parts.join(", ")
        }
    }
}

/// 프레임 하나의 위치와 시각(원본 `McvFrameInfo`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct McvFrameInfo {
    /// 비트스트림 시작(MCV 블록 기준).
    pub data_offset: i64,
    /// 비트스트림 길이.
    pub data_count: i32,
    /// 알파 비트스트림 시작(MCV 블록 기준, 없으면 원본 기본값 `-1`).
    pub alpha_data_offset: i64,
    /// 알파 비트스트림 길이(없으면 0).
    pub alpha_data_count: i32,
    /// 지연(나노초).
    pub delay_ns: i64,
    /// 시작 시각(나노초).
    pub start_time_ns: i64,
}

impl Default for McvFrameInfo {
    /// 원본 생성자처럼 오프셋 두 개를 `-1`로 둔다.
    fn default() -> Self {
        Self {
            data_offset: -1,
            data_count: 0,
            alpha_data_offset: -1,
            alpha_data_count: 0,
            delay_ns: 0,
            start_time_ns: 0,
        }
    }
}

impl McvFrameInfo {
    /// 비트스트림의 바이트 범위(MCV 블록 기준).
    ///
    /// 음수 오프셋·길이면 `None`이다.
    #[must_use]
    pub fn data_range(&self) -> Option<Range<usize>> {
        byte_range(self.data_offset, self.data_count)
    }

    /// 알파 비트스트림의 바이트 범위. 원본처럼 `count > 0 && offset > -1`일 때만 있다.
    #[must_use]
    pub fn alpha_range(&self) -> Option<Range<usize>> {
        if self.alpha_data_count > 0 && self.alpha_data_offset > -1 {
            byte_range(self.alpha_data_offset, self.alpha_data_count)
        } else {
            None
        }
    }
}

fn byte_range(offset: i64, count: i32) -> Option<Range<usize>> {
    let start = usize::try_from(offset).ok()?;
    let len = usize::try_from(count).ok()?;
    let end = start.checked_add(len)?;
    Some(start..end)
}

/// MCV 헤더와 프레임 표(원본 `McvHeader`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct McvHeader {
    /// 서명(항상 `MCV0`).
    pub signature: [u8; 4],
    /// 헤더 길이 — 프레임 표가 시작하는 위치.
    pub header_length: u16,
    /// 마스크를 벗긴 FourCC(리틀 엔디언 정수).
    pub four_cc: u32,
    /// 폭.
    pub width: u16,
    /// 높이.
    pub height: u16,
    /// 데이터 플래그.
    pub data_flag: McvDataFlags,
    /// 지연 단위(나노초). 원본은 지역 변수로만 쓰지만 검증·표시를 위해 보존한다.
    pub frame_delay_unit: i64,
    /// 기본 지연(단위 수). `PerFrameDelay`가 없을 때 모든 프레임이 쓴다.
    pub default_delay: i32,
    /// 프레임 표가 끝난 위치(= 프레임 오프셋의 기준).
    pub data_start: usize,
    /// 프레임(원본 `Frames`, 길이 = 원본 `FrameCount`).
    pub frames: Vec<McvFrameInfo>,
}

impl McvHeader {
    /// MCV 블록(`Canvas#Video` 데이터 전체)에서 헤더를 읽는다.
    ///
    /// # Errors
    ///
    /// 서명 불일치, 잘린 헤더·표, 음수 프레임 수, 남은 바이트보다 큰 프레임 수,
    /// 지연·시각·오프셋 계산 넘침이면 [`WzError::Format`].
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        let mut cursor = Cursor { bytes, pos: 0 };
        let signature = cursor.array::<4>()?;
        if signature != MCV_SIGNATURE {
            return Err(WzError::Format(format!(
                "MCV 서명이 다르다({signature:02x?}, 기대 \"MCV0\")"
            )));
        }
        cursor.skip(2)?;
        let header_length = cursor.u16()?;
        let four_cc = cursor.u32()? ^ MCV_FOURCC_MASK;
        let width = cursor.u16()?;
        let height = cursor.u16()?;
        let frame_count = cursor.i32()?;
        let data_flag = McvDataFlags(cursor.u8()?);
        cursor.skip(3)?;
        let frame_delay_unit = cursor.i64()?;
        let default_delay = cursor.i32()?;

        if frame_count < 0 {
            return Err(WzError::Format(format!(
                "MCV 프레임 수가 음수다({frame_count})"
            )));
        }
        // 원본: s.Position = this.Offset + headerLen (고정 필드 안쪽이어도 그대로 따른다).
        // 블록 밖이면 원본은 프레임이 0개일 때 조용히 통과하지만, 여기서는 손상으로 본다.
        if usize::from(header_length) > bytes.len() {
            return Err(WzError::Format(format!(
                "MCV 헤더 길이({header_length})가 블록({}바이트)을 넘는다",
                bytes.len()
            )));
        }
        cursor.pos = usize::from(header_length);
        let frame_count = usize::try_from(frame_count)
            .map_err(|_| WzError::Format("MCV 프레임 수가 범위를 벗어났다".to_owned()))?;
        let remaining = bytes.len().saturating_sub(cursor.pos);
        // 플래그가 켠 표를 모두 합친 크기로 할당 전에 막는다(표가 잘린 거대한 프레임 수 방지).
        if frame_count > remaining / table_bytes_per_frame(data_flag) {
            return Err(WzError::Format(format!(
                "MCV 프레임 수({frame_count})의 표가 남은 {remaining}바이트에 들어가지 않는다"
            )));
        }

        let mut frames = vec![McvFrameInfo::default(); frame_count];
        for frame in &mut frames {
            frame.data_offset = i64::from(cursor.i32()?);
            frame.data_count = cursor.i32()?;
        }
        if data_flag.contains(McvDataFlags::ALPHA_MAP) {
            for frame in &mut frames {
                frame.alpha_data_offset = i64::from(cursor.i32()?);
                frame.alpha_data_count = cursor.i32()?;
            }
        }
        if data_flag.contains(McvDataFlags::PER_FRAME_DELAY) {
            for frame in &mut frames {
                frame.delay_ns = scale(i64::from(cursor.i32()?), frame_delay_unit, "지연")?;
            }
        } else {
            let delay = scale(i64::from(default_delay), frame_delay_unit, "기본 지연")?;
            for frame in &mut frames {
                frame.delay_ns = delay;
            }
        }
        if data_flag.contains(McvDataFlags::PER_FRAME_TIMELINE) {
            for frame in &mut frames {
                frame.start_time_ns = scale(cursor.i64()?, frame_delay_unit, "시작 시각")?;
            }
        } else {
            let mut time: i64 = 0;
            for frame in &mut frames {
                frame.start_time_ns = time;
                time = time
                    .checked_add(frame.delay_ns)
                    .ok_or_else(|| WzError::Format("MCV 누적 시각이 넘친다".to_owned()))?;
            }
        }

        // seotbeo: 비트 8이면 `count: i32` 뒤 `i32` × count를 읽고 버린다(음수면 원본 루프가
        // 돌지 않는다 — 0개로 본다).
        if data_flag.contains(McvDataFlags::EXTRA_TABLE_8) {
            let count = cursor.i32()?;
            let count = usize::try_from(count).unwrap_or(0);
            let bytes_needed = count
                .checked_mul(4)
                .ok_or_else(|| WzError::Format("MCV 비트 8 표 크기가 넘친다".to_owned()))?;
            cursor.advance(bytes_needed)?;
        }

        // 각 프레임의 끝 시각이 넘치면 재생 시간을 만들 수 없다 — 손상으로 본다.
        for frame in &frames {
            if frame.start_time_ns.checked_add(frame.delay_ns).is_none() {
                return Err(WzError::Format(
                    "MCV 프레임 끝 시각(시작 + 지연)이 넘친다".to_owned(),
                ));
            }
        }

        let data_start = cursor.pos;
        let base = i64::try_from(data_start)
            .map_err(|_| WzError::Format("MCV 데이터 시작이 범위를 벗어났다".to_owned()))?;
        for frame in &mut frames {
            frame.data_offset = frame
                .data_offset
                .checked_add(base)
                .ok_or_else(|| WzError::Format("MCV 프레임 오프셋이 넘친다".to_owned()))?;
            if frame.alpha_data_count > 0 && frame.alpha_data_offset > -1 {
                frame.alpha_data_offset = frame
                    .alpha_data_offset
                    .checked_add(base)
                    .ok_or_else(|| WzError::Format("MCV 알파 오프셋이 넘친다".to_owned()))?;
            }
        }

        Ok(Self {
            signature,
            header_length,
            four_cc,
            width,
            height,
            data_flag,
            frame_delay_unit,
            default_delay,
            data_start,
            frames,
        })
    }

    /// 프레임 수(원본 `FrameCount`).
    #[must_use]
    pub fn frame_count(&self) -> usize {
        self.frames.len()
    }

    /// FourCC를 글자로(`VP80`·`VP90` 등). 출력할 수 없는 바이트는 `.`이다.
    #[must_use]
    pub fn four_cc_text(&self) -> String {
        self.four_cc
            .to_le_bytes()
            .iter()
            .map(|&byte| {
                if byte.is_ascii_graphic() || byte == b' ' {
                    char::from(byte)
                } else {
                    '.'
                }
            })
            .collect()
    }

    /// 마지막 프레임이 끝나는 시각(나노초) — 시작 시각 + 지연의 최댓값. 프레임이 없으면 0.
    #[must_use]
    pub fn duration_ns(&self) -> i64 {
        self.frames
            .iter()
            .map(|frame| frame.start_time_ns.saturating_add(frame.delay_ns))
            .max()
            .unwrap_or(0)
            .max(0)
    }

    /// `index`번 프레임의 비트스트림을 `bytes`(MCV 블록)에서 꺼낸다.
    ///
    /// # Errors
    ///
    /// 프레임 번호가 없거나 범위가 블록을 벗어나면 [`WzError::Format`].
    pub fn frame_data<'a>(&self, bytes: &'a [u8], index: usize) -> Result<&'a [u8]> {
        let frame = self.frame(index)?;
        slice(bytes, self.payload(frame.data_range()), index, "프레임")
    }

    /// `index`번 프레임의 알파 비트스트림. 알파가 없는 프레임이면 `Ok(None)`.
    ///
    /// # Errors
    ///
    /// 프레임 번호가 없거나 범위가 블록을 벗어나면 [`WzError::Format`].
    pub fn alpha_data<'a>(&self, bytes: &'a [u8], index: usize) -> Result<Option<&'a [u8]>> {
        let frame = self.frame(index)?;
        match frame.alpha_range() {
            None => Ok(None),
            range @ Some(_) => slice(bytes, self.payload(range), index, "알파").map(Some),
        }
    }

    /// 데이터 영역(표 뒤)에서 시작하는 범위만 남긴다. 음수 상대 오프셋이 헤더·표를
    /// 가리키면 프레임 데이터로 내주지 않는다.
    fn payload(&self, range: Option<Range<usize>>) -> Option<Range<usize>> {
        range.filter(|range| range.start >= self.data_start)
    }

    fn frame(&self, index: usize) -> Result<&McvFrameInfo> {
        self.frames.get(index).ok_or_else(|| {
            WzError::Format(format!(
                "MCV 프레임 {index}이 없다(프레임 {}개)",
                self.frames.len()
            ))
        })
    }
}

fn slice<'a>(
    bytes: &'a [u8],
    range: Option<Range<usize>>,
    index: usize,
    what: &str,
) -> Result<&'a [u8]> {
    range
        .and_then(|range| bytes.get(range))
        .ok_or_else(|| WzError::Format(format!("MCV {what} {index}의 범위가 블록을 벗어났다")))
}

fn scale(value: i64, unit: i64, what: &str) -> Result<i64> {
    value
        .checked_mul(unit)
        .ok_or_else(|| WzError::Format(format!("MCV {what}({value} × {unit}ns)가 넘친다")))
}

/// 리틀 엔디언 바이트 커서(범위 검사 포함).
struct Cursor<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl Cursor<'_> {
    fn array<const N: usize>(&mut self) -> Result<[u8; N]> {
        let end = self
            .pos
            .checked_add(N)
            .ok_or_else(|| WzError::Format("MCV 위치가 넘친다".to_owned()))?;
        let chunk = self.bytes.get(self.pos..end).ok_or_else(|| {
            WzError::Format(format!(
                "MCV가 잘렸다({}바이트 위치에서 {N}바이트 필요, 전체 {})",
                self.pos,
                self.bytes.len()
            ))
        })?;
        let mut out = [0_u8; N];
        out.copy_from_slice(chunk);
        self.pos = end;
        Ok(out)
    }

    fn advance(&mut self, count: usize) -> Result<()> {
        let end = self
            .pos
            .checked_add(count)
            .filter(|end| *end <= self.bytes.len())
            .ok_or_else(|| {
                WzError::Format(format!(
                    "MCV가 잘렸다({}바이트 위치에서 {count}바이트 필요, 전체 {})",
                    self.pos,
                    self.bytes.len()
                ))
            })?;
        self.pos = end;
        Ok(())
    }

    fn skip(&mut self, count: usize) -> Result<()> {
        match count {
            2 => self.array::<2>().map(|_| ()),
            3 => self.array::<3>().map(|_| ()),
            _ => Err(WzError::Format(format!("MCV 건너뛰기 {count}바이트"))),
        }
    }

    fn u8(&mut self) -> Result<u8> {
        Ok(self.array::<1>()?[0])
    }

    fn u16(&mut self) -> Result<u16> {
        self.array().map(u16::from_le_bytes)
    }

    fn u32(&mut self) -> Result<u32> {
        self.array().map(u32::from_le_bytes)
    }

    fn i32(&mut self) -> Result<i32> {
        self.array().map(i32::from_le_bytes)
    }

    fn i64(&mut self) -> Result<i64> {
        self.array().map(i64::from_le_bytes)
    }
}

impl WzImage {
    /// `Canvas#Video` 노드의 MCV 헤더를 읽는다(원본 `Wz_Video.ReadVideoFileHeader`).
    ///
    /// # Errors
    ///
    /// 데이터 위치가 img 범위를 벗어나거나 [`McvHeader::parse`]가 실패하면 오류.
    pub fn video_header(&self, video: &WzVideo) -> Result<McvHeader> {
        // 블록 전체를 복사하지 않고 img 버퍼를 빌려 읽는다.
        McvHeader::parse(self.block(video.data_offset, video.data_length, &self.name)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture_video::{McvFrameSpec, McvSpec, build_mcv as build};

    fn basic(flags: u8) -> McvSpec<'static> {
        McvSpec {
            header_length: 36,
            four_cc: b"VP80",
            width: 320,
            height: 240,
            flags,
            delay_unit: 1_000_000,
            default_delay: 33,
            frames: vec![
                McvFrameSpec::new(b"frame-0", Some(b"a0"), 40, 0),
                McvFrameSpec::new(b"frame-1!", None, 50, 100),
                McvFrameSpec::new(b"f2", Some(b"alpha-2"), 60, 250),
            ],
            extra_table_8: Vec::new(),
        }
    }

    #[test]
    fn reads_fixed_header_fields() {
        let bytes = build(&basic(0));
        let header = McvHeader::parse(&bytes).unwrap();
        assert_eq!(&header.signature, b"MCV0");
        assert_eq!(header.header_length, 36);
        assert_eq!(header.four_cc_text(), "VP80");
        assert_eq!((header.width, header.height), (320, 240));
        assert_eq!(header.frame_count(), 3);
        assert_eq!(header.data_flag, McvDataFlags::DEFAULT);
        assert_eq!(header.data_flag.describe(), "Default");
    }

    #[test]
    fn default_delay_accumulates_start_times() {
        let bytes = build(&basic(0));
        let header = McvHeader::parse(&bytes).unwrap();
        let delays: Vec<_> = header.frames.iter().map(|f| f.delay_ns).collect();
        let starts: Vec<_> = header.frames.iter().map(|f| f.start_time_ns).collect();
        assert_eq!(delays, vec![33_000_000; 3]);
        assert_eq!(starts, vec![0, 33_000_000, 66_000_000]);
        assert_eq!(header.duration_ns(), 99_000_000);
        // 알파 표가 없으면 원본 기본값(-1, 0)이다.
        assert!(header.frames.iter().all(|f| f.alpha_data_offset == -1));
        assert!(header.frames.iter().all(|f| f.alpha_range().is_none()));
    }

    #[test]
    fn frame_offsets_are_rebased_to_data_start() {
        let bytes = build(&basic(0));
        let header = McvHeader::parse(&bytes).unwrap();
        assert_eq!(header.data_start, 36 + 3 * 8);
        assert_eq!(header.frame_data(&bytes, 0).unwrap(), b"frame-0");
        assert_eq!(header.frame_data(&bytes, 1).unwrap(), b"frame-1!");
        assert_eq!(header.frame_data(&bytes, 2).unwrap(), b"f2");
        assert_eq!(header.alpha_data(&bytes, 0).unwrap(), None);
    }

    #[test]
    fn alpha_map_is_read_and_rebased_only_when_present() {
        let bytes = build(&basic(1));
        let header = McvHeader::parse(&bytes).unwrap();
        assert_eq!(header.data_flag.describe(), "AlphaMap");
        assert_eq!(header.data_start, 36 + 3 * 8 * 2);
        assert_eq!(header.alpha_data(&bytes, 0).unwrap(), Some(&b"a0"[..]));
        assert_eq!(header.alpha_data(&bytes, 1).unwrap(), None);
        // 알파 없는 프레임은 원본처럼 -1을 그대로 둔다(데이터 시작을 더하지 않는다).
        assert_eq!(header.frames[1].alpha_data_offset, -1);
        assert_eq!(header.alpha_data(&bytes, 2).unwrap(), Some(&b"alpha-2"[..]));
        assert_eq!(header.frame_data(&bytes, 2).unwrap(), b"f2");
    }

    #[test]
    fn per_frame_delay_and_timeline() {
        let bytes = build(&basic(1 | 2 | 4));
        let header = McvHeader::parse(&bytes).unwrap();
        assert_eq!(
            header.data_flag.describe(),
            "AlphaMap, PerFrameDelay, PerFrameTimeline"
        );
        let delays: Vec<_> = header.frames.iter().map(|f| f.delay_ns).collect();
        let starts: Vec<_> = header.frames.iter().map(|f| f.start_time_ns).collect();
        assert_eq!(delays, vec![40_000_000, 50_000_000, 60_000_000]);
        assert_eq!(starts, vec![0, 100_000_000, 250_000_000]);
        assert_eq!(header.duration_ns(), 310_000_000);
        assert_eq!(header.data_start, 36 + 3 * (8 + 8 + 4 + 8));
        assert_eq!(header.frame_data(&bytes, 1).unwrap(), b"frame-1!");
    }

    #[test]
    fn per_frame_delay_without_timeline_accumulates() {
        let bytes = build(&basic(2));
        let header = McvHeader::parse(&bytes).unwrap();
        let starts: Vec<_> = header.frames.iter().map(|f| f.start_time_ns).collect();
        assert_eq!(starts, vec![0, 40_000_000, 90_000_000]);
    }

    #[test]
    fn longer_header_length_skips_padding() {
        let mut spec = basic(0);
        spec.header_length = 48;
        let bytes = build(&spec);
        let header = McvHeader::parse(&bytes).unwrap();
        assert_eq!(header.data_start, 48 + 24);
        assert_eq!(header.frame_data(&bytes, 0).unwrap(), b"frame-0");
    }

    #[test]
    fn unknown_flag_bits_are_kept() {
        let flags = McvDataFlags(0x82);
        assert!(flags.contains(McvDataFlags::PER_FRAME_DELAY));
        assert!(!flags.contains(McvDataFlags::ALPHA_MAP));
        assert_eq!(flags.describe(), "PerFrameDelay, 0x80");
        assert!(McvDataFlags(0x08).contains(McvDataFlags::EXTRA_TABLE_8));
    }

    #[test]
    fn rejects_bad_signature() {
        let mut bytes = build(&basic(0));
        bytes[3] = b'1';
        let err = McvHeader::parse(&bytes).unwrap_err();
        assert!(err.to_string().contains("서명"), "{err}");
    }

    #[test]
    fn rejects_truncated_header_and_tables() {
        let bytes = build(&basic(1 | 2 | 4));
        for len in [0, 3, 10, 35, 36, 50, 36 + 3 * 8 + 4] {
            assert!(McvHeader::parse(&bytes[..len]).is_err(), "len={len}");
        }
    }

    #[test]
    fn rejects_negative_or_oversized_frame_count() {
        let mut bytes = build(&basic(0));
        bytes[16..20].copy_from_slice(&(-1_i32).to_le_bytes());
        assert!(McvHeader::parse(&bytes).is_err());
        // 거대한 프레임 수는 할당 전에 막는다.
        bytes[16..20].copy_from_slice(&i32::MAX.to_le_bytes());
        let err = McvHeader::parse(&bytes).unwrap_err();
        assert!(err.to_string().contains("들어가지 않는다"), "{err}");
    }

    #[test]
    fn frame_count_check_counts_every_flagged_table() {
        // 기본 표(8바이트/프레임)에는 들어가지만 알파·지연·타임라인 표까지는 못 들어가는 수.
        let mut bytes = build(&basic(1 | 2 | 4));
        let remaining = bytes.len() - 36;
        let count = i32::try_from(remaining / 8).unwrap();
        bytes[16..20].copy_from_slice(&count.to_le_bytes());
        let err = McvHeader::parse(&bytes).unwrap_err();
        assert!(err.to_string().contains("들어가지 않는다"), "{err}");
    }

    #[test]
    fn header_length_past_block_is_rejected_even_without_frames() {
        let mut spec = basic(0);
        spec.frames.clear();
        let mut bytes = build(&spec);
        bytes[6..8].copy_from_slice(&1000_u16.to_le_bytes());
        let err = McvHeader::parse(&bytes).unwrap_err();
        assert!(err.to_string().contains("헤더 길이"), "{err}");
    }

    #[test]
    fn negative_relative_offset_never_returns_header_bytes() {
        let mut bytes = build(&basic(1));
        // 프레임 0 오프셋을 -10으로: 데이터 시작(84)을 더하면 74 — 알파 표 안쪽.
        bytes[36..40].copy_from_slice(&(-10_i32).to_le_bytes());
        // 알파 0 오프셋을 -4로: 원본 규칙(`offset > -1`)상 알파 없음으로 본다(재배치하지 않음).
        bytes[60..64].copy_from_slice(&(-4_i32).to_le_bytes());
        let header = McvHeader::parse(&bytes).unwrap();
        assert_eq!(header.frames[0].data_offset, 74);
        assert!(header.frame_data(&bytes, 0).is_err());
        assert_eq!(header.alpha_data(&bytes, 0).unwrap(), None);
        assert_eq!(header.frame_data(&bytes, 1).unwrap(), b"frame-1!");
    }

    #[test]
    fn flag_8_extra_table_is_skipped_before_data() {
        // seotbeo 포크: 비트 8이면 타임라인 뒤 `count` + i32 × count를 건너뛴다.
        let mut spec = basic(1 | 2 | 4 | 8);
        spec.extra_table_8 = vec![7, -1, 42];
        let bytes = build(&spec);
        let header = McvHeader::parse(&bytes).unwrap();
        assert_eq!(
            header.data_flag.describe(),
            "AlphaMap, PerFrameDelay, PerFrameTimeline, 0x08"
        );
        assert_eq!(header.data_start, 36 + 3 * 28 + 4 + 3 * 4);
        assert_eq!(header.frame_data(&bytes, 0).unwrap(), b"frame-0");
        assert_eq!(header.alpha_data(&bytes, 2).unwrap(), Some(&b"alpha-2"[..]));

        // 빈 표도 개수 4바이트는 있다.
        let mut spec = basic(8);
        spec.extra_table_8.clear();
        let bytes = build(&spec);
        let header = McvHeader::parse(&bytes).unwrap();
        assert_eq!(header.data_start, 36 + 3 * 8 + 4);
        assert_eq!(header.frame_data(&bytes, 2).unwrap(), b"f2");
    }

    #[test]
    fn flag_8_table_count_is_bounded() {
        let mut spec = basic(8);
        spec.extra_table_8 = vec![1];
        let mut bytes = build(&spec);
        // 개수 위치: 헤더 36 + 프레임 표 24.
        bytes[60..64].copy_from_slice(&i32::MAX.to_le_bytes());
        assert!(McvHeader::parse(&bytes).is_err());
        // 음수 개수는 원본처럼 0개(루프가 돌지 않는다).
        bytes[60..64].copy_from_slice(&(-3_i32).to_le_bytes());
        let header = McvHeader::parse(&bytes).unwrap();
        assert_eq!(header.data_start, 64);
    }

    #[test]
    fn frame_end_time_overflow_is_rejected() {
        let mut spec = basic(2 | 4);
        spec.delay_unit = 1;
        spec.frames[0].start = i64::MAX - 5;
        spec.frames[0].delay = 10;
        let err = McvHeader::parse(&build(&spec)).unwrap_err();
        assert!(err.to_string().contains("끝 시각"), "{err}");
    }

    #[test]
    fn rejects_delay_overflow() {
        let mut spec = basic(0);
        spec.delay_unit = i64::MAX;
        spec.default_delay = 2;
        let bytes = build(&spec);
        assert!(McvHeader::parse(&bytes).is_err());

        let mut spec = basic(4);
        spec.delay_unit = 2;
        spec.frames[0].start = i64::MAX;
        assert!(McvHeader::parse(&build(&spec)).is_err());

        // 누적 시각 넘침.
        let mut spec = basic(2);
        spec.delay_unit = i64::MAX / 2;
        spec.frames = vec![
            McvFrameSpec::new(b"a", None, 1, 0),
            McvFrameSpec::new(b"b", None, 1, 0),
            McvFrameSpec::new(b"c", None, 1, 0),
        ];
        assert!(McvHeader::parse(&build(&spec)).is_err());
    }

    #[test]
    fn out_of_range_frame_is_an_error_not_a_panic() {
        let bytes = build(&basic(1));
        let header = McvHeader::parse(&bytes).unwrap();
        assert!(header.frame_data(&bytes, 3).is_err());
        // 알파 2는 블록 맨 끝이다 — 한 바이트 잘리면 오류.
        assert!(header.alpha_data(&bytes[..bytes.len() - 1], 2).is_err());
        assert!(header.alpha_data(&bytes, 9).is_err());

        // 음수 데이터 길이.
        let mut corrupt = bytes.clone();
        corrupt[36 + 4..36 + 8].copy_from_slice(&(-5_i32).to_le_bytes());
        let header = McvHeader::parse(&corrupt).unwrap();
        assert!(header.frames[0].data_range().is_none());
        assert!(header.frame_data(&corrupt, 0).is_err());
    }

    #[test]
    fn short_header_length_follows_original_seek() {
        // 원본은 헤더 길이가 고정 필드보다 짧아도 그 위치로 돌아가 표를 읽는다.
        let mut bytes = build(&basic(0));
        bytes[6..8].copy_from_slice(&0_u16.to_le_bytes());
        let header = McvHeader::parse(&bytes).unwrap();
        assert_eq!(header.header_length, 0);
        assert_eq!(header.data_start, 24);
        assert_eq!(
            header.frames[0].data_offset,
            24 + i64::from(u32::from_le_bytes(*b"MCV0") as i32)
        );
    }

    #[test]
    fn empty_video_has_zero_duration() {
        let mut spec = basic(0);
        spec.frames.clear();
        let header = McvHeader::parse(&build(&spec)).unwrap();
        assert_eq!(header.frame_count(), 0);
        assert_eq!(header.duration_ns(), 0);
    }

    #[test]
    fn wz_image_reads_video_header_from_canvas_video_node() {
        use crate::crypto::KeyKind;
        use crate::fixture_img::{ImgBuilder, ImgValue};
        use crate::fixture_video::sample_mcv_bytes;
        use crate::image::{WzImage, checksum_of};
        use crate::node::WzValue;

        let mcv = sample_mcv_bytes();
        let mut builder = ImgBuilder::new(KeyKind::Kms);
        builder.property(&[("Int", ImgValue::Int(1)), ("clip", ImgValue::Video(&mcv))]);
        let bytes = builder.finish();
        let image = WzImage::parse(
            "Video.img",
            0,
            Some(checksum_of(&bytes)),
            bytes,
            KeyKind::Kms,
        )
        .unwrap();
        let node = image
            .root
            .children
            .iter()
            .find(|node| node.name == "clip")
            .unwrap();
        let WzValue::Video(video) = &node.value else {
            panic!("동영상 노드가 아니다: {:?}", node.value);
        };
        assert_eq!(video.unknown, 0x07);
        assert_eq!(image.video_bytes(video).unwrap(), mcv);
        let header = image.video_header(video).unwrap();
        assert_eq!(header.four_cc_text(), "VP90");
        assert_eq!((header.width, header.height), (64, 48));
        assert_eq!(header.frame_count(), 3);
        assert_eq!(header.duration_ns(), 300_000_000);
        assert_eq!(header.frame_data(&mcv, 0).unwrap(), b"key-frame-0");
        assert_eq!(header.alpha_data(&mcv, 2).unwrap(), Some(&b"alpha-2"[..]));
    }
}
