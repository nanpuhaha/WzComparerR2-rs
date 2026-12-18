//! ANI-02 — 멀티프레임 애니메이션과 클립 옵션
//! (원본 `Common/Animation/MultiFrameAnimationData.cs`, `MultiFrameAnimator.cs`,
//! `Common/Controls/AnimationClipOptions.cs`).
//!
//! 멀티프레임은 `0`,`1`,… 각 행에 **여러 부위(레이어)** 의 캔버스가 있고, 행마다 하나의
//! `delay`를 공유한다(예: 몸·무기·망토를 같은 시간표로 그린다). `0` 행에서 본 이름들이
//! 애니메이션 이름이 되고, 뒤 행에도 같은 이름이 모두 있어야 한다.
//!
//! # 원본과 같은 점
//!
//! * 행의 `delay`는 `Math.Abs(GetValueEx<int>(120))` — 없으면 120ms, 0은 0 그대로다.
//! * 첫 행에만 새 이름이 올 수 있다(`i != 0`에서 새 이름이 나오면 데이터 전체가 잘못된 것).
//! * 행마다 프레임 수가 같지 않으면 `None`(원본 `anime.Frames.Count != count`).
//! * 애니메이터는 고른 애니메이션 하나를 `time % 길이`로 재생하고 `a0 → a1`을 보간한다.

use wcr_wz::{WzImage, WzValue};

use crate::chara::value::read_int;

use super::frames::{
    DEFAULT_FRAME_DELAY, Frame, FrameCursor, FrameLinks, FrameRect, MAX_FRAMES, Timeline,
};

/// 멀티프레임 데이터 — 원본 `MultiFrameAnimationData`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MultiFrameAnimationData {
    rows: Vec<(String, Vec<Frame>)>,
}

impl MultiFrameAnimationData {
    /// 프레임이 하나도 없으면 `None`(원본도 `null`).
    #[must_use]
    pub fn new(rows: Vec<(String, Vec<Frame>)>) -> Option<Self> {
        if rows.is_empty() {
            None
        } else {
            Some(Self { rows })
        }
    }

    /// 애니메이션 이름 목록(첫 행 순서).
    pub fn animations(&self) -> impl Iterator<Item = &str> {
        self.rows.iter().map(|(name, _)| name.as_str())
    }

    /// 애니메이션 수.
    #[must_use]
    pub fn len(&self) -> usize {
        self.rows.len()
    }

    /// 비었는가.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    /// 이름으로 프레임 목록.
    #[must_use]
    pub fn frames(&self, name: &str) -> Option<&[Frame]> {
        self.rows
            .iter()
            .find(|(stored, _)| stored == name)
            .map(|(_, frames)| frames.as_slice())
    }

    /// 번호로 프레임 목록.
    #[must_use]
    pub fn frames_at(&self, index: usize) -> Option<&[Frame]> {
        self.rows.get(index).map(|(_, frames)| frames.as_slice())
    }

    /// 번호로 이름.
    #[must_use]
    pub fn name_at(&self, index: usize) -> Option<&str> {
        self.rows.get(index).map(|(name, _)| name.as_str())
    }

    /// 한 애니메이션의 모든 프레임을 감싸는 사각형(원본 `GetBound`).
    #[must_use]
    pub fn bound(&self, name: &str) -> Option<FrameRect> {
        let frames = self.frames(name)?;
        let mut iter = frames.iter();
        let first = iter.next()?.rect();
        let (mut left, mut top) = (i64::from(first.left), i64::from(first.top));
        let (mut right, mut bottom) = (first.right_i64(), first.bottom_i64());
        for frame in iter {
            let rect = frame.rect();
            left = left.min(i64::from(rect.left));
            top = top.min(i64::from(rect.top));
            right = right.max(rect.right_i64());
            bottom = bottom.max(rect.bottom_i64());
        }
        Some(FrameRect {
            left: i32::try_from(left).unwrap_or(i32::MIN),
            top: i32::try_from(top).unwrap_or(i32::MIN),
            width: i32::try_from(right.saturating_sub(left)).unwrap_or(i32::MAX),
            height: i32::try_from(bottom.saturating_sub(top)).unwrap_or(i32::MAX),
        })
    }

    /// 이 노드가 멀티프레임 모양인가 — 첫 행(`0`)의 자식이 **이름 있는 부위**들이고
    /// 행에 `delay`가 있을 때. (프레임 애니메이션은 자식이 `0`,`1`,… 숫자다.)
    #[must_use]
    pub fn is_multi_frame(image: &WzImage, inner: &str) -> bool {
        let Some(node) = find(image, inner) else {
            return false;
        };
        let Some(row) = node.find("0") else {
            return false;
        };
        // 프레임 노드 자체가 캔버스(또는 `canvas` 자식)면 프레임 애니메이션이다.
        if has_canvas(row) {
            return false;
        }
        let mut named = 0_usize;
        for child in &row.children {
            if child.name == "delay" {
                continue;
            }
            if child.name.bytes().all(|byte| byte.is_ascii_digit()) {
                return false;
            }
            // 부위는 캔버스이거나 링크(공용 그림)를 가진다.
            if !has_canvas(child)
                && child.find("_outlink").is_none()
                && child.find("_inlink").is_none()
            {
                return false;
            }
            named += 1;
        }
        named > 0
    }

    /// 이미지 안 노드에서 읽는다(원본 `MultiFrameAnimationData.CreateFromNode`).
    #[must_use]
    pub fn from_image(image: &WzImage, inner: &str, links: &mut dyn FrameLinks) -> Option<Self> {
        find(image, inner)?;
        let mut rows: Vec<(String, Vec<Frame>)> = Vec::new();
        let mut frame_index = 0_usize;
        while frame_index < MAX_FRAMES {
            let row_path = join(inner, &frame_index.to_string());
            let Some(row) = find(image, &row_path) else {
                break;
            };
            // 행 자체가 UOL이면 대상 행으로(원본과 같은 `while`).
            let (row, row_path) = resolve_row(image, row, &row_path)?;
            let delay = abs_delay(row.find("delay"));
            let mut count = 0_usize;
            for child in &row.children {
                if child.name == "delay" {
                    continue;
                }
                let child_path = join(&row_path, &child.name);
                let Some(frame) = super::frames::frame_at(image, child, &child_path, links) else {
                    continue;
                };
                let mut frame = frame;
                frame.delay = delay;
                match rows.iter_mut().find(|(name, _)| name == &child.name) {
                    Some((_, frames)) => frames.push(frame),
                    None => {
                        if frame_index != 0 {
                            // 첫 행에 없던 이름이 뒤 행에 나오면 데이터가 잘못된 것이다.
                            return None;
                        }
                        rows.push((child.name.clone(), vec![frame]));
                    }
                }
                count += 1;
            }
            // 행마다 프레임 수가 같아야 한다(원본 `anime.Frames.Count != count`).
            if rows.len() != count {
                return None;
            }
            frame_index += 1;
        }
        Self::new(rows)
    }
}

/// 멀티프레임 재생기 — 원본 `MultiFrameAnimator`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MultiFrameAnimator {
    selected: Option<usize>,
    timeline: Timeline,
    time_ms: u64,
}

impl MultiFrameAnimator {
    /// 첫 애니메이션을 고른 상태로 만든다(원본 생성자).
    #[must_use]
    pub fn new(data: &MultiFrameAnimationData) -> Self {
        let selected = if data.is_empty() { None } else { Some(0) };
        let timeline = selected
            .and_then(|index| data.frames_at(index))
            .map(timeline_of)
            .unwrap_or_default();
        Self {
            selected,
            timeline,
            time_ms: 0,
        }
    }

    /// 고른 애니메이션 번호.
    #[must_use]
    pub fn selected(&self) -> Option<usize> {
        self.selected
    }

    /// 고른 애니메이션 이름.
    #[must_use]
    pub fn selected_name<'a>(&self, data: &'a MultiFrameAnimationData) -> Option<&'a str> {
        self.selected.and_then(|index| data.name_at(index))
    }

    /// 애니메이션을 고른다(시간을 0으로 되돌린다 — 원본 세터).
    pub fn select(&mut self, data: &MultiFrameAnimationData, index: Option<usize>) {
        self.selected = index.filter(|index| *index < data.len());
        self.timeline = self
            .selected
            .and_then(|index| data.frames_at(index))
            .map(timeline_of)
            .unwrap_or_default();
        self.time_ms = 0;
    }

    /// 이름으로 고른다. 없으면 `false`.
    pub fn select_name(&mut self, data: &MultiFrameAnimationData, name: &str) -> bool {
        match data.animations().position(|stored| stored == name) {
            Some(index) => {
                self.select(data, Some(index));
                true
            }
            None => false,
        }
    }

    /// 한 바퀴 길이(ms).
    #[must_use]
    pub fn length(&self) -> u64 {
        self.timeline.length()
    }

    /// 타임라인.
    #[must_use]
    pub fn timeline(&self) -> &Timeline {
        &self.timeline
    }

    /// 현재 시각(ms).
    #[must_use]
    pub fn time(&self) -> u64 {
        self.time_ms
    }

    /// 시각을 옮긴다.
    pub fn seek(&mut self, time_ms: u64) {
        let length = self.length();
        self.time_ms = if length == 0 { 0 } else { time_ms % length };
    }

    /// 경과 시간만큼 진행한다(원본 `Update`).
    pub fn advance(&mut self, elapsed_ms: u64) {
        let length = self.length();
        if length == 0 {
            self.time_ms = 0;
            return;
        }
        self.time_ms = self.time_ms.saturating_add(elapsed_ms) % length;
    }

    /// 처음으로(원본 `Reset`).
    pub fn reset(&mut self) {
        self.time_ms = 0;
    }

    /// 다음/이전 프레임 시작으로 이동한다.
    pub fn step(&mut self, direction: i32) {
        let Some((index, progress)) = self.timeline.position(self.time_ms) else {
            return;
        };
        let count = self.timeline.len();
        if count == 0 {
            return;
        }
        let target = if direction >= 0 {
            (index + 1) % count
        } else if self.time_ms > self.timeline.start(index) || progress > 0.0 {
            index
        } else {
            (index + count - 1) % count
        };
        self.time_ms = self.timeline.start(target);
    }

    /// 지금 그릴 프레임 상태.
    #[must_use]
    pub fn cursor(&self, data: &MultiFrameAnimationData) -> Option<FrameCursor> {
        let (index, progress) = self.timeline.position(self.time_ms)?;
        let frame = self
            .selected
            .and_then(|row| data.frames_at(row))?
            .get(index)?;
        Some(FrameCursor {
            index,
            progress,
            alpha: frame.alpha_at(progress),
        })
    }
}

/// 캡처(녹화) 클립 옵션 — 원본 `AnimationClipOptions`.
///
/// 원본은 이 값을 캡처 UI에서 받아 재생 구간·자를 곳·출력 크기를 정한다.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct AnimationClipOptions {
    /// 시작 시각(ms). 없으면 0.
    pub start_ms: Option<u32>,
    /// 끝 시각(ms). 없으면 애니메이션 길이.
    pub stop_ms: Option<u32>,
    /// 자를 왼쪽.
    pub left: Option<i32>,
    /// 자를 위.
    pub top: Option<i32>,
    /// 자를 오른쪽(포함하지 않음).
    pub right: Option<i32>,
    /// 자를 아래(포함하지 않음).
    pub bottom: Option<i32>,
    /// 출력 폭(원본 크기에서 늘리거나 줄인다).
    pub output_width: Option<u32>,
    /// 출력 높이.
    pub output_height: Option<u32>,
}

impl AnimationClipOptions {
    /// 클립이 걸린 재생 구간 `(시작, 끝)`(ms). 길이를 넘지 않게 자른다.
    #[must_use]
    pub fn time_range(&self, length: u64) -> (u64, u64) {
        let start = u64::from(self.start_ms.unwrap_or(0)).min(length);
        let stop = self
            .stop_ms
            .map_or(length, |value| u64::from(value).min(length))
            .max(start);
        (start, stop)
    }

    /// 자를 사각형(네 값이 모두 있고 폭·높이가 양수일 때만).
    #[must_use]
    pub fn crop_rect(&self) -> Option<FrameRect> {
        let left = self.left?;
        let top = self.top?;
        let right = self.right?;
        let bottom = self.bottom?;
        let width = right.checked_sub(left)?;
        let height = bottom.checked_sub(top)?;
        if width <= 0 || height <= 0 {
            return None;
        }
        Some(FrameRect {
            left,
            top,
            width,
            height,
        })
    }

    /// 출력 크기(둘 다 있을 때만).
    #[must_use]
    pub fn output_size(&self) -> Option<(u32, u32)> {
        Some((self.output_width?, self.output_height?))
    }
}

/// 노드가 캔버스이거나 캔버스 자식을 가졌는가.
fn has_canvas(node: &wcr_wz::WzNode) -> bool {
    matches!(node.value, WzValue::Canvas(_))
        || node
            .children
            .iter()
            .any(|child| matches!(child.value, WzValue::Canvas(_)))
}

fn timeline_of(frames: &[Frame]) -> Timeline {
    Timeline::new(frames.iter().map(|frame| frame.delay))
}

/// 행의 `delay` — 원본 `Math.Abs(GetValueEx<int>(120))`. 명시적 0은 0 그대로.
fn abs_delay(node: Option<&wcr_wz::WzNode>) -> i32 {
    let value = node.and_then(read_int).unwrap_or(DEFAULT_FRAME_DELAY);
    value.checked_abs().unwrap_or(i32::MAX)
}

fn find<'a>(image: &'a WzImage, inner: &str) -> Option<&'a wcr_wz::WzNode> {
    let inner = inner.trim_matches('/');
    if inner.is_empty() {
        Some(&image.root)
    } else {
        image.root.find_path(inner)
    }
}

fn join(parent: &str, name: &str) -> String {
    if parent.is_empty() {
        name.to_owned()
    } else {
        format!("{parent}/{name}")
    }
}

/// 행 노드가 `UOL`이면 대상을 따라간다(원본 `while (frameNode.Value is Wz_Uol)`).
fn resolve_row<'a>(
    image: &'a WzImage,
    mut node: &'a wcr_wz::WzNode,
    path: &str,
) -> Option<(&'a wcr_wz::WzNode, String)> {
    let mut current_path = path.to_owned();
    for _ in 0..8 {
        let WzValue::Uol(url) = &node.value else {
            return Some((node, current_path));
        };
        let target = resolve_relative(&current_path, url)?;
        node = find(image, &target)?;
        current_path = target;
    }
    None
}

/// 상대 경로를 `base`(노드 경로)의 부모 기준으로 푼다.
fn resolve_relative(base: &str, url: &str) -> Option<String> {
    let mut parts: Vec<&str> = base.split('/').filter(|part| !part.is_empty()).collect();
    parts.pop();
    for segment in url.trim_matches('/').split(['/', '\\']) {
        match segment {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            other => parts.push(other),
        }
    }
    Some(parts.join("/"))
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;
    use wcr_wz::{WzCanvas, WzNode, WzValue};

    fn canvas(width: i32) -> WzNode {
        WzNode {
            name: "canvas".to_owned(),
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
            children: Vec::new(),
        }
    }

    fn int(name: &str, value: i32) -> WzNode {
        WzNode {
            name: name.to_owned(),
            value: WzValue::Int(value),
            children: Vec::new(),
        }
    }

    fn dir(name: &str, children: Vec<WzNode>) -> WzNode {
        WzNode {
            name: name.to_owned(),
            value: WzValue::None,
            children,
        }
    }

    fn layer(name: &str, width: i32) -> WzNode {
        dir(name, vec![canvas(width)])
    }

    fn image(root: WzNode) -> WzImage {
        WzImage::from_root_for_test(root)
    }

    #[test]
    fn reads_rows_sharing_delay() {
        let root = dir(
            "Test.img",
            vec![dir(
                "ring",
                vec![
                    dir("0", vec![int("delay", 80), layer("nw", 2), layer("c", 3)]),
                    dir("1", vec![int("delay", 40), layer("nw", 4), layer("c", 5)]),
                ],
            )],
        );
        let image = image(root);
        let data =
            MultiFrameAnimationData::from_image(&image, "ring", &mut super::super::frames::NoLinks)
                .unwrap();
        assert_eq!(data.animations().collect::<Vec<_>>(), vec!["nw", "c"]);
        let nw = data.frames("nw").unwrap();
        assert_eq!(nw.len(), 2);
        assert_eq!((nw[0].width(), nw[1].width()), (2, 4));
        assert_eq!((nw[0].delay, nw[1].delay), (80, 40), "행 delay를 공유");
        assert_eq!(data.bound("c").unwrap().width, 5);
    }

    #[test]
    fn rejects_rows_with_different_layers() {
        let root = dir(
            "Test.img",
            vec![dir(
                "a",
                vec![
                    dir("0", vec![int("delay", 100), layer("x", 1)]),
                    dir("1", vec![int("delay", 100), layer("x", 1), layer("y", 1)]),
                ],
            )],
        );
        let image = image(root);
        assert!(
            MultiFrameAnimationData::from_image(&image, "a", &mut super::super::frames::NoLinks)
                .is_none()
        );
    }

    #[test]
    fn default_delay_and_zero_rows() {
        let root = dir(
            "Test.img",
            vec![dir(
                "a",
                vec![
                    dir("0", vec![layer("x", 1)]),
                    dir("1", vec![int("delay", 0), layer("x", 1)]),
                ],
            )],
        );
        let image = image(root);
        let data =
            MultiFrameAnimationData::from_image(&image, "a", &mut super::super::frames::NoLinks)
                .unwrap();
        let frames = data.frames("x").unwrap();
        assert_eq!(frames[0].delay, 120, "delay가 없으면 120");
        assert_eq!(frames[1].delay, 0, "명시적 0은 그대로");
    }

    #[test]
    fn animator_selects_and_advances() {
        let root = dir(
            "Test.img",
            vec![dir(
                "a",
                vec![
                    dir("0", vec![int("delay", 100), layer("x", 1), layer("y", 2)]),
                    dir("1", vec![int("delay", 100), layer("x", 3), layer("y", 4)]),
                ],
            )],
        );
        let image = image(root);
        let data =
            MultiFrameAnimationData::from_image(&image, "a", &mut super::super::frames::NoLinks)
                .unwrap();
        let mut animator = MultiFrameAnimator::new(&data);
        assert_eq!(animator.selected_name(&data), Some("x"));
        assert_eq!(animator.length(), 200);
        animator.advance(120);
        assert_eq!(animator.cursor(&data).unwrap().index, 1);
        assert!(animator.select_name(&data, "y"));
        assert_eq!(animator.time(), 0, "애니메이션을 바꾸면 처음부터");
        assert!(!animator.select_name(&data, "z"));
        animator.select(&data, None);
        assert_eq!(animator.length(), 0);
        assert!(animator.cursor(&data).is_none());
    }

    #[test]
    fn clip_options_range_and_crop() {
        let clip = AnimationClipOptions {
            start_ms: Some(50),
            stop_ms: Some(500),
            left: Some(2),
            top: Some(3),
            right: Some(12),
            bottom: Some(9),
            output_width: Some(40),
            output_height: Some(24),
        };
        assert_eq!(clip.time_range(300), (50, 300));
        assert_eq!(clip.time_range(100), (50, 100));
        let crop = clip.crop_rect().unwrap();
        assert_eq!(
            (crop.left, crop.top, crop.width, crop.height),
            (2, 3, 10, 6)
        );
        assert_eq!(clip.output_size(), Some((40, 24)));
        let inverted = AnimationClipOptions {
            left: Some(10),
            right: Some(5),
            ..AnimationClipOptions::default()
        };
        assert!(inverted.crop_rect().is_none());
    }
}
