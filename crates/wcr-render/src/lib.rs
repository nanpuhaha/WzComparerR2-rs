//! 렌더 계층: 픽셀 버퍼, 페인터, 씬 그래프, wgpu 디바이스.
//!
//! # 경계 (불변식)
//!
//! * `wcr-wz`(파서)와 `wcr-core`(도메인)에만 의존한다. `wcr-app`은 알지 못한다.
//! * **헤드리스가 가능해야 한다.** 창 없이 [`gpu::GpuContext::headless`]로 디바이스를 만들고
//!   텍스처에 그려 픽셀을 읽는 경로가 골든 테스트의 기반이다.
//! * CPU 경로([`RasterImage`] + [`Painter`])는 `wgpu` 없이(`--no-default-features`)도 동작한다.
//!
//! # 이식 지점
//!
//! * MAP-01~MAP-14, AVT-01~05, ANI-01~04: `docs/feature-map.md` §5-D~E.

#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

pub mod audio;
pub mod capture;
pub mod compare;
pub mod map;
pub mod painter;
pub mod scene;
pub mod shader;
pub mod tooltip;

#[cfg(feature = "gpu")]
pub mod gpu;

pub use audio::{
    AudioClip, AudioEngine, AudioError, AudioFormat, ClipInfo, PlaybackState, decode_clip,
    decode_pcm_wav, to_device_format,
};
pub use capture::{
    CaptureError, ComposeOptions, Layer, capture_animation, capture_merged, capture_multi,
    capture_png_sequence, compose, compose_at, gif_alpha_mix,
};
pub use compare::{CompareOptions, change_color, paint_compare};
pub use map::{
    MapCamera, MapViewOptions, MapViewStats, MinimapOptions, SpriteFrame, SpriteSequence,
    SpriteSource, render_map, render_minimap,
};
pub use painter::{Painter, RasterImage, Rect};
pub use scene::{Scene, SceneLayer};
pub use tooltip::{AbGlyphSource, GlyphSource, PaintOptions, Rgba8Image, paint_card};
