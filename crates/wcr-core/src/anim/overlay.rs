//! ANI-02(중첩) — 두 애니메이션을 시간·위치·알파를 어긋나게 겹치는 재생 계획
//! (원본 `FrameAnimationData.MergeAnimationData`·`OverlayOptions`·`TimelineData`).
//!
//! 원본 오버레이는 `add` 애니메이션의 텍스처를 `base` 프레임에 미리 합성해 **새 `Frame`
//! 목록**을 만든다(픽셀 합성은 `MergeFrameTextures`). 여기서는 픽셀을 모르는 계층이므로
//! "언제 어떤 base/add 프레임을 얼마의 알파로 어디에 그리는가"만 계획하고, 실제 합성은
//! `wcr-render::capture`가 한다.
//!
//! # 원본과 같은 점
//!
//! * `delay_offset`만큼 늦게 `add`가 시작하고, 끝나는 시각은 둘 중 늦은 쪽이다.
//! * `add`는 `frame_start..=frame_end` 구간만 쓴다.
//! * `move_x`/`move_y`는 `add`의 기준점을 **뺀다**(원본 `Origin - move`).
//! * 알파 타임라인(`AlphaKey`의 `alpha`/`delay`)이 있으면 그 구간별 알파를, 없으면
//!   `options.alpha`(0~100)를 쓴다.
//!
//! # 원본과 다른 점(의도)
//!
//! 원본은 병합 구간을 `min(base 전체 길이, add 전체 길이)`로 자르고 남는 쪽을 그대로
//! 덧붙이며 프레임을 **가변 분할**한다. 여기서는 두 타임라인의 경계를 합집합으로 잘라
//! 같은 재생 결과(같은 시각에 같은 그림)를 만들되, 프레임 경계가 더 잘게 나뉠 수 있다.
//! 투명 구간(둘 다 없음)은 지우지 않고 그대로 둔다(원본의 더미 프레임과 같은 역할).

use super::frames::{FrameAnimationData, Timeline};

/// 오버레이 옵션 — 원본 `OverlayOptions`의 재생 관련 값.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OverlayOptions {
    /// `add`가 시작하는 시각(ms, base 기준). 음수는 0으로 본다.
    pub delay_offset: i32,
    /// `add`를 오른쪽으로 옮기는 양(px).
    pub move_x: i32,
    /// `add`를 아래로 옮기는 양(px).
    pub move_y: i32,
    /// `add`의 첫 프레임 번호.
    pub frame_start: usize,
    /// `add`의 마지막 프레임 번호(포함). 없으면 끝까지.
    pub frame_end: Option<usize>,
    /// 알파 타임라인이 없을 때 `add`에 곱할 알파(0~100).
    pub alpha: u8,
    /// `add` 프레임을 가산 혼합으로 그릴지(원본 `Blend` 대신 옵션으로).
    pub additive: bool,
}

impl Default for OverlayOptions {
    fn default() -> Self {
        Self {
            delay_offset: 0,
            move_x: 0,
            move_y: 0,
            frame_start: 0,
            frame_end: None,
            alpha: 100,
            additive: false,
        }
    }
}

/// 알파 타임라인 한 항목 — 원본 `TimelineData`(`Alpha`, `Delay`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AlphaKey {
    /// 이 구간의 알파(0~100).
    pub alpha: u8,
    /// 이 구간의 길이(ms).
    pub delay: u32,
}

/// 합성 계획의 프레임 한 칸.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MergedFrame {
    /// `base` 프레임 번호(없으면 투명).
    pub base: Option<usize>,
    /// `add` 프레임 번호(없으면 투명).
    pub add: Option<usize>,
    /// `add`에 곱할 알파(0~100).
    pub add_alpha: u8,
    /// 이 칸의 표시 시간(ms).
    pub delay: u32,
}

/// 두 애니메이션의 합성 계획.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MergedAnimation {
    frames: Vec<MergedFrame>,
    shift: (i32, i32),
    additive: bool,
}

impl MergedAnimation {
    /// `base`에 `add`를 겹친 계획을 만든다.
    ///
    /// `add`가 비었거나 `frame_start`가 범위 밖이면 `base`만 그대로 옮긴 계획이다.
    #[must_use]
    pub fn merge(
        base: &FrameAnimationData,
        add: &FrameAnimationData,
        options: &OverlayOptions,
        alpha_timeline: &[AlphaKey],
    ) -> Option<Self> {
        let base_timeline = base.timeline();
        let base_length = base_timeline.length();
        let start = u64::from(options.delay_offset.max(0) as u32);

        // `add`에서 쓸 구간.
        let add_frames = add.frames();
        let first = options.frame_start.min(add_frames.len());
        let last = options
            .frame_end
            .map_or(add_frames.len(), |end| end.saturating_add(1))
            .min(add_frames.len());
        let slice = if first < last {
            &add_frames[first..last]
        } else {
            &[][..]
        };
        let add_timeline = Timeline::new(slice.iter().map(|frame| frame.delay));
        let add_length = add_timeline.length();
        let total = base_length.max(start.saturating_add(add_length));
        if base_length == 0 && add_length == 0 {
            return None;
        }

        // 두 타임라인의 경계를 합집합으로 모은다.
        let mut boundaries: Vec<u64> =
            Vec::with_capacity(base_timeline.len() + add_timeline.len() + 4);
        boundaries.push(0);
        boundaries.push(total);
        for index in 0..base_timeline.len() {
            boundaries.push(base_timeline.start(index));
        }
        boundaries.push(base_length);
        for index in 0..add_timeline.len() {
            boundaries.push(start.saturating_add(add_timeline.start(index)));
        }
        boundaries.push(start.saturating_add(add_length));
        boundaries.retain(|value| *value <= total);
        boundaries.sort_unstable();
        boundaries.dedup();

        let mut frames = Vec::with_capacity(boundaries.len().saturating_sub(1));
        for pair in boundaries.windows(2) {
            let (from, to) = (pair[0], pair[1]);
            if to <= from {
                continue;
            }
            let delay = u32::try_from(to.saturating_sub(from)).unwrap_or(u32::MAX);
            let base_index = (from < base_length)
                .then(|| base_timeline.index_at(from))
                .flatten();
            let add_index = (from >= start && from < start.saturating_add(add_length))
                .then(|| from.saturating_sub(start))
                .and_then(|local| add_timeline.index_at(local));
            frames.push(MergedFrame {
                base: base_index,
                add: add_index,
                add_alpha: alpha_at(alpha_timeline, from, options.alpha),
                delay,
            });
        }
        if frames.is_empty() {
            return None;
        }
        Some(Self {
            frames,
            shift: (options.move_x, options.move_y),
            additive: options.additive,
        })
    }

    /// 계획된 프레임들.
    #[must_use]
    pub fn frames(&self) -> &[MergedFrame] {
        &self.frames
    }

    /// 프레임 수.
    #[must_use]
    pub fn len(&self) -> usize {
        self.frames.len()
    }

    /// 비었는가.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.frames.is_empty()
    }

    /// 전체 길이(ms).
    #[must_use]
    pub fn total_delay(&self) -> u64 {
        self.frames
            .iter()
            .map(|frame| u64::from(frame.delay))
            .fold(0_u64, u64::saturating_add)
    }

    /// `add` 프레임을 옮길 양(원본 `Origin - move`).
    #[must_use]
    pub fn shift(&self) -> (i32, i32) {
        self.shift
    }

    /// `add`를 가산 혼합으로 그리는가.
    #[must_use]
    pub fn additive(&self) -> bool {
        self.additive
    }
}

/// `time_ms` 시점의 알파(0~100) — 알파 타임라인의 현재 구간.
fn alpha_at(timeline: &[AlphaKey], time_ms: u64, default: u8) -> u8 {
    let mut start = 0_u64;
    for key in timeline {
        let end = start.saturating_add(u64::from(key.delay));
        if time_ms < end || key.delay == 0 {
            return key.alpha.min(100);
        }
        start = end;
    }
    default.min(100)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;
    use wcr_wz::{WzCanvas, WzNode, WzValue};

    use crate::anim::frames::{Frame, FrameAnimationData};

    fn frame(delay: i32, width: i32) -> Frame {
        let node = WzNode {
            name: "0".to_owned(),
            value: WzValue::Canvas(WzCanvas {
                width,
                height: 1,
                format: 2,
                scale: 0,
                pages: 0,
                unknown1: 0,
                data_offset: 0,
                data_length: 0,
            }),
            children: vec![WzNode {
                name: "delay".to_owned(),
                value: WzValue::Int(delay),
                children: Vec::new(),
            }],
        };
        Frame::from_node(&node, None, "0".to_owned()).unwrap()
    }

    fn animation(delays: &[i32]) -> FrameAnimationData {
        FrameAnimationData::new(
            delays
                .iter()
                .enumerate()
                .map(|(index, delay)| frame(*delay, index as i32 + 1))
                .collect(),
        )
        .unwrap()
    }

    #[test]
    fn add_starts_after_offset_and_keeps_base_tail() {
        let base = animation(&[100, 100]);
        let add = animation(&[100, 100]);
        let merged = MergedAnimation::merge(
            &base,
            &add,
            &OverlayOptions {
                delay_offset: 150,
                ..OverlayOptions::default()
            },
            &[],
        )
        .unwrap();
        // 경계: 0, 100, 150, 200, 250, 350
        let plan: Vec<(Option<usize>, Option<usize>, u32)> = merged
            .frames()
            .iter()
            .map(|frame| (frame.base, frame.add, frame.delay))
            .collect();
        assert_eq!(
            plan,
            vec![
                (Some(0), None, 100),
                (Some(1), None, 50),
                (Some(1), Some(0), 50),
                (None, Some(0), 50),
                (None, Some(1), 100),
            ]
        );
        assert_eq!(merged.total_delay(), 350, "끝나는 시각은 둘 중 늦은 쪽");
    }

    #[test]
    fn slice_and_shift_are_applied() {
        let base = animation(&[100]);
        let add = animation(&[10, 20, 30]);
        let merged = MergedAnimation::merge(
            &base,
            &add,
            &OverlayOptions {
                frame_start: 1,
                frame_end: Some(1),
                move_x: 7,
                move_y: -3,
                ..OverlayOptions::default()
            },
            &[],
        )
        .unwrap();
        assert_eq!(merged.shift(), (7, -3));
        // base는 1프레임(100ms), add는 1번 프레임만(20ms) — base가 길어 뒤가 base다.
        let plan: Vec<(Option<usize>, Option<usize>, u32)> = merged
            .frames()
            .iter()
            .map(|frame| (frame.base, frame.add, frame.delay))
            .collect();
        assert_eq!(plan, vec![(Some(0), Some(0), 20), (Some(0), None, 80)]);
    }

    #[test]
    fn alpha_timeline_and_default_alpha() {
        let base = animation(&[100, 100]);
        let add = animation(&[100, 100]);
        let keys = [
            AlphaKey {
                alpha: 40,
                delay: 100,
            },
            AlphaKey {
                alpha: 90,
                delay: 100,
            },
        ];
        let merged =
            MergedAnimation::merge(&base, &add, &OverlayOptions::default(), &keys).unwrap();
        let alphas: Vec<u8> = merged
            .frames()
            .iter()
            .map(|frame| frame.add_alpha)
            .collect();
        assert_eq!(alphas, vec![40, 90]);
        let default = MergedAnimation::merge(
            &base,
            &add,
            &OverlayOptions {
                alpha: 55,
                ..OverlayOptions::default()
            },
            &[],
        )
        .unwrap();
        assert!(default.frames().iter().all(|frame| frame.add_alpha == 55));
        // 빈 데이터끼리는 계획이 없다.
        let empty = FrameAnimationData::new(Vec::new());
        assert!(empty.is_none());
    }
}
