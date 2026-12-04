//! MapRender 탭 상태 — 맵 데이터 파싱·스프라이트 해석·합성·내보내기 (MAP-01~04 Slice 1).
//!
//! 선택한 노드가 맵 이미지(`100000000.img`처럼 9자리)이거나 그 안이면 `wcr-core::map`으로
//! [`MapData`]를 읽고, `wcr-render::map`으로 화면 크기만큼 RGBA8을 합성해 텍스처로 올린다.
//!
//! # 스프라이트 키 해석 (원본 `ResourceLoader` + `Wz_NodeExtension2.GetLinkedSourceNode`)
//!
//! 맵 데이터는 그림을 **키로만** 들고 있다(`Map/Back/grassySoil.img/back/3`,
//! `Map/Tile/woodMarble.img/bsc/1`, `Map/Obj/acc1.img/...`). 이 키를 문서 트리에서 찾을 때는
//! 문서를 어디서 열었는지에 따라 앞부분이 다르다:
//!
//! ```text
//! DATA/Map 폴더를 열면      루트=Map.wz → 키의 `Map/`을 떼고 찾는다
//! DATA/Map/Map/Map1 폴더를 열면 키의 `Map/Map1/`을 떼고 찾는다
//! DATA 루트를 열면          키 그대로 찾는다
//! ```
//!
//! 그래서 **앞 조각을 하나씩 떼어 보고**, 그래도 없으면 `Map/`을 붙여 본다. 실제 배포본의
//! Back/Tile/Obj 캔버스는 1×1 자리표식 + `_outlink`(다른 `_Canvas` 패키지)이고, 미니맵 canvas도
//! 같은 방식이다. `_outlink`는 루트 기준, `_inlink`는 지금 이미지 안 경로다(원본과 같다).
//! `origin`/`z`는 **원래 노드**(자리표식)의 값을 쓴다 — 원본 `LoadFrame`이 그렇게 읽는다.
//!
//! # 캐시
//!
//! 맵 한 장은 그림 수천 개를 쓴다. `Document`의 이미지 LRU(64개)를 돌려 쓰면 매 프레임 다시
//! 풀게 되므로 여기서 따로 `키 → 디코드된 그림` 캐시를 들고, 상한을 넘으면 통째로 버린다.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use egui::TextureHandle;
use wcr_core::map::{MapData, SpriteRef};
use wcr_render::map::{
    MapCamera, MapViewOptions, MapViewStats, SpriteFrame, SpriteSource, render_map,
};
use wcr_render::painter::RasterImage;
use wcr_wz::{WzNode, WzValue};

use crate::document::Document;

/// 텍스처 이름 접두(진단용).
const TEXTURE_PREFIX: &str = "wcr-map:";
/// 스프라이트 캐시 상한(그림 수). 넘으면 통째로 버린다.
const MAX_SPRITES: usize = 4096;
/// `_outlink`/`_inlink`/`0` 하위를 따라가는 최대 횟수(순환·깊이 방어).
const MAX_LINK_HOPS: usize = 6;

/// 합성 결과 미리보기(화면 텍스처 + PNG용 원본 픽셀).
pub struct MapPreview {
    /// 어떤 맵·설정으로 만든 것인지(캐시 키).
    pub key: String,
    /// 화면에 그릴 텍스처.
    pub handle: TextureHandle,
    /// 폭.
    pub width: u32,
    /// 높이.
    pub height: u32,
    /// PNG 저장에 쓸 원본 픽셀.
    pub image: Arc<RasterImage>,
}

impl std::fmt::Debug for MapPreview {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("MapPreview")
            .field("key", &self.key)
            .field("width", &self.width)
            .field("height", &self.height)
            .finish_non_exhaustive()
    }
}

/// 디코드된 스프라이트(캐시 항목).
#[derive(Debug, Clone)]
pub(crate) struct CachedSprite {
    image: Arc<RasterImage>,
    origin: (i32, i32),
    z: i32,
}

/// 키 → 그림 캐시.
#[derive(Debug, Default)]
pub struct SpriteCache {
    entries: HashMap<String, Option<CachedSprite>>,
}

impl SpriteCache {
    /// 키 하나를 본다.
    #[must_use]
    pub(crate) fn get(&self, key: &str) -> Option<Option<CachedSprite>> {
        self.entries.get(key).cloned()
    }

    /// 결과를 넣는다(상한을 넘으면 통째로 비운다).
    pub(crate) fn insert(&mut self, key: &str, sprite: Option<CachedSprite>) {
        if self.entries.len() >= MAX_SPRITES {
            self.entries.clear();
        }
        self.entries.insert(key.to_owned(), sprite);
    }

    /// 비운다(맵이 바뀌었을 때).
    pub fn clear(&mut self) {
        self.entries.clear();
    }

    /// 담긴 항목 수(진단).
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// 비었는가.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

/// MapRender 탭 상태.
#[derive(Debug)]
pub struct MapRenderState {
    /// 이 맵을 읽지 못한 이유.
    pub error: Option<String>,
    /// 참고 문구(맵 링크 추적, 미니맵 해석 결과 등).
    pub note: Option<String>,
    /// 읽은 맵(없으면 아직 로드 전).
    pub data: Option<MapData>,
    /// 카메라(없으면 아직 로드 전).
    pub camera: Option<MapCamera>,
    /// 그리기 옵션.
    pub options: MapViewOptions,
    /// 합성 결과.
    pub preview: Option<MapPreview>,
    /// 마지막 합성 통계.
    pub stats: MapViewStats,
    /// 마지막 PNG 저장 경로.
    pub last_png: Option<PathBuf>,
    /// 스프라이트 캐시.
    cache: SpriteCache,
    /// 같은 맵을 다시 읽지 않도록 하는 키(문서 revision + 노드 경로 + 맵 ID).
    loaded_key: Option<(u64, String)>,
    /// 다시 그려야 하는가.
    dirty: bool,
    /// 지금 미리보기의 화면 크기.
    viewport: (u32, u32),
}

impl Default for MapRenderState {
    fn default() -> Self {
        Self {
            error: None,
            note: None,
            data: None,
            camera: None,
            options: MapViewOptions::default(),
            preview: None,
            stats: MapViewStats::default(),
            last_png: None,
            cache: SpriteCache::default(),
            loaded_key: None,
            dirty: true,
            viewport: (0, 0),
        }
    }
}

impl MapRenderState {
    /// 맵이 로드됐는가.
    #[must_use]
    pub fn is_loaded(&self) -> bool {
        self.data.is_some()
    }

    /// 화면 크기가 바뀌었거나 옵션·카메라가 바뀌었을 때 다시 그리게 한다.
    pub fn mark_dirty(&mut self) {
        self.dirty = true;
    }

    /// 상태를 비운다(선택이 맵이 아닐 때).
    pub fn clear(&mut self) {
        self.data = None;
        self.camera = None;
        self.preview = None;
        self.stats = MapViewStats::default();
        self.error = None;
        self.note = None;
        self.loaded_key = None;
        self.cache.clear();
        self.dirty = true;
    }
}

/// 스프라이트 해석기(문서 + 캐시).
struct Resolver<'a> {
    document: Option<&'a Document>,
    cache: &'a mut SpriteCache,
    base_image: String,
}

impl Resolver<'_> {
    /// 키 → 디코드된 그림. 실패도 캐시한다(같은 키를 반복해 열지 않는다).
    fn resolve(&mut self, key: &str) -> Option<CachedSprite> {
        if let Some(cached) = self.cache.get(key) {
            return cached;
        }
        let resolved = self.decode_key(key);
        self.cache.insert(key, resolved.clone());
        resolved
    }

    fn decode_key(&self, key: &str) -> Option<CachedSprite> {
        let document = self.document?;
        let (mut image_path, mut inner) = self.find_image_and_inner(document, key)?;
        let mut origin: Option<(i32, i32)> = None;
        let mut z: Option<i32> = None;
        for _ in 0..MAX_LINK_HOPS {
            let image = document.open_image_by_path(&image_path).ok()?;
            let node = image.root.find_path(&inner)?;
            if origin.is_none() {
                origin = vector_of(node.find("origin"));
            }
            if z.is_none() {
                z = int_of(node.find("z"));
            }
            // 자리표식(1×1)은 `_outlink`/`_inlink`로 진짜 그림을 가리킨다. 원본
            // `LoadFrame`도 링크를 먼저 따라가고 `origin`은 원래 노드에서 읽는다.
            if let Some(outlink) = text_of(node.find("_outlink")) {
                (image_path, inner) = self.find_image_and_inner(document, &outlink)?;
                continue;
            }
            if let Some(inlink) = text_of(node.find("_inlink")) {
                inner = inlink;
                continue;
            }
            if let WzValue::Canvas(canvas) = &node.value {
                return decode(&image, canvas, origin.unwrap_or((0, 0)), z.unwrap_or(0));
            }
            // 원본 `InnerLoadAnimationData`: `0` 하위가 프레임 목록이다.
            let child = node.find("0")?;
            if !matches!(child.value, WzValue::None | WzValue::Canvas(_)) {
                return None;
            }
            inner = format!("{inner}/0");
        }
        None
    }

    /// 키 하나를 해석한다(진단·미리보기용 — 캐시를 거치지 않는다).
    fn peek(&mut self, key: &str) -> Option<(u32, u32)> {
        let sprite = self.resolve(key)?;
        Some((sprite.image.width(), sprite.image.height()))
    }

    /// 키를 (이미지 경로, 이미지 안 경로)로 바꾼다. 문서 배치에 따라 앞 조각을 떼어 본다.
    fn find_image_and_inner(&self, document: &Document, key: &str) -> Option<(String, String)> {
        let normalized = key.trim_matches('/').replace('\\', "/");
        let mut candidates = Vec::new();
        candidates.push(normalized.clone());
        let mut rest = normalized.clone();
        while let Some(position) = rest.find('/') {
            rest = rest[position + 1..].to_owned();
            if !rest.is_empty() {
                candidates.push(rest.clone());
            }
        }
        candidates.push(format!("Map/{normalized}"));
        for candidate in candidates {
            let Some((image_path, inner)) = split_at_image(&candidate) else {
                continue;
            };
            let Some(node) = document.node_by_path(&image_path) else {
                continue;
            };
            if matches!(node.value, WzValue::Image(_) | WzValue::MsImage(_)) {
                return Some((image_path, inner));
            }
        }
        // 이미지 경계가 없는 키(지금 맵 이미지 안)는 맵 이미지 기준으로 본다.
        if !self.base_image.is_empty() {
            return Some((self.base_image.clone(), normalized));
        }
        None
    }
}

/// 캔버스 하나를 RGBA8로 디코드한다.
fn decode(
    image: &wcr_wz::WzImage,
    canvas: &wcr_wz::WzCanvas,
    origin: (i32, i32),
    z: i32,
) -> Option<CachedSprite> {
    let decoded = image.decode_canvas(canvas).ok()?;
    let raster = RasterImage::from_rgba8(decoded.width, decoded.height, decoded.rgba8)?;
    Some(CachedSprite {
        image: Arc::new(raster),
        origin,
        z,
    })
}

impl SpriteSource for Resolver<'_> {
    fn frame(&mut self, key: &str, _time_ms: u32) -> Option<SpriteFrame> {
        let resolved = self.resolve(key)?;
        Some(SpriteFrame {
            image: resolved.image,
            origin: resolved.origin,
            z: resolved.z,
        })
    }
}

/// `A/B.img/inner/path` → (`A/B.img`, `inner/path`).
fn split_at_image(path: &str) -> Option<(String, String)> {
    let components: Vec<&str> = path.split('/').filter(|part| !part.is_empty()).collect();
    let position = components
        .iter()
        .position(|component| component.ends_with(".img"))?;
    let image_path = components[..=position].join("/");
    let inner = components[position + 1..].join("/");
    Some((image_path, inner))
}

fn text_of(node: Option<&WzNode>) -> Option<String> {
    match node.map(|node| &node.value) {
        Some(WzValue::String(text)) => Some(text.clone()),
        _ => None,
    }
}

fn int_of(node: Option<&WzNode>) -> Option<i32> {
    match node.map(|node| &node.value) {
        Some(WzValue::Int(value)) => Some(*value),
        Some(WzValue::Short(value)) => Some(i32::from(*value)),
        Some(WzValue::Long(value)) => i32::try_from(*value).ok(),
        _ => None,
    }
}

fn vector_of(node: Option<&WzNode>) -> Option<(i32, i32)> {
    match node.map(|node| &node.value) {
        Some(WzValue::Vector { x, y }) => Some((*x, *y)),
        _ => None,
    }
}

impl crate::state::AppState {
    /// 선택한 노드가 맵이면 데이터를 읽고(바뀌었을 때만) 화면 크기로 다시 그린다.
    ///
    /// UI는 이 함수를 매 프레임 부르고 `maprender.preview`를 그리기만 한다(상태는 UI 밖).
    pub fn refresh_maprender(&mut self, ctx: &egui::Context, viewport: (f32, f32)) {
        let width = viewport.0.max(1.0).round() as u32;
        let height = viewport.1.max(1.0).round() as u32;
        let Some(document) = self.document.as_ref() else {
            self.maprender.clear();
            return;
        };
        let Some(selected) = self.selected.clone() else {
            self.maprender.clear();
            return;
        };
        let Some((image_path, _)) = document.image_ancestor(&selected) else {
            self.maprender.clear();
            return;
        };
        let image_name = document
            .node(&image_path)
            .map(|node| node.name.clone())
            .unwrap_or_default();
        if wcr_core::map::parse_map_id(&image_name).is_none() {
            self.maprender.clear();
            return;
        }

        let key = (document.revision(), image_path.key());
        if self.maprender.loaded_key.as_ref() != Some(&key) {
            self.load_map(&image_path, &image_name, &key);
        }
        let Some(data) = self.maprender.data.as_ref() else {
            return;
        };
        // 카메라가 없으면 지도 전체가 보이게 맞춘다.
        if self.maprender.camera.is_none() {
            let world = data.bounds();
            self.maprender.camera = Some(MapCamera::fit_all(world, width, height));
            self.maprender.dirty = true;
        }
        if self.maprender.viewport != (width, height) {
            if let Some(camera) = self.maprender.camera.as_mut() {
                camera.set_viewport(width, height);
            }
            self.maprender.viewport = (width, height);
            self.maprender.dirty = true;
        }
        if !self.maprender.dirty
            && self
                .maprender
                .preview
                .as_ref()
                .is_some_and(|preview| preview.width == width && preview.height == height)
        {
            return;
        }
        self.render_map_view(ctx, width, height);
    }

    /// 맵 이미지 하나를 읽는다(정보가 없으면 오류 문구만 남긴다).
    fn load_map(
        &mut self,
        image_path: &crate::path::NodePath,
        image_name: &str,
        key: &(u64, String),
    ) {
        self.maprender.clear();
        self.maprender.loaded_key = Some(key.clone());
        let Some(document) = self.document.as_ref() else {
            return;
        };
        let path_text = image_path.name_path();
        let image = match document.open_image_by_path(&path_text) {
            Ok(image) => image,
            Err(error) => {
                self.maprender.error = Some(error);
                return;
            }
        };
        let mut data = MapData::from_image(&image);
        let mut note = format!("{image_name} · 노드 {}개", image.node_count());

        // `info/link`가 있으면 그 맵을 대신 읽는다(원본 `MapData.Load`).
        if let Some(link) = data.link {
            let linked = MapData::linked_image_path(link);
            let candidates = [linked.clone(), linked.trim_start_matches("Map/").to_owned()];
            let mut loaded = false;
            for candidate in candidates {
                if document.node_by_path(&candidate).is_none() {
                    continue;
                }
                match document.open_image_by_path(&candidate) {
                    Ok(linked_image) => {
                        let linked_data = MapData::from_image(&linked_image);
                        note = format!(
                            "{image_name} → 링크 {link} ({candidate}) · 노드 {}개",
                            linked_image.node_count()
                        );
                        data = linked_data;
                        loaded = true;
                        break;
                    }
                    Err(error) => {
                        self.maprender.error =
                            Some(format!("링크 맵({link})을 열지 못했다: {error}"));
                    }
                }
            }
            if !loaded {
                note.push_str(&format!(" · 링크 {link}를 찾지 못해 원본을 그린다"));
            }
        }

        // 미니맵 canvas가 다른 패키지의 `_Canvas`에 있는지 한 번 확인한다(Slice 2에서 그린다).
        if let Some(canvas_ref) = data.mini_map.as_ref().and_then(|mini| mini.canvas.clone()) {
            let sprite = match &canvas_ref {
                SpriteRef::Outlink(path) => path.clone(),
                SpriteRef::Inlink(inner) => format!("{path_text}/{inner}"),
            };
            let mut cache = SpriteCache::default();
            let mut resolver = Resolver {
                document: Some(document),
                cache: &mut cache,
                base_image: path_text.clone(),
            };
            match resolver.peek(&sprite) {
                Some((width, height)) => note.push_str(&format!(" · 미니맵 {width}×{height}")),
                None => note.push_str(" · 미니맵 canvas 해석 실패"),
            }
        }

        self.maprender.cache.clear();
        self.maprender.error = None;
        self.maprender.note = Some(note);
        self.maprender.data = Some(data);
        self.maprender.camera = None;
        self.maprender.dirty = true;
    }

    /// 지금 카메라·옵션으로 합성해 텍스처를 만든다.
    fn render_map_view(&mut self, ctx: &egui::Context, width: u32, height: u32) {
        let Some(data) = self.maprender.data.take() else {
            return;
        };
        let Some(camera) = self.maprender.camera.clone() else {
            self.maprender.data = Some(data);
            return;
        };
        let options = self.maprender.options.clone();

        let mut resolver = Resolver {
            document: self.document.as_ref(),
            cache: &mut self.maprender.cache,
            base_image: self
                .maprender
                .loaded_key
                .as_ref()
                .map(|(_, path)| path.clone())
                .unwrap_or_default(),
        };
        let (frame, stats) = render_map(&data, &camera, &mut resolver, &options);
        let image = Arc::new(frame);
        let pixels = image.pixels().to_vec();
        let texture = ctx.load_texture(
            format!("{TEXTURE_PREFIX}{width}x{height}"),
            egui::ColorImage::from_rgba_unmultiplied([width as usize, height as usize], &pixels),
            egui::TextureOptions::NEAREST,
        );

        self.maprender.data = Some(data);
        self.maprender.stats = stats;
        self.maprender.preview = Some(MapPreview {
            key: format!("{width}x{height}"),
            handle: texture,
            width,
            height,
            image,
        });
        self.maprender.dirty = false;
    }

    /// 합성 결과를 `export_dir/<맵이름>.png`로 저장한다(EXP-02 인코더).
    ///
    /// # Errors
    ///
    /// 미리보기가 없거나, PNG 인코드·파일 쓰기가 실패하면 메시지.
    pub fn export_map_png(&mut self) -> Result<PathBuf, String> {
        let preview = self
            .maprender
            .preview
            .as_ref()
            .ok_or_else(|| "맵 미리보기가 없다".to_owned())?;
        let bytes = wcr_core::encode_rgba8(preview.width, preview.height, preview.image.pixels())
            .map_err(|error| format!("PNG를 만들지 못했다: {error}"))?;
        let name = self.map_png_name();
        std::fs::create_dir_all(&self.export_dir)
            .map_err(|error| format!("저장 폴더를 만들지 못했다: {error}"))?;
        let target = crate::state::unique_export_path(&self.export_dir, &name);
        std::fs::write(&target, &bytes)
            .map_err(|error| format!("PNG를 저장하지 못했다: {error}"))?;
        self.maprender.last_png = Some(target.clone());
        self.last_export = Some(target.clone());
        self.status = format!(
            "맵 PNG를 저장했다: {} ({}×{}, {}바이트)",
            target.display(),
            preview.width,
            preview.height,
            bytes.len()
        );
        Ok(target)
    }

    fn map_png_name(&self) -> String {
        let stem = self
            .maprender
            .data
            .as_ref()
            .and_then(|data| data.id.map(|id| format!("{id:09}")))
            .unwrap_or_else(|| "map".to_owned());
        format!("map-{stem}.png")
    }

    /// 카메라를 지도 전체에 맞춘다.
    pub fn map_fit_camera(&mut self) {
        let Some(data) = self.maprender.data.as_ref() else {
            return;
        };
        let world = data.bounds();
        let viewport = self.maprender.viewport;
        if let Some(camera) = self.maprender.camera.as_mut() {
            *camera = MapCamera::fit_all(world, viewport.0.max(1), viewport.1.max(1));
            self.maprender.dirty = true;
        }
    }

    /// 배율을 바꾼다(화면 중심 기준).
    pub fn map_zoom(&mut self, factor: f32) {
        let viewport = self.maprender.viewport;
        let center = (viewport.0 as f32 / 2.0, viewport.1 as f32 / 2.0);
        if let Some(camera) = self.maprender.camera.as_mut() {
            camera.zoom_at(center, factor);
            self.maprender.dirty = true;
        }
    }
}
