//! 뷰어 애니메이션 상태 — 재생·프레임 이동·멀티프레임·오버레이·녹화 (ANI-01/02/04).
//!
//! 원본은 `PictureBoxEx`(재생)·`AnimationControl`(재생/일시정지·프레임 이동)·`FrmCaptureAniOptions`
//! (녹화 옵션)·`AnimationRecoder`(녹화)가 나눠 맡는다. 여기서는 상태 하나가 그 일을 모으고,
//! 프레임 모델·타임라인은 `wcr-core::anim`, 픽셀 합성·인코딩은 `wcr-render::capture` +
//! `wcr-core::export`가 한다.
//!
//! 픽셀은 프레임을 처음 그릴 때 디코드해 캐시한다(`WzImage::decode_canvas_page`). 이미지도
//! 작은 LRU(4장)로 다시 열지 않는다 — 프레임마다 이미지 전체를 zlib 해제하지 않기 위해서다.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use egui::TextureHandle;
use wcr_core::anim::frames::{Frame, FrameAnimationData, FrameAnimator, FrameLinks, FrameOptions};
use wcr_core::anim::multi::{AnimationClipOptions, MultiFrameAnimationData, MultiFrameAnimator};
use wcr_core::anim::overlay::{MergedAnimation, OverlayOptions};
use wcr_core::{AnimationFrame, encode_apng, encode_gif};
use wcr_render::capture::{
    CaptureError, ComposeOptions, Layer, capture_animation, capture_merged, capture_multi,
    capture_png_sequence, compose,
};
use wcr_render::tooltip::Rgba8Image;
use wcr_wz::WzImage;

use crate::document::Document;
use crate::path::NodePath;

/// 녹화 출력 형식.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CaptureFormat {
    /// PNG 프레임 시퀀스.
    PngSequence,
    /// GIF89a.
    Gif,
    /// APNG.
    Apng,
}

impl CaptureFormat {
    /// 선택지(라벨·값).
    pub const ALL: [Self; 3] = [Self::Gif, Self::Apng, Self::PngSequence];

    /// 화면 라벨.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::PngSequence => "PNG 시퀀스",
            Self::Gif => "GIF",
            Self::Apng => "APNG",
        }
    }
}

impl Default for CaptureFormat {
    #[inline]
    fn default() -> Self {
        Self::Gif
    }
}

/// 재생 한 장의 캐시된 미리보기.
pub struct PreviewFrame {
    /// 프레임 번호(멀티프레임·오버레이도 이 번호로 캐시한다).
    pub index: usize,
    /// 올려 둔 텍스처.
    pub texture: TextureHandle,
    /// 폭.
    pub width: u32,
    /// 높이.
    pub height: u32,
}

impl std::fmt::Debug for PreviewFrame {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("PreviewFrame")
            .field("index", &self.index)
            .field("width", &self.width)
            .field("height", &self.height)
            .finish_non_exhaustive()
    }
}

/// 겹쳐 둔 오버레이(원본 오버레이 창).
#[derive(Debug)]
pub struct Overlay {
    /// 겹칠 애니메이션(고를 때 복사해 둔다 — 원본도 프레임을 합성한 뒤 원본을 버린다).
    pub add: Arc<FrameAnimationData>,
    /// 합성 계획.
    pub merged: MergedAnimation,
    /// 겹칠 애니메이션의 기준 이미지.
    pub add_image: String,
}

/// 미리보기 합성의 한 층(그림은 캐시가 공유한다).
struct PreviewLayer {
    image: Arc<Rgba8Image>,
    origin: (i32, i32),
    alpha: u8,
    additive: bool,
}

/// 뷰어 애니메이션 상태.
#[derive(Debug)]
pub struct AnimationState {
    /// 어떤 선택·문서 리비전에 대해 만든 것인가.
    key: Option<String>,
    /// 프레임 캔버스가 든 기준 이미지 경로.
    pub base_image: String,
    /// 프레임 애니메이션(멀티프레임이면 `None`).
    pub frames: Option<Arc<FrameAnimationData>>,
    /// 멀티프레임(여러 부위) 애니메이션.
    pub multi: Option<Arc<MultiFrameAnimationData>>,
    /// 프레임 재생기.
    pub animator: FrameAnimator,
    /// 멀티프레임 재생기.
    pub multi_animator: MultiFrameAnimator,
    /// 읽지 못한 이유(선택이 애니메이션이 아닐 때).
    pub error: Option<String>,
    /// 재생 중인가.
    pub playing: bool,
    /// 재생 속도(0.25~4).
    pub speed: f32,
    /// 원점(0,0) 표시.
    pub show_origin: bool,
    /// 겹쳐 둔 오버레이.
    pub overlay: Option<Overlay>,
    /// 오버레이 재생 시각(ms) — 겹친 계획은 기준 애니메이션보다 길 수 있어 따로 둔다.
    overlay_time: u64,
    /// 오버레이 옵션(지연·이동·알파).
    pub overlay_options: OverlayOptions,
    /// 녹화 클립 옵션(구간·자르기·출력 크기).
    pub clip: AnimationClipOptions,
    /// GIF/APNG 프레임 간격(ms).
    pub preferred_delay: u32,
    /// 정지 프레임 최대 간격(ms).
    pub max_frame_delay: Option<u32>,
    /// 바탕을 흰색으로 채울지(투명 GIF 대신).
    pub opaque_background: bool,
    /// GIF 반투명 픽셀을 바탕색과 섞을지.
    pub gif_mix: bool,
    /// 녹화 형식.
    pub format: CaptureFormat,
    /// 지금 그릴 미리보기.
    pub preview: Option<PreviewFrame>,
    /// 프레임별 디코드 캐시.
    cache: Vec<Option<Arc<Rgba8Image>>>,
    /// 오버레이 프레임 디코드 캐시.
    overlay_cache: Vec<Option<Arc<Rgba8Image>>>,
    /// 이미지 오픈 캐시(최근 4장).
    images: Vec<(String, WzImage)>,
}

impl Default for AnimationState {
    fn default() -> Self {
        Self {
            key: None,
            base_image: String::new(),
            frames: None,
            multi: None,
            animator: FrameAnimator::default(),
            multi_animator: MultiFrameAnimator::default(),
            error: None,
            playing: true,
            speed: 1.0,
            show_origin: false,
            overlay: None,
            overlay_time: 0,
            overlay_options: OverlayOptions::default(),
            clip: AnimationClipOptions::default(),
            preferred_delay: 20,
            max_frame_delay: None,
            opaque_background: false,
            gif_mix: false,
            format: CaptureFormat::Gif,
            preview: None,
            cache: Vec::new(),
            overlay_cache: Vec::new(),
            images: Vec::new(),
        }
    }
}

impl AnimationState {
    /// 선택이 바뀌었으면 애니메이션을 다시 읽는다.
    ///
    /// 같은 `(경로, 리비전)`이면 아무 일도 하지 않는다(매 프레임 다시 읽지 않는다).
    pub fn sync(&mut self, document: &Document, path: &NodePath, revision: u64) {
        let key = format!("{}#{revision}", path.key());
        if self.key.as_deref() == Some(key.as_str()) {
            return;
        }
        self.key = Some(key);
        self.frames = None;
        self.multi = None;
        self.overlay = None;
        self.overlay_time = 0;
        self.error = None;
        self.preview = None;
        self.cache.clear();
        self.overlay_cache.clear();
        self.animator = FrameAnimator::default();
        self.multi_animator = MultiFrameAnimator::default();
        self.base_image.clear();

        let Some((image_path, inner)) = document.image_ancestor(path) else {
            self.error = Some("이미지 안 노드만 애니메이션으로 재생할 수 있다".to_owned());
            return;
        };
        let base_image = image_path.name_path();
        let Ok(image) = document.open_image_by_path(&base_image) else {
            self.error = Some(format!("이미지를 열지 못했다: {base_image}"));
            return;
        };
        self.base_image = base_image;
        let inner_name = inner.name_path();
        let mut links = DocumentLinks { document };
        let options = FrameOptions::default();
        // 멀티프레임(`0` 행 아래 이름 있는 부위들)은 프레임보다 먼저 본다 — 그 모양은
        // 프레임 수집기가 행을 프레임으로 오인할 수 있다.
        if MultiFrameAnimationData::is_multi_frame(&image, &inner_name)
            && let Some(data) = MultiFrameAnimationData::from_image(&image, &inner_name, &mut links)
        {
            self.multi_animator = MultiFrameAnimator::new(&data);
            self.cache = vec![None; data.frames_at(0).map_or(0, <[Frame]>::len)];
            self.multi = Some(Arc::new(data));
            return;
        }
        // 프레임 목록(`0`,`1`,…).
        if let Some(data) =
            FrameAnimationData::from_image(&image, &inner_name, &options, &mut links)
        {
            self.animator = FrameAnimator::new(&data);
            self.cache = vec![None; data.len()];
            self.frames = Some(Arc::new(data));
            return;
        }
        if let Some(data) = MultiFrameAnimationData::from_image(&image, &inner_name, &mut links) {
            self.multi_animator = MultiFrameAnimator::new(&data);
            self.cache = vec![None; data.frames_at(0).map_or(0, <[Frame]>::len)];
            self.multi = Some(Arc::new(data));
            return;
        }
        self.error = Some(
            "프레임이 없는 노드다 — `0`,`1`,… 프레임 목록이나 멀티프레임(이름 있는 부위) 노드를 고르세요"
                .to_owned(),
        );
    }

    /// 문서를 바꿀 때 비운다.
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// 애니메이션이 있는가.
    #[must_use]
    pub fn is_ready(&self) -> bool {
        self.frames.is_some() || self.multi.is_some()
    }

    /// 지금 재생 중인 애니메이션의 총 길이(ms).
    #[must_use]
    pub fn length(&self) -> u64 {
        if self.overlay.is_some() {
            return self
                .overlay
                .as_ref()
                .map_or(0, |overlay| overlay.merged.total_delay());
        }
        if self.multi.is_some() {
            return self.multi_animator.length();
        }
        self.animator.length()
    }

    /// 지금 그리는 프레임 번호(멀티프레임·오버레이 포함).
    #[must_use]
    pub fn current_index(&self) -> Option<usize> {
        if self.overlay.is_some() {
            return None;
        }
        if let Some(multi) = self.multi.as_ref() {
            return self.multi_animator.cursor(multi).map(|cursor| cursor.index);
        }
        self.frames
            .as_ref()
            .and_then(|data| self.animator.cursor(data).map(|cursor| cursor.index))
    }

    /// 미리보기 텍스처를 다시 올려야 하는가를 가르는 키.
    ///
    /// 오버레이는 알파·위치가 시각에 따라 달라지므로 시각을 키로 쓴다.
    #[must_use]
    pub fn preview_key(&self) -> Option<u64> {
        if self.overlay.is_some() {
            return Some(self.time());
        }
        self.current_index().map(|index| index as u64)
    }

    /// 합성 미리보기 안에서 애니메이션 원점(0,0)이 놓이는 픽셀 좌표.
    ///
    /// 합성 이미지는 모든 프레임의 합집합이므로 원점은 `(-bounds.left, -bounds.top)`이다.
    #[must_use]
    pub fn origin_in_preview(&self) -> Option<(f32, f32)> {
        if let Some(overlay) = self.overlay.as_ref() {
            let base = self.frames.as_ref()?;
            let base_bound = base.bound()?;
            let add_bound = overlay.add.bound()?;
            let shift = overlay.merged.shift();
            let left = i64::from(base_bound.left)
                .min(i64::from(add_bound.left).saturating_sub(i64::from(shift.0)));
            let top = i64::from(base_bound.top)
                .min(i64::from(add_bound.top).saturating_sub(i64::from(shift.1)));
            return Some(((-left) as f32, (-top) as f32));
        }
        if let Some(multi) = self.multi.as_ref() {
            let bound = multi.bound(self.multi_animator.selected_name(multi)?)?;
            return Some((
                (-i64::from(bound.left)) as f32,
                (-i64::from(bound.top)) as f32,
            ));
        }
        let bound = self.frames.as_ref()?.bound()?;
        Some((
            (-i64::from(bound.left)) as f32,
            (-i64::from(bound.top)) as f32,
        ))
    }

    /// 지금 애니메이션의 프레임 수.
    #[must_use]
    pub fn frame_count(&self) -> usize {
        if self.overlay.is_some() {
            return self
                .overlay
                .as_ref()
                .map_or(0, |overlay| overlay.merged.len());
        }
        if let Some(multi) = self.multi.as_ref() {
            return self
                .multi_animator
                .selected()
                .and_then(|index| multi.frames_at(index))
                .map_or(0, <[Frame]>::len);
        }
        self.frames.as_ref().map_or(0, |data| data.len())
    }

    /// 현재 시각(ms).
    ///
    /// 오버레이가 있으면 **겹친 계획의 시각**이다 — 계획이 기준 애니메이션보다 길 수 있으므로
    /// 기준 애니메이터의 시각을 그대로 쓰면 뒤쪽(기준이 끝난 뒤) 구간을 재생하지 못한다.
    #[must_use]
    pub fn time(&self) -> u64 {
        if let Some(overlay) = self.overlay.as_ref() {
            let total = overlay.merged.total_delay();
            return if total == 0 {
                0
            } else {
                self.overlay_time % total
            };
        }
        if self.multi.is_some() {
            return self.multi_animator.time();
        }
        self.animator.time()
    }

    /// 재생 속도를 반영해 시간을 진행한다.
    pub fn tick(&mut self, dt_seconds: f32) {
        if !self.playing || !self.is_ready() {
            return;
        }
        let dt_ms = (f64::from(dt_seconds.max(0.0)) * 1000.0 * f64::from(self.speed)).max(0.0);
        let elapsed = dt_ms.round().min(f64::from(u32::MAX)) as u64;
        if elapsed == 0 {
            return;
        }
        if let Some(overlay) = self.overlay.as_ref() {
            let total = overlay.merged.total_delay();
            self.overlay_time = if total == 0 {
                0
            } else {
                self.overlay_time.saturating_add(elapsed) % total
            };
        } else if self.multi.is_some() {
            self.multi_animator.advance(elapsed);
        } else {
            self.animator.advance(elapsed);
        }
    }

    /// 처음으로 되돌린다.
    pub fn restart(&mut self) {
        self.animator.reset();
        self.multi_animator.reset();
        self.overlay_time = 0;
        self.preview = None;
    }

    /// 프레임 하나 앞/뒤로(일시정지 상태에서 쓴다).
    pub fn step(&mut self, direction: i32) {
        if self.overlay.is_some() {
            let merged = self.overlay.as_ref().map(|overlay| overlay.merged.clone());
            if let Some(merged) = merged {
                self.step_overlay(&merged, direction);
            }
        } else if self.multi.is_some() {
            self.multi_animator.step(direction);
        } else {
            self.animator.step(direction);
        }
        self.playing = false;
        self.preview = None;
    }

    /// 겹친 계획의 앞/뒤 칸 시작으로 이동한다.
    fn step_overlay(&mut self, merged: &MergedAnimation, direction: i32) {
        let total = merged.total_delay();
        if total == 0 || merged.is_empty() {
            return;
        }
        let time = self.overlay_time % total;
        let mut start = 0_u64;
        let mut current = 0_usize;
        for (index, plan) in merged.frames().iter().enumerate() {
            let end = start.saturating_add(u64::from(plan.delay));
            if time < end {
                current = index;
                break;
            }
            start = end;
            current = index;
        }
        let next_start = |index: usize| -> u64 {
            merged
                .frames()
                .iter()
                .take(index)
                .map(|plan| u64::from(plan.delay))
                .fold(0_u64, u64::saturating_add)
                % total
        };
        let count = merged.len();
        let target = if direction >= 0 {
            (current + 1) % count
        } else if time > next_start(current) {
            current
        } else {
            (current + count - 1) % count
        };
        self.overlay_time = next_start(target);
    }

    /// 시각을 옮긴다(슬라이더).
    pub fn seek(&mut self, time_ms: u64) {
        if let Some(overlay) = self.overlay.as_ref() {
            let total = overlay.merged.total_delay();
            self.overlay_time = if total == 0 { 0 } else { time_ms % total };
        } else if self.multi.is_some() {
            self.multi_animator.seek(time_ms);
        } else {
            self.animator.seek(time_ms);
        }
        self.preview = None;
    }

    /// 멀티프레임 애니메이션을 고른다.
    pub fn select_multi(&mut self, index: usize) {
        let Some(data) = self.multi.clone() else {
            return;
        };
        self.multi_animator.select(&data, Some(index));
        self.cache = vec![None; data.frames_at(index).map_or(0, <[Frame]>::len)];
        self.preview = None;
    }

    /// 미리보기 합성 옵션 — 프레임이 바뀌어도 그림 크기가 흔들리지 않게 전체 합집합을 쓴다.
    #[must_use]
    pub fn preview_options(&self) -> ComposeOptions {
        ComposeOptions {
            bounds: self.preview_bounds(),
            ..ComposeOptions::default()
        }
    }

    /// 미리보기 합성 사각형(애니메이션 전체 합집합).
    fn preview_bounds(&self) -> Option<(i64, i64, i64, i64)> {
        let rects = |bound: wcr_core::anim::frames::FrameRect| {
            (
                i64::from(bound.left),
                i64::from(bound.top),
                bound.right_i64(),
                bound.bottom_i64(),
            )
        };
        if let Some(overlay) = self.overlay.as_ref() {
            let base = rects(self.frames.as_ref()?.bound()?);
            let add_raw = self.overlay_bound(overlay);
            let add = add_raw?;
            return Some((
                base.0.min(add.0),
                base.1.min(add.1),
                base.2.max(add.2),
                base.3.max(add.3),
            ));
        }
        if let Some(multi) = self.multi.as_ref() {
            let name = self.multi_animator.selected_name(multi)?;
            return Some(rects(multi.bound(name)?));
        }
        Some(rects(self.frames.as_ref()?.bound()?))
    }

    /// 오버레이 `add`의 사각형(이동 반영).
    fn overlay_bound(&self, overlay: &Overlay) -> Option<(i64, i64, i64, i64)> {
        let bound = overlay.add.bound()?;
        let shift = overlay.merged.shift();
        Some((
            i64::from(bound.left).saturating_sub(i64::from(shift.0)),
            i64::from(bound.top).saturating_sub(i64::from(shift.1)),
            bound.right_i64().saturating_sub(i64::from(shift.0)),
            bound.bottom_i64().saturating_sub(i64::from(shift.1)),
        ))
    }

    /// 지금 선택을 오버레이로 겹친다(원본 오버레이 창의 기본값: 지연 0·이동 0·알파 100).
    pub fn attach_overlay(&mut self, document: &Document, path: &NodePath) -> Result<(), String> {
        let base = self
            .frames
            .clone()
            .ok_or_else(|| "프레임 애니메이션만 겹칠 수 있다".to_owned())?;
        let Some((image_path, inner)) = document.image_ancestor(path) else {
            return Err("이미지 안 노드만 겹칠 수 있다".to_owned());
        };
        let add_image = image_path.name_path();
        let image = document
            .open_image_by_path(&add_image)
            .map_err(|error| format!("이미지를 열지 못했다: {error}"))?;
        let mut links = DocumentLinks { document };
        let add = FrameAnimationData::from_image(
            &image,
            &inner.name_path(),
            &FrameOptions::default(),
            &mut links,
        )
        .ok_or_else(|| "겹칠 노드에 프레임이 없다".to_owned())?;
        let merged = MergedAnimation::merge(&base, &add, &self.overlay_options, &[])
            .ok_or_else(|| "겹칠 프레임이 없다".to_owned())?;
        self.overlay_cache = vec![None; add.len()];
        self.overlay = Some(Overlay {
            add: Arc::new(add),
            merged,
            add_image,
        });
        self.restart();
        Ok(())
    }

    /// 오버레이를 다시 계획한다(옵션 변경).
    pub fn rebuild_overlay(&mut self) {
        let (Some(base), Some(overlay)) = (self.frames.clone(), self.overlay.as_ref()) else {
            return;
        };
        if let Some(merged) =
            MergedAnimation::merge(&base, &overlay.add, &self.overlay_options, &[])
        {
            if let Some(overlay) = self.overlay.as_mut() {
                overlay.merged = merged;
            }
            self.restart();
        }
    }

    /// 오버레이를 뺀다.
    pub fn clear_overlay(&mut self) {
        self.overlay = None;
        self.overlay_cache.clear();
        self.restart();
    }

    /// 지금 시점의 그림을 합성한다(뷰어 미리보기). 디코드는 캐시한다.
    pub fn compose_preview(&mut self, document: &Document) -> Option<Rgba8Image> {
        let options = self.preview_options();
        if let Some(overlay) = &self.overlay {
            let base = self.frames.clone()?;
            let add = overlay.add.clone();
            let time = self.time();
            let plan = *overlay_plan_at(&overlay.merged, time)?;
            let shift = overlay.merged.shift();
            let additive = overlay.merged.additive();
            let base_image = self.base_image.clone();
            let add_image = overlay.add_image.clone();
            let mut layers: Vec<PreviewLayer> = Vec::new();
            if let Some(index) = plan.base
                && let Some(frame) = base.frames().get(index)
            {
                let image = self.decode(document, &base, &base_image, index)?;
                layers.push(PreviewLayer {
                    image,
                    origin: frame.origin,
                    alpha: 255,
                    additive: frame.blend,
                });
            }
            if let Some(index) = plan.add
                && let Some(frame) = add.frames().get(index)
            {
                let image = self.decode_overlay(document, &add, &add_image, index)?;
                layers.push(PreviewLayer {
                    image,
                    origin: (
                        frame.origin.0.saturating_sub(shift.0),
                        frame.origin.1.saturating_sub(shift.1),
                    ),
                    alpha: alpha_percent(plan.add_alpha),
                    additive: frame.blend || additive,
                });
            }
            let refs: Vec<Layer<'_>> = layers
                .iter()
                .map(|layer| Layer {
                    image: &layer.image,
                    origin: layer.origin,
                    alpha: layer.alpha,
                    additive: layer.additive,
                })
                .collect();
            return compose(&refs, &options).ok();
        }
        if let Some(multi) = self.multi.clone() {
            let selected = self.multi_animator.selected()?;
            let cursor = self.multi_animator.cursor(&multi)?;
            let frame = multi.frames_at(selected)?.get(cursor.index)?.clone();
            let base_image = self.base_image.clone();
            let image = self.decode(
                document,
                &multi_frames(&multi, Some(selected)),
                &base_image,
                cursor.index,
            )?;
            let layer = Layer {
                image: &image,
                origin: frame.origin,
                alpha: cursor.alpha,
                additive: frame.blend,
            };
            return compose(&[layer], &options).ok();
        }
        let data = self.frames.clone()?;
        let cursor = self.animator.cursor(&data)?;
        let frame = data.frames().get(cursor.index)?;
        let base_image = self.base_image.clone();
        let image = self.decode(document, &data, &base_image, cursor.index)?;
        let layer = Layer {
            image: &image,
            origin: frame.origin,
            alpha: cursor.alpha,
            additive: frame.blend,
        };
        compose(&[layer], &options).ok()
    }

    /// 프레임 그림 하나(캐시).
    fn decode(
        &mut self,
        document: &Document,
        data: &FrameAnimationData,
        base_image: &str,
        index: usize,
    ) -> Option<Arc<Rgba8Image>> {
        if let Some(Some(cached)) = self.cache.get(index) {
            return Some(cached.clone());
        }
        let frame = data.frames().get(index)?;
        let target = frame.image.as_deref().unwrap_or(base_image);
        let image = self.image(document, target)?;
        let pixels = image
            .decode_canvas_page(&frame.canvas, page_index(frame.page))
            .ok()?;
        let decoded = Arc::new(Rgba8Image {
            width: pixels.width,
            height: pixels.height,
            pixels: pixels.rgba8,
        });
        if let Some(slot) = self.cache.get_mut(index) {
            *slot = Some(decoded.clone());
        }
        Some(decoded)
    }

    fn decode_overlay(
        &mut self,
        document: &Document,
        data: &FrameAnimationData,
        add_image: &str,
        index: usize,
    ) -> Option<Arc<Rgba8Image>> {
        if let Some(Some(cached)) = self.overlay_cache.get(index) {
            return Some(cached.clone());
        }
        let frame = data.frames().get(index)?;
        let target = frame.image.as_deref().unwrap_or(add_image);
        let image = self.image(document, target)?;
        let pixels = image
            .decode_canvas_page(&frame.canvas, page_index(frame.page))
            .ok()?;
        let decoded = Arc::new(Rgba8Image {
            width: pixels.width,
            height: pixels.height,
            pixels: pixels.rgba8,
        });
        if let Some(slot) = self.overlay_cache.get_mut(index) {
            *slot = Some(decoded.clone());
        }
        Some(decoded)
    }

    /// 이미지 하나(최근 4장 캐시).
    fn image(&mut self, document: &Document, path: &str) -> Option<&WzImage> {
        if let Some(position) = self.images.iter().position(|(key, _)| key == path) {
            let (key, image) = self.images.remove(position);
            self.images.push((key, image));
            return self.images.last().map(|(_, image)| image);
        }
        let image = document.open_image_by_path(path).ok()?;
        if self.images.len() >= 4 {
            self.images.remove(0);
        }
        self.images.push((path.to_owned(), image));
        self.images.last().map(|(_, image)| image)
    }

    /// 녹화할 프레임 목록을 만든다(클립 구간 적용).
    ///
    /// # Errors
    ///
    /// 디코드·합성 실패.
    pub fn capture_frames(
        &mut self,
        document: &Document,
    ) -> Result<Vec<AnimationFrame>, CaptureError> {
        let range = self.clip.time_range(self.length());
        let options = self.compose_options();
        let base_image = self.base_image.clone();
        let preferred = self.preferred_delay;
        let max_delay = self.max_frame_delay;
        let mut frames = if let Some(overlay) = &self.overlay {
            let base = self.frames.clone().ok_or(CaptureError::NoFrames)?;
            let add = overlay.add.clone();
            let merged = overlay.merged.clone();
            let add_image = overlay.add_image.clone();
            let mut base_cache: Vec<Option<Rgba8Image>> = vec![None; base.len()];
            let mut add_cache: Vec<Option<Rgba8Image>> = vec![None; add.len()];
            let mut base_decode = |index: usize| -> Option<Rgba8Image> {
                decode_cached(document, &base, &base_image, index, &mut base_cache)
            };
            let mut add_decode = |index: usize| -> Option<Rgba8Image> {
                decode_cached(document, &add, &add_image, index, &mut add_cache)
            };
            capture_merged(
                &merged,
                &base,
                &add,
                &mut base_decode,
                &mut add_decode,
                &options,
            )?
        } else if let Some(multi) = self.multi.clone() {
            let selected = self.multi_animator.selected();
            let data = multi_frames(&multi, selected);
            let mut cache: Vec<Option<Rgba8Image>> = vec![None; data.len()];
            let mut decode = |index: usize| -> Option<Rgba8Image> {
                decode_cached(document, &data, &base_image, index, &mut cache)
            };
            let animator = self.multi_animator.clone();
            capture_multi(
                &multi,
                &animator,
                &mut decode,
                preferred,
                max_delay,
                &options,
            )?
        } else {
            let data = self.frames.clone().ok_or(CaptureError::NoFrames)?;
            let mut cache: Vec<Option<Rgba8Image>> = vec![None; data.len()];
            let mut decode = |index: usize| -> Option<Rgba8Image> {
                decode_cached(document, &data, &base_image, index, &mut cache)
            };
            capture_animation(&data, &mut decode, preferred, max_delay, &options)?
        };
        if self.format == CaptureFormat::Gif && self.gif_mix {
            let mix = if self.opaque_background {
                [255, 255, 255]
            } else {
                [0, 0, 0]
            };
            wcr_render::capture::gif_alpha_mix(&mut frames, mix, 8);
        }
        Ok(trim_frames(frames, range))
    }

    /// 녹화 옵션에서 합성 옵션을 만든다.
    #[must_use]
    pub fn compose_options(&self) -> ComposeOptions {
        ComposeOptions {
            bounds: None,
            crop: self.clip.crop_rect().map(|rect| {
                (
                    i64::from(rect.left),
                    i64::from(rect.top),
                    rect.right_i64(),
                    rect.bottom_i64(),
                )
            }),
            output_size: self.clip.output_size(),
            background: if self.opaque_background {
                [255, 255, 255, 255]
            } else {
                [0, 0, 0, 0]
            },
        }
    }

    /// 녹화해 파일로 저장한다. 저장한 경로(시퀀스는 첫 파일)를 돌려준다.
    ///
    /// # Errors
    ///
    /// 프레임이 없거나, 인코드·파일 쓰기가 실패하면.
    pub fn export(
        &mut self,
        document: &Document,
        dir: &Path,
        stem: &str,
    ) -> Result<PathBuf, String> {
        let frames = self
            .capture_frames(document)
            .map_err(|error| error.to_string())?;
        if frames.is_empty() {
            return Err("녹화할 프레임이 없다".to_owned());
        }
        std::fs::create_dir_all(dir)
            .map_err(|error| format!("저장 폴더를 만들지 못했다: {error}"))?;
        let stem = crate::export_path::sanitize_file_stem(stem, "animation");
        match self.format {
            CaptureFormat::PngSequence => {
                let folder = dir.join(&stem);
                std::fs::create_dir_all(&folder)
                    .map_err(|error| format!("저장 폴더를 만들지 못했다: {error}"))?;
                let sequence =
                    capture_png_sequence(&frames, &stem).map_err(|error| error.to_string())?;
                let mut first = None;
                for (name, bytes) in sequence {
                    let target = crate::export_path::unique_export_path(&folder, &name);
                    std::fs::write(&target, &bytes)
                        .map_err(|error| format!("{name}를 저장하지 못했다: {error}"))?;
                    if first.is_none() {
                        first = Some(target);
                    }
                }
                first.ok_or_else(|| "PNG 시퀀스가 비었다".to_owned())
            }
            CaptureFormat::Gif => {
                let bytes = encode_gif(&frames).map_err(|error| error.to_string())?;
                let target = crate::export_path::unique_export_path(dir, &format!("{stem}.gif"));
                std::fs::write(&target, &bytes)
                    .map_err(|error| format!("GIF를 저장하지 못했다: {error}"))?;
                Ok(target)
            }
            CaptureFormat::Apng => {
                let bytes = encode_apng(&frames).map_err(|error| error.to_string())?;
                let target = crate::export_path::unique_export_path(dir, &format!("{stem}.png"));
                std::fs::write(&target, &bytes)
                    .map_err(|error| format!("APNG를 저장하지 못했다: {error}"))?;
                Ok(target)
            }
        }
    }
}

/// 오버레이 계획에서 `time_ms`가 속한 칸.
fn overlay_plan_at(
    merged: &MergedAnimation,
    time_ms: u64,
) -> Option<&wcr_core::anim::overlay::MergedFrame> {
    let total = merged.total_delay();
    let time = if total == 0 { 0 } else { time_ms % total };
    let mut start = 0_u64;
    for plan in merged.frames() {
        let end = start.saturating_add(u64::from(plan.delay));
        if time < end {
            return Some(plan);
        }
        start = end;
    }
    merged.frames().last()
}

/// 알파 퍼센트(0~100)를 0~255로.
fn alpha_percent(percent: u8) -> u8 {
    let percent = u32::from(percent.min(100));
    u8::try_from((percent * 255 + 50) / 100).unwrap_or(255)
}

fn page_index(page: i32) -> usize {
    usize::try_from(page.max(0)).unwrap_or(0)
}

fn multi_frames(data: &MultiFrameAnimationData, selected: Option<usize>) -> FrameAnimationData {
    let frames = selected
        .and_then(|index| data.frames_at(index))
        .unwrap_or_default()
        .to_vec();
    FrameAnimationData::new(frames).unwrap_or_default()
}

/// 캐시를 쓰는 프레임 디코드.
fn decode_cached(
    document: &Document,
    data: &FrameAnimationData,
    base_image: &str,
    index: usize,
    cache: &mut [Option<Rgba8Image>],
) -> Option<Rgba8Image> {
    if let Some(Some(image)) = cache.get(index) {
        return Some(image.clone());
    }
    let frame = data.frames().get(index)?;
    let target = frame.image.as_deref().unwrap_or(base_image);
    let image = document.open_image_by_path(target).ok()?;
    let pixels = image
        .decode_canvas_page(&frame.canvas, page_index(frame.page))
        .ok()?;
    let decoded = Rgba8Image {
        width: pixels.width,
        height: pixels.height,
        pixels: pixels.rgba8,
    };
    if let Some(slot) = cache.get_mut(index) {
        *slot = Some(decoded.clone());
    }
    Some(decoded)
}

/// 재생 구간 `[start, stop)`(ms)으로 프레임 목록을 자른다.
///
/// 프레임은 `delay`만큼 이어지므로 경계에 걸친 프레임은 남는 시간만 남긴다.
#[must_use]
pub fn trim_frames(frames: Vec<AnimationFrame>, (start, stop): (u64, u64)) -> Vec<AnimationFrame> {
    if stop <= start {
        return Vec::new();
    }
    let mut out = Vec::with_capacity(frames.len());
    let mut time = 0_u64;
    for mut frame in frames {
        let delay = u64::from(frame.delay_ms);
        let from = time.max(start);
        let to = time.saturating_add(delay).min(stop);
        time = time.saturating_add(delay);
        if to <= from {
            continue;
        }
        frame.delay_ms = u32::try_from(to.saturating_sub(from))
            .unwrap_or(u32::MAX)
            .max(1);
        out.push(frame);
    }
    out
}

/// 다른 이미지의 캔버스를 여는 조회기(원본 `findNode`).
struct DocumentLinks<'a> {
    document: &'a Document,
}

impl FrameLinks for DocumentLinks<'_> {
    fn outlink_frame(&mut self, url: &str) -> Option<Frame> {
        let (image_path, inner) = split_link(url)?;
        for candidate in link_candidates(&image_path) {
            let Ok(image) = self.document.open_image_by_path(&candidate) else {
                continue;
            };
            let node = if inner.is_empty() {
                &image.root
            } else {
                image.root.find_path(&inner)?
            };
            return Frame::from_node(node, Some(candidate), inner);
        }
        None
    }
}

/// `_outlink` 값을 `(이미지 경로, 이미지 안 경로)`로 나눈다.
fn split_link(url: &str) -> Option<(String, String)> {
    let normalized = url.trim_matches('/').replace('\\', "/");
    let position = normalized.find(".img")?;
    let image = normalized[..position + 4].to_owned();
    let inner = normalized[position + 4..].trim_matches('/').to_owned();
    Some((image, inner))
}

/// 문서 루트 배치가 달라도 찾도록 앞 조각을 떼어 본다(`DATA/` 아래 등).
fn link_candidates(path: &str) -> Vec<String> {
    let mut candidates = vec![path.to_owned()];
    let mut rest = path.to_owned();
    while let Some(position) = rest.find('/') {
        rest = rest[position + 1..].to_owned();
        if rest.contains(".img") {
            candidates.push(rest.clone());
        }
    }
    candidates
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;

    fn frame(delay: u32) -> AnimationFrame {
        AnimationFrame::new(1, 1, vec![0, 0, 0, 255], delay)
    }

    #[test]
    fn trim_cuts_partial_frames() {
        let frames = vec![frame(100), frame(100), frame(100)];
        let trimmed = trim_frames(frames.clone(), (50, 250));
        assert_eq!(trimmed.len(), 3);
        assert_eq!(trimmed[0].delay_ms, 50);
        assert_eq!(trimmed[1].delay_ms, 100);
        assert_eq!(trimmed[2].delay_ms, 50, "경계에 걸친 마지막 프레임");
        let all = trim_frames(frames.clone(), (0, 300));
        assert_eq!(all.len(), 3);
        assert_eq!(all.iter().map(|f| f.delay_ms).sum::<u32>(), 300);
        assert!(trim_frames(frames, (200, 200)).is_empty());
    }

    #[test]
    fn split_link_finds_image_and_inner() {
        let (image, inner) = split_link("Set/Cap/_Canvas/x.img/icon").unwrap();
        assert_eq!(image, "Set/Cap/_Canvas/x.img");
        assert_eq!(inner, "icon");
        let (image, inner) = split_link("Character/Cap/01000000.img").unwrap();
        assert_eq!(image, "Character/Cap/01000000.img");
        assert!(inner.is_empty());
        assert!(split_link("no_image_here").is_none());
        let candidates = link_candidates("DATA/Character/Cap/x.img");
        assert_eq!(candidates[0], "DATA/Character/Cap/x.img");
        assert!(candidates.contains(&"Character/Cap/x.img".to_owned()));
    }

    #[test]
    fn alpha_percent_scales() {
        assert_eq!(alpha_percent(0), 0);
        assert_eq!(alpha_percent(100), 255);
        assert_eq!(alpha_percent(200), 255);
        assert!(alpha_percent(50) >= 127);
    }
}
