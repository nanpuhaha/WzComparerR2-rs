//! 애니메이션 런타임 (ANI-01~04).
//!
//! * [`frames`] — 캔버스 프레임 애니메이션(원본 `Frame`·`FrameAnimationData`·`FrameAnimator`)와
//!   GIF/APNG 캡처 타임라인(원본 `GetGifTimeLine`).
//! * [`multi`] — 멀티프레임(여러 부위를 한 프레임에 겹쳐 그리는) 애니메이션과 클립 옵션
//!   (원본 `MultiFrameAnimationData`·`MultiFrameAnimator`·`AnimationClipOptions`).
//! * [`overlay`] — 두 애니메이션을 시간·위치·알파를 어긋나게 겹치는 계획(원본
//!   `FrameAnimationData.MergeAnimationData`). 픽셀 합성은 `wcr-render::capture`가 한다.
//! * [`spine`] — Spine 2.x JSON / 4.x JSON·바이너리 판독, 애틀러스, 타임라인 포즈 평가.
//!
//! MapRender의 스프라이트 해석(`wcr-app::maprender::Resolver`)은 WZ 노드·캔버스에 붙은
//! 지도 전용 경로라 여기로 옮기지 않았다. ANI-01의 프레임 모델은 뷰어·캡처가 같은 규칙을
//! 쓰도록 이 크레이트에 둔다.

pub mod frames;
pub mod multi;
pub mod overlay;
pub mod spine;

pub use frames::{
    DEFAULT_FRAME_DELAY, Frame, FrameAnimationData, FrameAnimator, FrameCursor, FrameLinks,
    FrameOptions, FrameRect, KeyFrame, NoLinks, Timeline, gif_timeline,
};
pub use multi::{AnimationClipOptions, MultiFrameAnimationData, MultiFrameAnimator};
pub use overlay::{AlphaKey, MergedAnimation, MergedFrame, OverlayOptions};
