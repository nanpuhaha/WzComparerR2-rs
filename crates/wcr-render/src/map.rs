//! 맵 합성기 (MAP-01/MAP-03/MAP-04) — 원본 `FrmMapRender2.SceneRendering.cs`의 CPU 대응.
//!
//! WZ에서 읽은 [`MapData`]와 스프라이트 해석기([`SpriteSource`])를 받아 **RGBA8 한 장**으로
//! 그린다. 결정적이라 같은 입력이면 같은 픽셀이 나오고, GPU 없이 테스트할 수 있다. 앱은 이
//! 결과를 텍스처로 올려 보여 주고 같은 버퍼를 PNG로 저장한다.
//!
//! # 그리기 순서 (원본 `MapScene` 컨테이너 순회와 같다)
//!
//! ```text
//! 1. 뒤쪽 배경   back (front == false), Index 순     ← 타일/시차 이동 포함
//! 2. 층 0..7     obj (z, Index 순) → reactor → tile (frame z, Index 순)
//! 3. 비행/생명체  Life(몹·NPC) — 원본 `Fly` 컨테이너
//! 4. 앞쪽 배경   back (front == true), Index 순
//! 5. 효과        파티클·조명 표식(디버그)
//! 6. 디버그      발판 선 · 포탈 표식 · 지도 경계(옵션)
//! ```
//!
//! 원본은 층마다 `Obj` → `Reactor` → `Tile` 순서로 그리고, 생명체는 `Fly` 컨테이너(층 다음,
//! 앞 배경 전)에 있다. 여기서도 그 순서를 지킨다. 배경의 시차 이동은 원본 `GetMeshBack`의 식을
//! 그대로 옮겼다: 스크롤 모드가 아니면 `위치 += 카메라중심 * (100 + rx) / 100`(rx=0이면 화면 고정,
//! -100이면 월드 고정), 스크롤 모드면 `rx * 기준거리 * 시간 / 20000`을 타일 간격으로 나눈 나머지만큼 민다.
//!
//! # Slice 2에서 더한 것
//!
//! * **애니메이션**: 해석기가 [`SpriteSequence`]를 주고, `time_ms` 시점 프레임을 고른다(`delay`,
//!   `a0`→`a1` 알파 보간).
//! * **가산 혼합**: 프레임 `blend`가 켜져 있으면 목적지에 더한다(원본 `BlendState.Additive`).
//! * **몹/NPC·반응기**: 그림을 그리고 통계에 센다. 이동(`BehaviorController`)은 Slice 3다.
//! * **오브젝트 이동**: `moveType`·`moveNode`로 위치·알파·뒤집기를 보정한다.
//! * **미니맵**: [`render_minimap`]이 캔버스와 카메라 사각형을 한 장으로 합성한다.
//! * **`screenMode`**: 비트 2(1024×768)를 실제 화면 크기로 판정한다(원본 `IsBackVisible`).
//!
//! # Slice 3에서 더한 것
//!
//! * **생명체 자세**: `MapViewOptions::life_poses`(`life` 인덱스 → 위치·뒤집기·애니메이션)가 있으면
//!   그 자리에 `stand`/`move`/`jump` 그림을 그린다(없으면 `fly`→`stand` 순으로 물러난다).
//! * **스킬·아바타 미리보기**: `MapViewOptions::previews`를 맨 위에 그린다(MAP-13).
//! * **사다리 디버그**: `show_ladders`가 사다리·줄을 선으로 보여 준다.
//!
//! # 아직 없는 것
//!
//! 스파인, 물·조명 셰이더, 실제 파티클 시스템(MAP-06/05/12 — Slice 4).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use crate::shader::{LightSettings, WaterSettings, spot_falloff};
use wcr_core::Color;
use wcr_core::map::{
    Back, Life, LifeKind, LifePose, MapData, MapRect, MiniMapInfo, Obj, ObjMotion, PatchVisibility,
    Tile, TileMode,
};

use crate::painter::RasterImage;

/// 프레임 `delay`가 없을 때의 기본값(원본 `LoadFrame`과 `FrameAnimator`).
pub const DEFAULT_FRAME_DELAY: u32 = 120;

/// 해석된 스프라이트 한 장.
#[derive(Debug, Clone)]
pub struct SpriteFrame {
    /// 픽셀(여러 배치가 공유할 수 있게 `Arc`).
    pub image: Arc<RasterImage>,
    /// 기준점(원본 프레임의 `origin`) — 이 점이 배치 좌표에 온다.
    pub origin: (i32, i32),
    /// 원본 프레임의 `z`(타일 그리기 순서).
    pub z: i32,
    /// 프레임 알파 시작값(`a0`, 기본 255).
    pub alpha: u8,
    /// 프레임 알파 끝값(`a1`, 기본 `alpha`). `a0 != a1`이면 프레임 안에서 보간한다.
    pub alpha_to: u8,
    /// 가산 혼합(`blend`가 0이 아니면 켜진다 — 원본 `LoadFrame`).
    pub blend: bool,
    /// 오브젝트 이동 정보(그림 세트의 `moveType`).
    pub motion: Option<Arc<ObjMotion>>,
}

impl SpriteFrame {
    /// 그림을 만든다(알파 255, 보통 혼합, 이동 없음).
    #[must_use]
    pub fn new(image: Arc<RasterImage>, origin: (i32, i32)) -> Self {
        Self {
            image,
            origin,
            z: 0,
            alpha: 255,
            alpha_to: 255,
            blend: false,
            motion: None,
        }
    }

    /// 프레임 알파(`a0`→`a1`)를 지정한다.
    #[must_use]
    pub fn with_alpha(mut self, alpha: u8, alpha_to: u8) -> Self {
        self.alpha = alpha;
        self.alpha_to = alpha_to;
        self
    }

    /// 가산 혼합을 켠다.
    #[must_use]
    pub fn with_blend(mut self, blend: bool) -> Self {
        self.blend = blend;
        self
    }

    /// `z`(그리기 순서)를 지정한다.
    #[must_use]
    pub fn with_z(mut self, z: i32) -> Self {
        self.z = z;
        self
    }

    /// 오브젝트 이동을 붙인다.
    #[must_use]
    pub fn with_motion(mut self, motion: Option<Arc<ObjMotion>>) -> Self {
        self.motion = motion;
        self
    }

    /// 프레임 안 진행도(`0..1`)에서의 알파(원본 `FrameAnimator`의 `Lerp(A0, A1, progress)`).
    #[must_use]
    pub fn alpha_at(&self, progress: f32) -> u8 {
        if self.alpha == self.alpha_to {
            return self.alpha;
        }
        let progress = progress.clamp(0.0, 1.0);
        let from = f32::from(self.alpha);
        let to = f32::from(self.alpha_to);
        (from + (to - from) * progress).round().clamp(0.0, 255.0) as u8
    }
}

/// 프레임 묶음(원본 `FrameAnimationData` + `FrameAnimator`).
///
/// 원본은 `delay`를 누적한 타임라인을 만들어 `time_ms % 전체길이`로 프레임을 고르고, 프레임 안
/// 진행도로 `a0`→`a1`을 보간한다. 여기서도 같은 방식이다(결정적).
#[derive(Debug, Clone, Default)]
pub struct SpriteSequence {
    frames: Vec<SpriteFrame>,
    /// 누적 끝 시각(ms). `ends[i]`는 `i`번 프레임이 끝나는 시각이다.
    ends: Vec<u64>,
}

impl SpriteSequence {
    /// 프레임들과 각 `delay`(ms)로 만든다. `delay`가 없거나 0이면 [`DEFAULT_FRAME_DELAY`]다.
    ///
    /// 누적 끝 시각은 `u64`다 — 원본 `FrameAnimator`처럼 `delay` 0을 1ms로 눌러 두면 1ms짜리
    /// 프레임이 생기고, `u32`로 더하다 넘치면 뒤쪽 프레임에 영영 닿지 못한다(프레임 수천 장 ×
    /// `delay` 수만 ms면 실제로 넘친다).
    #[must_use]
    pub fn new(frames: Vec<SpriteFrame>, delays: &[u32]) -> Self {
        let mut ends = Vec::with_capacity(frames.len());
        let mut total = 0_u64;
        for index in 0..frames.len() {
            let delay = delays.get(index).copied().unwrap_or(DEFAULT_FRAME_DELAY);
            let delay = u64::from(if delay == 0 {
                DEFAULT_FRAME_DELAY
            } else {
                delay
            });
            total = total.saturating_add(delay);
            ends.push(total);
        }
        Self { frames, ends }
    }

    /// 한 장짜리(정지 그림).
    #[must_use]
    pub fn single(frame: SpriteFrame) -> Self {
        Self::new(vec![frame], &[DEFAULT_FRAME_DELAY])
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
    pub fn total_duration(&self) -> u64 {
        self.ends.last().copied().unwrap_or(0)
    }

    /// `time_ms` 시점의 프레임(알파를 보간해 돌려준다). 없으면 `None`.
    #[must_use]
    pub fn pick(&self, time_ms: u32) -> Option<SpriteFrame> {
        if self.frames.is_empty() {
            return None;
        }
        let total = self.total_duration();
        if total == 0 {
            return self.frames.first().cloned();
        }
        let time = u64::from(time_ms) % total;
        let index = self.ends.iter().position(|end| time < *end)?;
        let start = if index == 0 { 0 } else { self.ends[index - 1] };
        let length = self.ends[index].saturating_sub(start).max(1);
        let progress = (time - start) as f32 / length as f32;
        let mut frame = self.frames[index].clone();
        frame.alpha = frame.alpha_at(progress);
        frame.alpha_to = frame.alpha;
        Some(frame)
    }
}

/// 스프라이트 키 → 그림. 앱이 WZ에서 읽어 캐시한다(테스트는 단색 그림을 준다).
pub trait SpriteSource {
    /// `key`의 `time_ms` 시점 프레임. 없으면 `None`(그 항목은 건너뛰고 통계에 남는다).
    fn frame(&mut self, key: &str, time_ms: u32) -> Option<SpriteFrame>;
}

/// 카메라(원본 `Camera`의 이동·확대 부분).
#[derive(Debug, Clone, PartialEq)]
pub struct MapCamera {
    center: (f32, f32),
    zoom: f32,
    width: u32,
    height: u32,
    world: MapRect,
    clamp: bool,
}

/// 확대 허용 범위(원본은 1.1^zoomLevel, 여기서는 연속 값).
///
/// 하한이 0.1이면 5830px 폭의 실제 맵(헤네시스)이 583px보다 좁은 패널에서 `fit_all`로도
/// 다 들어오지 않는다(400px 패널은 0.069배가 필요하다). 그래서 0.02까지 허용한다.
pub const MIN_ZOOM: f32 = 0.02;
/// 확대 허용 범위.
pub const MAX_ZOOM: f32 = 4.0;

impl MapCamera {
    /// 월드를 화면에 맞춘다(중심 = 월드 중심, 배율 1). 월드가 비었으면 (0,0) 중심.
    #[must_use]
    pub fn fit(world: MapRect, width: u32, height: u32) -> Self {
        let center = if world.is_empty() {
            (0.0, 0.0)
        } else {
            world.center()
        };
        Self {
            center,
            zoom: 1.0,
            width,
            height,
            world,
            clamp: true,
        }
    }

    /// 지도 전체가 화면에 들어오게 맞춘다(경계가 비었으면 [`MapCamera::fit`]과 같다).
    ///
    /// 원본은 배율을 사용자가 고르지만, 미리보기는 처음에 지도 전체가 보이는 편이 낫다.
    /// 너무 작은 지도를 늘리지는 않는다(최대 1배).
    #[must_use]
    pub fn fit_all(world: MapRect, width: u32, height: u32) -> Self {
        let mut camera = Self::fit(world, width, height);
        if !world.is_empty() {
            let zoom_x = if world.width() > 0 {
                width.max(1) as f32 / world.width() as f32
            } else {
                f32::INFINITY
            };
            let zoom_y = if world.height() > 0 {
                height.max(1) as f32 / world.height() as f32
            } else {
                f32::INFINITY
            };
            let zoom = zoom_x.min(zoom_y);
            camera.zoom = if zoom.is_finite() {
                zoom.clamp(MIN_ZOOM, 1.0)
            } else {
                1.0
            };
        }
        camera
    }

    /// 값을 직접 지정한다(배율은 범위로 자르고, 비유한 좌표·배율은 월드 중심으로 돌린다).
    #[must_use]
    pub fn new(center: (f32, f32), zoom: f32, width: u32, height: u32, world: MapRect) -> Self {
        let zoom = if zoom.is_finite() {
            zoom.clamp(MIN_ZOOM, MAX_ZOOM)
        } else {
            1.0
        };
        let fallback = if world.is_empty() {
            (0.0, 0.0)
        } else {
            (
                ((f64::from(world.left) + f64::from(world.right)) / 2.0) as f32,
                ((f64::from(world.top) + f64::from(world.bottom)) / 2.0) as f32,
            )
        };
        let center = (
            if center.0.is_finite() {
                center.0
            } else {
                fallback.0
            },
            if center.1.is_finite() {
                center.1
            } else {
                fallback.1
            },
        );
        Self {
            center,
            zoom,
            width,
            height,
            world,
            clamp: true,
        }
    }

    /// 전체 맵 축소 캡처용 카메라(배율 하한 [`MIN_ZOOM`]과 경계 클램프를 걸지 않는다).
    #[must_use]
    pub fn new_unclamped(
        center: (f32, f32),
        zoom: f32,
        width: u32,
        height: u32,
        world: MapRect,
    ) -> Self {
        let zoom = if zoom.is_finite() && zoom > 0.0 {
            zoom.min(MAX_ZOOM)
        } else {
            MIN_ZOOM
        };
        let fallback = if world.is_empty() {
            (0.0, 0.0)
        } else {
            (
                ((f64::from(world.left) + f64::from(world.right)) / 2.0) as f32,
                ((f64::from(world.top) + f64::from(world.bottom)) / 2.0) as f32,
            )
        };
        let center = (
            if center.0.is_finite() {
                center.0
            } else {
                fallback.0
            },
            if center.1.is_finite() {
                center.1
            } else {
                fallback.1
            },
        );
        Self {
            center,
            zoom,
            width,
            height,
            world,
            clamp: false,
        }
    }

    /// 화면 폭.
    #[must_use]
    pub const fn width(&self) -> u32 {
        self.width
    }

    /// 화면 높이.
    #[must_use]
    pub const fn height(&self) -> u32 {
        self.height
    }

    /// 배율.
    #[must_use]
    pub const fn zoom(&self) -> f32 {
        self.zoom
    }

    /// 월드 중심.
    #[must_use]
    pub const fn center(&self) -> (f32, f32) {
        self.center
    }

    /// 지도 경계.
    #[must_use]
    pub const fn world(&self) -> MapRect {
        self.world
    }

    /// 경계 밖으로 나가지 않게 할 것인가.
    pub fn set_clamp(&mut self, clamp: bool) {
        self.clamp = clamp;
    }

    /// 화면 크기 변경(가능하면 월드 안으로 다시 붙인다).
    pub fn set_viewport(&mut self, width: u32, height: u32) {
        self.width = width.max(1);
        self.height = height.max(1);
        self.clamp_to_world();
    }

    /// 월드 중심을 옮긴다(경계가 켜져 있으면 붙인다).
    pub fn set_center(&mut self, x: f32, y: f32) {
        if !x.is_finite() || !y.is_finite() {
            return;
        }
        self.center = (x, y);
        self.clamp_to_world();
    }

    /// 화면 픽셀만큼 끌어 옮긴다(오른쪽으로 끌면 지도가 오른쪽으로 간다 → 중심은 왼쪽으로).
    pub fn pan_screen(&mut self, dx: f32, dy: f32) {
        if !dx.is_finite() || !dy.is_finite() {
            return;
        }
        let next_x = self.center.0 - dx / self.zoom;
        let next_y = self.center.1 - dy / self.zoom;
        if !next_x.is_finite() || !next_y.is_finite() {
            return;
        }
        self.center = (next_x, next_y);
        self.clamp_to_world();
    }

    /// 배율을 지정한다(커서 아래 월드 점은 유지하지 않는다).
    pub fn set_zoom(&mut self, zoom: f32) {
        if !zoom.is_finite() {
            return;
        }
        self.zoom = zoom.clamp(MIN_ZOOM, MAX_ZOOM);
        self.clamp_to_world();
    }

    /// 화면의 한 점을 고정한 채 배율을 바꾼다(휠 확대).
    pub fn zoom_at(&mut self, screen: (f32, f32), factor: f32) {
        if !screen.0.is_finite() || !screen.1.is_finite() || !factor.is_finite() || factor <= 0.0 {
            return;
        }
        let before = self.screen_to_world(screen.0, screen.1);
        let next_zoom = (self.zoom * factor).clamp(MIN_ZOOM, MAX_ZOOM);
        self.zoom = next_zoom;
        let after = self.screen_to_world(screen.0, screen.1);
        let next_x = self.center.0 + before.0 - after.0;
        let next_y = self.center.1 + before.1 - after.1;
        if next_x.is_finite() && next_y.is_finite() {
            self.center = (next_x, next_y);
        }
        self.clamp_to_world();
    }

    /// 화면 좌표 → 월드.
    #[must_use]
    pub fn screen_to_world(&self, x: f32, y: f32) -> (f32, f32) {
        (
            self.center.0 + (x - self.width as f32 / 2.0) / self.zoom,
            self.center.1 + (y - self.height as f32 / 2.0) / self.zoom,
        )
    }

    /// 월드 좌표 → 화면(소수).
    #[must_use]
    pub fn world_to_screen(&self, x: f32, y: f32) -> (f32, f32) {
        (
            (x - self.center.0) * self.zoom + self.width as f32 / 2.0,
            (y - self.center.1) * self.zoom + self.height as f32 / 2.0,
        )
    }

    /// 지금 보이는 월드 사각형.
    #[must_use]
    pub fn visible_world(&self) -> MapRect {
        let (left, top) = self.screen_to_world(0.0, 0.0);
        let (right, bottom) = self.screen_to_world(self.width as f32, self.height as f32);
        MapRect::new(
            left.floor() as i32,
            top.floor() as i32,
            right.ceil() as i32,
            bottom.ceil() as i32,
        )
    }

    /// 월드 밖으로 나가지 않게 중심을 붙인다(월드가 화면보다 작거나 반올림 역전 시 가운데).
    pub fn clamp_to_world(&mut self) {
        if !self.clamp || self.world.is_empty() {
            return;
        }
        let zoom = f64::from(self.zoom);
        if !zoom.is_finite() || zoom <= 0.0 {
            return;
        }
        let half_w = f64::from(self.width) / 2.0 / zoom;
        let half_h = f64::from(self.height) / 2.0 / zoom;

        let left = f64::from(self.world.left);
        let right = f64::from(self.world.right);
        let min_x = left + half_w;
        let max_x = right - half_w;
        self.center.0 = if min_x >= max_x {
            ((left + right) / 2.0) as f32
        } else {
            let cx = if self.center.0.is_finite() {
                f64::from(self.center.0)
            } else {
                (left + right) / 2.0
            };
            cx.clamp(min_x, max_x) as f32
        };

        let top = f64::from(self.world.top);
        let bottom = f64::from(self.world.bottom);
        let min_y = top + half_h;
        let max_y = bottom - half_h;
        self.center.1 = if min_y >= max_y {
            ((top + bottom) / 2.0) as f32
        } else {
            let cy = if self.center.1.is_finite() {
                f64::from(self.center.1)
            } else {
                (top + bottom) / 2.0
            };
            cy.clamp(min_y, max_y) as f32
        };
    }
}

/// 맵 위에 얹는 미리보기 그림(스킬 이펙트·아바타 등, MAP-13).
///
/// 렌더는 키를 해석하지 않는다 — 앱이 고른 키를 그대로 물어본다([`SpriteSource::frame`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreviewPlacement {
    /// 월드 x(그림 기준점이 온다).
    pub x: i32,
    /// 월드 y.
    pub y: i32,
    /// 스프라이트 키(`Skill/...`, `Mob/...` 등).
    pub key: String,
    /// 좌우 뒤집기.
    pub flip: bool,
    /// 투명도(0~255).
    pub alpha: u8,
}

impl PreviewPlacement {
    /// 그림 하나를 배치한다(불투명, 뒤집지 않음).
    #[must_use]
    pub fn new(key: impl Into<String>, x: i32, y: i32) -> Self {
        Self {
            x,
            y,
            key: key.into(),
            flip: false,
            alpha: 255,
        }
    }
}

/// 파티클 하나(앱이 시뮬레이션한 결과, MAP-06).
#[derive(Debug, Clone, PartialEq)]
pub struct ParticleDraw {
    /// 텍스처 키(앱 해석기 기준).
    pub key: String,
    /// 월드 x.
    pub x: f32,
    /// 월드 y.
    pub y: f32,
    /// 그림 크기(px, 0이면 [`Self::scale`]을 쓴다 — 고전 방식).
    pub size: f32,
    /// 그림 배율(모듈 방식).
    pub scale: f32,
    /// 회전(도).
    pub rotation: f32,
    /// 색(RGBA, 0~1).
    pub color: [f32; 4],
    /// 가산 혼합.
    pub additive: bool,
}

/// 스파인 사각형 하나(앱이 포즈를 평가해 넘긴다, MAP-12).
#[derive(Debug, Clone, PartialEq)]
pub struct SpineDraw {
    /// 페이지 텍스처 키.
    pub key: String,
    /// 월드 좌표 네 꼭짓점(좌상·우상·우하·좌하).
    pub corners: [[f32; 2]; 4],
    /// UV.
    pub uvs: [[f32; 2]; 4],
    /// 색(RGBA, 0~1).
    pub color: [f32; 4],
    /// 가산 혼합.
    pub additive: bool,
}

/// 무엇을 그릴지.
#[derive(Debug, Clone, PartialEq)]
pub struct MapViewOptions {
    /// 뒤쪽 배경.
    pub show_back: bool,
    /// 앞쪽 배경.
    pub show_front: bool,
    /// 오브젝트.
    pub show_objects: bool,
    /// 타일.
    pub show_tiles: bool,
    /// 몹·NPC(원본 `PatchVisibility.MobVisible`/`NpcVisible`).
    pub show_life: bool,
    /// 몹만.
    pub show_mobs: bool,
    /// NPC만.
    pub show_npcs: bool,
    /// 반응기(원본 `PatchVisibility.ReactorVisible`).
    pub show_reactors: bool,
    /// 파티클 위치 표식(Slice 2는 표식만 — 원본 `ParticleItem`).
    pub show_particles: bool,
    /// 조명 위치 표식(Slice 2는 표식만 — 원본 `MapLight`).
    pub show_lights: bool,
    /// 미니맵 오버레이(앱이 [`render_minimap`]으로 합성한다 — `render_map`은 쓰지 않는다).
    pub show_minimap: bool,
    /// 포탈 표식(디버그).
    pub show_portals: bool,
    /// 발판 선(디버그).
    pub show_footholds: bool,
    /// 사다리·줄(디버그 — 원본은 게임 클라이언트가 그린다).
    pub show_ladders: bool,
    /// 지도 경계 사각형(디버그).
    pub show_bounds: bool,
    /// 배경색(기본 투명 — 앱이 어두운 배경 위에 얹는다).
    pub background: Color,
    /// 화면 모드(원본 `Camera.DisplayMode`, `screenMode` 판정에 쓴다).
    pub display_mode: i32,
    /// 표시 화면 크기 프리셋(원본 `Camera.Width/Height` 대응). `None`이면 뷰포트 크기다.
    ///
    /// `screenMode` 비트 2는 화면이 정확히 1024×768일 때만 그린다(원본 `IsBackVisible`).
    pub screen: Option<(u32, u32)>,
    /// 애니메이션 시각(ms).
    pub time_ms: u32,
    /// 몹·NPC 자세(`life` 인덱스 → 위치·그림). 비어 있으면 맵 데이터의 `x`/`y`와 `stand`다.
    pub life_poses: BTreeMap<u32, LifePose>,
    /// 스킬·아바타 미리보기(맨 위에 그린다, MAP-13).
    pub previews: Vec<PreviewPlacement>,
    /// 조명 라이트맵을 적용할지(MAP-05).
    ///
    /// 원본 `PrepareLightMap`/`ApplyLightMap`처럼 화면 전체를 곱셈 합성한다. 기본은 꺼 둔다
    /// (map.light가 있는 맵에서 켜면 화면이 어두워진다).
    pub apply_light: bool,
    /// 물 오버레이(`waterBack`/`waterFront` CPU 폴백). `None`이면 그리지 않는다.
    pub water: Option<WaterSettings>,
    /// 파티클(MAP-06) — 앱이 시뮬레이션한 결과.
    pub particles: Vec<ParticleDraw>,
    /// 스파인 배경(MAP-12) — 앱이 포즈를 평가해 넘긴 사각형.
    pub spine: Vec<SpineDraw>,
    /// 시차 배경(`rx`/`ry`)의 기준점 — 원본 `Camera.Center`.
    ///
    /// `None`이면 지금 카메라 중심을 쓴다(화면 미리보기). 전체 맵 캡처처럼 **여러 카메라로
    /// 한 장을 나눠 그릴 때**는 블록마다 카메라 중심이 달라지므로, 원본 `FrmMapRender2.Capture`가
    /// `Camera.Center`를 고정한 채 `WorldRect`만 옮기는 것처럼 이 값을 한 번 정해 두어야
    /// 블록 사이에 배경이 다시 놓이지 않는다.
    pub parallax_center: Option<(f32, f32)>,
    /// 태그·퀘스트 조건부 표시(원본 `PatchVisibility`, 이슈 #38 S2a) — 조건이 어긋난 배경·
    /// 오브젝트·파티클 배치를 그리지 않는다. 기본값은 모두 보인다.
    pub visibility: PatchVisibility,
}

impl Default for MapViewOptions {
    fn default() -> Self {
        Self {
            show_back: true,
            show_front: true,
            show_objects: true,
            show_tiles: true,
            show_life: true,
            show_mobs: true,
            show_npcs: true,
            show_reactors: true,
            show_particles: false,
            show_lights: false,
            show_minimap: true,
            show_portals: false,
            show_footholds: false,
            show_ladders: false,
            show_bounds: false,
            background: Color {
                r: 0,
                g: 0,
                b: 0,
                a: 0,
            },
            display_mode: 0,
            screen: None,
            time_ms: 0,
            life_poses: BTreeMap::new(),
            previews: Vec::new(),
            apply_light: false,
            water: None,
            particles: Vec::new(),
            spine: Vec::new(),
            parallax_center: None,
            visibility: PatchVisibility::default(),
        }
    }
}

impl MapViewOptions {
    /// `screenMode` 판정에 쓸 화면 크기(프리셋이 없으면 뷰포트).
    #[must_use]
    pub fn screen_size(&self, viewport: (u32, u32)) -> (u32, u32) {
        self.screen.unwrap_or(viewport)
    }

    /// 시차 배경의 기준점(원본 `Camera.Center`) — 없으면 이 카메라의 중심.
    #[must_use]
    pub fn parallax_center(&self, camera: &MapCamera) -> (f32, f32) {
        self.parallax_center.unwrap_or_else(|| camera.center())
    }
}

/// 그린 결과의 통계(탭 표시·골든).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MapViewStats {
    /// 뒤쪽 배경 수.
    pub backs: usize,
    /// 앞쪽 배경 수.
    pub fronts: usize,
    /// 오브젝트 수.
    pub objects: usize,
    /// 타일 수.
    pub tiles: usize,
    /// 포탈 표식 수.
    pub portals: usize,
    /// 발판 선 수.
    pub footholds: usize,
    /// 사다리·줄 선 수.
    pub ladders: usize,
    /// 화면 밖이라 건너뛴 항목 수.
    pub culled: usize,
    /// 스프라이트를 찾지 못한 항목 수.
    pub missing: usize,
    /// 찾지 못한 키(최대 8개, 진단용).
    pub missing_keys: Vec<String>,
    /// 맵에 있는 몹·NPC 수(그린 수는 `mobs`/`npcs`).
    pub life: usize,
    /// 그린 몹 수.
    pub mobs: usize,
    /// 그린 NPC 수.
    pub npcs: usize,
    /// 그린 반응기 수.
    pub reactors: usize,
    /// 그린 파티클 표식 수.
    pub particles: usize,
    /// 그린 파티클 그림 수(MAP-06).
    pub particle_sprites: usize,
    /// 그린 스파인 사각형 수(MAP-12).
    pub spine: usize,
    /// 라이트맵을 적용했는가.
    pub lightmap: bool,
    /// 물 오버레이를 적용했는가.
    pub water: bool,
    /// 그린 조명 표식 수.
    pub lights: usize,
    /// 그린 미리보기(스킬·아바타) 수.
    pub previews: usize,
    /// 그린 미리보기의 화면 사각형(미리보기 인덱스, x, y, 폭, 높이 — 화면 px).
    ///
    /// 끌기 히트 판정은 그림이 실제로 그려진 자리로 한다(기준점이 그림 아래·가운데 어디든
    /// 보이는 부분을 집을 수 있게). 정렬·비교를 위해 정수 픽셀이다.
    pub preview_rects: Vec<(usize, i32, i32, u32, u32)>,
}

/// 맵을 그린다.
///
/// 반환값의 이미지는 `camera.width × camera.height` RGBA8이다.
pub fn render_map(
    data: &MapData,
    camera: &MapCamera,
    sprites: &mut dyn SpriteSource,
    options: &MapViewOptions,
) -> (RasterImage, MapViewStats) {
    let mut frame = RasterImage::new(camera.width(), camera.height());
    let mut stats = MapViewStats {
        life: data.life.len(),
        ..MapViewStats::default()
    };
    if frame.is_empty() {
        return (frame, stats);
    }
    if options.background.a > 0 {
        frame.fill(options.background);
    }
    let mut painter = FramePainter {
        camera,
        frame: &mut frame,
        stats: &mut stats,
    };
    painter.draw(data, sprites, options);
    (frame, stats)
}

/// 그리기 도중 상태(빌림을 한 곳에 모은다).
struct FramePainter<'a> {
    camera: &'a MapCamera,
    frame: &'a mut RasterImage,
    stats: &'a mut MapViewStats,
}

impl FramePainter<'_> {
    fn draw(&mut self, data: &MapData, sprites: &mut dyn SpriteSource, options: &MapViewOptions) {
        // 발판 id → 층. 원본 `LoadLife`는 생명체를 발판 컨테이너(층 안 `Tile` 뒤)에 붙이고,
        // 발판이 없는 것만 `Fly.Sky`(층 다음)에 둔다.
        let life_layers: BTreeMap<i32, u8> = data
            .footholds
            .iter()
            .flat_map(|group| group.footholds.iter())
            .map(|foothold| (foothold.id, foothold.layer))
            .collect();
        if options.show_back {
            for back in ordered_backs(data, false, &options.visibility) {
                if self.draw_back(back, sprites, options) {
                    self.stats.backs += 1;
                }
            }
        }
        // 스파인 배경(MAP-12) — 배경 그림 뒤가 아니라 배경 다음·층 앞에 둔다(배경 스파인 용도).
        if !options.spine.is_empty() {
            self.draw_spine(sprites, options);
        }
        // 원본 `LoadLife`/`LoadReactor`는 생명체·반응기를 층 컨테이너에 넣는다. 층 번호가
        // `data.layers`에만 있는 것은 아니다 — 발판 층이 8 이상이거나 중간 층이 빈 맵(희소
        // 레이어)에서는 생명체·반응기가 붙은 층이 `data.layers`에 없다. 그때도 조용히 빠지지
        // 않도록 **데이터 층 ∪ 생명체 발판 층 ∪ 반응기 층**의 합집합을 층 번호 순으로 돈다.
        let reactor_level = reactor_layer(data);
        let mut levels: BTreeSet<i32> = data
            .layers
            .iter()
            .map(|layer| i32::from(layer.level))
            .collect();
        levels.extend(
            data.life
                .iter()
                .filter(|life| !life.hide)
                .filter_map(|life| life_layer(life, &life_layers))
                .map(i32::from),
        );
        levels.insert(i32::from(reactor_level));
        for level in levels {
            let layer = data
                .layers
                .iter()
                .find(|layer| i32::from(layer.level) == level);
            if let Some(layer) = layer {
                if options.show_objects {
                    let mut objects: Vec<&Obj> = layer
                        .objects
                        .iter()
                        .filter(|obj| {
                            !obj.hide && !obj.light && options.visibility.allows(&obj.condition)
                        })
                        .collect();
                    objects.sort_by_key(|obj| (obj.z, obj.index));
                    for obj in objects {
                        if self.draw_object(obj, sprites, options) {
                            self.stats.objects += 1;
                        }
                    }
                }
                // 원본 `LayerNode`의 컨테이너 순서: `Obj` → `Reactor` → `Tile` → `Foothold`.
                if options.show_reactors && level == i32::from(reactor_level) {
                    self.draw_reactors(data, sprites, options);
                }
                if options.show_tiles {
                    let mut tiles: Vec<(&Tile, Option<SpriteFrame>)> =
                        Vec::with_capacity(layer.tiles.len());
                    for tile in &layer.tiles {
                        let sprite = match layer.tile_sprite_key(tile) {
                            Some(key) => self.fetch(&key, sprites, options.time_ms),
                            None => {
                                self.stats.missing += 1;
                                None
                            }
                        };
                        tiles.push((tile, sprite));
                    }
                    tiles.sort_by_key(|(tile, sprite)| {
                        (sprite.as_ref().map(|s| s.z).unwrap_or(0), tile.index)
                    });
                    for (tile, sprite) in tiles {
                        if let Some(sprite) = sprite
                            && self.draw_tile_sprite(tile, &sprite)
                        {
                            self.stats.tiles += 1;
                        }
                    }
                }
            } else if options.show_reactors && level == i32::from(reactor_level) {
                // 희소 레이어(해당 층이 `data.layers`에 없는 경우) 폴백.
                self.draw_reactors(data, sprites, options);
            }
            // 원본 `LayerNode.Foothold` 컨테이너 — 타일 뒤, 이 층에 붙은 생명체.
            self.draw_life(
                data,
                sprites,
                options,
                u8::try_from(level).ok(),
                &life_layers,
            );
        }
        // 원본 `Fly` 컨테이너(층 다음, 앞 배경 전): 발판이 없거나 발판 id가 맵에 없는
        // 생명체가 여기 있다(발판에 붙은 생명체는 위 층 루프에서 이미 그렸다).
        self.draw_life(data, sprites, options, None, &life_layers);
        if options.show_front {
            for back in ordered_backs(data, true, &options.visibility) {
                if self.draw_back(back, sprites, options) {
                    self.stats.fronts += 1;
                }
            }
        }
        // 원본 `Effect` 컨테이너 — Slice 2는 위치 표식만 그린다(실제 시스템은 MAP-06/05).
        self.draw_effects(data, options);
        // 파티클(MAP-06) — 원본 `Effect` 컨테이너의 실제 그림.
        if !options.particles.is_empty() {
            self.draw_particles(sprites, options);
        }
        // 스킬·아바타 미리보기(원본 `Fly.Skill`/`DraggableItem`) — 맵 위에 가장 나중에 얹는다.
        self.draw_previews(sprites, options);
        // 물·빛(MAP-05) — 장면 위에 한 번 적용한다(원본 `ApplyLightMap`과 같은 순서).
        self.apply_light(data, sprites, options);
        self.apply_water(options);
        let view_w = self.camera.width() as f32;
        let view_h = self.camera.height() as f32;
        if options.show_footholds {
            for group in &data.footholds {
                for foothold in &group.footholds {
                    let (x1, y1) = self
                        .camera
                        .world_to_screen(foothold.x1 as f32, foothold.y1 as f32);
                    let (x2, y2) = self
                        .camera
                        .world_to_screen(foothold.x2 as f32, foothold.y2 as f32);
                    if !x1.is_finite()
                        || !y1.is_finite()
                        || !x2.is_finite()
                        || !y2.is_finite()
                        || x1.max(x2) < 0.0
                        || x1.min(x2) >= view_w
                        || y1.max(y2) < 0.0
                        || y1.min(y2) >= view_h
                    {
                        self.stats.culled += 1;
                        continue;
                    }
                    self.frame.draw_line(
                        x1.round() as i32,
                        y1.round() as i32,
                        x2.round() as i32,
                        y2.round() as i32,
                        Color {
                            r: 80,
                            g: 220,
                            b: 120,
                            a: 220,
                        },
                    );
                    self.stats.footholds += 1;
                }
            }
        }
        if options.show_ladders {
            for rope in &data.ladder_ropes {
                let (x, y1) = self
                    .camera
                    .world_to_screen(rope.x as f32, rope.top() as f32);
                let (_, y2) = self
                    .camera
                    .world_to_screen(rope.x as f32, rope.bottom() as f32);
                if !x.is_finite()
                    || !y1.is_finite()
                    || !y2.is_finite()
                    || x < 0.0
                    || x >= view_w
                    || y1.max(y2) < 0.0
                    || y1.min(y2) >= view_h
                {
                    self.stats.culled += 1;
                    continue;
                }
                self.frame.draw_line(
                    x.round() as i32,
                    y1.round() as i32,
                    x.round() as i32,
                    y2.round() as i32,
                    Color {
                        r: 120,
                        g: 200,
                        b: 255,
                        a: 220,
                    },
                );
                self.stats.ladders += 1;
            }
        }
        if options.show_portals {
            for portal in &data.portals {
                let (x, y) = self
                    .camera
                    .world_to_screen(portal.x as f32, portal.y as f32);
                if !x.is_finite() || !y.is_finite() {
                    self.stats.culled += 1;
                    continue;
                }
                let cx = x.round();
                let cy = y.round();
                if cx + 4.0 < 0.0 || cx - 4.0 >= view_w || cy + 4.0 < 0.0 || cy - 20.0 >= view_h {
                    self.stats.culled += 1;
                    continue;
                }
                let color = match portal.kind {
                    wcr_core::map::PortalKind::StartPoint => Color {
                        r: 255,
                        g: 160,
                        b: 40,
                        a: 240,
                    },
                    _ => Color {
                        r: 220,
                        g: 80,
                        b: 240,
                        a: 240,
                    },
                };
                let center = (cx as i32, cy as i32);
                self.frame
                    .draw_line(center.0, center.1 - 12, center.0, center.1 + 4, color);
                self.frame.draw_circle(center.0, center.1 - 16, 4, color);
                self.stats.portals += 1;
            }
        }
        if options.show_bounds {
            let world = self.camera.world();
            let (x1, y1) = self
                .camera
                .world_to_screen(world.left as f32, world.top as f32);
            let (x2, y2) = self
                .camera
                .world_to_screen(world.right as f32, world.bottom as f32);
            self.frame.draw_rect(
                x1.round() as i32,
                y1.round() as i32,
                x2.round() as i32,
                y2.round() as i32,
                Color {
                    r: 120,
                    g: 160,
                    b: 255,
                    a: 200,
                },
            );
        }
    }

    /// 스파인 사각형(MAP-12) — 앱이 평가한 포즈를 그대로 그린다.
    fn draw_spine(&mut self, sprites: &mut dyn SpriteSource, options: &MapViewOptions) {
        for draw in &options.spine {
            let Some(sprite) = self.fetch(&draw.key, sprites, options.time_ms) else {
                continue;
            };
            let screen: [[f32; 2]; 4] = draw.corners.map(|corner| {
                let (x, y) = self.camera.world_to_screen(corner[0], corner[1]);
                [x, y]
            });
            let (left, top, right, bottom) = quad_bounds(&screen);
            if right < 0.0
                || bottom < 0.0
                || left > self.camera.width() as f32
                || top > self.camera.height() as f32
            {
                self.stats.culled += 1;
                continue;
            }
            self.blit_quad(&sprite.image, screen, draw.uvs, draw.color, draw.additive);
            self.stats.spine += 1;
        }
    }

    /// 파티클 그림(MAP-06) — 회전·배율을 반영해 텍스처 하나를 그린다.
    fn draw_particles(&mut self, sprites: &mut dyn SpriteSource, options: &MapViewOptions) {
        for draw in &options.particles {
            let Some(sprite) = self.fetch(&draw.key, sprites, options.time_ms) else {
                continue;
            };
            let (width, height) = (sprite.image.width() as f32, sprite.image.height() as f32);
            if width <= 0.0 || height <= 0.0 || !draw.x.is_finite() || !draw.y.is_finite() {
                continue;
            }
            let factor = if draw.size > 0.0 {
                // 고전 방식: `size`는 텍스처 대각선의 절반 기준 반지름(원본 `size / rad`).
                let rad = (width * width + height * height).sqrt() / std::f32::consts::SQRT_2;
                draw.size / rad.max(0.001)
            } else {
                draw.scale
            };
            if !factor.is_finite() || factor <= 0.0 {
                continue;
            }
            let (cx, cy) = self.camera.world_to_screen(draw.x, draw.y);
            let half_width = width * factor * self.camera.zoom() / 2.0;
            let half_height = height * factor * self.camera.zoom() / 2.0;
            let radians = draw.rotation.to_radians();
            let (sin, cos) = radians.sin_cos();
            let mut corners = [[0.0_f32; 2]; 4];
            for (index, (sx, sy)) in [(-1.0_f32, -1.0_f32), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)]
                .into_iter()
                .enumerate()
            {
                let x = sx * half_width;
                let y = sy * half_height;
                corners[index] = [cx + x * cos - y * sin, cy + x * sin + y * cos];
            }
            let (left, top, right, bottom) = quad_bounds(&corners);
            if right < 0.0
                || bottom < 0.0
                || left > self.camera.width() as f32
                || top > self.camera.height() as f32
            {
                self.stats.culled += 1;
                continue;
            }
            self.blit_quad(
                &sprite.image,
                corners,
                [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
                draw.color,
                draw.additive,
            );
            self.stats.particle_sprites += 1;
        }
    }

    /// 물·빛(MAP-05) — 라이트맵을 곱하고 물을 얹는다.
    fn apply_light(
        &mut self,
        data: &MapData,
        sprites: &mut dyn SpriteSource,
        options: &MapViewOptions,
    ) {
        if !options.apply_light {
            return;
        }
        let Some(settings) = settings_light(data, options) else {
            return;
        };
        let width = self.frame.width() as usize;
        let height = self.frame.height() as usize;
        if width == 0 || height == 0 {
            return;
        }
        let Some(pixels) = width.checked_mul(height) else {
            return;
        };
        // 라이트맵: back_color로 채우고 스포트 라이트를 더한다(원본 `PrepareLightMap`).
        let mut map = vec![
            [
                settings.back_color[0],
                settings.back_color[1],
                settings.back_color[2],
            ];
            pixels
        ];
        for light in &settings.lights {
            let (left, top) = self
                .camera
                .world_to_screen(light.x - light.outer_radius, light.y - light.outer_radius);
            let (right, bottom) = self
                .camera
                .world_to_screen(light.x + light.outer_radius, light.y + light.outer_radius);
            let start_x = (left.floor() as i32).max(0);
            let start_y = (top.floor() as i32).max(0);
            let end_x = (right.ceil() as i32).min(width as i32);
            let end_y = (bottom.ceil() as i32).min(height as i32);
            for y in start_y..end_y {
                for x in start_x..end_x {
                    let (world_x, world_y) = self.camera.screen_to_world(x as f32, y as f32);
                    let falloff = spot_falloff(light, world_x, world_y) * light.color[3];
                    if falloff <= 0.0 {
                        continue;
                    }
                    let pixel = &mut map[y as usize * width + x as usize];
                    pixel[0] += light.color[0] * falloff;
                    pixel[1] += light.color[1] * falloff;
                    pixel[2] += light.color[2] * falloff;
                }
            }
        }
        // 조명 오브젝트(원본 `DrawTextureLight`) — `light`가 켜진 오브젝트 그림을 더한다.
        for layer in &data.layers {
            for obj in &layer.objects {
                if !obj.light || obj.hide {
                    continue;
                }
                let Some(key) = obj.sprite_key() else {
                    continue;
                };
                let Some(sprite) = self.fetch(&key, sprites, options.time_ms) else {
                    continue;
                };
                let (mut center_x, mut center_y) =
                    self.camera.world_to_screen(obj.x as f32, obj.y as f32);
                let mut flip = obj.flip;
                let mut alpha = 1.0_f32;
                // 그리기 경로와 같게 이동(motion)·뒤집기·추가 알파를 반영한다.
                if let Some(motion) = sprite.motion.as_deref() {
                    let (dx, dy) = motion.offset(options.time_ms);
                    center_x += dx * self.camera.zoom();
                    center_y += dy * self.camera.zoom();
                    flip = motion.flip(options.time_ms, obj.flip);
                    alpha = motion.alpha(options.time_ms) as f32 / 255.0;
                }
                let origin_x = if flip {
                    sprite.image.width() as f32 - sprite.origin.0 as f32
                } else {
                    sprite.origin.0 as f32
                };
                let zoom = self.camera.zoom();
                let left = center_x - origin_x * zoom;
                let top = center_y - sprite.origin.1 as f32 * zoom;
                let screen_w = (sprite.image.width() as f32 * zoom).round().max(1.0) as i64;
                let screen_h = (sprite.image.height() as f32 * zoom).round().max(1.0) as i64;
                let left = left.round() as i64;
                let top = top.round() as i64;
                // 화면 밖이면 루프를 돌리지 않는다.
                if left + screen_w <= 0
                    || top + screen_h <= 0
                    || left >= width as i64
                    || top >= height as i64
                {
                    continue;
                }
                let image_width = sprite.image.width() as f32;
                let image_height = sprite.image.height() as f32;
                for dy in 0..screen_h {
                    let y = top + dy;
                    if y < 0 || y >= height as i64 {
                        continue;
                    }
                    let source_y = ((dy as f32 + 0.5) / zoom).floor();
                    if !(0.0..image_height).contains(&source_y) {
                        continue;
                    }
                    for dx in 0..screen_w {
                        let x = left + dx;
                        if x < 0 || x >= width as i64 {
                            continue;
                        }
                        let source_x = ((dx as f32 + 0.5) / zoom).floor();
                        if !(0.0..image_width).contains(&source_x) {
                            continue;
                        }
                        let source_x = if flip {
                            sprite.image.width() - 1 - source_x as u32
                        } else {
                            source_x as u32
                        };
                        let Some(source) = sprite.image.pixel(source_x as i32, source_y as i32)
                        else {
                            continue;
                        };
                        let alpha = f32::from(source[3]) / 255.0 * alpha;
                        if alpha <= 0.0 {
                            continue;
                        }
                        let pixel = &mut map[y as usize * width + x as usize];
                        pixel[0] += f32::from(source[0]) / 255.0 * alpha;
                        pixel[1] += f32::from(source[1]) / 255.0 * alpha;
                        pixel[2] += f32::from(source[2]) / 255.0 * alpha;
                    }
                }
            }
        }
        let limit = if settings.luminance_limit > 0.0 {
            settings.luminance_limit
        } else {
            1.0
        };
        for y in 0..height {
            for x in 0..width {
                let light = map[y * width + x];
                if let Some(pixel) = self.frame.pixel(x as i32, y as i32) {
                    let mut color = Color {
                        r: pixel[0],
                        g: pixel[1],
                        b: pixel[2],
                        a: pixel[3],
                    };
                    color.r = ((f32::from(color.r) * light[0].min(limit)).round()).clamp(0.0, 255.0)
                        as u8;
                    color.g = ((f32::from(color.g) * light[1].min(limit)).round()).clamp(0.0, 255.0)
                        as u8;
                    color.b = ((f32::from(color.b) * light[2].min(limit)).round()).clamp(0.0, 255.0)
                        as u8;
                    self.frame.set_pixel(x as i32, y as i32, color);
                }
            }
        }
        self.stats.lightmap = true;
    }

    /// 물 오버레이(MAP-05 CPU 폴백).
    fn apply_water(&mut self, options: &MapViewOptions) {
        let Some(water) = options.water.as_ref() else {
            return;
        };
        let width = self.frame.width();
        let height = self.frame.height();
        if width == 0 || height == 0 {
            return;
        }
        for y in 0..height {
            let (_, world_y) = self.camera.screen_to_world(0.0, y as f32);
            if world_y < water.min_y {
                continue;
            }
            // 아래로 벗어난 화면은 마지막 깊이 색으로 이어진다(예전에는 여기서 물이 끈겼다).
            let world_y = world_y.min(water.max_y);
            // 같은 행의 모든 열이 같은 물 색을 쓴다 — 행마다 한 번만 계산한다.
            let water_pixel = water.pixel(world_y, options.time_ms, y as f32, height as f32);
            if water_pixel[3] <= 0.0 {
                continue;
            }
            let source = [
                (water_pixel[0].clamp(0.0, 1.0) * 255.0) as u8,
                (water_pixel[1].clamp(0.0, 1.0) * 255.0) as u8,
                (water_pixel[2].clamp(0.0, 1.0) * 255.0) as u8,
                (water_pixel[3].clamp(0.0, 1.0) * 255.0) as u8,
            ];
            for x in 0..width {
                if let Some(dest) = self.frame.pixel(x as i32, y as i32)
                    && let Some(blended) = blend(dest, source, 255)
                {
                    self.frame.set_pixel(
                        x as i32,
                        y as i32,
                        Color {
                            r: blended[0],
                            g: blended[1],
                            b: blended[2],
                            a: blended[3],
                        },
                    );
                }
            }
        }
        self.stats.water = true;
    }

    /// 배경 하나. 그렸으면 `true`.
    fn draw_back(
        &mut self,
        back: &Back,
        sprites: &mut dyn SpriteSource,
        options: &MapViewOptions,
    ) -> bool {
        const MAX_BACK_TILES: i64 = 65_536;

        if !visible_in_screen_mode(back, options, (self.camera.width(), self.camera.height())) {
            self.stats.culled += 1;
            return false;
        }
        let Some(key) = back.sprite_key() else {
            self.stats.missing += 1;
            return false;
        };
        let Some(sprite) = self.fetch(&key, sprites, options.time_ms) else {
            return false;
        };
        let (image_width, image_height) = (sprite.image.width(), sprite.image.height());
        if image_width == 0 || image_height == 0 {
            self.stats.culled += 1;
            return false;
        }
        let (mut world_x, mut world_y) = (f64::from(back.x), f64::from(back.y));
        let step_x = back
            .tile_step_x(image_width)
            .map(f64::from)
            .unwrap_or_else(|| f64::from(image_width));
        let step_y = back
            .tile_step_y(image_height)
            .map(f64::from)
            .unwrap_or_else(|| f64::from(image_height));

        if back.flow_x.is_some() || back.flow_y.is_some() {
            if let Some(rate) = back.flow_x
                && rate != 0
            {
                world_x += back_scroll_offset(back, rate, back.wx, step_x, options.time_ms);
            }
            if let Some(rate) = back.flow_y
                && rate != 0
            {
                world_y += back_scroll_offset(back, rate, back.wy, step_y, options.time_ms);
            }
        } else {
            let anchor = options.parallax_center(self.camera);
            if back.tile_mode.scroll_horizontal() {
                world_x += back_scroll_offset(back, back.rx, back.wx, step_x, options.time_ms);
            } else {
                world_x += f64::from(anchor.0) * (100_i64 + i64::from(back.rx)) as f64 / 100.0;
            }
            if back.tile_mode.scroll_vertical() {
                world_y += back_scroll_offset(back, back.ry, back.wy, step_y, options.time_ms);
            } else {
                world_y += f64::from(anchor.1) * (100_i64 + i64::from(back.ry)) as f64 / 100.0;
            }
        }
        let zoom = f64::from(self.camera.zoom());
        let screen_x = (world_x.floor() - f64::from(self.camera.center().0)) * zoom
            + f64::from(self.camera.width()) / 2.0;
        let screen_y = (world_y.floor() - f64::from(self.camera.center().1)) * zoom
            + f64::from(self.camera.height()) / 2.0;

        // 기준점은 뒤집힘도 반영한다(원본 `MeshBatcher.DrawItem`의 `FlipX` 기준점 =
        // `(Width - Origin.X, Origin.Y)`). 배경도 `flip`이면 같은 규칙이다.
        let origin_x = if back.flip {
            f64::from(image_width) - f64::from(sprite.origin.0)
        } else {
            f64::from(sprite.origin.0)
        };
        let left = screen_x - origin_x * zoom;
        let top = screen_y - f64::from(sprite.origin.1) * zoom;

        // 타일 범위: 화면 사각형을 덮는 인덱스.
        let repeat_x = back.tile_mode.horizontal() && step_x > 0.0;
        let repeat_y = back.tile_mode.vertical() && step_y > 0.0;
        if !repeat_x && !repeat_y && !self.sprite_visible(left as f32, top as f32, &sprite) {
            self.stats.culled += 1;
            return false;
        }

        // 1×1 단색·스텁 타일은 수십억 회 `blit` 대신 화면 덮개 영역을 직접 한 번 채운다.
        if image_width == 1 && image_height == 1 && (repeat_x || repeat_y) {
            let tile_screen = zoom.round().max(1.0);
            let raw_step_x = step_x * zoom;
            let raw_step_y = step_y * zoom;
            if (!repeat_x || raw_step_x <= tile_screen) && (!repeat_y || raw_step_y <= tile_screen)
            {
                let alpha = mul_alpha(back.alpha, sprite.alpha);
                if alpha == 0 {
                    self.stats.culled += 1;
                    return false;
                }
                let Some(source) = sprite.image.pixel(0, 0) else {
                    self.stats.culled += 1;
                    return false;
                };
                if source[3] == 0 || (u32::from(source[3]) * u32::from(alpha)) < 255 {
                    self.stats.culled += 1;
                    return false;
                }
                let frame_w = i64::from(self.frame.width());
                let frame_h = i64::from(self.frame.height());
                let (x0, x1) = if repeat_x {
                    (0_i64, frame_w)
                } else {
                    (
                        (left.floor() as i64).max(0),
                        ((left.floor() + tile_screen) as i64).min(frame_w),
                    )
                };
                let (y0, y1) = if repeat_y {
                    (0_i64, frame_h)
                } else {
                    (
                        (top.floor() as i64).max(0),
                        ((top.floor() + tile_screen) as i64).min(frame_h),
                    )
                };
                if x0 >= x1 || y0 >= y1 {
                    self.stats.culled += 1;
                    return false;
                }
                for py in y0..y1 {
                    for px in x0..x1 {
                        let Some(dest) = self.frame.pixel(px as i32, py as i32) else {
                            continue;
                        };
                        let blended = if sprite.blend {
                            blend_additive(dest, source, alpha)
                        } else {
                            blend(dest, source, alpha)
                        };
                        if let Some(blended) = blended {
                            self.frame.set_pixel(
                                px as i32,
                                py as i32,
                                Color {
                                    r: blended[0],
                                    g: blended[1],
                                    b: blended[2],
                                    a: blended[3],
                                },
                            );
                        }
                    }
                }
                return true;
            }
        }

        let screen_step_x = (step_x * zoom).max(1.0);
        let screen_step_y = (step_y * zoom).max(1.0);
        let sprite_screen_w = f64::from(image_width) * zoom;
        let sprite_screen_h = f64::from(image_height) * zoom;
        let (start_x, end_x) = if repeat_x {
            tile_indices(
                left,
                screen_step_x,
                sprite_screen_w,
                f64::from(self.camera.width()),
            )
        } else {
            (0, 1)
        };
        let (start_y, end_y) = if repeat_y {
            tile_indices(
                top,
                screen_step_y,
                sprite_screen_h,
                f64::from(self.camera.height()),
            )
        } else {
            (0, 1)
        };
        let count_x = end_x.saturating_sub(start_x).max(0);
        let count_y = end_y.saturating_sub(start_y).max(0);
        let (stride_x, stride_y) = if count_x.saturating_mul(count_y) > MAX_BACK_TILES {
            let overlap_x = (sprite_screen_w / screen_step_x).floor().max(1.0) as i64;
            let overlap_y = (sprite_screen_h / screen_step_y).floor().max(1.0) as i64;
            (overlap_x, overlap_y)
        } else {
            (1, 1)
        };

        let mut drawn = false;
        let mut blits = 0_i64;
        let mut ty = start_y;
        while ty < end_y && blits < MAX_BACK_TILES {
            let mut tx = start_x;
            while tx < end_x && blits < MAX_BACK_TILES {
                let x = (left + tx as f64 * screen_step_x) as f32;
                let y = (top + ty as f64 * screen_step_y) as f32;
                if self.sprite_visible(x, y, &sprite) {
                    self.blit(&sprite, x, y, back.flip, back.alpha);
                    drawn = true;
                    blits += 1;
                }
                tx = tx.saturating_add(stride_x);
            }
            ty = ty.saturating_add(stride_y);
        }
        if !drawn {
            self.stats.culled += 1;
        }
        drawn
    }

    /// 오브젝트 하나.
    fn draw_object(
        &mut self,
        obj: &Obj,
        sprites: &mut dyn SpriteSource,
        options: &MapViewOptions,
    ) -> bool {
        let Some(key) = obj.sprite_key() else {
            self.stats.missing += 1;
            return false;
        };
        let Some(sprite) = self.fetch(&key, sprites, options.time_ms) else {
            return false;
        };
        let (mut x, mut y) = self.camera.world_to_screen(obj.x as f32, obj.y as f32);
        let mut flip = obj.flip;
        // 배치 알파는 255 — 프레임 알파(`sprite.alpha`)는 [`FramePainter::blit`]이 한 번만 곱한다.
        // 여기서 `sprite.alpha`를 넘기면 블릿이 또 곱해 알파가 제곱된다(128 → 64).
        let mut alpha = 255;
        // 원본 `GetMeshObj` + `GetMovingObjPos`: 이동은 월드 좌표 보정으로 더한다.
        if let Some(motion) = sprite.motion.as_deref() {
            let (dx, dy) = motion.offset(options.time_ms);
            x += dx * self.camera.zoom();
            y += dy * self.camera.zoom();
            flip = motion.flip(options.time_ms, obj.flip);
            alpha = motion.alpha(options.time_ms);
        }
        let (left, top) = self.sprite_topleft(x, y, &sprite, flip);
        if !self.sprite_visible(left, top, &sprite) {
            self.stats.culled += 1;
            return false;
        }
        self.blit(&sprite, left, top, flip, alpha);
        true
    }

    /// 몹·NPC(원본 `GetMeshLife` + `Fly` 컨테이너).
    ///
    /// 원본은 발판에 붙여 `Z0 = 프레임 z`, `Z1 = Index`로 정렬한다(컨테이너 안에서만). 여기도
    /// 같은 키로 정렬한다 — 그림은 한 번씩만 물어보고(없으면 `missing`에 한 번) 그대로 쓴다.
    fn draw_life(
        &mut self,
        data: &MapData,
        sprites: &mut dyn SpriteSource,
        options: &MapViewOptions,
        layer: Option<u8>,
        life_layers: &BTreeMap<i32, u8>,
    ) {
        if !options.show_life {
            return;
        }
        let mut items: Vec<(&Life, Option<SpriteFrame>)> = Vec::new();
        for life in &data.life {
            if life.hide || life_layer(life, life_layers) != layer {
                continue;
            }
            let visible = match life.kind {
                LifeKind::Mob => options.show_mobs,
                LifeKind::Npc => options.show_npcs,
                LifeKind::Unknown => false,
            };
            if !visible {
                continue;
            }
            // 자세가 있으면 그 위치·그림을, 없으면 맵 데이터의 `x`/`y`와 `stand`를 쓴다(Slice 2 동작).
            let sprite = match options.life_poses.get(&life.index) {
                Some(pose) => {
                    let mut keys = life.sprite_keys_for(pose.animation);
                    // 상태 그림이 하나도 없으면 `stand`로 물러난다(원본은 애니메이션 목록으로
                    // 움직임 자체를 막지만, 우리 컨트롤러는 그림 목록을 읽지 않는다).
                    if let Some(key) = life.sprite_key()
                        && !keys.contains(&key)
                    {
                        keys.push(key);
                    }
                    if keys.is_empty() {
                        self.stats.missing += 1;
                        None
                    } else {
                        self.fetch_any(&keys, sprites, options.time_ms)
                    }
                }
                None => match life.sprite_key() {
                    Some(key) => self.fetch(&key, sprites, options.time_ms),
                    None => {
                        self.stats.missing += 1;
                        None
                    }
                },
            };
            items.push((life, sprite));
        }
        items.sort_by_key(|(life, sprite)| (sprite.as_ref().map(|s| s.z).unwrap_or(0), life.index));
        for (life, sprite) in items {
            let Some(sprite) = sprite else {
                continue;
            };
            let pose = options.life_poses.get(&life.index);
            let ((x, y), flip) = match pose {
                Some(pose) => (self.camera.world_to_screen(pose.x, pose.y), pose.flip),
                None => (
                    self.camera.world_to_screen(life.x as f32, life.y as f32),
                    life.flip,
                ),
            };
            let (left, top) = self.sprite_topleft(x, y, &sprite, flip);
            if !self.sprite_visible(left, top, &sprite) {
                self.stats.culled += 1;
                continue;
            }
            self.blit(&sprite, left, top, flip, 255);
            match life.kind {
                LifeKind::Mob => self.stats.mobs += 1,
                LifeKind::Npc => self.stats.npcs += 1,
                LifeKind::Unknown => {}
            }
        }
    }

    /// 반응기(원본 `LayerNode.Reactor` 컨테이너).
    fn draw_reactors(
        &mut self,
        data: &MapData,
        sprites: &mut dyn SpriteSource,
        options: &MapViewOptions,
    ) {
        let mut items: Vec<(&wcr_core::map::Reactor, Option<SpriteFrame>)> = Vec::new();
        for reactor in &data.reactors {
            let sprite = match reactor.sprite_key() {
                Some(key) => self.fetch(&key, sprites, options.time_ms),
                None => {
                    self.stats.missing += 1;
                    None
                }
            };
            items.push((reactor, sprite));
        }
        items.sort_by_key(|(reactor, sprite)| {
            (sprite.as_ref().map(|s| s.z).unwrap_or(0), reactor.index)
        });
        for (reactor, sprite) in items {
            let Some(sprite) = sprite else {
                continue;
            };
            let (x, y) = self
                .camera
                .world_to_screen(reactor.x as f32, reactor.y as f32);
            let (left, top) = self.sprite_topleft(x, y, &sprite, reactor.flip);
            if !self.sprite_visible(left, top, &sprite) {
                self.stats.culled += 1;
                continue;
            }
            self.blit(&sprite, left, top, reactor.flip, 255);
            self.stats.reactors += 1;
        }
    }

    /// 파티클·조명 위치 표식(원본 `ParticleItem`/`MapLight` 배치).
    ///
    /// 실제 파티클 시스템과 빛 계산은 Slice 4다. 여기서는 배치가 어디에 있는지만 보여 준다.
    fn draw_effects(&mut self, data: &MapData, options: &MapViewOptions) {
        if options.show_particles {
            for particle in &data.particles {
                for placement in &particle.placements {
                    if options
                        .visibility
                        .hides_start_hidden(placement.start_hidden, &placement.condition)
                        || !options
                            .visibility
                            .allows_particle(&particle.condition, &placement.condition)
                    {
                        continue;
                    }
                    if self.draw_marker(
                        placement.x,
                        placement.y,
                        Color {
                            r: 120,
                            g: 220,
                            b: 255,
                            a: 220,
                        },
                    ) {
                        self.stats.particles += 1;
                    }
                }
            }
        }
        if options.show_lights
            && let Some(light) = data.light.as_ref()
        {
            for item in &light.lights {
                if self.draw_marker(
                    item.x,
                    item.y,
                    Color {
                        r: 255,
                        g: 230,
                        b: 120,
                        a: 220,
                    },
                ) {
                    self.stats.lights += 1;
                }
            }
        }
    }

    /// 월드 좌표에 작은 마름모 표식을 찍는다(화면 밖이면 건너뛴다).
    fn draw_marker(&mut self, world_x: i32, world_y: i32, color: Color) -> bool {
        let (x, y) = self.camera.world_to_screen(world_x as f32, world_y as f32);
        let center = (x.round() as i32, y.round() as i32);
        // 표식 반지름은 3이다(아래 선). 컬링 여유도 3으로 맞춘다 — 4로 두면 화면 밖 1px
        // 위치의 표식이 `true`를 돌려주어 `particles`/`lights` 통계가 부풀었다.
        if center.0 < -3
            || center.1 < -3
            || center.0 > self.camera.width() as i32 + 3
            || center.1 > self.camera.height() as i32 + 3
        {
            return false;
        }
        self.frame
            .draw_line(center.0 - 3, center.1, center.0, center.1 - 3, color);
        self.frame
            .draw_line(center.0, center.1 - 3, center.0 + 3, center.1, color);
        self.frame
            .draw_line(center.0 + 3, center.1, center.0, center.1 + 3, color);
        self.frame
            .draw_line(center.0, center.1 + 3, center.0 - 3, center.1, color);
        true
    }

    /// 미리 가져온 타일 스프라이트 하나를 그린다.
    fn draw_tile_sprite(&mut self, tile: &Tile, sprite: &SpriteFrame) -> bool {
        let (x, y) = self.camera.world_to_screen(tile.x as f32, tile.y as f32);
        let (left, top) = self.sprite_topleft(x, y, sprite, false);
        if !self.sprite_visible(left, top, sprite) {
            self.stats.culled += 1;
            return false;
        }
        self.blit(sprite, left, top, false, 255);
        true
    }

    /// 해석기에 물어보고, 없으면 통계에 남긴다.
    fn fetch(
        &mut self,
        key: &str,
        sprites: &mut dyn SpriteSource,
        time_ms: u32,
    ) -> Option<SpriteFrame> {
        match sprites.frame(key, time_ms) {
            Some(sprite) => Some(sprite),
            None => {
                self.stats.missing += 1;
                if self.stats.missing_keys.len() < 8
                    && !self.stats.missing_keys.iter().any(|seen| seen == key)
                {
                    self.stats.missing_keys.push(key.to_owned());
                }
                None
            }
        }
    }

    /// 후보 키를 차례로 물어보고 처음 오는 그림을 쓴다(원본 `Prefer`). 모두 없으면 **첫 키만**
    /// `missing`에 남긴다(대체 그림을 시도했다고 통계가 부풀지 않게).
    fn fetch_any(
        &mut self,
        keys: &[String],
        sprites: &mut dyn SpriteSource,
        time_ms: u32,
    ) -> Option<SpriteFrame> {
        for key in keys {
            if let Some(sprite) = sprites.frame(key, time_ms) {
                return Some(sprite);
            }
        }
        if let Some(key) = keys.first() {
            self.stats.missing += 1;
            if self.stats.missing_keys.len() < 8
                && !self.stats.missing_keys.iter().any(|seen| seen == key)
            {
                self.stats.missing_keys.push(key.clone());
            }
        }
        None
    }

    /// 스킬·아바타 미리보기(원본 `SkillItem`/`DraggableItem`의 화면 표시).
    ///
    /// 원본은 `Fly.Skill` 컨테이너에 넣어 층·앞배경 뒤에 그리지만, 드래그하며 놓는 테스트
    /// 그림이라 맨 위(디버그 표식 앞)에 얹는 쪽이 보기 쉽다.
    fn draw_previews(&mut self, sprites: &mut dyn SpriteSource, options: &MapViewOptions) {
        for (index, preview) in options.previews.iter().enumerate() {
            let Some(sprite) = self.fetch(&preview.key, sprites, options.time_ms) else {
                continue;
            };
            let (x, y) = self
                .camera
                .world_to_screen(preview.x as f32, preview.y as f32);
            let (left, top) = self.sprite_topleft(x, y, &sprite, preview.flip);
            if !self.sprite_visible(left, top, &sprite) {
                self.stats.culled += 1;
                continue;
            }
            self.blit(&sprite, left, top, preview.flip, preview.alpha);
            self.stats.previews += 1;
            if sprite.image.width() > 0 && sprite.image.height() > 0 {
                let zoom = self.camera.zoom();
                let width = (sprite.image.width() as f32 * zoom).round().max(1.0) as u32;
                let height = (sprite.image.height() as f32 * zoom).round().max(1.0) as u32;
                self.stats.preview_rects.push((
                    index,
                    left.floor() as i32,
                    top.floor() as i32,
                    width,
                    height,
                ));
            }
        }
    }

    /// 그림의 화면 좌상단. 뒤집혀 있으면 기준점이 `(w - origin.x, origin.y)`가 된다
    /// (원본 `MeasureDrawingRect` + `SpriteEffects.FlipHorizontally`와 같다).
    fn sprite_topleft(&self, x: f32, y: f32, sprite: &SpriteFrame, flip: bool) -> (f32, f32) {
        let zoom = self.camera.zoom();
        let origin_x = if flip {
            sprite.image.width() as f32 - sprite.origin.0 as f32
        } else {
            sprite.origin.0 as f32
        };
        (x - origin_x * zoom, y - sprite.origin.1 as f32 * zoom)
    }

    fn sprite_visible(&self, left: f32, top: f32, sprite: &SpriteFrame) -> bool {
        let width = sprite.image.width() as f32 * self.camera.zoom();
        let height = sprite.image.height() as f32 * self.camera.zoom();
        left + width > 0.0
            && top + height > 0.0
            && left < self.camera.width() as f32
            && top < self.camera.height() as f32
    }

    /// 스프라이트를 확대·축소해 합성한다(최근접 표본).
    ///
    /// `alpha`는 배치의 알파(배경 `a`)이고, 프레임 알파(`a0`/`a1`)와 곱해진다. 프레임이 가산
    /// 혼합(`blend`)이면 목적지에 더한다(원본 `BlendState.Additive`).
    fn blit(&mut self, sprite: &SpriteFrame, left: f32, top: f32, flip: bool, alpha: u8) {
        let alpha = mul_alpha(alpha, sprite.alpha);
        if alpha == 0 || !left.is_finite() || !top.is_finite() {
            return;
        }
        let zoom = self.camera.zoom();
        if !zoom.is_finite() || zoom <= 0.0 {
            return;
        }
        let width = sprite.image.width();
        let height = sprite.image.height();
        if width == 0 || height == 0 {
            return;
        }
        let start_x = left.floor() as i64;
        let start_y = top.floor() as i64;
        let screen_w = (f64::from(width) * f64::from(zoom)).round().max(1.0) as i64;
        let screen_h = (f64::from(height) * f64::from(zoom)).round().max(1.0) as i64;
        let frame_w = i64::from(self.frame.width());
        let frame_h = i64::from(self.frame.height());
        let dy_start = (-start_y).max(0);
        let dy_end = (frame_h - start_y).min(screen_h);
        let dx_start = (-start_x).max(0);
        let dx_end = (frame_w - start_x).min(screen_w);
        if dy_start >= dy_end || dx_start >= dx_end {
            return;
        }
        for dy in dy_start..dy_end {
            let y = (start_y + dy) as i32;
            let source_y = ((dy as f32 + 0.5) / zoom).floor() as u32;
            if source_y >= height {
                continue;
            }
            for dx in dx_start..dx_end {
                let x = (start_x + dx) as i32;
                let source_x = ((dx as f32 + 0.5) / zoom).floor() as u32;
                if source_x >= width {
                    continue;
                }
                let source_x = if flip { width - 1 - source_x } else { source_x };
                let Some(source) = sprite.image.pixel(source_x as i32, source_y as i32) else {
                    continue;
                };
                if source[3] == 0 || (u32::from(source[3]) * u32::from(alpha)) < 255 {
                    continue;
                }
                let Some(dest) = self.frame.pixel(x, y) else {
                    continue;
                };
                let blended = if sprite.blend {
                    blend_additive(dest, source, alpha)
                } else {
                    blend(dest, source, alpha)
                };
                if let Some(blended) = blended {
                    self.frame.set_pixel(
                        x,
                        y,
                        Color {
                            r: blended[0],
                            g: blended[1],
                            b: blended[2],
                            a: blended[3],
                        },
                    );
                }
            }
        }
    }
    /// 텍스처 사각형(스파인·파티클)을 두 삼각형으로 합성한다.
    ///
    /// UV 보간은 무게중심 좌표로 하고, 표본은 최근접이다(결정적). `color`의 알파를 곱한다.
    fn blit_quad(
        &mut self,
        image: &RasterImage,
        corners: [[f32; 2]; 4],
        uvs: [[f32; 2]; 4],
        color: [f32; 4],
        additive: bool,
    ) {
        let alpha = (color[3].clamp(0.0, 1.0) * 255.0) as u8;
        if alpha == 0 || image.width() == 0 || image.height() == 0 {
            return;
        }
        let (left, top, right, bottom) = quad_bounds(&corners);
        let start_x = (left.floor() as i32).max(0);
        let start_y = (top.floor() as i32).max(0);
        let end_x = (right.ceil() as i32).min(self.frame.width() as i32);
        let end_y = (bottom.ceil() as i32).min(self.frame.height() as i32);
        for y in start_y..end_y {
            for x in start_x..end_x {
                let point = [x as f32 + 0.5, y as f32 + 0.5];
                let Some((u, v)) = interpolate_uv(&corners, &uvs, point) else {
                    continue;
                };
                // uv가 1.0(오른쪽·아래 경계)이면 `width`가 되어 마지막 열·행이 빠진다 — 안쪽으로 당긴다.
                let max_x = image.width().saturating_sub(1);
                let max_y = image.height().saturating_sub(1);
                let source_x =
                    ((u * image.width() as f32).floor() as i64).clamp(0, max_x as i64) as i32;
                let source_y =
                    ((v * image.height() as f32).floor() as i64).clamp(0, max_y as i64) as i32;
                let Some(source) = image.pixel(source_x, source_y) else {
                    continue;
                };
                if source[3] == 0 {
                    continue;
                }
                let tinted = [
                    (u32::from(source[0]) * u32::from((color[0].clamp(0.0, 1.0) * 255.0) as u8)
                        / 255) as u8,
                    (u32::from(source[1]) * u32::from((color[1].clamp(0.0, 1.0) * 255.0) as u8)
                        / 255) as u8,
                    (u32::from(source[2]) * u32::from((color[2].clamp(0.0, 1.0) * 255.0) as u8)
                        / 255) as u8,
                    source[3],
                ];
                let Some(dest) = self.frame.pixel(x, y) else {
                    continue;
                };
                let blended = if additive {
                    blend_additive(dest, tinted, alpha)
                } else {
                    blend(dest, tinted, alpha)
                };
                if let Some(blended) = blended {
                    self.frame.set_pixel(
                        x,
                        y,
                        Color {
                            r: blended[0],
                            g: blended[1],
                            b: blended[2],
                            a: blended[3],
                        },
                    );
                }
            }
        }
    }
}

/// 사각형의 화면 경계.
fn quad_bounds(corners: &[[f32; 2]; 4]) -> (f32, f32, f32, f32) {
    let mut left = f32::INFINITY;
    let mut top = f32::INFINITY;
    let mut right = f32::NEG_INFINITY;
    let mut bottom = f32::NEG_INFINITY;
    for corner in corners {
        left = left.min(corner[0]);
        top = top.min(corner[1]);
        right = right.max(corner[0]);
        bottom = bottom.max(corner[1]);
    }
    (left, top, right, bottom)
}

/// 사각형(두 삼각형) 안의 점의 UV. 밖이면 `None`.
fn interpolate_uv(
    corners: &[[f32; 2]; 4],
    uvs: &[[f32; 2]; 4],
    point: [f32; 2],
) -> Option<(f32, f32)> {
    for triangle in [[0_usize, 1, 2], [0, 2, 3]] {
        let a = corners[triangle[0]];
        let b = corners[triangle[1]];
        let c = corners[triangle[2]];
        let denominator = (b[1] - c[1]) * (a[0] - c[0]) + (c[0] - b[0]) * (a[1] - c[1]);
        if denominator.abs() <= f32::EPSILON {
            continue;
        }
        let l1 =
            ((b[1] - c[1]) * (point[0] - c[0]) + (c[0] - b[0]) * (point[1] - c[1])) / denominator;
        let l2 =
            ((c[1] - a[1]) * (point[0] - c[0]) + (a[0] - c[0]) * (point[1] - c[1])) / denominator;
        let l3 = 1.0 - l1 - l2;
        if l1 >= -1e-4 && l2 >= -1e-4 && l3 >= -1e-4 {
            let u = l1 * uvs[triangle[0]][0] + l2 * uvs[triangle[1]][0] + l3 * uvs[triangle[2]][0];
            let v = l1 * uvs[triangle[0]][1] + l2 * uvs[triangle[1]][1] + l3 * uvs[triangle[2]][1];
            return Some((u.clamp(0.0, 1.0), v.clamp(0.0, 1.0)));
        }
    }
    None
}

/// 맵 데이터의 조명을 CPU 라이트맵 설정으로.
fn settings_light(data: &MapData, options: &MapViewOptions) -> Option<LightSettings> {
    if !options.apply_light {
        return None;
    }
    data.light.as_ref().and_then(LightSettings::from_map)
}

/// 배경을 그리는 순서 — 원본은 `Back`/`Front` 컨테이너를 각각 `(Z0, Z1)`로 정렬하고
/// `Z0 = Index`, `Z1 = -1`이다(=`Index` 오름차순). 실제 데이터는 파일 순서와 `Index`가
/// 다른 맵이 많아(샘플 425장 중 211장) 파일 순서로 그리면 겹치는 배경의 앞뒤가 뒤집힌다.
/// 같은 `Index`는 파일 순서를 지킨다(안정 정렬).
fn ordered_backs<'a>(
    data: &'a MapData,
    front: bool,
    visibility: &PatchVisibility,
) -> Vec<&'a Back> {
    let mut backs: Vec<&Back> = data
        .backs
        .iter()
        .filter(|back| back.is_front == front && visibility.allows(&back.condition))
        .collect();
    backs.sort_by_key(|back| back.index);
    backs
}

/// 원본 `GetBackScrollOffset` — 스크롤 배경의 시간 오프셋.
fn back_scroll_offset(back: &Back, rate: i32, explicit: i32, tile: f64, time_ms: u32) -> f64 {
    let reference = if back.absolute_distance && explicit != 0 {
        f64::from(explicit.unsigned_abs())
    } else {
        100.0
    };
    let mut offset = f64::from(rate) * reference * f64::from(time_ms) / 20_000.0;
    if tile > 0.0 {
        offset %= tile;
    }
    offset
}

/// 화면 한 축을 덮는 타일 인덱스 범위(음수 포함, 중첩 타일 포함).
fn tile_indices(start: f64, step: f64, sprite_extent: f64, screen: f64) -> (i64, i64) {
    if !start.is_finite()
        || !step.is_finite()
        || !sprite_extent.is_finite()
        || !screen.is_finite()
        || step <= 0.0
    {
        return (0, 1);
    }
    let first_f = ((-start - sprite_extent.max(0.0)) / step).floor() - 1.0;
    let last_f = ((screen - start) / step).ceil() + 1.0;
    let first = first_f.clamp(-1e15, 1e15) as i64;
    let last = last_f.clamp(-1e15, 1e15) as i64;
    (first, last.max(first.saturating_add(1)))
}

/// 원본 `IsBackVisible` — `screenMode`가 있으면 해당 화면 모드에서만 그린다.
///
/// 원본(`FrmMapRender2.SceneRendering.cs`의 `IsBackVisible`)은 이렇게 판정한다:
///
/// 1. `screenMode == 0` → 항상 그린다.
/// 2. `screenMode & 2 != 0`이고 화면이 **정확히** 1024×768 → 그린다(비트 2의 특례).
/// 3. 그 밖에는 `screenMode == display_mode + 1` → 그린다.
///
/// 그래서 `screenMode == 3`도 1024×768에서는 그려진다 — 비트 검사를 `== 2`로 바꾸면 원본과
/// 달라진다(실데이터에 `screenMode` 3인 배경이 있다). 원본과 같은 비트 의미를 유지하고,
/// 이 동작을 테스트로 고정해 둔다.
fn visible_in_screen_mode(back: &Back, options: &MapViewOptions, viewport: (u32, u32)) -> bool {
    if back.screen_mode == 0 {
        return true;
    }
    let screen = options.screen_size(viewport);
    if back.screen_mode & 2 != 0 && screen == (1024, 768) {
        return true;
    }
    i64::from(back.screen_mode) == i64::from(options.display_mode) + 1
}

/// 생명체가 붙은 층(원본 `LoadLife`: `fh`가 있으면 그 발판의 층, 없으면 `None`=하늘).
fn life_layer(life: &Life, life_layers: &BTreeMap<i32, u8>) -> Option<u8> {
    if life.foothold == 0 {
        return None;
    }
    life_layers.get(&life.foothold).copied()
}

/// 반응기를 그릴 층 — 원본 `LoadReactor`는 발판이 있는 첫 층에 넣는다(없으면 0층).
fn reactor_layer(data: &MapData) -> u8 {
    data.footholds
        .iter()
        .filter(|group| !group.footholds.is_empty())
        .map(|group| group.layer)
        .min()
        .unwrap_or(0)
}

/// 알파 두 개를 곱한다(프레임 알파 × 배치 알파).
fn mul_alpha(first: u8, second: u8) -> u8 {
    ((u32::from(first) * u32::from(second) + 127) / 255).min(255) as u8
}

/// 가산 혼합(원본 `BlendState.Additive`)을 **스트레이트 알파** 버퍼 규칙으로 합성한다.
///
/// `RasterImage`는 premultiply하지 않은 RGBA8이고 egui 합성·PNG 저장도 그렇게 읽는다. 그래서
/// 더한 뒤 알파로 나눠(premultiplied → straight) 저장해야 한다:
///
/// ```text
/// sa    = 소스알파 × 배치알파
/// out_a = min(255, dest_a + sa)
/// out_rgb = (dest_rgb·dest_a + src_rgb·sa) / out_a
/// ```
///
/// 예전에는 `dest_rgb + src_rgb·sa/255`를 그대로 straight 버퍼에 넣어, 투명 바탕 위 반투명
/// 소스가 `[200,0,0,128]` → `[100,0,0,128]`처럼 어둡게(premultiplied RGB가 straight로 저장돼
/// 알파가 한 번 더 곱해짐) 남았고, 반투명 `dest` 위에서는 `dest_a` 가중이 빠져
/// 과도하게 밝았다.
pub(crate) fn blend_additive(dest: [u8; 4], source: [u8; 4], alpha: u8) -> Option<[u8; 4]> {
    let sa = u32::from(source[3]) * u32::from(alpha) / 255;
    if sa == 0 {
        return Some(dest);
    }
    let da = u32::from(dest[3]);
    let out_a = (da + sa).min(255);
    if out_a == 0 {
        return Some([0, 0, 0, 0]);
    }
    let mix = |src: u8, dst: u8| -> u8 {
        let numerator = u32::from(src) * sa + u32::from(dst) * da;
        ((numerator + out_a / 2) / out_a).min(255) as u8
    };
    Some([
        mix(source[0], dest[0]),
        mix(source[1], dest[1]),
        mix(source[2], dest[2]),
        out_a as u8,
    ])
}

/// 소스 오버 알파 합성(스트레이트 알파). 결과가 완전 투명이면 `None`.
pub(crate) fn blend(dest: [u8; 4], source: [u8; 4], alpha: u8) -> Option<[u8; 4]> {
    let sa = u32::from(source[3]) * u32::from(alpha) / 255;
    if sa == 0 {
        return Some(dest);
    }
    let da = u32::from(dest[3]);
    let out_a = sa + da * (255 - sa) / 255;
    if out_a == 0 {
        return Some([0, 0, 0, 0]);
    }
    let mix = |src: u8, dst: u8| -> u8 {
        let numerator = u32::from(src) * sa + u32::from(dst) * da * (255 - sa) / 255;
        ((numerator + out_a / 2) / out_a).min(255) as u8
    };
    Some([
        mix(source[0], dest[0]),
        mix(source[1], dest[1]),
        mix(source[2], dest[2]),
        out_a.min(255) as u8,
    ])
}

/// 선·원·사각형(디버그 표식). `RasterImage`에 직접 그린다.
impl RasterImage {
    /// 선 하나(뷰포트 클리핑 + `i64` 브레젠험).
    pub fn draw_line(&mut self, x0: i32, y0: i32, x1: i32, y1: i32, color: Color) {
        if self.is_empty() || color.a == 0 {
            return;
        }
        let w_max_i32 = (self.width() - 1).min(i32::MAX as u32) as i32;
        let h_max_i32 = (self.height() - 1).min(i32::MAX as u32) as i32;
        let (cx0, cy0, cx1, cy1) = if x0 >= 0
            && y0 >= 0
            && x0 <= w_max_i32
            && y0 <= h_max_i32
            && x1 >= 0
            && y1 >= 0
            && x1 <= w_max_i32
            && y1 <= h_max_i32
        {
            (i64::from(x0), i64::from(y0), i64::from(x1), i64::from(y1))
        } else {
            let x0f = f64::from(x0);
            let y0f = f64::from(y0);
            let dx = f64::from(x1) - x0f;
            let dy = f64::from(y1) - y0f;
            let w_max = f64::from(self.width() - 1);
            let h_max = f64::from(self.height() - 1);
            let mut t0 = 0.0_f64;
            let mut t1 = 1.0_f64;
            for (p, q) in [(-dx, x0f), (dx, w_max - x0f), (-dy, y0f), (dy, h_max - y0f)] {
                if p == 0.0 {
                    if q < 0.0 {
                        return;
                    }
                } else {
                    let r = q / p;
                    if p < 0.0 {
                        if r > t1 {
                            return;
                        }
                        t0 = t0.max(r);
                    } else {
                        if r < t0 {
                            return;
                        }
                        t1 = t1.min(r);
                    }
                }
            }
            (
                (x0f + t0 * dx).round().clamp(0.0, w_max) as i64,
                (y0f + t0 * dy).round().clamp(0.0, h_max) as i64,
                (x0f + t1 * dx).round().clamp(0.0, w_max) as i64,
                (y0f + t1 * dy).round().clamp(0.0, h_max) as i64,
            )
        };

        let mut x = cx0;
        let mut y = cy0;
        let dx = (cx1 - cx0).abs();
        let dy = -(cy1 - cy0).abs();
        let sx = if cx0 < cx1 { 1_i64 } else { -1_i64 };
        let sy = if cy0 < cy1 { 1_i64 } else { -1_i64 };
        let mut error = dx + dy;
        loop {
            self.set_pixel(x as i32, y as i32, color);
            if x == cx1 && y == cy1 {
                break;
            }
            let double = 2 * error;
            if double >= dy {
                error += dy;
                x += sx;
            }
            if double <= dx {
                error += dx;
                y += sy;
            }
        }
    }

    /// 속이 찬 원(뷰포트 클리핑 + 오버플로 방지).
    pub fn draw_circle(&mut self, cx: i32, cy: i32, radius: i32, color: Color) {
        if radius < 0 || color.a == 0 || self.is_empty() {
            return;
        }
        let cx64 = i64::from(cx);
        let cy64 = i64::from(cy);
        let r = i64::from(radius);
        let x0 = (cx64 - r).max(0);
        let y0 = (cy64 - r).max(0);
        let x1 = (cx64 + r).min(i64::from(self.width()) - 1);
        let y1 = (cy64 + r).min(i64::from(self.height()) - 1);
        if x0 > x1 || y0 > y1 {
            return;
        }
        let r_sq = i128::from(r) * i128::from(r);
        for py in y0..=y1 {
            let dy = i128::from(py - cy64);
            let dy_sq = dy * dy;
            for px in x0..=x1 {
                let dx = i128::from(px - cx64);
                if dx * dx + dy_sq <= r_sq {
                    self.set_pixel(px as i32, py as i32, color);
                }
            }
        }
    }

    /// 사각형 테두리.
    pub fn draw_rect(&mut self, x0: i32, y0: i32, x1: i32, y1: i32, color: Color) {
        self.draw_line(x0, y0, x1, y0, color);
        self.draw_line(x1, y0, x1, y1, color);
        self.draw_line(x1, y1, x0, y1, color);
        self.draw_line(x0, y1, x0, y0, color);
    }
}

/// 미니맵 합성 설정.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MinimapOptions {
    /// 결과 폭.
    pub width: u32,
    /// 결과 높이.
    pub height: u32,
    /// 배경(미니맵이 덮지 않는 곳).
    pub background: Color,
    /// 카메라 사각형 색(원본 노란 테두리).
    pub camera_color: Color,
}

impl MinimapOptions {
    /// 크기만 정한 기본 설정(반투명 검정 바탕, 노란 카메라 테두리).
    #[must_use]
    pub const fn new(width: u32, height: u32) -> Self {
        Self {
            width,
            height,
            background: Color {
                r: 0,
                g: 0,
                b: 0,
                a: 178,
            },
            camera_color: Color {
                r: 255,
                g: 220,
                b: 40,
                a: 255,
            },
        }
    }
}

/// 미니맵 한 장(원본 `UIMiniMap`의 미니맵 본체 + 카메라 사각형).
///
/// * 캔버스는 `miniMap/width·height·centerX·centerY`가 가리키는 월드 영역([`MiniMapInfo::map_region`])을
///   그린다. 크기가 0이면 원본처럼 카메라의 월드 사각형을 쓴다.
/// * 캔버스는 비율을 지켜 결과 안에 가운데로 넣는다(원본 `offset = (rect - canvas) / 2`). 지금
///   보이는 월드 사각형(`camera`)도 **그 캔버스가 들어간 사각형**에 맞춰 노란 테두리를 그린다
///   (예전에는 레터박스 여백을 무시하고 결과 전체에 그리고, 카메라가 지역 밖일 때 테두리 선만
///   남겼다).
#[must_use]
pub fn render_minimap(
    mini: &MiniMapInfo,
    canvas: Option<&RasterImage>,
    camera: MapRect,
    options: &MinimapOptions,
) -> RasterImage {
    let mut frame = RasterImage::new(options.width.max(1), options.height.max(1));
    if options.background.a > 0 {
        frame.fill(options.background);
    }
    // 0 크기 옵션은 여기서 1로 올라간다. 아래 계산은 전부 **실제 프레임 크기**를 쓴다 —
    // 예전에는 `options.width as i32 - 1`이 `-1`이 되어 `clamp(0, -1)`이 패닉했다.
    let out_w = frame.width();
    let out_h = frame.height();
    let region = mini.map_region().unwrap_or(camera);
    if region.width() <= 0 || region.height() <= 0 {
        return frame;
    }
    // 캔버스가 있으면 그 사각형이 지역 전체를 나타낸다(비율 유지·가운데). 없으면 결과 전체.
    let (draw_x, draw_y, draw_w, draw_h) = match canvas.filter(|canvas| !canvas.is_empty()) {
        Some(canvas) => {
            let scale =
                (out_w as f32 / canvas.width() as f32).min(out_h as f32 / canvas.height() as f32);
            let width = ((canvas.width() as f32 * scale).round().max(1.0) as u32).min(out_w);
            let height = ((canvas.height() as f32 * scale).round().max(1.0) as u32).min(out_h);
            let offset_x = (out_w - width) / 2;
            let offset_y = (out_h - height) / 2;
            blit_scaled(
                &mut frame,
                canvas,
                offset_x as i32,
                offset_y as i32,
                width,
                height,
            );
            (
                offset_x as i32,
                offset_y as i32,
                width as i32,
                height as i32,
            )
        }
        None => (0, 0, out_w as i32, out_h as i32),
    };
    // 카메라가 지역 밖으로 완전히 나갔으면 그리지 않는다 — 양 끝을 `0`/`max`로 눌러 테두리
    // 1px 선만 남기지 않는다.
    if camera.right <= region.left
        || camera.left >= region.right
        || camera.bottom <= region.top
        || camera.top >= region.bottom
    {
        return frame;
    }
    // 월드 → 미니맵 픽셀(캔버스가 들어간 사각형 기준 — 레터박스 여백을 지킨다).
    // `f64`로 투영하고 먼저 클램프한 뒤 `i32`로 바꿔 큰 `camera` 좌표에서도 오버플로가 없다.
    let region_w = f64::from(region.right) - f64::from(region.left);
    let region_h = f64::from(region.bottom) - f64::from(region.top);
    if region_w <= 0.0 || region_h <= 0.0 || draw_w <= 0 || draw_h <= 0 {
        return frame;
    }
    let scale_x = f64::from(draw_w) / region_w;
    let scale_y = f64::from(draw_h) / region_h;
    let right_edge = draw_x + draw_w - 1;
    let bottom_edge = draw_y + draw_h - 1;
    let map_x = |world: i32| -> i32 {
        let projected =
            f64::from(draw_x) + ((f64::from(world) - f64::from(region.left)) * scale_x).round();
        projected.clamp(f64::from(draw_x), f64::from(right_edge)) as i32
    };
    let map_y = |world: i32| -> i32 {
        let projected =
            f64::from(draw_y) + ((f64::from(world) - f64::from(region.top)) * scale_y).round();
        projected.clamp(f64::from(draw_y), f64::from(bottom_edge)) as i32
    };
    let left = map_x(camera.left);
    let right = map_x(camera.right);
    let top = map_y(camera.top);
    let bottom = map_y(camera.bottom);
    frame.draw_rect(left, top, right, bottom, options.camera_color);
    frame
}

/// 그림을 `target` 크기로 늘려 그 사각형에 알파 합성한다(최근접 표본).
fn blit_scaled(
    target: &mut RasterImage,
    source: &RasterImage,
    x: i32,
    y: i32,
    width: u32,
    height: u32,
) {
    if width == 0 || height == 0 || source.is_empty() {
        return;
    }
    for dy in 0..height {
        let source_y = (u64::from(dy) * u64::from(source.height()) / u64::from(height)) as u32;
        for dx in 0..width {
            let source_x = (u64::from(dx) * u64::from(source.width()) / u64::from(width)) as u32;
            let Some(src) = source.pixel(source_x as i32, source_y as i32) else {
                continue;
            };
            let dst_x = x + dx as i32;
            let dst_y = y + dy as i32;
            let Some(dest) = target.pixel(dst_x, dst_y) else {
                continue;
            };
            if let Some(blended) = blend(dest, src, 255) {
                target.set_pixel(
                    dst_x,
                    dst_y,
                    Color {
                        r: blended[0],
                        g: blended[1],
                        b: blended[2],
                        a: blended[3],
                    },
                );
            }
        }
    }
}

/// 타일 모드가 실제로 쓰이는지 보는 헬퍼(테스트·진단).
#[must_use]
pub fn tile_mode_summary(mode: TileMode) -> &'static str {
    if mode.is_none() {
        "none"
    } else if mode.scroll_horizontal() || mode.scroll_vertical() {
        "scroll"
    } else if mode.horizontal() && mode.vertical() {
        "both"
    } else if mode.horizontal() {
        "horizontal"
    } else {
        "vertical"
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::sync::Arc;

    use wcr_core::Color;
    use wcr_core::map::{Back, Layer, MapData, MapRect, Obj, Tile, TileMode};

    use super::{MapCamera, MapViewOptions, SpriteFrame, SpriteSource, render_map};

    /// 테스트 그림 하나(색·크기·기준점·z).
    type SolidEntry = (Color, (u32, u32), (i32, i32), i32);

    /// 키마다 단색 그림을 주는 해석기.
    #[derive(Default)]
    struct SolidSprites {
        frames: BTreeMap<String, SolidEntry>,
        asked: Vec<String>,
    }

    impl SolidSprites {
        fn add(&mut self, key: &str, color: [u8; 4], size: (u32, u32), origin: (i32, i32)) {
            self.add_with_z(key, color, size, origin, 0);
        }

        fn add_with_z(
            &mut self,
            key: &str,
            color: [u8; 4],
            size: (u32, u32),
            origin: (i32, i32),
            z: i32,
        ) {
            self.frames.insert(
                key.to_owned(),
                (
                    Color {
                        r: color[0],
                        g: color[1],
                        b: color[2],
                        a: color[3],
                    },
                    size,
                    origin,
                    z,
                ),
            );
        }
    }

    impl SpriteSource for SolidSprites {
        fn frame(&mut self, key: &str, _time_ms: u32) -> Option<SpriteFrame> {
            self.asked.push(key.to_owned());
            let (color, size, origin, z) = *self.frames.get(key)?;
            let mut image = crate::painter::RasterImage::new(size.0, size.1);
            image.fill(color);
            Some(SpriteFrame::new(Arc::new(image), origin).with_z(z))
        }
    }

    fn empty_map() -> MapData {
        MapData {
            layers: (0..8)
                .map(|level| Layer {
                    level,
                    ..Layer::default()
                })
                .collect(),
            vrect: MapRect::new(0, 0, 100, 100),
            ..MapData::default()
        }
    }

    fn pixel(image: &crate::painter::RasterImage, x: i32, y: i32) -> [u8; 4] {
        image.pixel(x, y).expect("픽셀")
    }

    #[test]
    fn fit_all_shows_whole_world() {
        let world = MapRect::new(0, 0, 800, 600);
        let camera = MapCamera::fit_all(world, 400, 300);
        assert!((camera.zoom() - 0.5).abs() < 1e-6);
        assert_eq!(camera.center(), (400.0, 300.0));
        // 지도 전체가 화면 안에 들어온다.
        let (left, top) = camera.world_to_screen(0.0, 0.0);
        let (right, bottom) = camera.world_to_screen(800.0, 600.0);
        assert!(left >= -1.0 && top >= -1.0, "{left},{top}");
        assert!(right <= 401.0 && bottom <= 301.0, "{right},{bottom}");

        // 작은 지도는 늘리지 않는다.
        let camera = MapCamera::fit_all(MapRect::new(0, 0, 40, 30), 400, 300);
        assert_eq!(camera.zoom(), 1.0);
    }

    #[test]
    fn camera_fit_pan_zoom_and_clamp() {
        let world = MapRect::new(-100, -50, 300, 150);
        let mut camera = MapCamera::fit(world, 200, 100);
        assert_eq!(camera.center(), (100.0, 50.0));
        assert_eq!(camera.zoom(), 1.0);

        // 화면 중심은 월드 중심을 가리킨다.
        let (sx, sy) = camera.world_to_screen(100.0, 50.0);
        assert!((sx - 100.0).abs() < 1e-3 && (sy - 50.0).abs() < 1e-3);

        // 끌기: 오른쪽으로 10px 끌면 중심은 왼쪽으로 10.
        camera.pan_screen(10.0, 0.0);
        assert!((camera.center().0 - 90.0).abs() < 1e-3);

        // 경계 밖으로는 나가지 않는다.
        camera.pan_screen(-10_000.0, -10_000.0);
        assert!(
            (camera.center().0 - 200.0).abs() < 1e-3,
            "오른쪽 끝: {}",
            camera.center().0
        );
        assert!(
            (camera.center().1 - 100.0).abs() < 1e-3,
            "아래 끝: {}",
            camera.center().1
        );

        // 줌은 커서 아래 점을 고정한다.
        camera.set_center(100.0, 50.0);
        let before = camera.screen_to_world(30.0, 60.0);
        camera.zoom_at((30.0, 60.0), 2.0);
        let after = camera.screen_to_world(30.0, 60.0);
        assert!((before.0 - after.0).abs() < 1e-3);
        assert!((before.1 - after.1).abs() < 1e-3);
        assert_eq!(camera.zoom(), 2.0);

        // 배율은 범위로 자른다.
        camera.set_zoom(1000.0);
        assert_eq!(camera.zoom(), super::MAX_ZOOM);
        camera.set_zoom(0.0);
        assert_eq!(camera.zoom(), super::MIN_ZOOM);

        let unclamped = super::MapCamera::new_unclamped(
            (0.0, 0.0),
            0.005,
            100,
            100,
            wcr_core::map::MapRect::new(-1000, -1000, 1000, 1000),
        );
        assert!((unclamped.zoom() - 0.005).abs() < 1e-6);

        let unclamped_nan = super::MapCamera::new_unclamped(
            (f32::NAN, f32::INFINITY),
            0.005,
            100,
            100,
            wcr_core::map::MapRect::new(-100, 0, 100, 200),
        );
        assert_eq!(unclamped_nan.center(), (0.0, 100.0));
    }

    #[test]
    fn draws_back_tile_and_object_with_order() {
        let mut map = empty_map();
        let mut back = Back {
            index: 0,
            set: Some("bg".to_owned()),
            no: Some("0".to_owned()),
            ani: 0,
            x: 0,
            y: 0,
            rx: -100,
            ry: -100,
            tile_mode: TileMode::NONE,
            alpha: 255,
            ..Back::default()
        };
        back.is_front = false;
        map.backs.push(back);
        map.layers[0].tile_set = Some("ts".to_owned());
        map.layers[0].tiles.push(Tile {
            index: 0,
            u: Some("bsc".to_owned()),
            no: Some("0".to_owned()),
            x: 10,
            y: 10,
            z_m: None,
        });
        map.layers[0].objects.push(Obj {
            index: 0,
            set: Some("obj".to_owned()),
            l0: Some("a".to_owned()),
            l1: Some("b".to_owned()),
            l2: Some("c".to_owned()),
            x: 12,
            y: 12,
            z: 1,
            flip: false,
            hide: false,
            light: false,
            spine_ani: None,
            ..Obj::default()
        });

        let mut sprites = SolidSprites::default();
        sprites.add("Map/Back/bg.img/back/0", [0, 0, 255, 255], (4, 4), (0, 0));
        sprites.add("Map/Tile/ts.img/bsc/0", [0, 255, 0, 255], (4, 4), (0, 0));
        sprites.add("Map/Obj/obj.img/a/b/c", [255, 0, 0, 255], (4, 4), (0, 0));

        let camera = MapCamera::new((50.0, 50.0), 1.0, 100, 100, map.vrect);
        let options = MapViewOptions::default();
        let (image, stats) = render_map(&map, &camera, &mut sprites, &options);
        assert_eq!(stats.backs, 1);
        assert_eq!(stats.tiles, 1);
        assert_eq!(stats.objects, 1);

        // 배경은 화면 전체를 덮는다.
        assert_eq!(pixel(&image, 2, 2), [0, 0, 255, 255]);
        // 타일과 오브젝트가 겹치는 곳은 **타일**이 나중에 그려져 이긴다(원본 컨테이너 순서).
        assert_eq!(pixel(&image, 13, 13), [0, 255, 0, 255]);
        // 오브젝트만 있는 곳.
        assert_eq!(pixel(&image, 15, 15), [255, 0, 0, 255]);
    }

    #[test]
    fn patch_visibility_hides_tagged_and_quest_gated_items() {
        use wcr_core::map::{DisplayCondition, QuestCondition};
        let mut map = empty_map();
        map.backs.push(Back {
            set: Some("bg".to_owned()),
            no: Some("0".to_owned()),
            rx: -100,
            ry: -100,
            alpha: 255,
            condition: DisplayCondition {
                quests: vec![QuestCondition { id: 1000, state: 1 }],
                ..DisplayCondition::default()
            },
            ..Back::default()
        });
        map.layers[0].objects.push(Obj {
            set: Some("obj".to_owned()),
            l0: Some("a".to_owned()),
            l1: Some("b".to_owned()),
            l2: Some("c".to_owned()),
            x: 12,
            y: 12,
            condition: DisplayCondition {
                tags: vec!["night".to_owned()],
                ..DisplayCondition::default()
            },
            ..Obj::default()
        });
        let mut sprites = SolidSprites::default();
        sprites.add("Map/Back/bg.img/back/0", [0, 0, 255, 255], (4, 4), (0, 0));
        sprites.add("Map/Obj/obj.img/a/b/c", [255, 0, 0, 255], (4, 4), (0, 0));
        let camera = MapCamera::new((50.0, 50.0), 1.0, 100, 100, map.vrect);

        let mut options = MapViewOptions::default();
        let (_, stats) = render_map(&map, &camera, &mut sprites, &options);
        assert_eq!((stats.backs, stats.objects), (1, 1), "기본은 모두 보인다");

        options.visibility.set_tag_visible("night", false);
        options.visibility.set_quest(1000, 2);
        let (image, stats) = render_map(&map, &camera, &mut sprites, &options);
        assert_eq!((stats.backs, stats.objects), (0, 0));
        assert_eq!(pixel(&image, 15, 15)[3], 0, "아무것도 그리지 않는다");

        options
            .visibility
            .set_quest(1000, wcr_core::map::ANY_QUEST_STATE);
        let (_, stats) = render_map(&map, &camera, &mut sprites, &options);
        assert_eq!((stats.backs, stats.objects), (1, 0), "-1은 모든 상태");
    }

    #[test]
    fn backs_draw_in_index_order_not_file_order() {
        // 실제 데이터는 `back` 노드 이름(=`Index`)이 파일 순서와 다른 맵이 많다
        // (예: 0,1,2,5,4,6,7,3…). 원본은 컨테이너를 `Z0 = Index`로 정렬하므로 파일 순서가
        // 아니라 Index 순서로 그린다 — 나중에 그린 배경이 위에 온다.
        let mut map = empty_map();
        let later = Back {
            index: 1,
            set: Some("bg".to_owned()),
            no: Some("1".to_owned()),
            x: 0,
            y: 0,
            rx: -100,
            ry: -100,
            alpha: 255,
            ..Back::default()
        };
        map.backs.push(later); // 파일에서 먼저 나오지만 Index=1
        let earlier = Back {
            index: 0,
            set: Some("bg".to_owned()),
            no: Some("0".to_owned()),
            rx: -100,
            ry: -100,
            alpha: 255,
            ..Back::default()
        };
        map.backs.push(earlier);

        let mut sprites = SolidSprites::default();
        sprites.add("Map/Back/bg.img/back/0", [0, 0, 200, 255], (8, 8), (0, 0));
        sprites.add("Map/Back/bg.img/back/1", [200, 0, 0, 255], (8, 8), (0, 0));
        let camera = MapCamera::new((4.0, 4.0), 1.0, 8, 8, MapRect::new(0, 0, 8, 8));
        let (image, stats) = render_map(&map, &camera, &mut sprites, &MapViewOptions::default());
        assert_eq!(stats.backs, 2);
        // Index=1(빨강)이 나중에 그려져 이긴다.
        assert_eq!(pixel(&image, 2, 2), [200, 0, 0, 255]);
    }

    #[test]
    fn flipped_back_uses_mirrored_origin() {
        // 배경도 뒤집히면 기준점이 `(폭 - origin.x, origin.y)`가 된다
        // (원본 `MeshBatcher.DrawItem`). 4×2 그림, origin (1,2), 위치 (20,20)이면
        // 뒤집힌 왼쪽 = 20 - (4-1) = 17 (안 뒤집힌 왼쪽 = 19).
        let mut map = empty_map();
        let mut back = Back {
            index: 0,
            set: Some("bg".to_owned()),
            no: Some("0".to_owned()),
            x: 20,
            y: 20,
            rx: -100,
            ry: -100,
            alpha: 255,
            flip: true,
            ..Back::default()
        };
        back.is_front = false;
        map.backs.push(back);
        let mut sprites = SolidSprites::default();
        sprites.add("Map/Back/bg.img/back/0", [200, 0, 0, 255], (4, 2), (1, 2));
        let camera = MapCamera::new((20.0, 20.0), 1.0, 40, 40, MapRect::new(0, 0, 40, 40));
        let (image, _) = render_map(&map, &camera, &mut sprites, &MapViewOptions::default());
        assert_eq!(pixel(&image, 17, 18), [200, 0, 0, 255]);
        assert_eq!(pixel(&image, 16, 18), [0, 0, 0, 0]);
        // 뒤집지 않았을 때의 자리(19..22)는 비어 있어야 한다.
        assert_eq!(pixel(&image, 22, 18), [0, 0, 0, 0]);
    }

    #[test]
    fn flipped_back_tiling_covers_screen_leftwards() {
        // 뒤집힌 배경의 타일도 뒤집힌 기준점을 따라 왼쪽으로 이어진다(화면을 빈틈없이 덮는다).
        let mut map = empty_map();
        map.backs.push(Back {
            index: 0,
            set: Some("bg".to_owned()),
            no: Some("0".to_owned()),
            x: 0,
            y: 0,
            cx: 4,
            cy: 0,
            rx: -100,
            ry: -100,
            tile_mode: TileMode::HORIZONTAL,
            alpha: 255,
            flip: true,
            ..Back::default()
        });
        let mut sprites = SolidSprites::default();
        sprites.add("Map/Back/bg.img/back/0", [10, 20, 30, 255], (4, 4), (0, 0));
        let camera = MapCamera::new((20.0, 2.0), 1.0, 40, 10, MapRect::new(0, 0, 40, 10));
        let (image, stats) = render_map(&map, &camera, &mut sprites, &MapViewOptions::default());
        assert_eq!(stats.backs, 1);
        for x in 0..40 {
            assert_eq!(pixel(&image, x, 4), [10, 20, 30, 255], "x={x}");
        }
    }

    #[test]
    fn fit_all_keeps_whole_large_map_visible_in_narrow_viewport() {
        // 헤네시스(VR 370,-1100 ~ 6200,664 = 5830×1764)를 400×240 패널에 넣으려면 0.0686배가
        // 필요하다. 배율 하한이 0.1이면 `맞춤`인데도 지도 양옆이 잘린다.
        let world = MapRect::new(370, -1100, 6200, 664);
        let camera = MapCamera::fit_all(world, 400, 240);
        assert!(camera.zoom() < 0.1, "배율 {}", camera.zoom());
        let (left, top) = camera.world_to_screen(370.0, -1100.0);
        let (right, bottom) = camera.world_to_screen(6200.0, 664.0);
        assert!(left >= -1.0 && top >= -1.0, "{left},{top}");
        assert!(right <= 401.0 && bottom <= 241.0, "{right},{bottom}");
    }

    #[test]
    fn front_back_draws_over_layers() {
        let mut map = empty_map();
        map.layers[0].tile_set = Some("ts".to_owned());
        map.layers[0].tiles.push(Tile {
            index: 0,
            u: Some("bsc".to_owned()),
            no: Some("0".to_owned()),
            x: 0,
            y: 0,
            z_m: None,
        });
        map.backs.push(Back {
            index: 0,
            set: Some("front".to_owned()),
            no: Some("0".to_owned()),
            ani: 0,
            x: 0,
            y: 0,
            rx: -100,
            ry: -100,
            alpha: 255,
            is_front: true,
            ..Back::default()
        });
        let mut sprites = SolidSprites::default();
        sprites.add("Map/Tile/ts.img/bsc/0", [0, 255, 0, 255], (4, 4), (0, 0));
        sprites.add(
            "Map/Back/front.img/back/0",
            [255, 0, 255, 255],
            (4, 4),
            (0, 0),
        );
        let camera = MapCamera::new((2.0, 2.0), 1.0, 8, 8, MapRect::new(0, 0, 8, 8));
        let (image, stats) = render_map(&map, &camera, &mut sprites, &MapViewOptions::default());
        assert_eq!(stats.fronts, 1);
        assert_eq!(pixel(&image, 2, 2), [255, 0, 255, 255]);
    }

    #[test]
    fn horizontal_tiling_repeats_by_cx() {
        let mut map = empty_map();
        map.backs.push(Back {
            index: 0,
            set: Some("bg".to_owned()),
            no: Some("0".to_owned()),
            ani: 0,
            x: 0,
            y: 0,
            cx: 4,
            cy: 0,
            rx: -100,
            ry: -100,
            tile_mode: TileMode::HORIZONTAL,
            alpha: 255,
            ..Back::default()
        });
        let mut sprites = SolidSprites::default();
        sprites.add("Map/Back/bg.img/back/0", [10, 20, 30, 255], (4, 4), (0, 0));
        let camera = MapCamera::new((20.0, 2.0), 1.0, 40, 10, MapRect::new(0, 0, 40, 10));
        let (image, stats) = render_map(&map, &camera, &mut sprites, &MapViewOptions::default());
        assert_eq!(stats.backs, 1);
        for x in 0..40 {
            assert_eq!(pixel(&image, x, 4), [10, 20, 30, 255], "x={x}");
        }
    }

    #[test]
    fn missing_and_offscreen_are_counted() {
        let mut map = empty_map();
        map.layers[0].tile_set = Some("ts".to_owned());
        map.layers[0].tiles.push(Tile {
            index: 0,
            u: Some("bsc".to_owned()),
            no: Some("0".to_owned()),
            x: 10_000,
            y: 10_000,
            z_m: None,
        });
        map.layers[0].tiles.push(Tile {
            index: 1,
            u: Some("bsc".to_owned()),
            no: Some("9".to_owned()),
            x: 50,
            y: 50,
            z_m: None,
        });
        let mut sprites = SolidSprites::default();
        sprites.add("Map/Tile/ts.img/bsc/0", [1, 2, 3, 255], (4, 4), (0, 0));
        let camera = MapCamera::new((50.0, 50.0), 1.0, 100, 100, map.vrect);
        let (_, stats) = render_map(&map, &camera, &mut sprites, &MapViewOptions::default());
        assert_eq!(stats.missing, 1);
        assert_eq!(stats.missing_keys, vec!["Map/Tile/ts.img/bsc/9".to_owned()]);
        assert_eq!(stats.tiles, 0);
        assert!(stats.culled >= 1, "{stats:?}");
    }

    #[test]
    fn alpha_blends_with_background() {
        let mut map = empty_map();
        map.layers[0].tile_set = Some("ts".to_owned());
        map.layers[0].tiles.push(Tile {
            index: 0,
            u: Some("bsc".to_owned()),
            no: Some("0".to_owned()),
            x: 0,
            y: 0,
            z_m: None,
        });
        let mut sprites = SolidSprites::default();
        // 절반 투명 흰 그림.
        sprites.add(
            "Map/Tile/ts.img/bsc/0",
            [255, 255, 255, 128],
            (4, 4),
            (0, 0),
        );
        let camera = MapCamera::new((2.0, 2.0), 1.0, 8, 8, MapRect::new(0, 0, 8, 8));
        let options = MapViewOptions {
            background: Color {
                r: 0,
                g: 0,
                b: 0,
                a: 255,
            },
            ..MapViewOptions::default()
        };
        let (image, _) = render_map(&map, &camera, &mut sprites, &options);
        let blended = pixel(&image, 2, 2);
        assert!(blended[0] > 120 && blended[0] < 135, "{blended:?}");
        assert_eq!(blended[3], 255);
    }

    #[test]
    fn overlay_toggles_draw_marks() {
        let mut map = empty_map();
        map.footholds.push(wcr_core::map::FootholdGroup {
            index: 0,
            layer: 0,
            footholds: vec![wcr_core::map::Foothold {
                id: 1,
                x1: 0,
                y1: 50,
                x2: 100,
                y2: 50,
                prev: 0,
                next: 0,
                piece: 0,
                layer: 0,
                group: 0,
            }],
        });
        map.portals.push(wcr_core::map::Portal {
            index: 0,
            name: Some("sp".to_owned()),
            kind: wcr_core::map::PortalKind::StartPoint,
            x: 50,
            y: 50,
            horizontal_impact: 0,
            vertical_impact: 0,
            h_range: 0,
            v_range: 0,
            to_map: None,
            to_name: None,
            script: None,
            image: 0,
            enchant_portal: false,
            shown_at_minimap: false,
        });
        let mut sprites = SolidSprites::default();
        let camera = MapCamera::new((50.0, 50.0), 1.0, 100, 100, map.vrect);
        let (plain, _) = render_map(&map, &camera, &mut sprites, &MapViewOptions::default());
        assert_eq!(pixel(&plain, 50, 50), [0, 0, 0, 0]);

        let options = MapViewOptions {
            show_footholds: true,
            show_portals: true,
            show_bounds: true,
            ..MapViewOptions::default()
        };
        let (marked, stats) = render_map(&map, &camera, &mut sprites, &options);
        assert_eq!(stats.footholds, 1);
        assert_eq!(stats.portals, 1);
        assert_ne!(pixel(&marked, 50, 50), [0, 0, 0, 0]);
    }

    #[test]
    fn zoom_scales_sprites() {
        let mut map = empty_map();
        map.layers[0].tile_set = Some("ts".to_owned());
        map.layers[0].tiles.push(Tile {
            index: 0,
            u: Some("bsc".to_owned()),
            no: Some("0".to_owned()),
            x: 0,
            y: 0,
            z_m: None,
        });
        let mut sprites = SolidSprites::default();
        sprites.add("Map/Tile/ts.img/bsc/0", [9, 9, 9, 255], (4, 4), (0, 0));
        // 중심을 4,4로 두면 타일은 화면 6,6에서 시작한다(8px → 16px).
        let camera = MapCamera::new((4.0, 4.0), 2.0, 32, 32, MapRect::new(0, 0, 8, 8));
        let (image, _) = render_map(&map, &camera, &mut sprites, &MapViewOptions::default());
        assert_eq!(pixel(&image, 8, 8), [9, 9, 9, 255]);
        assert_eq!(pixel(&image, 15, 15), [9, 9, 9, 255]);
        assert_eq!(pixel(&image, 16, 16), [0, 0, 0, 0]);
        assert_eq!(pixel(&image, 5, 5), [0, 0, 0, 0]);
    }

    #[test]
    fn tile_sort_uses_frame_z() {
        let mut map = empty_map();
        map.layers[0].tile_set = Some("ts".to_owned());
        // 파일 순서는 0,1이지만 z가 1,0이라 1번 타일이 먼저 그려진다.
        map.layers[0].tiles.push(Tile {
            index: 0,
            u: Some("bsc".to_owned()),
            no: Some("0".to_owned()),
            x: 0,
            y: 0,
            z_m: None,
        });
        map.layers[0].tiles.push(Tile {
            index: 1,
            u: Some("bsc".to_owned()),
            no: Some("1".to_owned()),
            x: 1,
            y: 0,
            z_m: None,
        });
        let mut sprites = SolidSprites::default();
        sprites.add_with_z("Map/Tile/ts.img/bsc/0", [1, 0, 0, 255], (4, 4), (0, 0), 1);
        sprites.add_with_z("Map/Tile/ts.img/bsc/1", [0, 1, 0, 255], (4, 4), (0, 0), 0);
        let camera = MapCamera::new((2.0, 2.0), 1.0, 8, 8, MapRect::new(0, 0, 8, 8));
        let (image, _) = render_map(&map, &camera, &mut sprites, &MapViewOptions::default());
        // 겹치는 2..5 픽셀: z=1 타일(빨강)이 나중에 그려져 이긴다.
        assert_eq!(pixel(&image, 2, 2), [1, 0, 0, 255]);
        // z=0 타일만 있는 오른쪽 1px.
        assert_eq!(pixel(&image, 6, 2), [0, 1, 0, 255]);
    }
}

#[cfg(test)]
mod flip_tests {
    use std::collections::BTreeMap;
    use std::sync::Arc;

    use wcr_core::map::{Layer, MapData, MapRect, Obj};

    use super::{MapCamera, MapViewOptions, SpriteFrame, SpriteSource, render_map};

    struct OneSprite(Arc<crate::painter::RasterImage>, (i32, i32));

    impl SpriteSource for OneSprite {
        fn frame(&mut self, _key: &str, _time: u32) -> Option<SpriteFrame> {
            Some(SpriteFrame::new(self.0.clone(), self.1))
        }
    }

    fn map_with_obj(flip: bool) -> MapData {
        let mut map = MapData {
            vrect: MapRect::new(0, 0, 40, 40),
            layers: (0..8)
                .map(|level| Layer {
                    level,
                    ..Layer::default()
                })
                .collect(),
            ..MapData::default()
        };
        map.layers[0].objects.push(Obj {
            index: 0,
            set: Some("s".to_owned()),
            l0: Some("a".to_owned()),
            l1: Some("b".to_owned()),
            l2: Some("c".to_owned()),
            x: 20,
            y: 20,
            z: 0,
            flip,
            hide: false,
            light: false,
            spine_ani: None,
            ..Obj::default()
        });
        let _ = BTreeMap::<String, u8>::new();
        map
    }

    #[test]
    fn flipped_sprite_mirrors_around_origin() {
        // 4×2 그림, 기준점 (1,2). 뒤집으면 기준점이 (w-1, 2) = (3,2)이 되어 왼쪽으로 3칸 옮겨진다.
        let mut image = crate::painter::RasterImage::new(4, 2);
        image.fill(wcr_core::Color {
            r: 200,
            g: 0,
            b: 0,
            a: 255,
        });
        let image = Arc::new(image);
        let camera = MapCamera::new((20.0, 20.0), 1.0, 40, 40, MapRect::new(0, 0, 40, 40));

        let mut normal = OneSprite(image.clone(), (1, 2));
        let (plain, _) = render_map(
            &map_with_obj(false),
            &camera,
            &mut normal,
            &MapViewOptions::default(),
        );
        // 정상: 왼쪽 = 20 - 1 = 19.
        assert_eq!(plain.pixel(19, 18), Some([200, 0, 0, 255]));
        assert_eq!(plain.pixel(18, 18), Some([0, 0, 0, 0]));

        let mut flipped = OneSprite(image, (1, 2));
        let (mirror, _) = render_map(
            &map_with_obj(true),
            &camera,
            &mut flipped,
            &MapViewOptions::default(),
        );
        // 뒤집힘: 왼쪽 = 20 - 3 = 17.
        assert_eq!(mirror.pixel(17, 18), Some([200, 0, 0, 255]));
        assert_eq!(mirror.pixel(16, 18), Some([0, 0, 0, 0]));
    }
}

#[cfg(test)]
mod slice2_tests {
    use std::collections::BTreeMap;
    use std::sync::Arc;

    use wcr_core::Color;
    use wcr_core::map::{
        Back, Layer, Life, LifeAnimation, LifeKind, LifePose, Light2D, MapData, MapLight, MapRect,
        MiniMapInfo, Obj, ObjMotion, ObjMoveNode, Particle, ParticlePlacement, Reactor, Tile,
        TileMode,
    };

    use super::{
        MapCamera, MapViewOptions, MinimapOptions, PreviewPlacement, SpriteFrame, SpriteSequence,
        SpriteSource, render_map, render_minimap,
    };
    use crate::painter::RasterImage;

    /// 키별로 미리 만든 프레임을 그대로 주는 해석기(시간을 무시한다).
    #[derive(Default)]
    struct Scripted {
        frames: BTreeMap<String, SpriteFrame>,
    }

    impl Scripted {
        fn add(&mut self, key: &str, color: [u8; 4], size: (u32, u32)) {
            self.insert(key, solid(color, size));
        }

        fn insert(&mut self, key: &str, frame: SpriteFrame) {
            self.frames.insert(key.to_owned(), frame);
        }
    }

    impl SpriteSource for Scripted {
        fn frame(&mut self, key: &str, time_ms: u32) -> Option<SpriteFrame> {
            let mut frame = self.frames.get(key).cloned()?;
            // 시간에 따라 프레임을 고르는 경로도 여기서 한 번 거친다(시퀀스 테스트용).
            frame.alpha = frame.alpha_at((time_ms % 1000) as f32 / 1000.0);
            Some(frame)
        }
    }

    fn solid(color: [u8; 4], size: (u32, u32)) -> SpriteFrame {
        let mut image = RasterImage::new(size.0, size.1);
        image.fill(Color {
            r: color[0],
            g: color[1],
            b: color[2],
            a: color[3],
        });
        SpriteFrame::new(Arc::new(image), (0, 0))
    }

    fn empty_map() -> MapData {
        MapData {
            vrect: MapRect::new(0, 0, 100, 100),
            layers: (0..8)
                .map(|level| Layer {
                    level,
                    ..Layer::default()
                })
                .collect(),
            ..MapData::default()
        }
    }

    fn black_background() -> Color {
        Color {
            r: 0,
            g: 0,
            b: 0,
            a: 255,
        }
    }

    fn tile_at(x: i32, y: i32) -> Tile {
        Tile {
            index: 0,
            u: Some("bsc".to_owned()),
            no: Some("0".to_owned()),
            x,
            y,
            z_m: None,
        }
    }

    #[test]
    fn sequence_picks_frames_by_delay_and_lerps_alpha() {
        let frames = vec![
            solid([200, 0, 0, 255], (2, 2)).with_alpha(0, 200),
            solid([0, 0, 200, 255], (2, 2)),
        ];
        let sequence = SpriteSequence::new(frames, &[100, 200]);
        assert_eq!(sequence.len(), 2);
        assert_eq!(sequence.total_duration(), 300);

        let first = sequence.pick(0).expect("프레임");
        assert_eq!(first.alpha, 0);
        // 프레임 안 진행도 50% → 0 + 200 * 0.5 = 100.
        let middle = sequence.pick(50).expect("프레임");
        assert_eq!(middle.alpha, 100, "{:?}", middle.alpha);
        // 두 번째 프레임은 끝까지 255.
        assert_eq!(sequence.pick(100).expect("프레임").alpha, 255);
        assert_eq!(sequence.pick(299).expect("프레임").alpha, 255);
        // 한 바퀴 돌면 첫 프레임으로 돌아온다.
        assert_eq!(sequence.pick(300).expect("프레임").alpha, 0);

        let single = SpriteSequence::single(solid([1, 2, 3, 255], (1, 1)));
        assert_eq!(
            single.total_duration(),
            u64::from(super::DEFAULT_FRAME_DELAY)
        );
        assert_eq!(single.pick(9_999).expect("프레임").alpha, 255);
        assert!(SpriteSequence::default().pick(0).is_none());
    }

    #[test]
    fn additive_frame_adds_to_destination() {
        let mut map = empty_map();
        map.layers[0].tile_set = Some("ts".to_owned());
        map.layers[0].tiles.push(tile_at(0, 0));
        let mut sprites = Scripted::default();
        sprites.insert(
            "Map/Tile/ts.img/bsc/0",
            solid([100, 50, 25, 255], (4, 4)).with_blend(true),
        );
        let camera = MapCamera::new((2.0, 2.0), 1.0, 8, 8, MapRect::new(0, 0, 8, 8));
        let options = MapViewOptions {
            background: Color {
                r: 10,
                g: 20,
                b: 30,
                a: 255,
            },
            ..MapViewOptions::default()
        };
        let (image, _) = render_map(&map, &camera, &mut sprites, &options);
        assert_eq!(image.pixel(2, 2), Some([110, 70, 55, 255]));

        // 투명 바탕 위에서는 더한 만큼만 남는다(알파도 더한다).
        let options = MapViewOptions::default();
        let (image, _) = render_map(&map, &camera, &mut sprites, &options);
        assert_eq!(image.pixel(2, 2), Some([100, 50, 25, 255]));

        // 알파가 있는 가산 프레임은 소스 알파만큼만 더한다.
        let mut sprites = Scripted::default();
        sprites.insert(
            "Map/Tile/ts.img/bsc/0",
            solid([200, 0, 0, 128], (4, 4)).with_blend(true),
        );
        let (image, _) = render_map(
            &map,
            &camera,
            &mut sprites,
            &MapViewOptions {
                background: black_background(),
                ..MapViewOptions::default()
            },
        );
        assert_eq!(image.pixel(2, 2), Some([100, 0, 0, 255]));
    }

    #[test]
    fn frame_alpha_multiplies_placement_alpha() {
        // 배경 `a`(배치 알파)와 프레임 `a0`(알파)가 곱해진다(원본 `MeshBatcher`의 `Alpha` × `Frame.A0`).
        let mut map = empty_map();
        let mut back = Back {
            index: 0,
            set: Some("bg".to_owned()),
            no: Some("0".to_owned()),
            x: 0,
            y: 0,
            rx: -100,
            ry: -100,
            alpha: 128,
            ..Back::default()
        };
        back.is_front = false;
        map.backs.push(back);
        let mut sprites = Scripted::default();
        sprites.insert(
            "Map/Back/bg.img/back/0",
            solid([255, 255, 255, 255], (8, 8)).with_alpha(128, 128),
        );
        let camera = MapCamera::new((4.0, 4.0), 1.0, 8, 8, MapRect::new(0, 0, 8, 8));
        let (image, _) = render_map(
            &map,
            &camera,
            &mut sprites,
            &MapViewOptions {
                background: black_background(),
                ..MapViewOptions::default()
            },
        );
        // 128 × 128 / 255 ≈ 64.
        let pixel = image.pixel(2, 2).expect("픽셀");
        assert!((60..=66).contains(&pixel[0]), "{pixel:?}");
    }

    #[test]
    fn draws_mobs_npcs_and_reactors_with_toggles() {
        let mut map = empty_map();
        map.life.push(Life {
            index: 0,
            kind: LifeKind::Mob,
            id: 100_100,
            x: 10,
            y: 10,
            ..Life::default()
        });
        map.life.push(Life {
            index: 1,
            kind: LifeKind::Npc,
            id: 9_010_000,
            x: 30,
            y: 10,
            ..Life::default()
        });
        map.reactors.push(Reactor {
            index: 0,
            id: 2_210_000,
            x: 20,
            y: 30,
            ..Reactor::default()
        });
        map.footholds.push(wcr_core::map::FootholdGroup {
            index: 0,
            layer: 0,
            footholds: vec![wcr_core::map::Foothold {
                id: 1,
                x1: 0,
                y1: 60,
                x2: 100,
                y2: 60,
                prev: 0,
                next: 0,
                piece: 0,
                layer: 0,
                group: 0,
            }],
        });
        let mut sprites = Scripted::default();
        sprites.add("Mob/0100100.img/stand/0", [220, 40, 40, 255], (4, 4));
        sprites.add("Npc/9010000.img/stand/0", [40, 220, 80, 255], (4, 4));
        sprites.add("Reactor/2210000.img/0/0", [40, 80, 220, 255], (6, 6));
        let camera = MapCamera::new((20.0, 20.0), 1.0, 60, 60, MapRect::new(0, 0, 60, 60));
        let (image, stats) = render_map(&map, &camera, &mut sprites, &MapViewOptions::default());
        assert_eq!((stats.mobs, stats.npcs, stats.reactors), (1, 1, 1));
        assert_eq!(stats.life, 2);
        // 중심 (20,20), 폭 60 → 화면 = 월드 - 20 + 30 = 월드 + 10.
        assert_eq!(image.pixel(20, 20), Some([220, 40, 40, 255]));
        assert_eq!(image.pixel(40, 20), Some([40, 220, 80, 255]));
        assert_eq!(image.pixel(30, 40), Some([40, 80, 220, 255]));

        // 몹만 끄기.
        let (_, stats) = render_map(
            &map,
            &camera,
            &mut sprites,
            &MapViewOptions {
                show_mobs: false,
                ..MapViewOptions::default()
            },
        );
        assert_eq!((stats.mobs, stats.npcs, stats.reactors), (0, 1, 1));

        // 생명체 전체 끄기, 반응기 끄기.
        let (image, stats) = render_map(
            &map,
            &camera,
            &mut sprites,
            &MapViewOptions {
                show_life: false,
                show_reactors: false,
                ..MapViewOptions::default()
            },
        );
        assert_eq!((stats.mobs, stats.npcs, stats.reactors), (0, 0, 0));
        assert_eq!(image.pixel(20, 20), Some([0, 0, 0, 0]));

        // 숨긴 몹(`hide`)은 그리지 않는다.
        map.life[0].hide = true;
        let (_, stats) = render_map(&map, &camera, &mut sprites, &MapViewOptions::default());
        assert_eq!(stats.mobs, 0);
    }

    #[test]
    fn foothold_life_draws_inside_its_layer_after_tiles() {
        // 원본 `LoadLife`는 `fh`가 있으면 그 발판 컨테이너(층 안 `Tile` 뒤)에 붙인다.
        // 같은 층의 오브젝트·타일보다 나중에 그려지므로 생명체가 위에 온다.
        let mut map = empty_map();
        map.footholds.push(wcr_core::map::FootholdGroup {
            index: 0,
            layer: 0,
            footholds: vec![wcr_core::map::Foothold {
                id: 7,
                x1: 0,
                y1: 20,
                x2: 40,
                y2: 20,
                prev: 0,
                next: 0,
                piece: 0,
                layer: 0,
                group: 0,
            }],
        });
        map.layers[0].tile_set = Some("ts".to_owned());
        map.layers[0].tiles.push(tile_at(8, 8));
        map.layers[0].objects.push(Obj {
            index: 0,
            set: Some("s".to_owned()),
            l0: Some("a".to_owned()),
            l1: Some("b".to_owned()),
            l2: Some("c".to_owned()),
            x: 10,
            y: 10,
            z: 0,
            flip: false,
            hide: false,
            light: false,
            spine_ani: None,
            ..Obj::default()
        });
        map.life.push(Life {
            index: 0,
            kind: LifeKind::Mob,
            id: 100_100,
            x: 10,
            y: 10,
            foothold: 7,
            ..Life::default()
        });
        // 발판 id가 맵에 없으면 하늘(`Fly.Sky`)로 본다.
        map.life.push(Life {
            index: 1,
            kind: LifeKind::Npc,
            id: 9_010_000,
            x: 30,
            y: 30,
            foothold: 99,
            ..Life::default()
        });
        let mut sprites = Scripted::default();
        sprites.add("Map/Tile/ts.img/bsc/0", [0, 200, 0, 255], (6, 6));
        sprites.add("Map/Obj/s.img/a/b/c", [250, 210, 40, 255], (4, 4));
        sprites.add("Mob/0100100.img/stand/0", [220, 40, 40, 255], (4, 4));
        sprites.add("Npc/9010000.img/stand/0", [40, 220, 80, 255], (4, 4));
        let camera = MapCamera::new((20.0, 20.0), 1.0, 60, 60, MapRect::new(0, 0, 60, 60));
        let (image, stats) = render_map(&map, &camera, &mut sprites, &MapViewOptions::default());
        assert_eq!((stats.mobs, stats.npcs), (1, 1), "{stats:?}");
        // 오브젝트·타일이 겹치는 자리에서도 발판에 붙은 몹이 마지막에 그려진다.
        assert_eq!(image.pixel(20, 20), Some([220, 40, 40, 255]));
        // 발판 id가 없는 NPC는 하늘로 가지만 여전히 그려진다.
        assert_eq!(image.pixel(40, 40), Some([40, 220, 80, 255]));
        // 생명체를 끄면 타일이 보인다.
        let (image, _) = render_map(
            &map,
            &camera,
            &mut sprites,
            &MapViewOptions {
                show_life: false,
                ..MapViewOptions::default()
            },
        );
        assert_eq!(image.pixel(20, 20), Some([0, 200, 0, 255]));
    }

    #[test]
    fn object_motion_moves_and_flips() {
        let mut map = empty_map();
        map.layers[0].objects.push(Obj {
            index: 0,
            set: Some("s".to_owned()),
            l0: Some("a".to_owned()),
            l1: Some("b".to_owned()),
            l2: Some("c".to_owned()),
            x: 20,
            y: 20,
            z: 0,
            flip: false,
            hide: false,
            light: false,
            spine_ani: None,
            ..Obj::default()
        });
        let mut sprites = Scripted::default();
        let motion = ObjMotion {
            move_type: 3,
            move_r: 0,
            nodes: vec![ObjMoveNode {
                move_w: 10,
                move_h: 10,
                move_p: 1_000,
                move_delay: 0,
                start_pos: (0, 0),
                start_time: 0,
                is_last: true,
            }],
        };
        sprites.insert(
            "Map/Obj/s.img/a/b/c",
            solid([250, 210, 40, 255], (2, 2)).with_motion(Some(Arc::new(motion))),
        );
        let camera = MapCamera::new((20.0, 20.0), 1.0, 40, 40, MapRect::new(0, 0, 40, 40));
        // time 0: cos=1, sin=0 → (30, 20).
        let options = MapViewOptions {
            time_ms: 0,
            ..MapViewOptions::default()
        };
        let (image, _) = render_map(&map, &camera, &mut sprites, &options);
        assert_eq!(image.pixel(30, 20), Some([250, 210, 40, 255]));
        assert_eq!(image.pixel(20, 20), Some([0, 0, 0, 0]));
        // time 250: cos=0, sin=1 → (20, 30).
        let options = MapViewOptions {
            time_ms: 250,
            ..MapViewOptions::default()
        };
        let (image, _) = render_map(&map, &camera, &mut sprites, &options);
        assert_eq!(image.pixel(20, 30), Some([250, 210, 40, 255]));
    }

    #[test]
    fn screen_mode_bit_two_needs_1024x768() {
        let mut map = empty_map();
        let mut back = Back {
            index: 0,
            set: Some("bg".to_owned()),
            no: Some("0".to_owned()),
            rx: 0,
            ry: 0,
            alpha: 255,
            screen_mode: 2,
            ..Back::default()
        };
        back.is_front = false;
        map.backs.push(back);
        let mut sprites = Scripted::default();
        sprites.add("Map/Back/bg.img/back/0", [30, 30, 30, 255], (8, 8));
        let camera = MapCamera::new((4.0, 4.0), 1.0, 8, 8, MapRect::new(0, 0, 8, 8));

        // 프리셋이 없으면 뷰포트(8×8) → 그리지 않는다.
        let (_, stats) = render_map(&map, &camera, &mut sprites, &MapViewOptions::default());
        assert_eq!(stats.backs, 0, "{stats:?}");
        // 1024×768 프리셋에서만 그린다.
        let options = MapViewOptions {
            screen: Some((1024, 768)),
            ..MapViewOptions::default()
        };
        let (image, stats) = render_map(&map, &camera, &mut sprites, &options);
        assert_eq!(stats.backs, 1);
        assert_eq!(image.pixel(5, 5), Some([30, 30, 30, 255]));

        // screenMode 3은 8×8 창에서는 그리지 않는다(비트 2도 displayMode도 아님).
        map.backs[0].screen_mode = 3;
        let (_, stats) = render_map(&map, &camera, &mut sprites, &MapViewOptions::default());
        assert_eq!(stats.backs, 0);
        // 원본 `IsBackVisible`은 `screenMode & 2`와 정확한 1024×768을 같이 본다 — 그래서
        // screenMode 3도 1024×768에서는 그려진다(비트 의미를 `== 2`로 좁히면 원본과 다르다).
        let (_, stats) = render_map(
            &map,
            &camera,
            &mut sprites,
            &MapViewOptions {
                screen: Some((1024, 768)),
                ..MapViewOptions::default()
            },
        );
        assert_eq!(stats.backs, 1, "{stats:?}");
        let (_, stats) = render_map(
            &map,
            &camera,
            &mut sprites,
            &MapViewOptions {
                display_mode: 2,
                ..MapViewOptions::default()
            },
        );
        assert_eq!(stats.backs, 1);
    }

    #[test]
    fn particle_and_light_markers_are_opt_in() {
        let mut map = empty_map();
        map.particles.push(Particle {
            name: "snow".to_owned(),
            path: None,
            rx: -100,
            ry: -100,
            z: 0,
            placements: vec![
                ParticlePlacement {
                    x: 10,
                    y: 10,
                    ..ParticlePlacement::default()
                },
                ParticlePlacement {
                    x: 12,
                    y: 12,
                    start_hidden: true,
                    ..ParticlePlacement::default()
                },
            ],
            ..Particle::default()
        });
        map.light = Some(MapLight {
            mode: 0,
            lights: vec![Light2D {
                kind: 0,
                x: 40,
                y: 40,
                ..Light2D::default()
            }],
            ..MapLight::default()
        });
        let mut sprites = Scripted::default();
        let camera = MapCamera::new((20.0, 20.0), 1.0, 60, 60, MapRect::new(0, 0, 60, 60));
        let (image, stats) = render_map(&map, &camera, &mut sprites, &MapViewOptions::default());
        assert_eq!((stats.particles, stats.lights), (0, 0));
        assert_eq!(image.pixel(20, 20), Some([0, 0, 0, 0]));

        let options = MapViewOptions {
            show_particles: true,
            show_lights: true,
            ..MapViewOptions::default()
        };
        let (image, stats) = render_map(&map, &camera, &mut sprites, &options);
        // `startHidden` 배치는 세지 않는다.
        assert_eq!((stats.particles, stats.lights), (1, 1), "{stats:?}");
        // 표식은 마름모 테두리다(가운데는 비어 있다).
        assert_ne!(image.pixel(20, 17), Some([0, 0, 0, 0]));
        assert_eq!(image.pixel(20, 20), Some([0, 0, 0, 0]));
        assert_ne!(image.pixel(50, 47), Some([0, 0, 0, 0]));
    }

    #[test]
    fn start_hidden_particle_appears_when_its_tag_is_shown() {
        // 원본 `GetMeshParticle`: `startHidden`이어도 태그가 표에서 켜지면 그린다(이슈 #38 S2a).
        let mut map = empty_map();
        map.particles.push(Particle {
            name: "event".to_owned(),
            rx: -100,
            ry: -100,
            placements: vec![ParticlePlacement {
                x: 12,
                y: 12,
                start_hidden: true,
                condition: wcr_core::map::DisplayCondition {
                    tags: vec!["evt".to_owned()],
                    ..wcr_core::map::DisplayCondition::default()
                },
                ..ParticlePlacement::default()
            }],
            ..Particle::default()
        });
        let mut sprites = Scripted::default();
        let camera = MapCamera::new((20.0, 20.0), 1.0, 60, 60, MapRect::new(0, 0, 60, 60));
        let mut options = MapViewOptions {
            show_particles: true,
            ..MapViewOptions::default()
        };
        let (_, stats) = render_map(&map, &camera, &mut sprites, &options);
        assert_eq!(stats.particles, 0, "기본 태그 표시만으로는 드러나지 않는다");
        options.visibility.set_tag_visible("evt", true);
        let (_, stats) = render_map(&map, &camera, &mut sprites, &options);
        assert_eq!(stats.particles, 1, "태그를 켜면 드러난다");
    }

    #[test]
    fn life_pose_moves_sprite_and_uses_animation_key() {
        let mut map = empty_map();
        map.life.push(Life {
            index: 0,
            kind: LifeKind::Mob,
            id: 100_100,
            x: 10,
            y: 10,
            ..Life::default()
        });
        let mut sprites = Scripted::default();
        sprites.add("Mob/0100100.img/stand/0", [0, 0, 220, 255], (2, 2));
        sprites.add("Mob/0100100.img/move/0", [220, 0, 0, 255], (2, 2));
        let camera = MapCamera::new((50.0, 50.0), 1.0, 100, 100, MapRect::new(0, 0, 100, 100));

        // 자세가 없으면 맵 데이터 위치의 `stand` 그림(Slice 2 동작).
        let (image, stats) = render_map(&map, &camera, &mut sprites, &MapViewOptions::default());
        assert_eq!(image.pixel(10, 10), Some([0, 0, 220, 255]));
        assert_eq!(stats.mobs, 1);

        // 자세가 있으면 그 위치·그림(`move`)으로 그린다.
        let mut options = MapViewOptions::default();
        options.life_poses.insert(
            0,
            LifePose {
                x: 40.0,
                y: 40.0,
                flip: false,
                animation: LifeAnimation::Move,
            },
        );
        let (image, stats) = render_map(&map, &camera, &mut sprites, &options);
        assert_eq!(
            image.pixel(10, 10),
            Some([0, 0, 0, 0]),
            "예전 위치에 남았다"
        );
        assert_eq!(image.pixel(40, 40), Some([220, 0, 0, 255]));
        assert_eq!(stats.mobs, 1);
        assert_eq!(stats.missing, 0);
    }

    #[test]
    fn preview_is_drawn_on_top_and_counted() {
        let mut map = empty_map();
        map.layers[0].tile_set = Some("ts".to_owned());
        map.layers[0].tiles.push(tile_at(48, 48));
        let mut sprites = Scripted::default();
        sprites.add("Map/Tile/ts.img/bsc/0", [10, 10, 10, 255], (10, 10));
        sprites.add("Skill/50000.img/summon/0", [0, 220, 0, 255], (4, 4));
        let camera = MapCamera::new((50.0, 50.0), 1.0, 100, 100, MapRect::new(0, 0, 100, 100));
        let mut options = MapViewOptions::default();
        options
            .previews
            .push(PreviewPlacement::new("Skill/50000.img/summon/0", 50, 50));
        let (image, stats) = render_map(&map, &camera, &mut sprites, &options);
        assert_eq!(image.pixel(50, 50), Some([0, 220, 0, 255]));
        assert_eq!(stats.previews, 1);

        // 없는 키는 `missing`에 남고 그려지지 않는다.
        options
            .previews
            .push(PreviewPlacement::new("Skill/none.img/0", 20, 20));
        let (image, stats) = render_map(&map, &camera, &mut sprites, &options);
        assert_eq!(stats.previews, 1);
        assert_eq!(stats.missing, 1);
        assert_eq!(image.pixel(20, 20), Some([0, 0, 0, 0]));
        // 실제로 그려진 화면 사각형을 남긴다 — 앱의 끌기 히트 판정이 쓴다.
        assert_eq!(stats.preview_rects.len(), 1);
        let (index, left, top, width, height) = stats.preview_rects[0];
        assert_eq!((index, width, height), (0, 4, 4));
        assert_eq!((left, top), (50, 50));
    }

    #[test]
    fn parallax_center_keeps_back_fixed_across_tiled_cameras() {
        // 화면 고정 배경(`rx=0`, 비반복)은 카메라 중심을 기준으로 놓인다. 전체 맵 캡처처럼
        // 한 장을 여러 카메라로 나눠 그리면 중심이 블록마다 달라져 배경이 블록마다 다시 놓인다.
        // `parallax_center`를 한 번 정하면 어떤 카메라로 그려도 같은 월드 자리에 온다.
        let mut map = empty_map();
        map.backs.push(Back {
            index: 0,
            set: Some("bg".to_owned()),
            no: Some("0".to_owned()),
            rx: 0,
            ry: -100,
            tile_mode: TileMode::NONE,
            alpha: 255,
            ..Back::default()
        });
        let mut sprites = Scripted::default();
        sprites.add("Map/Back/bg.img/back/0", [230, 30, 230, 255], (8, 8));
        let world = MapRect::new(0, 0, 4096, 64);
        let block = |left: u32| {
            let mut camera = MapCamera::new((left as f32 + 1024.0, 32.0), 1.0, 2048, 64, world);
            camera.set_clamp(false);
            camera
        };
        let mut options = MapViewOptions {
            background: black_background(),
            ..MapViewOptions::default()
        };

        // 기준점이 없으면 블록마다 중심에 다시 놓인다(각 블록 1024에 8×8).
        let (first, _) = render_map(&map, &block(0), &mut sprites, &options);
        let (second, _) = render_map(&map, &block(2048), &mut sprites, &options);
        assert_eq!(first.pixel(1024, 0), Some([230, 30, 230, 255]));
        assert_eq!(second.pixel(1024, 0), Some([230, 30, 230, 255]));

        // 맵 중심을 기준점으로 고정하면 4096에 한 번만 그려진다(첫 블록에는 없다).
        options.parallax_center = Some((2048.0, 32.0));
        let (first, _) = render_map(&map, &block(0), &mut sprites, &options);
        let (second, _) = render_map(&map, &block(2048), &mut sprites, &options);
        assert_eq!(first.pixel(1024, 0), Some([0, 0, 0, 255]));
        assert_eq!(second.pixel(0, 0), Some([230, 30, 230, 255]));
    }

    #[test]
    fn minimap_scales_canvas_and_marks_the_camera_rect() {
        let mini = MiniMapInfo {
            width: 100,
            height: 50,
            center_x: 0,
            center_y: 0,
            mag: 2,
            ..MiniMapInfo::default()
        };
        let mut canvas = RasterImage::new(100, 50);
        canvas.fill(Color {
            r: 160,
            g: 40,
            b: 180,
            a: 255,
        });
        let camera = MapRect::new(0, 0, 50, 25);
        let options = MinimapOptions::new(200, 100);
        let image = render_minimap(&mini, Some(&canvas), camera, &options);
        assert_eq!((image.width(), image.height()), (200, 100));
        // 캔버스가 두 배로 늘어난다.
        assert_eq!(image.pixel(120, 30), Some([160, 40, 180, 255]));
        // 카메라 사각형(월드 0,0~50,25)은 미니맵 0,0~100,50 → 노란 테두리.
        assert_eq!(image.pixel(0, 0), Some([255, 220, 40, 255]));
        assert_eq!(image.pixel(100, 50), Some([255, 220, 40, 255]));
        assert_eq!(image.pixel(50, 0), Some([255, 220, 40, 255]));
        // 테두리 안쪽은 캔버스 색.
        assert_eq!(image.pixel(10, 10), Some([160, 40, 180, 255]));

        // 캔버스가 없어도 카메라 사각형은 그린다(배경 위).
        let image = render_minimap(&mini, None, camera, &options);
        assert_eq!(image.pixel(10, 10), Some([0, 0, 0, 178]));

        // 미니맵 크기가 0이면 카메라 사각형을 영역으로 쓴다 → 테두리가 가장자리에 붙는다.
        let mini = MiniMapInfo::default();
        let image = render_minimap(&mini, None, camera, &options);
        assert_eq!(image.pixel(0, 0), Some([255, 220, 40, 255]));
    }

    #[test]
    fn minimap_keeps_canvas_aspect_ratio() {
        let mini = MiniMapInfo {
            width: 64,
            height: 64,
            ..MiniMapInfo::default()
        };
        let mut canvas = RasterImage::new(64, 32);
        canvas.fill(Color::rgb(10, 200, 10));
        let options = MinimapOptions::new(100, 100);
        let image = render_minimap(&mini, Some(&canvas), MapRect::new(0, 0, 64, 64), &options);
        // 100×50으로 그려지고 위아래 25px씩 여백이 남는다. 카메라 사각형은 그 사각형의
        // 테두리(y 25·y 74)에 그려진다 — 예전에는 여백을 무시해 y 0·99에 그렸다.
        assert_eq!(image.pixel(50, 40), Some([10, 200, 10, 255]));
        assert_eq!(image.pixel(50, 10), Some([0, 0, 0, 178]));
        assert_eq!(image.pixel(50, 25), Some([255, 220, 40, 255]));
        assert_eq!(image.pixel(50, 74), Some([255, 220, 40, 255]));
    }

    #[test]
    fn minimap_camera_rect_respects_letterbox_and_hides_outside() {
        // 캔버스 비율(2:1)과 결과 비율(1:1)이 다르면 레터박스 여백이 생긴다. 노란 카메라
        // 테두리는 **캔버스가 들어간 사각형**(y 25..74) 안에만 그려져야 하고, 바깥 여백까지
        // 넘어가면 안 된다.
        let mini = MiniMapInfo {
            width: 64,
            height: 64,
            ..MiniMapInfo::default()
        };
        let mut canvas = RasterImage::new(64, 32);
        canvas.fill(Color::rgb(10, 200, 10));
        let options = MinimapOptions::new(100, 100);
        let yellow = [255, 220, 40, 255];
        let background = [0, 0, 0, 178];
        let image = render_minimap(&mini, Some(&canvas), MapRect::new(0, 0, 64, 64), &options);
        assert_eq!(image.pixel(0, 25), Some(yellow));
        assert_eq!(image.pixel(99, 25), Some(yellow));
        assert_eq!(image.pixel(0, 74), Some(yellow));
        assert_eq!(image.pixel(50, 74), Some(yellow));
        // 여백에는 테두리가 없다.
        assert_eq!(image.pixel(0, 24), Some(background));
        assert_eq!(image.pixel(50, 75), Some(background));

        // 카메라가 지역 밖으로 완전히 나갔으면 테두리를 그리지 않는다(1px 선도 남기지 않는다).
        let outside = render_minimap(
            &mini,
            Some(&canvas),
            MapRect::new(100, 100, 120, 120),
            &options,
        );
        assert!(
            !outside.pixels().as_chunks::<4>().0.contains(&yellow),
            "지역 밖 카메라에 테두리가 그려졌다"
        );
        // 일부만 걸친 경우는 걸친 구간으로 잘라 그린다.
        let partial = render_minimap(&mini, Some(&canvas), MapRect::new(0, 0, 200, 200), &options);
        assert_eq!(partial.pixel(99, 74), Some(yellow));

        // 0 크기 옵션도 패닉하지 않는다(예전에는 `clamp(0, -1)`이었다).
        let empty = render_minimap(
            &mini,
            Some(&canvas),
            MapRect::new(0, 0, 1, 1),
            &MinimapOptions::new(0, 0),
        );
        assert_eq!((empty.width(), empty.height()), (1, 1));
        // 폭만 0이어도 같다.
        let flat = render_minimap(
            &mini,
            None,
            MapRect::new(0, 0, 1, 1),
            &MinimapOptions::new(0, 40),
        );
        assert_eq!((flat.width(), flat.height()), (1, 40));
    }

    #[test]
    fn sprite_alpha_applied_once_for_object_life_and_reactor() {
        // `FramePainter::blit`이 프레임 알파를 곱하므로 배치 쪽은 255를 넘긴다. 예전에는
        // `sprite.alpha`를 또 넘겨 알파가 제곱됐다(128 → 64 → 검은 바탕에 50).
        let mut map = empty_map();
        map.layers[0].objects.push(Obj {
            index: 0,
            set: Some("s".to_owned()),
            l0: Some("a".to_owned()),
            l1: Some("b".to_owned()),
            l2: Some("c".to_owned()),
            x: 10,
            y: 10,
            z: 0,
            flip: false,
            hide: false,
            light: false,
            spine_ani: None,
            ..Obj::default()
        });
        map.life.push(Life {
            index: 0,
            kind: LifeKind::Mob,
            id: 100_100,
            x: 30,
            y: 10,
            ..Life::default()
        });
        map.reactors.push(Reactor {
            index: 0,
            id: 2_210_000,
            x: 20,
            y: 30,
            ..Reactor::default()
        });
        let mut sprites = Scripted::default();
        sprites.insert(
            "Map/Obj/s.img/a/b/c",
            solid([200, 0, 0, 255], (4, 4)).with_alpha(128, 128),
        );
        sprites.insert(
            "Mob/0100100.img/stand/0",
            solid([0, 200, 0, 255], (4, 4)).with_alpha(128, 128),
        );
        sprites.insert(
            "Reactor/2210000.img/0/0",
            solid([0, 0, 200, 255], (6, 6)).with_alpha(128, 128),
        );
        let camera = MapCamera::new((20.0, 20.0), 1.0, 60, 60, MapRect::new(0, 0, 60, 60));
        let (image, stats) = render_map(
            &map,
            &camera,
            &mut sprites,
            &MapViewOptions {
                background: black_background(),
                ..MapViewOptions::default()
            },
        );
        assert_eq!((stats.objects, stats.mobs, stats.reactors), (1, 1, 1));
        // 화면 = 월드 + 10. 200 × 128 / 255 ≈ 100 (예전에는 50이었다).
        let object = image.pixel(20, 20).expect("오브젝트");
        assert!((95..=105).contains(&object[0]), "{object:?}");
        let mob = image.pixel(40, 20).expect("몹");
        assert!((95..=105).contains(&mob[1]), "{mob:?}");
        let reactor = image.pixel(30, 40).expect("리액터");
        assert!((95..=105).contains(&reactor[2]), "{reactor:?}");
    }

    #[test]
    fn orphan_layer_life_and_reactor_still_draw() {
        // 발판 층이 8인데 `data.layers`에 8층이 없고(희소 레이어, 0·9층만) 반응기 층도 8이면
        // 예전에는 어느 통과에도 매칭되지 않아 생명체·반응기가 조용히 빠졌다.
        let mut map = empty_map();
        map.layers = vec![
            Layer {
                level: 0,
                ..Layer::default()
            },
            Layer {
                level: 9,
                ..Layer::default()
            },
        ];
        map.footholds.push(wcr_core::map::FootholdGroup {
            index: 0,
            layer: 8,
            footholds: vec![wcr_core::map::Foothold {
                id: 7,
                x1: 0,
                y1: 60,
                x2: 100,
                y2: 60,
                prev: 0,
                next: 0,
                piece: 0,
                layer: 8,
                group: 0,
            }],
        });
        map.life.push(Life {
            index: 0,
            kind: LifeKind::Mob,
            id: 100_100,
            x: 10,
            y: 10,
            foothold: 7,
            ..Life::default()
        });
        map.reactors.push(Reactor {
            index: 0,
            id: 2_210_000,
            x: 30,
            y: 10,
            ..Reactor::default()
        });
        let mut sprites = Scripted::default();
        sprites.add("Mob/0100100.img/stand/0", [220, 40, 40, 255], (4, 4));
        sprites.add("Reactor/2210000.img/0/0", [40, 80, 220, 255], (6, 6));
        let camera = MapCamera::new((20.0, 20.0), 1.0, 60, 60, MapRect::new(0, 0, 60, 60));
        let (image, stats) = render_map(&map, &camera, &mut sprites, &MapViewOptions::default());
        assert_eq!((stats.mobs, stats.reactors), (1, 1), "{stats:?}");
        assert_eq!(image.pixel(20, 20), Some([220, 40, 40, 255]));
        assert_eq!(image.pixel(40, 20), Some([40, 80, 220, 255]));
    }

    #[test]
    fn additive_blend_preserves_straight_alpha() {
        // 투명 바탕 위 반투명 가산: straight 버퍼에는 색이 그대로 남고 알파만 128이다
        // (예전에는 premultiplied `[100,0,0,128]`이 저장되어 알파가 한 번 더 곱해졌다).
        assert_eq!(
            super::blend_additive([0, 0, 0, 0], [200, 0, 0, 128], 255),
            Some([200, 0, 0, 128])
        );
        // 반투명 dest 위: dest 알파 가중이 들어가 과하게 밝지 않고, 결과 알파로 나눠 저장한다.
        assert_eq!(
            super::blend_additive([100, 100, 100, 128], [100, 0, 0, 128], 255),
            Some([100, 50, 50, 255])
        );
        // 불투명 dest는 예전처럼 그대로 더한다.
        assert_eq!(
            super::blend_additive([10, 20, 30, 255], [100, 50, 25, 255], 255),
            Some([110, 70, 55, 255])
        );
        // 알파가 0인 소스는 아무것도 바꾸지 않는다.
        assert_eq!(
            super::blend_additive([5, 6, 7, 8], [200, 0, 0, 0], 255),
            Some([5, 6, 7, 8])
        );
    }

    #[test]
    fn sequence_zero_delay_uses_default_and_ends_do_not_overflow() {
        let frames = vec![solid([1, 1, 1, 255], (1, 1)), solid([2, 2, 2, 255], (1, 1))];
        let sequence = SpriteSequence::new(frames, &[0, 0]);
        assert_eq!(
            sequence.total_duration(),
            u64::from(super::DEFAULT_FRAME_DELAY) * 2
        );
        // u32 누적이면 넘치는 길이도 u64로는 정확하다.
        let frames = vec![solid([1, 1, 1, 255], (1, 1)), solid([2, 2, 2, 255], (1, 1))];
        let sequence = SpriteSequence::new(frames, &[u32::MAX, 1_000]);
        assert_eq!(sequence.total_duration(), u64::from(u32::MAX) + 1_000);
        assert_eq!(sequence.pick(0).expect("프레임").alpha, 255);
        // 끝값이 u64라 마지막 프레임에도 닿는다(첫 구간이 u32::MAX까지라 경계값은 둘째 프레임).
        let last = sequence.pick(u32::MAX).expect("프레임");
        assert_eq!(last.image.pixel(0, 0), Some([2, 2, 2, 255]));
    }

    #[test]
    fn marker_culling_matches_its_radius() {
        // 표식 반지름은 3인데 컬링이 ±4라 화면 밖 1px 표식도 통계에 잡혔다.
        let mut map = empty_map();
        map.particles.push(Particle {
            name: "snow".to_owned(),
            path: None,
            rx: -100,
            ry: -100,
            z: 0,
            placements: vec![ParticlePlacement {
                x: 54,
                y: 20,
                ..ParticlePlacement::default()
            }],
            ..Particle::default()
        });
        let mut sprites = Scripted::default();
        let camera = MapCamera::new((20.0, 20.0), 1.0, 60, 60, MapRect::new(0, 0, 60, 60));
        let options = MapViewOptions {
            show_particles: true,
            ..MapViewOptions::default()
        };
        let (_, stats) = render_map(&map, &camera, &mut sprites, &options);
        assert_eq!(stats.particles, 0, "{stats:?}");
        // 화면 안(중심 63)이면 그린다.
        map.particles[0].placements[0].x = 53;
        let (_, stats) = render_map(&map, &camera, &mut sprites, &options);
        assert_eq!(stats.particles, 1, "{stats:?}");
    }

    #[test]
    fn camera_rejects_non_finite_inputs_and_handles_f32_ulp_clamp() {
        let world = MapRect::new(67_108_869, 0, 67_108_883, 100);
        // f32 정밀도 한계(ULP=8)에서 예전에는 min_x > max_x로 패닉했다.
        let mut cam = MapCamera::new((67_108_875.0, 50.0), 1.0, 12, 12, world);
        cam.clamp_to_world();
        assert!(cam.center().0.is_finite() && cam.center().1.is_finite());

        // NaN / Inf 입력은 모두 거부되어야 한다.
        let nan_cam = MapCamera::new((f32::NAN, f32::INFINITY), f32::NAN, 100, 100, world);
        assert!(nan_cam.center().0.is_finite() && nan_cam.center().1.is_finite());
        assert_eq!(nan_cam.zoom(), 1.0);

        let before = cam.clone();
        cam.set_zoom(f32::NAN);
        assert_eq!(cam.zoom(), before.zoom());
        cam.set_zoom(f32::INFINITY);
        assert_eq!(cam.zoom(), before.zoom());
        cam.zoom_at((f32::NAN, 5.0), 2.0);
        assert_eq!(cam.zoom(), before.zoom());
        cam.zoom_at((5.0, 5.0), -1.0);
        assert_eq!(cam.zoom(), before.zoom());
        cam.set_center(f32::NAN, 10.0);
        assert_eq!(cam.center(), before.center());
        cam.pan_screen(f32::INFINITY, 0.0);
        assert_eq!(cam.center(), before.center());
    }

    #[test]
    fn draw_line_and_circle_clip_extreme_coordinates_and_portals_cull_offscreen() {
        let mut img = RasterImage::new(20, 20);
        img.draw_line(-100, 5, 1_100_000_000, 5, Color::WHITE);
        assert_eq!(img.pixel(0, 5), Some([255, 255, 255, 255]));
        assert_eq!(img.pixel(19, 5), Some([255, 255, 255, 255]));
        img.draw_circle(i32::MAX, i32::MAX, i32::MAX, Color::WHITE);
        img.draw_circle(10, 10, i32::MIN, Color::WHITE);

        let mut map = empty_map();
        map.portals.push(wcr_core::map::Portal {
            index: 0,
            name: Some("far".to_owned()),
            kind: wcr_core::map::PortalKind::Visible,
            x: 10_000,
            y: 10_000,
            horizontal_impact: 0,
            vertical_impact: 0,
            h_range: 0,
            v_range: 0,
            to_map: None,
            to_name: None,
            script: None,
            image: 0,
            enchant_portal: false,
            shown_at_minimap: false,
        });
        let mut sprites = Scripted::default();
        let cam = MapCamera::new((10.0, 10.0), 1.0, 20, 20, MapRect::new(0, 0, 20, 20));
        let (_, stats) = render_map(
            &map,
            &cam,
            &mut sprites,
            &MapViewOptions {
                show_portals: true,
                ..MapViewOptions::default()
            },
        );
        assert_eq!(stats.portals, 0);
        assert!(stats.culled >= 1);
    }

    #[test]
    fn overlapping_back_tiles_and_1x1_tiny_step_do_not_miss_or_hang() {
        // cx < image_width 인 중첩 타일: 왼쪽 화면 밖(-40..-10)에서 시작해 화면(0..10)을 덮는다.
        let mut map = empty_map();
        map.backs.push(Back {
            index: 0,
            set: Some("bg".to_owned()),
            no: Some("0".to_owned()),
            x: 40,
            y: 0,
            cx: 10,
            cy: 0,
            rx: -100,
            ry: -100,
            tile_mode: TileMode::HORIZONTAL,
            alpha: 255,
            ..Back::default()
        });
        let mut sprites = Scripted::default();
        sprites.add("Map/Back/bg.img/back/0", [50, 150, 200, 255], (50, 20));
        let cam = MapCamera::new((20.0, 10.0), 1.0, 40, 20, MapRect::new(0, 0, 40, 20));
        let (image, stats) = render_map(&map, &cam, &mut sprites, &MapViewOptions::default());
        assert_eq!(stats.backs, 1);
        for x in 0..40 {
            assert_eq!(image.pixel(x, 10), Some([50, 150, 200, 255]), "x={x}");
        }

        // 1×1 타일 + cx=1, cy=1 + zoom=0.02 + 1920×1080도 즉시 1×1 빠른 경로로 채운다.
        let mut tiny_map = empty_map();
        tiny_map.backs.push(Back {
            index: 0,
            set: Some("tiny".to_owned()),
            no: Some("0".to_owned()),
            x: 0,
            y: 0,
            cx: 1,
            cy: 1,
            rx: 0,
            ry: 0,
            tile_mode: TileMode::BOTH,
            alpha: 255,
            ..Back::default()
        });
        sprites.add("Map/Back/tiny.img/back/0", [10, 20, 30, 255], (1, 1));
        let big_cam = MapCamera::new((0.0, 0.0), 0.02, 1920, 1080, MapRect::new(0, 0, 100, 100));
        let (big_img, big_stats) = render_map(
            &tiny_map,
            &big_cam,
            &mut sprites,
            &MapViewOptions::default(),
        );
        assert_eq!(big_stats.backs, 1);
        assert_eq!(big_img.pixel(0, 0), Some([10, 20, 30, 255]));
        assert_eq!(big_img.pixel(1919, 1079), Some([10, 20, 30, 255]));
    }

    #[test]
    fn reactor_draws_after_object_and_before_tile_on_its_layer() {
        let mut map = empty_map();
        map.layers[0].tile_set = Some("ts".to_owned());
        map.layers[0].objects.push(Obj {
            index: 0,
            set: Some("s".to_owned()),
            l0: Some("a".to_owned()),
            l1: Some("b".to_owned()),
            l2: Some("c".to_owned()),
            x: 10,
            y: 10,
            z: 0,
            flip: false,
            hide: false,
            light: false,
            spine_ani: None,
            ..Obj::default()
        });
        map.reactors.push(Reactor {
            index: 0,
            id: 2_210_000,
            x: 10,
            y: 10,
            ..Reactor::default()
        });
        map.layers[0].tiles.push(tile_at(10, 10));
        let mut sprites = Scripted::default();
        sprites.add("Map/Obj/s.img/a/b/c", [255, 0, 0, 255], (10, 10));
        sprites.add("Reactor/2210000.img/0/0", [0, 0, 255, 255], (8, 8));
        sprites.add("Map/Tile/ts.img/bsc/0", [0, 255, 0, 255], (4, 4));
        let cam = MapCamera::new((15.0, 15.0), 1.0, 30, 30, MapRect::new(0, 0, 30, 30));
        let (img, _) = render_map(&map, &cam, &mut sprites, &MapViewOptions::default());
        // (11,11): Obj, Reactor, Tile 모두 겹침 -> Tile(초록)이 맨 위!
        assert_eq!(img.pixel(11, 11), Some([0, 255, 0, 255]));
        // (15,15): Obj(10..20)와 Reactor(10..18)만 겹침 -> Reactor(파랑)가 Obj 위!
        assert_eq!(img.pixel(15, 15), Some([0, 0, 255, 255]));
        // (18,18): Obj만 있음 -> 빨강!
        assert_eq!(img.pixel(18, 18), Some([255, 0, 0, 255]));
    }

    #[test]
    fn minimap_handles_extreme_camera_coords_and_scroll_precision_at_large_time() {
        let mini = MiniMapInfo {
            width: 100,
            height: 100,
            center_x: 0,
            center_y: 0,
            mag: 1,
            ..MiniMapInfo::default()
        };
        let options = MinimapOptions::new(100, 100);
        let img = render_minimap(
            &mini,
            None,
            MapRect::new(i32::MIN, i32::MIN, i32::MAX, i32::MAX),
            &options,
        );
        assert_eq!(img.pixel(0, 0), Some([255, 220, 40, 255]));
        assert_eq!(img.pixel(99, 99), Some([255, 220, 40, 255]));

        // 큰 시각(time_ms)에서도 f64 모듈로 정밀도가 유지된다.
        let back = Back {
            rx: 100,
            ..Back::default()
        };
        let offset = super::back_scroll_offset(&back, 100, 0, 100.0, 2_000_000_000);
        assert!(offset.is_finite() && offset.abs() < 100.0);

        // id <= 0인 생명체/반응기는 missing 통계에 반영된다.
        let mut map = empty_map();
        map.life.push(Life {
            index: 0,
            kind: LifeKind::Mob,
            id: 0,
            ..Life::default()
        });
        map.reactors.push(Reactor {
            index: 0,
            id: 0,
            ..Reactor::default()
        });
        let mut sprites = Scripted::default();
        let cam = MapCamera::new((10.0, 10.0), 1.0, 20, 20, MapRect::new(0, 0, 20, 20));
        let (_, stats) = render_map(&map, &cam, &mut sprites, &MapViewOptions::default());
        assert_eq!(stats.missing, 2);
    }
}
