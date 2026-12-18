//! 합성 MCV 블록 빌더(테스트 전용, WZ-09).
//!
//! 원본 `Wz_Video.ReadVideoFileHeader`가 읽는 배치를 거꾸로 쓴다. 프레임 데이터는
//! 실제 VP8/VP9 비트스트림이 아니라 알아보기 쉬운 바이트다(헤더 판독만 검증한다).

use crate::video::MCV_FOURCC_MASK;

/// 프레임 하나.
#[derive(Debug, Clone, Copy)]
pub(crate) struct McvFrameSpec<'a> {
    /// 프레임 비트스트림.
    pub data: &'a [u8],
    /// 알파 비트스트림(없으면 표에 `(-1, 0)`).
    pub alpha: Option<&'a [u8]>,
    /// 지연(단위 수, `PerFrameDelay`일 때만 쓴다).
    pub delay: i32,
    /// 시작 시각(단위 수, `PerFrameTimeline`일 때만 쓴다).
    pub start: i64,
}

impl<'a> McvFrameSpec<'a> {
    pub(crate) const fn new(
        data: &'a [u8],
        alpha: Option<&'a [u8]>,
        delay: i32,
        start: i64,
    ) -> Self {
        Self {
            data,
            alpha,
            delay,
            start,
        }
    }
}

/// MCV 블록 전체.
#[derive(Debug, Clone)]
pub(crate) struct McvSpec<'a> {
    /// 헤더 길이(36 이상이면 0으로 채운다).
    pub header_length: u16,
    /// FourCC 글자(마스크 전).
    pub four_cc: &'a [u8; 4],
    /// 폭.
    pub width: u16,
    /// 높이.
    pub height: u16,
    /// `McvDataFlags` 비트.
    pub flags: u8,
    /// 지연 단위(나노초).
    pub delay_unit: i64,
    /// 기본 지연(단위 수).
    pub default_delay: i32,
    /// 프레임.
    pub frames: Vec<McvFrameSpec<'a>>,
    /// 비트 8(seotbeo)일 때 타임라인 뒤에 쓰는 `i32` 목록.
    pub extra_table_8: Vec<i32>,
}

/// `spec`을 MCV 바이트로 만든다. 데이터 영역은 프레임 데이터 전부, 그다음 알파 데이터 순이다.
pub(crate) fn build_mcv(spec: &McvSpec<'_>) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(b"MCV0");
    out.extend_from_slice(&[0, 0]);
    out.extend_from_slice(&spec.header_length.to_le_bytes());
    out.extend_from_slice(&(u32::from_le_bytes(*spec.four_cc) ^ MCV_FOURCC_MASK).to_le_bytes());
    out.extend_from_slice(&spec.width.to_le_bytes());
    out.extend_from_slice(&spec.height.to_le_bytes());
    out.extend_from_slice(&(spec.frames.len() as i32).to_le_bytes());
    out.push(spec.flags);
    out.extend_from_slice(&[0, 0, 0]);
    out.extend_from_slice(&spec.delay_unit.to_le_bytes());
    out.extend_from_slice(&spec.default_delay.to_le_bytes());
    out.resize(usize::from(spec.header_length).max(out.len()), 0);

    let mut data = Vec::new();
    let mut offsets = Vec::new();
    for frame in &spec.frames {
        offsets.push((data.len() as i32, frame.data.len() as i32));
        data.extend_from_slice(frame.data);
    }
    let mut alpha_offsets = Vec::new();
    for frame in &spec.frames {
        match frame.alpha {
            Some(alpha) => {
                alpha_offsets.push((data.len() as i32, alpha.len() as i32));
                data.extend_from_slice(alpha);
            }
            None => alpha_offsets.push((-1, 0)),
        }
    }
    for (offset, count) in &offsets {
        out.extend_from_slice(&offset.to_le_bytes());
        out.extend_from_slice(&count.to_le_bytes());
    }
    if spec.flags & 1 != 0 {
        for (offset, count) in &alpha_offsets {
            out.extend_from_slice(&offset.to_le_bytes());
            out.extend_from_slice(&count.to_le_bytes());
        }
    }
    if spec.flags & 2 != 0 {
        for frame in &spec.frames {
            out.extend_from_slice(&frame.delay.to_le_bytes());
        }
    }
    if spec.flags & 4 != 0 {
        for frame in &spec.frames {
            out.extend_from_slice(&frame.start.to_le_bytes());
        }
    }
    if spec.flags & 8 != 0 {
        out.extend_from_slice(&(spec.extra_table_8.len() as i32).to_le_bytes());
        for value in &spec.extra_table_8 {
            out.extend_from_slice(&value.to_le_bytes());
        }
    }
    out.extend_from_slice(&data);
    out
}

/// 골든·앱 테스트가 함께 쓰는 표본: VP90 64×48, 알파 + 프레임별 지연 3프레임(ms 단위).
pub(crate) fn sample_mcv_bytes() -> Vec<u8> {
    build_mcv(&McvSpec {
        header_length: 40,
        four_cc: b"VP90",
        width: 64,
        height: 48,
        flags: 1 | 2,
        delay_unit: 1_000_000,
        default_delay: 100,
        frames: vec![
            McvFrameSpec::new(b"key-frame-0", Some(b"alpha-0"), 120, 0),
            McvFrameSpec::new(b"inter-1", None, 80, 0),
            McvFrameSpec::new(b"inter-2", Some(b"alpha-2"), 100, 0),
        ],
        extra_table_8: Vec::new(),
    })
}
