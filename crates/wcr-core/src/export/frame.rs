//! 애니메이션 프레임과 인코더 공통 오류 (EXP-03).

use std::fmt;

/// RGBA8 프레임 한 장.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnimationFrame {
    /// 폭.
    pub width: u32,
    /// 높이.
    pub height: u32,
    /// RGBA8 픽셀(`width * height * 4`바이트).
    pub rgba: Vec<u8>,
    /// 화면에 보이는 시간(ms).
    pub delay_ms: u32,
}

impl AnimationFrame {
    /// 프레임을 만든다(길이 검사는 인코더가 한다).
    #[must_use]
    pub fn new(width: u32, height: u32, rgba: Vec<u8>, delay_ms: u32) -> Self {
        Self {
            width,
            height,
            rgba,
            delay_ms,
        }
    }
}

/// GIF/APNG 인코딩 오류.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum AnimationError {
    /// 프레임이 없다.
    NoFrames,
    /// 폭이나 높이가 0이다.
    EmptySize {
        /// 폭.
        width: u32,
        /// 높이.
        height: u32,
    },
    /// 프레임 크기가 첫 프레임과 다르다.
    FrameSize {
        /// 프레임 번호(0부터).
        index: usize,
        /// 기대 폭·높이.
        expected: (u32, u32),
        /// 이 프레임의 폭·높이.
        actual: (u32, u32),
    },
    /// 픽셀 버퍼 길이가 `width * height * 4`와 다르다.
    FrameLength {
        /// 프레임 번호(0부터).
        index: usize,
        /// 기대 바이트.
        expected: usize,
        /// 실제 바이트.
        actual: usize,
    },
    /// 크기 계산이 범위를 넘는다.
    TooLarge,
    /// 지연이 형식 상한을 넘는다(GIF 655,350ms).
    DelayTooLarge {
        /// 프레임 번호.
        index: usize,
        /// 요청한 지연(ms).
        delay_ms: u32,
    },
    /// 프레임 수가 형식 상한을 넘는다(APNG `acTL`은 u32).
    TooManyFrames,
}

impl fmt::Display for AnimationError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoFrames => write!(formatter, "프레임이 없다"),
            Self::EmptySize { width, height } => {
                write!(formatter, "프레임 크기가 0이다({width}×{height})")
            }
            Self::FrameSize {
                index,
                expected,
                actual,
            } => write!(
                formatter,
                "{index}번 프레임 크기가 다르다(기대 {}×{}, 실제 {}×{})",
                expected.0, expected.1, actual.0, actual.1
            ),
            Self::FrameLength {
                index,
                expected,
                actual,
            } => write!(
                formatter,
                "{index}번 프레임 픽셀 길이가 다르다(기대 {expected}바이트, 실제 {actual}바이트)"
            ),
            Self::TooLarge => write!(formatter, "프레임 크기가 너무 크다"),
            Self::DelayTooLarge { index, delay_ms } => write!(
                formatter,
                "{index}번 프레임 지연이 너무 길다({delay_ms}ms — GIF 상한 655,350ms)"
            ),
            Self::TooManyFrames => write!(formatter, "프레임이 너무 많다"),
        }
    }
}

impl std::error::Error for AnimationError {}

/// 프레임 목록의 공통 검사(크기 일치·픽셀 길이).
pub(crate) fn validate(frames: &[AnimationFrame]) -> Result<(u32, u32), AnimationError> {
    let first = frames.first().ok_or(AnimationError::NoFrames)?;
    if first.width == 0 || first.height == 0 {
        return Err(AnimationError::EmptySize {
            width: first.width,
            height: first.height,
        });
    }
    let expected_len = (first.width as usize)
        .checked_mul(first.height as usize)
        .and_then(|pixels| pixels.checked_mul(4))
        .ok_or(AnimationError::TooLarge)?;
    for (index, frame) in frames.iter().enumerate() {
        if (frame.width, frame.height) != (first.width, first.height) {
            return Err(AnimationError::FrameSize {
                index,
                expected: (first.width, first.height),
                actual: (frame.width, frame.height),
            });
        }
        if frame.rgba.len() != expected_len {
            return Err(AnimationError::FrameLength {
                index,
                expected: expected_len,
                actual: frame.rgba.len(),
            });
        }
    }
    Ok((first.width, first.height))
}
