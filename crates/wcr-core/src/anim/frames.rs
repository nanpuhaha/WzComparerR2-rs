//! ANI-01 — 캔버스 프레임 애니메이션 (원본 `Common/Animation/Frame.cs`,
//! `FrameAnimationData.cs`, `FrameAnimator.cs`).
//!
//! # 원본과 같은 점
//!
//! * 프레임은 `0`,`1`,… 이름의 자식이다. 하나라도 캔버스가 아니면 **거기서 멈춘다**
//!   (`FrameAnimationData.CreateFromNode`의 `break`).
//! * 프레임 노드의 `UOL`은 따라가고, 메타데이터(`origin`·`lt`·`rb`·`delay`·`z`·`a0`·`a1`)는
//!   **UOL 대상 노드**에서 읽는다(원본은 `frameNode`를 대상으로 바꾼 뒤 자식을 훑는다).
//! * `delay`는 `Math.Abs`로 절댓값을 쓰고, 0이면 **120ms**다.
//! * 타임라인은 `[0, d0, d0+d1, …]` 누적이고 `time % 전체길이`로 프레임을 고른다.
//!   프레임 안 진행도로 `a0 → a1`을 선형 보간한다(원본 `MathHelper.Lerp` → 정수 절단).
//!
//! # 원본과 다른 점(의도)
//!
//! * `time`이 프레임 경계와 정확히 같을 때 원본 `Array.BinarySearch`는 **중복 값이 있으면
//!   어느 인덱스든** 돌려준다(정의되지 않은 결과). 여기서는 항상 **뒤 프레임**을 고른다
//!   (길이 0 프레임은 건너뛴다) — 같은 입력에 같은 결과가 나오도록 정했다.
//! * `Frame`은 텍스처 대신 [`WzCanvas`]와 이미지 키를 들고 다닌다(픽셀 디코드는 앱·렌더 몫).
//! * `_outlink`(다른 이미지)은 [`FrameLinks`] 조회기에게 묻는다. 원본은 `findNode`로 같은 일을 한다.
//! * 캔버스 노드가 아니라 **캔버스를 자식으로 가진 노드**(`canvas` 자식)도 프레임으로 받는다
//!   (합성 픽스처·일부 배포 구조가 그렇다).
//!
//! 프레임 수 상한([`MAX_FRAMES`])은 손상된 WZ가 끝없는 `0..` 열로 메모리를 먹지 않게 한다.

use wcr_wz::{WzCanvas, WzImage, WzNode, WzValue};

use crate::chara::value::read_int;

/// `delay`가 없거나 0일 때의 기본 표시 시간(원본 `Frame.CreateFromNode`의 120).
pub const DEFAULT_FRAME_DELAY: i32 = 120;
/// 한 애니메이션의 프레임 수 상한.
pub const MAX_FRAMES: usize = 8192;
/// `UOL`·`_inlink`를 따라가는 최대 횟수(순환 방어).
const MAX_LINK_HOPS: usize = 8;

/// 프레임 사각형(왼쪽 위 원점 기준). 원본 `Frame.Rectangle`과 같은 뜻이다.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FrameRect {
    /// 왼쪽(`-origin.x`).
    pub left: i32,
    /// 위(`-origin.y`).
    pub top: i32,
    /// 폭(캔버스 폭).
    pub width: i32,
    /// 높이(캔버스 높이).
    pub height: i32,
}

impl FrameRect {
    /// 오른쪽(포함하지 않는 경계)을 `i64`로 준다.
    #[must_use]
    pub fn right_i64(self) -> i64 {
        i64::from(self.left).saturating_add(i64::from(self.width))
    }

    /// 아래(포함하지 않는 경계)를 `i64`로 준다.
    #[must_use]
    pub fn bottom_i64(self) -> i64 {
        i64::from(self.top).saturating_add(i64::from(self.height))
    }
}

/// 프레임 하나(원본 `Frame`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    /// 픽셀 메타데이터(오프셋·포맷·페이지 수). 디코드는 이 값을 든 이미지가 한다.
    pub canvas: WzCanvas,
    /// 캔버스가 들어 있는 이미지 경로(`None`이면 애니메이션이 시작한 이미지).
    pub image: Option<String>,
    /// 이미지 안 캔버스 노드 경로(진단·페이지 선택).
    pub path: String,
    /// 다중 페이지 캔버스에서 그릴 페이지(0부터).
    pub page: i32,
    /// 기준점(원본 `Frame.Origin`).
    pub origin: (i32, i32),
    /// 잘라 그릴 왼쪽 위(원본 `Frame.LT`).
    pub lt: (i32, i32),
    /// 잘라 그릴 오른쪽 아래(원본 `Frame.RB`).
    pub rb: (i32, i32),
    /// 그리기 순서(원본 `Frame.Z`).
    pub z: i32,
    /// 표시 시간(ms, 0 이상). 원본 `Frame.Delay`.
    pub delay: i32,
    /// 시작 알파(원본 `Frame.A0`).
    pub a0: i32,
    /// 끝 알파(원본 `Frame.A1`).
    pub a1: i32,
    /// 가산 혼합 여부(원본 `Frame.Blend`).
    pub blend: bool,
}

impl Frame {
    /// 캔버스 노드 하나를 프레임으로 읽는다(메타데이터는 같은 노드의 자식).
    ///
    /// `image`는 그 캔버스가 든 이미지 경로이고, `path`는 그 이미지 안 노드 경로다.
    /// 캔버스가 없는 노드(디렉터리)면 `None`.
    #[must_use]
    pub fn from_node(node: &WzNode, image: Option<String>, path: String) -> Option<Self> {
        Self::from_node_with_meta(node, node, image, path)
    }

    /// 캔버스는 `canvas_node`에서, 메타데이터는 `meta_node`에서 읽는다.
    ///
    /// `_inlink`/`_outlink` 자리표시자 프레임은 메타데이터가 자리표시자 노드에 있고
    /// 그림은 다른 노드에 있다(원본 `Frame.CreateFromNode`가 `GetLinkedSourceNode`로 하는 일).
    #[must_use]
    pub fn from_node_with_meta(
        canvas_node: &WzNode,
        meta_node: &WzNode,
        image: Option<String>,
        path: String,
    ) -> Option<Self> {
        let canvas = canvas_of(canvas_node)?.clone();
        let origin = vector_of(meta_node.find("origin")).unwrap_or((0, 0));
        // `lt`/`rb`가 없으면 캔버스 전체를 그린다(원본 기본값 `Point.Zero`).
        let lt = vector_of(meta_node.find("lt")).unwrap_or((0, 0));
        let rb = vector_of(meta_node.find("rb")).unwrap_or((canvas.width, canvas.height));
        let a0 = int_of(meta_node.find("a0")).unwrap_or(255).clamp(0, 255);
        let a1 = int_of(meta_node.find("a1"))
            .map(|value| value.clamp(0, 255))
            .unwrap_or(a0);
        Some(Self {
            canvas,
            image,
            path,
            page: 0,
            origin,
            lt,
            rb,
            z: int_of(meta_node.find("z")).unwrap_or(0),
            delay: delay_of(meta_node),
            a0,
            a1,
            blend: int_of(meta_node.find("blend")).is_some_and(|value| value != 0),
        })
    }

    /// 폭.
    #[must_use]
    pub const fn width(&self) -> i32 {
        self.canvas.width
    }

    /// 높이.
    #[must_use]
    pub const fn height(&self) -> i32 {
        self.canvas.height
    }

    /// 기준점을 반영한 사각형(원본 `Frame.Rectangle`).
    #[must_use]
    pub fn rect(&self) -> FrameRect {
        FrameRect {
            left: self.origin.0.saturating_neg(),
            top: self.origin.1.saturating_neg(),
            width: self.canvas.width,
            height: self.canvas.height,
        }
    }

    /// 프레임 안 진행도(`0..1`)에서의 알파 — 원본 `(int)MathHelper.Lerp(A0, A1, progress)`.
    ///
    /// 원본은 `float` 곱셈 뒤 `int`로 **절단**한다(반올림이 아니다).
    #[must_use]
    pub fn alpha_at(&self, progress: f64) -> u8 {
        if self.a0 == self.a1 {
            return clamp_alpha(self.a0);
        }
        let progress = progress.clamp(0.0, 1.0);
        let lerped = f64::from(self.a0) + (f64::from(self.a1) - f64::from(self.a0)) * progress;
        // 유한하지 않은 값은 원본에서도 cast가 정의되지 않는다 — 0으로 둔다.
        if !lerped.is_finite() {
            return 0;
        }
        clamp_alpha(lerped as i32)
    }

    /// 이 프레임의 `delay`(0 이상).
    #[must_use]
    pub const fn delay_ms(&self) -> u32 {
        // `delay_of`가 0 이상으로 정규화했으므로 부호 변환이 안전하다.
        self.delay as u32
    }
}

/// 프레임 목록을 읽는 옵션.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FrameOptions {
    /// `0..` 대신 **모든 자식**을 프레임으로 본다(원본 `ScanAllChildrenFrames`).
    pub scan_all_children: bool,
    /// 프레임 수 상한.
    pub max_frames: usize,
}

impl Default for FrameOptions {
    fn default() -> Self {
        Self {
            scan_all_children: false,
            max_frames: MAX_FRAMES,
        }
    }
}

/// 다른 이미지(`_outlink`)의 캔버스를 프레임으로 만들어 주는 조회기.
///
/// 원본 `GlobalFindNodeFunction`(`findNode`) 자리다. `wcr-core`는 열린 문서를 소유하지
/// 않으므로, 앱이 `Document`로 구현해 넘긴다.
pub trait FrameLinks {
    /// `url`(`_outlink` 값, 예: `Map/Back/x.img/spine/0`)이 가리키는 캔버스를 프레임으로.
    fn outlink_frame(&mut self, url: &str) -> Option<Frame>;
}

/// 아무 링크도 풀지 않는 조회기(같은 이미지만 보는 호출).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct NoLinks;

impl FrameLinks for NoLinks {
    fn outlink_frame(&mut self, _url: &str) -> Option<Frame> {
        None
    }
}

/// 누적 타임라인 — 원본 `FrameAnimator.CreateTimeline`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Timeline {
    /// `ends[i]`는 `i`번 프레임이 끝나는 시각(ms).
    ends: Vec<u64>,
}

impl Timeline {
    /// `delay` 목록으로 만든다(음수는 0으로 본다).
    #[must_use]
    pub fn new(delays: impl IntoIterator<Item = i32>) -> Self {
        let mut ends = Vec::new();
        let mut total = 0_u64;
        for delay in delays {
            total = total.saturating_add(u64::from(delay.max(0) as u32));
            ends.push(total);
        }
        Self { ends }
    }

    /// 한 바퀴 길이(ms).
    #[must_use]
    pub fn length(&self) -> u64 {
        self.ends.last().copied().unwrap_or(0)
    }

    /// 프레임 수.
    #[must_use]
    pub fn len(&self) -> usize {
        self.ends.len()
    }

    /// 프레임이 없는가.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.ends.is_empty()
    }

    /// `index` 프레임이 시작하는 시각(ms). 범위 밖이면 전체 길이.
    #[must_use]
    pub fn start(&self, index: usize) -> u64 {
        if index == 0 {
            return 0;
        }
        self.ends
            .get(index - 1)
            .copied()
            .unwrap_or_else(|| self.length())
    }

    /// `time_ms` 시점의 `(프레임 인덱스, 프레임 안 진행도)`.
    ///
    /// `time_ms`는 전체 길이로 나눈 나머지를 쓴다(원본 `Update`의 `%= _length`).
    /// 길이가 0이면 현재 프레임 그대로 진행도 0이다. 경계와 같으면 **뒤 프레임**이다.
    #[must_use]
    pub fn position(&self, time_ms: u64) -> Option<(usize, f64)> {
        if self.ends.is_empty() {
            return None;
        }
        let length = self.length();
        let time = if length == 0 { 0 } else { time_ms % length };
        let index = self.ends.partition_point(|end| *end <= time);
        if index >= self.ends.len() {
            // 길이가 0(모든 delay 0)이거나 마지막 경계와 같은 시각 — 마지막 프레임.
            return Some((self.ends.len().saturating_sub(1), 0.0));
        }
        let start = self.start(index);
        let end = self.ends[index];
        let duration = end.saturating_sub(start);
        let progress = if duration == 0 {
            0.0
        } else {
            (time.saturating_sub(start) as f64) / (duration as f64)
        };
        Some((index, progress))
    }

    /// `time_ms` 시각이 속한 프레임 인덱스(없으면 `None`).
    #[must_use]
    pub fn index_at(&self, time_ms: u64) -> Option<usize> {
        self.position(time_ms).map(|(index, _)| index)
    }
}

/// 지금 그릴 프레임과 그 상태.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FrameCursor {
    /// 프레임 번호(0부터).
    pub index: usize,
    /// 프레임 안 진행도(`0..1`).
    pub progress: f64,
    /// 이 시점의 알파(`a0 → a1` 보간).
    pub alpha: u8,
}

/// 프레임 재생기 — 원본 `FrameAnimator`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FrameAnimator {
    timeline: Timeline,
    time_ms: u64,
}

impl FrameAnimator {
    /// 애니메이션 데이터로 재생기를 만든다(원본 생성자의 `Load`).
    #[must_use]
    pub fn new(data: &FrameAnimationData) -> Self {
        Self {
            timeline: data.timeline(),
            time_ms: 0,
        }
    }

    /// 타임라인(프레임 지연 목록)을 그대로 본다.
    #[must_use]
    pub fn timeline(&self) -> &Timeline {
        &self.timeline
    }

    /// 한 바퀴 길이(ms).
    #[must_use]
    pub fn length(&self) -> u64 {
        self.timeline.length()
    }

    /// 현재 재생 시각(ms, `0..length`).
    #[must_use]
    pub fn time(&self) -> u64 {
        self.time_ms
    }

    /// 시각을 옮긴다(길이로 나눈 나머지).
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

    /// 처음으로 되돌린다(원본 `Reset`).
    pub fn reset(&mut self) {
        self.time_ms = 0;
    }

    /// 다음/이전 프레임으로 이동한다(프레임 이동 버튼).
    ///
    /// `direction > 0`이면 다음 프레임 시작, `< 0`이면 이전 프레임 시작이다.
    /// 프레임이 없으면 아무것도 하지 않는다.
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

    /// 지금 그릴 프레임 상태(프레임이 없으면 `None`).
    #[must_use]
    pub fn cursor(&self, data: &FrameAnimationData) -> Option<FrameCursor> {
        let (index, progress) = self.timeline.position(self.time_ms)?;
        let frame = data.frames.get(index)?;
        Some(FrameCursor {
            index,
            progress,
            alpha: frame.alpha_at(progress),
        })
    }
}

/// 한 프레임의 키 정보(원본 `KeyFrame`) — GIF 타임라인 계산에 쓴다.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeyFrame {
    /// 표시 시간(ms).
    pub length: u32,
    /// 알파가 변하는가(`a0 != a1`).
    pub animated: bool,
}

/// 프레임 애니메이션 데이터 — 원본 `FrameAnimationData`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FrameAnimationData {
    frames: Vec<Frame>,
}

impl FrameAnimationData {
    /// 프레임 목록으로 만든다. 비어 있으면 `None`(원본도 `null`).
    #[must_use]
    pub fn new(frames: Vec<Frame>) -> Option<Self> {
        if frames.is_empty() {
            None
        } else {
            Some(Self { frames })
        }
    }

    /// 프레임들.
    #[must_use]
    pub fn frames(&self) -> &[Frame] {
        &self.frames
    }

    /// 프레임 수.
    #[must_use]
    pub fn len(&self) -> usize {
        self.frames.len()
    }

    /// 프레임이 없는가.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.frames.is_empty()
    }

    /// 한 바퀴 길이(ms).
    #[must_use]
    pub fn total_delay(&self) -> u64 {
        self.timeline().length()
    }

    /// 누적 타임라인.
    #[must_use]
    pub fn timeline(&self) -> Timeline {
        Timeline::new(self.frames.iter().map(|frame| frame.delay))
    }

    /// 모든 프레임을 감싸는 사각형(원본 `GetBound`).
    #[must_use]
    pub fn bound(&self) -> Option<FrameRect> {
        let mut frames = self.frames.iter();
        let first = frames.next()?.rect();
        let (mut left, mut top) = (i64::from(first.left), i64::from(first.top));
        let (mut right, mut bottom) = (first.right_i64(), first.bottom_i64());
        for frame in frames {
            let rect = frame.rect();
            left = left.min(i64::from(rect.left));
            top = top.min(i64::from(rect.top));
            right = right.max(rect.right_i64());
            bottom = bottom.max(rect.bottom_i64());
        }
        Some(FrameRect {
            left: clamp_i32(left),
            top: clamp_i32(top),
            width: clamp_i32(right.saturating_sub(left)),
            height: clamp_i32(bottom.saturating_sub(top)),
        })
    }

    /// 키 프레임 목록(원본 `GetKeyFrames`).
    #[must_use]
    pub fn key_frames(&self) -> Vec<KeyFrame> {
        self.frames
            .iter()
            .map(|frame| KeyFrame {
                length: frame.delay_ms(),
                animated: frame.a0 != frame.a1,
            })
            .collect()
    }

    /// GIF/APNG 캡처 타임라인 — 원본 `AnimationRecoder.GetGifTimeLine`의 `FrameAnimator` 분기.
    ///
    /// * 알파가 변하는 프레임은 `preferred_delay`(ms)로 잘게 나눈다(남는 시간은 앞 조각에 더한다).
    /// * 정지 프레임은 `max_frame_delay`가 있으면 그 값으로 나누고, 없으면 통째로 한 장이다.
    #[must_use]
    pub fn gif_timeline(&self, preferred_delay: u32, max_frame_delay: Option<u32>) -> Vec<u32> {
        gif_timeline(&self.key_frames(), preferred_delay, max_frame_delay)
    }

    /// 이미지 안 노드(`inner`)에서 프레임 애니메이션을 읽는다.
    ///
    /// `inner`가 비면 이미지 루트다. 노드가 `UOL`이면 따라간다. 프레임이 하나도 없으면 `None`.
    #[must_use]
    pub fn from_image(
        image: &WzImage,
        inner: &str,
        options: &FrameOptions,
        links: &mut dyn FrameLinks,
    ) -> Option<Self> {
        let frames = collect_frames(image, None, inner, options, links, 0)?;
        Self::new(frames)
    }

    /// 캔버스 노드 하나를 한 장짜리 애니메이션으로(원본 `CreateFromPngNode`).
    #[must_use]
    pub fn from_png_node(image: &WzImage, inner: &str) -> Option<Self> {
        let node = find(image, inner)?;
        let target = resolve_placeholder(image, node, inner, 0, &mut NoLinks)?;
        let frame = target.frame?;
        Self::new(vec![frame])
    }
}

/// 키 프레임 목록에서 GIF 타임라인을 만든다(원본 `GetGifTimeLine`).
#[must_use]
pub fn gif_timeline(
    key_frames: &[KeyFrame],
    preferred_delay: u32,
    max_frame_delay: Option<u32>,
) -> Vec<u32> {
    let preferred = preferred_delay.max(1);
    let max_delay = max_frame_delay.map(|value| value.max(preferred));
    let mut timeline: Vec<u32> = Vec::new();
    for key in key_frames {
        let length = key.length;
        match (key.animated, max_delay) {
            (true, _) => {
                let mut remaining = length;
                while remaining > 0 {
                    if remaining >= preferred {
                        timeline.push(preferred);
                        remaining -= preferred;
                    } else {
                        match timeline.last_mut() {
                            Some(last) => *last = last.saturating_add(remaining),
                            // 첫 프레임이 최소 간격보다 짧아도 버리지 않는다.
                            None => timeline.push(remaining),
                        }
                        remaining = 0;
                    }
                }
            }
            (false, Some(max)) => {
                let mut remaining = length;
                while remaining > 0 {
                    if remaining >= max {
                        timeline.push(max);
                        remaining -= max;
                    } else {
                        timeline.push(remaining);
                        remaining = 0;
                    }
                }
            }
            (false, None) => timeline.push(length),
        }
    }
    timeline
}

/// 프레임 수집 결과 — 링크를 따라간 대상.
struct Resolved<'a> {
    /// 실제 캔버스 노드(같은 이미지 안).
    canvas_node: &'a WzNode,
    /// 메타데이터를 읽을 노드(자리표시자면 자리표시자 자신).
    meta_node: &'a WzNode,
    /// 캔버스가 든 이미지 경로(`None`이면 기준 이미지).
    image: Option<String>,
    /// 캔버스 노드 경로.
    path: String,
    /// 다른 이미지 링크라 조회기가 프레임을 만들었는가(못 풀면 프레임이 없다).
    frame: Option<Frame>,
    /// `_outlink`/`source` 자리표시자인가 — 풀지 못하면 1×1 자리표시자를 그리지 않는다.
    outlink: bool,
}

/// `inner` 노드를 찾는다(빈 경로는 루트).
fn find<'a>(image: &'a WzImage, inner: &str) -> Option<&'a WzNode> {
    let inner = inner.trim_matches('/');
    if inner.is_empty() {
        Some(&image.root)
    } else {
        image.root.find_path(inner)
    }
}

/// 노드가 캔버스인가(또는 캔버스 자식을 가졌는가).
fn canvas_of(node: &WzNode) -> Option<&WzCanvas> {
    match &node.value {
        WzValue::Canvas(canvas) => Some(canvas),
        _ => node.children.iter().find_map(|child| match &child.value {
            WzValue::Canvas(canvas) => Some(canvas),
            _ => None,
        }),
    }
}

fn int_of(node: Option<&WzNode>) -> Option<i32> {
    node.and_then(read_int)
}

fn vector_of(node: Option<&WzNode>) -> Option<(i32, i32)> {
    match node.map(|node| &node.value) {
        Some(WzValue::Vector { x, y }) => Some((*x, *y)),
        _ => None,
    }
}

fn string_of(node: Option<&WzNode>) -> Option<&str> {
    match node.map(|node| &node.value) {
        Some(WzValue::String(text)) => Some(text.as_str()),
        _ => None,
    }
}

/// 프레임 `delay`(원본 `Math.Abs(delay)`, 0/없음 → 120).
fn delay_of(node: &WzNode) -> i32 {
    let value = int_of(node.find("delay")).unwrap_or(0);
    let absolute = value.checked_abs().unwrap_or(i32::MAX);
    if absolute == 0 {
        DEFAULT_FRAME_DELAY
    } else {
        absolute
    }
}

fn clamp_alpha(value: i32) -> u8 {
    u8::try_from(value.clamp(0, 255)).unwrap_or(0)
}

fn clamp_i32(value: i64) -> i32 {
    i32::try_from(value).unwrap_or(if value < 0 { i32::MIN } else { i32::MAX })
}

/// 상대 경로(`../stand/0`)를 `base` 노드 기준으로 푼다(`base`의 **부모** 기준).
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

/// 이미지 루트 기준 경로(`stand/0/canvas`, `/a/b`, `..` 포함)를 정규화한다.
fn resolve_from_root(url: &str) -> Option<String> {
    let mut parts: Vec<&str> = Vec::new();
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

/// `UOL` 사슬과 `_inlink`를 같은 이미지 안에서 따라간다(원본은 부모 포인터로 한다).
///
/// `_outlink`(다른 이미지)는 [`FrameLinks`]에게 묻는다. 결과는 캔버스 노드와
/// 메타데이터 노드를 함께 준다.
fn resolve_placeholder<'a>(
    image: &'a WzImage,
    node: &'a WzNode,
    path: &str,
    depth: usize,
    links: &mut dyn FrameLinks,
) -> Option<Resolved<'a>> {
    if depth > MAX_LINK_HOPS {
        return None;
    }
    let mut current = node;
    let mut current_path = path.to_owned();
    // `UOL` 사슬을 먼저 따라간다(원본 `while (frameNode.Value is Wz_Uol)`).
    for _ in 0..MAX_LINK_HOPS {
        let WzValue::Uol(url) = &current.value else {
            break;
        };
        let target = resolve_relative(&current_path, url)?;
        current = find(image, &target)?;
        current_path = target;
    }
    // `_outlink`(다른 이미지)과 `source`는 조회기에게 묻는다(원본 `findNode`).
    if let Some(url) =
        string_of(current.find("_outlink")).or_else(|| string_of(current.find("source")))
    {
        let frame = links.outlink_frame(url);
        return Some(Resolved {
            canvas_node: current,
            meta_node: current,
            image: None,
            path: current_path,
            frame,
            outlink: true,
        });
    }
    // `_inlink`는 **이미지 루트 기준** 경로다(원본 `img.Node.FindNodeByPath(path.Split('/'))`).
    if let Some(url) = string_of(current.find("_inlink"))
        && let Some(target) = resolve_from_root(url)
        && let Some(target_node) = find(image, &target)
    {
        let inner = resolve_placeholder(image, target_node, &target, depth + 1, links)?;
        return Some(Resolved {
            meta_node: current,
            ..inner
        });
    }
    Some(Resolved {
        canvas_node: current,
        meta_node: current,
        image: None,
        path: current_path,
        frame: None,
        outlink: false,
    })
}

/// `node`를 프레임으로(링크 해석 포함). 캔버스가 없으면 `None`.
///
/// 실제 장비 애니메이션은 프레임이 **부위 이름을 한 겹 더** 가진다
/// (`stand1/0/cape` + `_outlink`). 그때는 링크가 붙은 부위를 먼저 따라가고, 링크가 없으면
/// 부위 디렉터리를 내려가 캔버스를 찾는다. `delay`처럼 부위에 없는 메타데이터는 프레임
/// 노드에서 가져온다.
pub(crate) fn frame_at(
    image: &WzImage,
    node: &WzNode,
    path: &str,
    links: &mut dyn FrameLinks,
) -> Option<Frame> {
    frame_at_depth(image, node, path, links, 0)
}

fn frame_at_depth(
    image: &WzImage,
    node: &WzNode,
    path: &str,
    links: &mut dyn FrameLinks,
    depth: usize,
) -> Option<Frame> {
    if depth > MAX_LINK_HOPS {
        return None;
    }
    let resolved = resolve_placeholder(image, node, path, 0, links)?;
    if let Some(mut frame) = resolved.frame {
        if node.find("delay").is_some() {
            frame.delay = delay_of(node);
        }
        return Some(frame);
    }
    if resolved.outlink {
        // 풀지 못한 다른 이미지 링크 — 자리표시자(1×1)를 프레임으로 쓰지 않는다.
        return None;
    }

    // 링크가 붙은 부위를 먼저 따라간다(`cape`가 1×1 자리표시자 + `_outlink`인 실제 모양).
    // 자리표시자를 먼저 집으면 1×1만 그리게 된다.
    for child in &resolved.canvas_node.children {
        if child.name == "delay" || !is_link_node(child) {
            continue;
        }
        let child_path = join(&resolved.path, &child.name);
        if let Some(mut frame) = frame_at_depth(image, child, &child_path, links, depth + 1) {
            if node.find("delay").is_some() {
                frame.delay = delay_of(node);
            }
            return Some(frame);
        }
    }
    if canvas_of(resolved.canvas_node).is_some() {
        return Frame::from_node_with_meta(
            resolved.canvas_node,
            resolved.meta_node,
            resolved.image,
            resolved.path,
        );
    }
    // 링크가 없는 부위 디렉터리(예: `stand2/0/cape`)는 캔버스를 찾을 때까지 내려간다.
    for child in &resolved.canvas_node.children {
        if child.name == "delay" {
            continue;
        }
        let child_path = join(&resolved.path, &child.name);
        if let Some(mut frame) = frame_at_depth(image, child, &child_path, links, depth + 1) {
            if node.find("delay").is_some() {
                frame.delay = delay_of(node);
            }
            return Some(frame);
        }
    }
    None
}

/// 노드가 링크(`UOL`·`_inlink`·`_outlink`·`source`)를 가졌는가.
fn is_link_node(node: &WzNode) -> bool {
    matches!(node.value, WzValue::Uol(_))
        || ["_inlink", "_outlink", "source"]
            .iter()
            .any(|name| string_of(node.find(name)).is_some())
}

/// 프레임 목록을 모은다(원본 `FrameAnimationData.CreateFromNode`).
fn collect_frames(
    image: &WzImage,
    image_key: Option<&str>,
    inner: &str,
    options: &FrameOptions,
    links: &mut dyn FrameLinks,
    depth: usize,
) -> Option<Vec<Frame>> {
    if depth > MAX_LINK_HOPS {
        return None;
    }
    let node = find(image, inner)?;
    // 애니메이션 노드 자체가 UOL이면 대상으로 옮긴다.
    let node = match &node.value {
        WzValue::Uol(url) => {
            let target = resolve_relative(inner, url)?;
            return collect_frames(image, image_key, &target, options, links, depth + 1);
        }
        _ => node,
    };

    // 캔버스 하나(또는 링크 자리표시자)면 한 장짜리다.
    //
    // **숫자 프레임(`0`,`1`,…)이 있으면 애니메이션이다** — `Map/Back/*.img/back`처럼 프레임이
    // 캔버스 자식인 경우, 캔버스 자식이 있다고 한 장으로 보면 21프레임짜리 배경이 1×1 한 장이
    // 된다(원본은 `frameNode.Value is Wz_Png`로 판정하므로 이 노드는 애니메이션이다).
    let linked = node.find("_inlink").is_some()
        || node.find("_outlink").is_some()
        || node.find("source").is_some();
    let own_canvas = matches!(node.value, WzValue::Canvas(_));
    let single_canvas = own_canvas || (canvas_of(node).is_some() && node.find("0").is_none());
    if linked || single_canvas {
        let mut frame = frame_at(image, node, inner, links)?;
        frame.image = image_key.map(str::to_owned).or(frame.image);
        return Some(vec![frame]);
    }

    let mut frames = Vec::new();
    if options.scan_all_children {
        for child in &node.children {
            let child_path = join(inner, &child.name);
            if let Some(frame) = frame_at(image, child, &child_path, links) {
                frames.push(frame);
            }
            if frames.len() >= options.max_frames {
                break;
            }
        }
        return (!frames.is_empty()).then_some(frames);
    }

    // `0` 아래가 다시 디렉터리면 그 안이 프레임 목록이다(합성·일부 배포 구조).
    // 단, 확장 객체(Object)는 값이 `None`이고 자식이 그 속성들이라 **캔버스 자식이 있으면
    // 프레임**이다(합성 픽스처의 `stand/0`이 그 모양이다).
    let first = node.find("0")?;
    // `0` 아래가 **다시 `0`을 가진 디렉터리**일 때만 한 겹 들어간다. 프레임이 부위 이름을
    // 가진 모양(`0/cape`)은 여기서 들어가지 않고 프레임으로 읽는다([`frame_at`]).
    let nested = !matches!(first.value, WzValue::Uol(_))
        && matches!(
            first.value,
            WzValue::None | WzValue::Image(_) | WzValue::MsImage(_)
        )
        && canvas_of(first).is_none()
        && first.find("0").is_some();
    if nested {
        return collect_frames(
            image,
            image_key,
            &join(inner, "0"),
            options,
            links,
            depth + 1,
        );
    }

    let mut index = 0_usize;
    while frames.len() < options.max_frames {
        let frame_path = join(inner, &index.to_string());
        let Some(child) = find(image, &frame_path) else {
            break;
        };
        let Some(mut frame) = frame_at(image, child, &frame_path, links) else {
            // 원본은 캔버스가 아닌 프레임에서 멈춘다.
            break;
        };
        frame.image = image_key.map(str::to_owned).or(frame.image);
        frames.push(frame);
        index += 1;
    }
    (!frames.is_empty()).then_some(frames)
}

fn join(parent: &str, name: &str) -> String {
    if parent.is_empty() {
        name.to_owned()
    } else {
        format!("{parent}/{name}")
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;

    fn canvas(width: i32, height: i32) -> WzNode {
        WzNode {
            name: "canvas".to_owned(),
            value: WzValue::Canvas(WzCanvas {
                width,
                height,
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

    fn frame_node(index: usize, delay: i32, origin: (i32, i32)) -> WzNode {
        dir(
            &index.to_string(),
            vec![
                WzNode {
                    name: "origin".to_owned(),
                    value: WzValue::Vector {
                        x: origin.0,
                        y: origin.1,
                    },
                    children: Vec::new(),
                },
                int("delay", delay),
                canvas(2, 2),
            ],
        )
    }

    fn anim(name: &str, frames: Vec<WzNode>) -> WzNode {
        dir(name, frames)
    }

    #[test]
    fn frame_reads_metadata_and_defaults_delay() {
        let node = dir(
            "0",
            vec![
                WzNode {
                    name: "origin".to_owned(),
                    value: WzValue::Vector { x: 3, y: 4 },
                    children: Vec::new(),
                },
                int("delay", -250),
                int("a0", 10),
                int("z", 7),
                int("blend", 1),
                canvas(5, 6),
            ],
        );
        let frame = Frame::from_node(&node, None, "stand/0".to_owned()).unwrap();
        assert_eq!(frame.delay, 250, "음수 지연은 절댓값(원본 Math.Abs)");
        assert_eq!(frame.origin, (3, 4));
        assert_eq!(frame.a0, 10);
        assert_eq!(frame.a1, 10, "a1이 없으면 a0을 쓴다");
        assert_eq!(frame.z, 7);
        assert!(frame.blend);
        assert_eq!(frame.rect().left, -3);
        assert_eq!(frame.rect().width, 5);
        assert_eq!(frame.rb, (5, 6), "rb 기본값은 캔버스 크기");

        let no_delay = dir("0", vec![canvas(1, 1)]);
        assert_eq!(
            Frame::from_node(&no_delay, None, "0".to_owned())
                .unwrap()
                .delay,
            DEFAULT_FRAME_DELAY
        );
        let zero = dir("0", vec![int("delay", 0), canvas(1, 1)]);
        assert_eq!(
            Frame::from_node(&zero, None, "0".to_owned()).unwrap().delay,
            DEFAULT_FRAME_DELAY
        );
    }

    #[test]
    fn timeline_matches_frame_animator_boundaries() {
        let timeline = Timeline::new([100, 200, 50]);
        assert_eq!(timeline.length(), 350);
        assert_eq!(timeline.position(0), Some((0, 0.0)));
        assert_eq!(timeline.position(99), Some((0, 0.99)));
        // 경계와 같으면 뒤 프레임(원본 BinarySearch는 정의되지 않지만 우리는 뒤로 정했다).
        assert_eq!(timeline.position(100), Some((1, 0.0)));
        assert_eq!(timeline.position(300), Some((2, 0.0)));
        // 한 바퀴를 넘으면 나머지.
        assert_eq!(timeline.position(450), Some((1, 0.0)));
        assert_eq!(
            timeline.position(1000),
            Some((2, 0.0)),
            "1000 % 350 = 300 — 2번 프레임 시작"
        );
    }

    #[test]
    fn zero_length_frames_are_skipped() {
        let timeline = Timeline::new([0, 100, 0, 100]);
        assert_eq!(timeline.position(0), Some((1, 0.0)));
        assert_eq!(timeline.position(99), Some((1, 0.99)));
        // 길이 0인 2번 프레임은 100ms 경계에서 바로 3번으로 넘어간다.
        assert_eq!(timeline.position(100), Some((3, 0.0)));
        let empty = Timeline::new([]);
        assert_eq!(empty.position(10), None);
        let all_zero = Timeline::new([0, 0]);
        assert_eq!(all_zero.position(10), Some((1, 0.0)));
    }

    #[test]
    fn alpha_lerp_truncates_like_cast() {
        let mut node = dir("0", vec![int("a0", 255), int("a1", 0), canvas(1, 1)]);
        node.children.push(int("delay", 100));
        let frame = Frame::from_node(&node, None, "0".to_owned()).unwrap();
        assert_eq!(frame.alpha_at(0.0), 255);
        assert_eq!(frame.alpha_at(0.5), 127, "127.5는 절단");
        assert_eq!(frame.alpha_at(1.0), 0);
        assert_eq!(frame.alpha_at(2.0), 0, "진행도는 0..1로 자른다");
    }

    #[test]
    fn animator_advances_and_steps() {
        let data = FrameAnimationData::new(vec![
            Frame::from_node(&frame_node(0, 100, (0, 0)), None, "0".to_owned()).unwrap(),
            Frame::from_node(&frame_node(1, 100, (0, 0)), None, "1".to_owned()).unwrap(),
            Frame::from_node(&frame_node(2, 100, (0, 0)), None, "2".to_owned()).unwrap(),
        ])
        .unwrap();
        let mut animator = FrameAnimator::new(&data);
        assert_eq!(animator.length(), 300);
        animator.advance(150);
        assert_eq!(animator.cursor(&data).unwrap().index, 1);
        animator.advance(200);
        assert_eq!(animator.time(), 50, "길이로 나눈 나머지");
        animator.seek(100);
        assert_eq!(animator.cursor(&data).unwrap().index, 1);
        animator.step(1);
        assert_eq!(animator.time(), 200);
        animator.step(-1);
        assert_eq!(animator.time(), 100);
        animator.step(-1);
        assert_eq!(animator.time(), 0);
        animator.step(-1);
        assert_eq!(animator.time(), 200, "처음에서 뒤로 가면 마지막 프레임");
        animator.reset();
        assert_eq!(animator.time(), 0);
    }

    #[test]
    fn gif_timeline_port() {
        // 알파가 변하는 250ms 프레임은 20ms씩 12조각, 남는 10ms는 앞 조각에 더해진다.
        let frames = vec![
            KeyFrame {
                length: 250,
                animated: true,
            },
            KeyFrame {
                length: 100,
                animated: false,
            },
        ];
        let timeline = gif_timeline(&frames, 20, None);
        assert_eq!(timeline.len(), 13);
        assert_eq!(
            timeline.iter().map(|value| u64::from(*value)).sum::<u64>(),
            350
        );
        assert_eq!(timeline[11], 30, "남는 시간은 앞 조각에 더한다");
        // 정지 프레임을 30ms로 쪼갠다.
        let split = gif_timeline(&frames, 20, Some(30));
        assert_eq!(
            split.iter().map(|value| u64::from(*value)).sum::<u64>(),
            350
        );
        assert!(split.ends_with(&[30, 10]));
        // 첫 프레임이 최소 간격보다 짧아도 버리지 않는다.
        let short = gif_timeline(
            &[KeyFrame {
                length: 5,
                animated: true,
            }],
            20,
            None,
        );
        assert_eq!(short, vec![5]);
    }

    fn image_from(root: WzNode) -> WzImage {
        // 테스트는 픽셀을 쓰지 않는다 — 노드 트리만 있으면 된다.
        WzImage::from_root_for_test(root)
    }

    #[test]
    fn collects_frames_with_uol_and_stops_at_bad_frame() {
        let root = dir(
            "Test.img",
            vec![anim(
                "stand",
                vec![
                    frame_node(0, 100, (1, 2)),
                    WzNode {
                        name: "1".to_owned(),
                        value: WzValue::Uol("../stand/0".to_owned()),
                        children: Vec::new(),
                    },
                    dir("2", vec![dir("not_canvas", Vec::new())]),
                    frame_node(3, 100, (0, 0)),
                ],
            )],
        );
        let image = image_from(root);
        let data =
            FrameAnimationData::from_image(&image, "stand", &FrameOptions::default(), &mut NoLinks)
                .unwrap();
        // 1번 UOL은 0번 프레임을 다시 보여 주고, 2번에서 멈춘다(원본 break).
        assert_eq!(data.len(), 2);
        assert_eq!(data.frames()[1].origin, (1, 2));
        assert_eq!(data.total_delay(), 200);
    }

    #[test]
    fn collects_nested_zero_directory() {
        let root = dir(
            "Test.img",
            vec![anim(
                "stand",
                vec![dir(
                    "0",
                    vec![frame_node(0, 50, (0, 0)), frame_node(1, 60, (0, 0))],
                )],
            )],
        );
        let image = image_from(root);
        let data =
            FrameAnimationData::from_image(&image, "stand", &FrameOptions::default(), &mut NoLinks)
                .unwrap();
        assert_eq!(data.len(), 2);
        assert_eq!(data.total_delay(), 110);
    }

    #[test]
    fn scan_all_children_reads_named_frames() {
        let root = dir(
            "Test.img",
            vec![anim(
                "0",
                vec![
                    frame_node(0, 0, (0, 0)),
                    dir("body", Vec::new()),
                    frame_node(1, 0, (0, 0)),
                ],
            )],
        );
        let image = image_from(root);
        let data = FrameAnimationData::from_image(
            &image,
            "0",
            &FrameOptions {
                scan_all_children: true,
                ..FrameOptions::default()
            },
            &mut NoLinks,
        )
        .unwrap();
        assert_eq!(data.len(), 2);
    }

    #[test]
    fn inlink_uses_placeholder_metadata_and_target_canvas() {
        let root = dir(
            "Test.img",
            vec![anim(
                "stand",
                vec![
                    frame_node(0, 100, (5, 6)),
                    dir(
                        "1",
                        vec![
                            int("delay", 250),
                            WzNode {
                                name: "_inlink".to_owned(),
                                value: WzValue::String("stand/0/canvas".to_owned()),
                                children: Vec::new(),
                            },
                            WzNode {
                                name: "canvas".to_owned(),
                                value: WzValue::Canvas(WzCanvas {
                                    width: 1,
                                    height: 1,
                                    format: 2,
                                    scale: 0,
                                    pages: 0,
                                    unknown1: 0,
                                    data_offset: 0,
                                    data_length: 0,
                                }),
                                children: Vec::new(),
                            },
                        ],
                    ),
                ],
            )],
        );
        let image = image_from(root);
        let data =
            FrameAnimationData::from_image(&image, "stand", &FrameOptions::default(), &mut NoLinks)
                .unwrap();
        assert_eq!(data.len(), 2);
        let frame = &data.frames()[1];
        assert_eq!(
            (frame.width(), frame.height()),
            (2, 2),
            "실제 그림은 링크 대상"
        );
        assert_eq!(frame.delay, 250, "지연은 자리표시자 노드 값");
    }

    #[test]
    fn outlink_uses_resolver() {
        struct OneLink;
        impl FrameLinks for OneLink {
            fn outlink_frame(&mut self, url: &str) -> Option<Frame> {
                if url != "Other/x.img/icon" {
                    return None;
                }
                let node = frame_node(0, 70, (2, 3));
                Frame::from_node(&node, Some("Other/x.img".to_owned()), "icon".to_owned())
            }
        }
        let root = dir(
            "Test.img",
            vec![anim(
                "stand",
                vec![dir(
                    "0",
                    vec![
                        WzNode {
                            name: "_outlink".to_owned(),
                            value: WzValue::String("Other/x.img/icon".to_owned()),
                            children: Vec::new(),
                        },
                        canvas(1, 1),
                    ],
                )],
            )],
        );
        let image = image_from(root);
        let data =
            FrameAnimationData::from_image(&image, "stand", &FrameOptions::default(), &mut OneLink)
                .unwrap();
        assert_eq!(data.len(), 1);
        assert_eq!(data.frames()[0].delay, 70);
        assert_eq!(data.frames()[0].image.as_deref(), Some("Other/x.img"));
        // 링크를 못 풀면 프레임이 없다(자리표시자 1×1을 그리지 않는다).
        assert!(
            FrameAnimationData::from_image(&image, "stand", &FrameOptions::default(), &mut NoLinks)
                .is_none()
        );
    }

    /// `Map/Back/*.img/back` 모양 — 애니메이션 노드의 **캔버스 자식**이 곧 프레임이다.
    /// 캔버스 자식이 있다고 한 장으로 보면 21프레임 배경이 1×1 한 장이 된다.
    #[test]
    fn canvas_children_with_numeric_names_are_frames() {
        struct Links;
        impl FrameLinks for Links {
            fn outlink_frame(&mut self, url: &str) -> Option<Frame> {
                let node = dir(
                    "frame",
                    vec![
                        int("z", 0),
                        WzNode {
                            name: "canvas".to_owned(),
                            value: WzValue::Canvas(WzCanvas {
                                width: 4,
                                height: 3,
                                format: 2,
                                scale: 0,
                                pages: 0,
                                unknown1: 0,
                                data_offset: 0,
                                data_length: 0,
                            }),
                            children: Vec::new(),
                        },
                    ],
                );
                let _ = url;
                Frame::from_node(&node, Some("_Canvas/x.img".to_owned()), "frame".to_owned())
            }
        }
        let placeholder = |index: usize| WzNode {
            name: index.to_string(),
            value: WzValue::Canvas(WzCanvas {
                width: 1,
                height: 1,
                format: 2,
                scale: 0,
                pages: 0,
                unknown1: 0,
                data_offset: 0,
                data_length: 0,
            }),
            children: vec![WzNode {
                name: "_outlink".to_owned(),
                value: WzValue::String(format!("Map/Back/_Canvas/x.img/back/{index}")),
                children: Vec::new(),
            }],
        };
        let root = dir(
            "x.img",
            vec![anim(
                "back",
                vec![placeholder(0), placeholder(1), placeholder(2)],
            )],
        );
        let image = image_from(root);
        let data =
            FrameAnimationData::from_image(&image, "back", &FrameOptions::default(), &mut Links)
                .expect("프레임 3장");
        assert_eq!(data.len(), 3);
        assert_eq!(
            (data.frames()[0].width(), data.frames()[0].height()),
            (4, 3)
        );
        // 링크를 못 풀어도 프레임 수는 3이다(자리표시자를 그리지 않을 뿐이다).
        let empty =
            FrameAnimationData::from_image(&image, "back", &FrameOptions::default(), &mut NoLinks);
        assert!(empty.is_none(), "링크를 못 풀면 그릴 프레임이 없다");
    }

    #[test]
    fn bounds_union_all_frames() {
        let data = FrameAnimationData::new(vec![
            Frame::from_node(&frame_node(0, 100, (1, 1)), None, "0".to_owned()).unwrap(),
            Frame::from_node(&frame_node(1, 100, (0, 0)), None, "1".to_owned()).unwrap(),
        ])
        .unwrap();
        let bound = data.bound().unwrap();
        assert_eq!((bound.left, bound.top), (-1, -1));
        assert_eq!((bound.width, bound.height), (3, 3));
    }
}
