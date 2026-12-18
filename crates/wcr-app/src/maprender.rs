//! MapRender 탭 상태 — 맵 데이터 파싱·스프라이트 해석·합성·내보내기 (MAP-01~04, MAP-09 Slice 2).
//!
//! 선택한 노드가 맵 이미지(`100000000.img`처럼 9자리)이거나 그 안이면 `wcr-core::map`으로
//! [`MapData`]를 읽고, `wcr-render::map`으로 화면 크기만큼 RGBA8을 합성해 텍스처로 올린다.
//!
//! # 스프라이트 키 해석 (원본 `ResourceLoader` + `Wz_NodeExtension2.GetLinkedSourceNode`)
//!
//! 맵 데이터는 그림을 **키로만** 들고 있다(`Map/Back/grassySoil.img/back/3`,
//! `Map/Tile/woodMarble.img/bsc/1`, `Map/Obj/acc1.img/...`, `Mob/0100100.img/stand/0`). 이 키를
//! 문서 트리에서 찾을 때는 문서를 어디서 열었는지에 따라 앞부분이 다르다:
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
//! `origin`/`z`/`delay`/`a0`/`a1`/`blend`는 **원래 노드**(자리표식·프레임 노드)의 값을 쓴다 —
//! 원본 `LoadFrame`이 그렇게 읽는다.
//!
//! # Slice 2에서 더한 것
//!
//! * **애니메이션**: 키 하나를 [`SpriteSequence`]로 풀어 캐시하고,
//!   `SpriteSource::frame(key, time_ms)`가 그 시각의 프레임(알파 보간 포함)을 준다. `ani`/`spine`
//!   이외의 프레임 목록(`0`,`1`,…)과 프레임별 `delay`를 읽는다.
//! * **생명체·반응기**: `Mob|Npc/<id>.img/stand/0`(없으면 `move` → `fly`), `Reactor/<id>.img/0/0`.
//! * **미니맵**: `miniMap/canvas`(`_outlink` 포함)를 해석해 카메라 사각형과 함께 한 장으로 합성한다.
//! * **포탈 안내**: `Graph.img`(건너가는 맵)와 `AreaCode.img`(지역 이름), 문서 안의
//!   `String/Map.img`(맵 이름)로 목적지 안내 문구를 만든다.
//!
//! # 캐시
//!
//! 맵 한 장은 그림 수천 개를 쓴다. `Document`의 이미지 LRU(64개)를 돌려 쓰면 매 프레임 다시
//! 풀게 되므로 여기서 따로 `키 → 프레임 묶음` 캐시를 들고, 상한을 넘으면 통째로 버린다.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use egui::TextureHandle;
use wcr_core::anim::spine::{Atlas, BlendMode, SkeletonData, SpineAsset, binary, binary_v2};
use wcr_core::map::{
    DisplayCondition, LifeSimulation, MapData, NpcDisplayInfo, ObjMotion, ParticleDesc,
    ParticleSystem, PatchVisibility, Portal, PortalGraph, SpriteRef, area_codes, area_name,
    graph_portals,
};
use wcr_render::map::{
    DEFAULT_FRAME_DELAY, MapCamera, MapViewOptions, MapViewStats, MinimapOptions, PreviewPlacement,
    SpriteFrame, SpriteSequence, SpriteSource, render_map, render_minimap,
};
use wcr_render::painter::RasterImage;
use wcr_wz::{WzImage, WzNode, WzValue};

use crate::document::Document;

/// 텍스처 이름 접두(진단용).
const TEXTURE_PREFIX: &str = "wcr-map:";
/// 미니맵 텍스처 이름 접두.
const MINIMAP_TEXTURE_PREFIX: &str = "wcr-minimap:";
/// 스프라이트 캐시 상한(키 수). 넘으면 통째로 버린다.
const MAX_SPRITES: usize = 4096;
/// `_outlink`/`_inlink`/`0` 하위를 따라가는 최대 횟수(순환·깊이 방어).
const MAX_LINK_HOPS: usize = 6;
/// 애니메이션 시각이 넘어가면 0으로 돌아가는 길이(1시간).
const ANIMATION_WRAP_MS: u32 = 3_600_000;
/// 미니맵 오버레이의 최대 크기(px). 원본 캔버스가 이보다 크면 줄여 그린다.
const MINIMAP_MAX_WIDTH: u32 = 320;
/// 미니맵 오버레이의 최대 높이(px).
const MINIMAP_MAX_HEIGHT: u32 = 200;
/// 전체 맵 캡처의 픽셀 상한(원본 `maxTextureWidth/Height` 4096씩 나누어 붙이는 것과 같은 목적).
const CAPTURE_MAX_PIXELS: u64 = 16 * 1024 * 1024;
/// 전체 맵 캡처 블록 한 변(원본은 4096 텍스처를 나눠 담는다 — CPU에서는 2048이 빠르다).
const CAPTURE_BLOCK: u32 = 2048;
/// 시뮬레이션 한 스텝(ms, 원본 `MaxFrameRate` 33ms).
const SIM_STEP_MS: f32 = 33.0;
/// 포탈 핀에 커서가 닿았다고 보는 거리(**화면 px**).
///
/// 포탈 핀은 화면 좌표에 반지름 4로 그려지므로 히트 반경도 화면 픽셀이어야 한다. 월드 단위로
/// 재면 `fit_all`(약 0.1배)에서 화면 2~3px밖에 되지 않아 집을 수 없다.
pub const PORTAL_HOVER_RADIUS_PX: f32 = 10.0;
/// 포탈 핀이 그려지는 높이(화면 px) — `wcr_render::map`이 `y - 16`에 원을 그린다.
pub const PORTAL_PIN_OFFSET_Y: f32 = 16.0;
/// 목적지 맵이 없다는 센티널(`999999999` — `sp`와 스크립트 전용 포탈).
///
/// "마을 귀환"이 아니다. 원본 `PortalItem`도 이 값을 목적지 없음으로 본다.
const NO_DESTINATION_MAP: i32 = 999_999_999;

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

/// 미니맵 오버레이(화면 텍스처 + PNG용 원본 픽셀).
pub struct MapMinimap {
    /// 화면에 그릴 텍스처.
    pub handle: TextureHandle,
    /// 폭.
    pub width: u32,
    /// 높이.
    pub height: u32,
    /// 합성 결과(카메라 사각형 포함).
    pub image: Arc<RasterImage>,
}

impl std::fmt::Debug for MapMinimap {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("MapMinimap")
            .field("width", &self.width)
            .field("height", &self.height)
            .finish_non_exhaustive()
    }
}

/// 미니맵 합성 입력 — 이 값이 같으면 다시 합성하지 않는다.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct MinimapKey {
    /// 맵 ID(맵이 바뀌면 당연히 다시).
    map: Option<i32>,
    /// 미리보기 화면 크기.
    viewport: (u32, u32),
    /// 보이는 월드 사각형(카메라).
    camera: wcr_core::map::MapRect,
    /// 해석한 캔버스 크기(없으면 미니맵 지역 크기를 쓴다).
    canvas: Option<(u32, u32)>,
    /// 결과 크기.
    size: (u32, u32),
}

/// 같은 맵을 다시 읽지 않도록 하는 키.
///
/// `Document::revision()`은 **무관한 이미지를 펼치거나 LRU가 축출될 때도 오른다**. 그 값을 키에
/// 넣으면 트리에서 다른 `.img`를 펼치기만 해도 맵을 다시 읽어 `SpriteCache`(4096개)가 비고
/// 카메라가 초기화되며 재생이 멈췄다. 그래서 문서 경로(정체성)와 선택한 이미지 노드 키만 쓴다.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LoadedKey {
    /// 문서(파일) 경로 — 다른 파일을 열면 바뀐다.
    document: PathBuf,
    /// 선택한 맵 이미지의 노드 키(`이름#색인`).
    image: String,
}

impl LoadedKey {
    /// 문서와 이미지 노드 키로 만든다.
    fn new(document: &std::path::Path, image: &str) -> Self {
        Self {
            document: document.to_path_buf(),
            image: image.to_owned(),
        }
    }
}

/// 디코드된 스프라이트(캐시 항목) — 프레임 묶음.
#[derive(Debug, Clone)]
pub(crate) struct CachedSprite {
    sequence: Arc<SpriteSequence>,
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

/// 맵 위에 놓은 미리보기(스킬 이펙트·아바타 등, MAP-13).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlacedPreview {
    /// 스프라이트 키(`Skill/...`, `Mob/...`).
    pub key: String,
    /// 월드 x.
    pub x: i32,
    /// 월드 y.
    pub y: i32,
    /// 좌우 뒤집기.
    pub flip: bool,
}

/// 파티클 시스템 하나(맵 배치 단위).
#[derive(Debug)]
pub struct ParticleRuntime {
    /// 배치 이름(진단).
    pub name: String,
    /// 설명이 들어 있던 이미지(`_inlink` 기준).
    pub base: String,
    /// 시뮬레이션.
    pub system: ParticleSystem,
    /// 시드(초기화에 다시 쓴다).
    pub seed: u64,
    /// 배치(월드 x, y, 시작 숨김).
    pub placements: Vec<(f32, f32, bool)>,
    /// 부모 파티클 조건(퀘스트는 모든 배치에 함께 적용 — 이슈 #38 S2a).
    pub parent_condition: DisplayCondition,
    /// 배치 조건(태그·배치 퀘스트).
    pub placement_condition: DisplayCondition,
}

/// 스파인 배경 하나(MAP-12).
#[derive(Debug)]
pub struct SpineRuntime {
    /// 화면에 보여 줄 이름(배경 세트/번호).
    pub label: String,
    /// 스켈레톤 노드 키(`Map/Back/<세트>.img/spineN/<no>`).
    pub key: String,
    /// 스켈레톤·애틀러스.
    pub asset: SpineAsset,
    /// 배치 좌표.
    pub x: i32,
    /// 배치 좌표.
    pub y: i32,
    /// 좌우 뒤집기.
    pub flip: bool,
    /// 고른 애니메이션.
    pub animation: Option<String>,
    /// 배경·오브젝트의 조건부 표시(이슈 #38 S2a).
    pub condition: DisplayCondition,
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
    /// 애니메이션 재생 중인가.
    pub playing: bool,
    /// 미니맵 오버레이(해석·합성된 것).
    pub minimap: Option<MapMinimap>,
    /// 미니맵을 만든 입력(같으면 다시 합성하지 않는다).
    minimap_key: Option<MinimapKey>,
    /// 포탈 안내 문구(포탈 순서, 빈 문자열은 안내 없음).
    pub portal_hints: Vec<String>,
    /// 이 맵의 조건 태그(옵션 창 토글 목록, 이슈 #38 S2a).
    pub map_tags: Vec<String>,
    /// 커서가 가리키는 포탈 index.
    pub hovered_portal: Option<usize>,
    /// 캔버스에서 눌러 고정한 포탈(버튼으로 이동할 때 쓴다 — 호버를 벗어나도 유지된다).
    pub selected_portal: Option<usize>,
    /// 미니맵 캔버스(해석 캐시, 없으면 배경만).
    minimap_canvas: Option<Arc<RasterImage>>,
    /// 지역 이름(`AreaCode.img`, 툴팁 보조).
    areas: Vec<(i32, String)>,
    /// 목적지 맵 이름(`String/Map.img`, 문서 안에 있을 때만).
    map_names: HashMap<i32, String>,
    /// 스프라이트 캐시.
    cache: SpriteCache,
    /// 같은 맵을 다시 읽지 않도록 하는 키(문서 경로 + 이미지 노드 키).
    loaded_key: Option<LoadedKey>,
    /// 지금 그리는 맵 이미지의 `/` 경로(링크 맵이면 링크 대상). `SpriteRef::Inlink` 기준이다.
    pub base_image: String,
    /// 다시 그려야 하는가.
    dirty: bool,
    /// 지금 미리보기의 화면 크기.
    viewport: (u32, u32),
    /// 몹·NPC AI 시뮬레이션(맵을 읽을 때 만든다).
    pub simulation: Option<LifeSimulation>,
    /// 시뮬레이션 재생 중인가.
    pub sim_playing: bool,
    /// 몹 AI를 그릴지(끄면 맵 데이터 위치의 `stand` 그림).
    pub sim_enabled: bool,
    /// 진행한 스텝 수(진단·골든).
    pub sim_steps: u32,
    /// 고정 스텝 사이에 남은 시간(ms).
    pub sim_accumulator_ms: f32,
    /// 미리보기로 놓을 스프라이트 키(사용자가 입력).
    pub preview_key: String,
    /// 놓은 미리보기.
    pub placed_previews: Vec<PlacedPreview>,
    /// 끌고 있는 미리보기 인덱스.
    pub preview_drag: Option<usize>,
    /// 클릭으로 미리보기를 놓는 모드인가.
    pub preview_armed: bool,
    /// 마지막 전체 맵 캡처 경로.
    pub last_full_png: Option<PathBuf>,
    /// 파티클 시스템들(MAP-06).
    pub particle_systems: Vec<ParticleRuntime>,
    /// 스파인 배경·오브젝트(MAP-12).
    pub spine_items: Vec<SpineRuntime>,
    /// `Graph.img` 포탈 연결(포탈 번호→목적지, MAP-08).
    pub graph: Vec<PortalGraph>,
    /// 고른 스파인(선택기).
    pub selected_spine: usize,
    /// 라이트맵(MAP-05)을 켤지.
    pub lightmap_enabled: bool,
    /// 물 오버레이(MAP-05)를 켤지.
    pub water_enabled: bool,
    /// 채팅 로그(MAP-10).
    pub chat: Vec<String>,
    /// 채팅 입력.
    pub chat_input: String,
    /// 채팅 상자를 볼지.
    pub show_chat: bool,
    /// 단축키 안내를 볼지.
    pub show_hotkeys: bool,
    /// 옵션 창을 볼지.
    pub show_options: bool,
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
            playing: false,
            minimap: None,
            minimap_key: None,
            portal_hints: Vec::new(),
            hovered_portal: None,
            selected_portal: None,
            minimap_canvas: None,
            areas: Vec::new(),
            map_names: HashMap::new(),
            cache: SpriteCache::default(),
            loaded_key: None,
            base_image: String::new(),
            dirty: true,
            viewport: (0, 0),
            simulation: None,
            sim_playing: false,
            sim_enabled: true,
            sim_steps: 0,
            sim_accumulator_ms: 0.0,
            preview_key: String::new(),
            placed_previews: Vec::new(),
            preview_drag: None,
            preview_armed: false,
            last_full_png: None,
            particle_systems: Vec::new(),
            spine_items: Vec::new(),
            graph: Vec::new(),
            map_tags: Vec::new(),
            selected_spine: 0,
            lightmap_enabled: false,
            water_enabled: false,
            chat: Vec::new(),
            chat_input: String::new(),
            show_chat: true,
            show_hotkeys: false,
            show_options: false,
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
        self.base_image.clear();
        self.playing = false;
        self.minimap = None;
        self.minimap_key = None;
        self.minimap_canvas = None;
        self.portal_hints.clear();
        self.hovered_portal = None;
        self.selected_portal = None;
        self.areas.clear();
        self.map_names.clear();
        self.cache.clear();
        self.simulation = None;
        self.sim_playing = false;
        self.sim_steps = 0;
        self.sim_accumulator_ms = 0.0;
        self.placed_previews.clear();
        self.preview_drag = None;
        self.preview_armed = false;
        self.particle_systems.clear();
        self.spine_items.clear();
        self.graph.clear();
        self.map_tags.clear();
        self.selected_spine = 0;
        self.dirty = true;
    }

    /// 애니메이션 시각을 진행한다(재생 중일 때만).
    ///
    /// `delta_ms`는 화면 프레임 간격(ms)이다. 너무 큰 값(창을 다시 활성화한 경우 등)은 한 번에
    /// 100ms까지만 반영해 애니메이션이 건너뛰지 않게 한다.
    pub fn advance_animation(&mut self, delta_ms: f32) {
        if !self.playing {
            return;
        }
        if !(delta_ms.is_finite() && delta_ms > 0.0) {
            return;
        }
        let delta = (delta_ms.min(100.0)).round() as u32;
        if delta == 0 {
            return;
        }
        self.options.time_ms = (self.options.time_ms.saturating_add(delta)) % ANIMATION_WRAP_MS;
        let dt = delta as f32 / 1000.0;
        for particle in &mut self.particle_systems {
            particle.system.step(dt);
        }
        self.dirty = true;
    }

    /// 애니메이션 시각을 0으로 되돌린다(파티클도 처음부터).
    pub fn reset_animation(&mut self) {
        self.options.time_ms = 0;
        for particle in &mut self.particle_systems {
            let desc = particle.system.desc().clone();
            particle.system = spawn_particle_system(desc, particle.seed, &particle.placements);
        }
        self.dirty = true;
    }

    /// 맵의 파티클·스파인 자원을 읽는다(그림 해석 전, 노드만).
    fn load_effects(&mut self, document: &Document, data: &MapData) {
        let base_image = self.base_image.clone();
        self.particle_systems.clear();
        let mut seed = 0x5eed_u64;
        for (particle_index, particle) in data.particles.iter().enumerate() {
            for (placement_index, placement) in particle.placements.iter().enumerate() {
                let path = placement
                    .path
                    .as_deref()
                    .or(particle.path.as_deref())
                    .map(|path| path.replace('\\', "/"));
                let key = path
                    .as_ref()
                    .map(|path| format!("{path}/{}", particle.name))
                    .unwrap_or_else(|| format!("Effect/particle.img/{}", particle.name));
                let primary = with_resolved_node(document, &base_image, &key, |_image, node| {
                    ParticleDesc::from_node(node).ok()
                })
                .flatten();
                // 본문이 없으면 `Effect/particle.img`로 물러난다. 이때 실제로 연 키를
                // `base`에 남겨야 그림(`SpriteRef::Inlink`)이 같은 이미지 안에서 풀린다.
                let fallback = format!("Effect/particle.img/{}", particle.name);
                let resolved = match primary {
                    Some(desc) => Some((key, desc)),
                    None => with_resolved_node(document, &base_image, &fallback, |_image, node| {
                        ParticleDesc::from_node(node).ok()
                    })
                    .flatten()
                    .map(|desc| (fallback, desc)),
                };
                let Some((base, desc)) = resolved else {
                    continue;
                };
                seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
                let placements = vec![(
                    placement.x as f32,
                    placement.y as f32,
                    placement.start_hidden,
                )];
                self.particle_systems.push(ParticleRuntime {
                    name: format!("{}/{placement_index}", particle.name),
                    base,
                    system: spawn_particle_system(desc, seed, &placements),
                    seed,
                    placements,
                    parent_condition: particle.condition.clone(),
                    placement_condition: placement.condition.clone(),
                });
            }
            let _ = particle_index;
        }
        self.spine_items.clear();
        for back in &data.backs {
            if back.ani != 2 {
                continue;
            }
            let Some(key) = back.sprite_key() else {
                continue;
            };
            let loaded = with_resolved_node(document, &base_image, &key, |image, node| {
                let spine_name = match node.find("spine").map(|node| &node.value) {
                    Some(WzValue::String(name)) => name.clone(),
                    _ => return None,
                };
                let atlas_text = match node
                    .find(&format!("{spine_name}.atlas"))
                    .map(|node| &node.value)
                {
                    Some(WzValue::String(text)) => text.clone(),
                    _ => return None,
                };
                if let Some(WzValue::String(text)) = node
                    .find(&format!("{spine_name}.json"))
                    .map(|node| &node.value)
                {
                    return SkeletonData::from_json(text)
                        .ok()
                        .map(|data| (atlas_text, data));
                }
                let raw = match node
                    .find(&format!("{spine_name}.skel"))
                    .map(|node| &node.value)
                {
                    Some(WzValue::RawData(raw)) => *raw,
                    _ => return None,
                };
                let bytes = image.raw_data_bytes(&raw).ok()?;
                read_skeleton_binary(&bytes).map(|data| (atlas_text, data))
            })
            .flatten();
            let Some((atlas_text, data)) = loaded else {
                continue;
            };
            let Ok(atlas) = Atlas::parse(&atlas_text) else {
                continue;
            };
            let animation = back
                .spine_ani
                .clone()
                .filter(|name| data.animations.contains_key(name))
                .or_else(|| data.animation_names().first().cloned());
            self.spine_items.push(SpineRuntime {
                label: format!(
                    "{}/{}",
                    back.set.as_deref().unwrap_or("-"),
                    back.no.as_deref().unwrap_or("-")
                ),
                key,
                asset: SpineAsset::new(data, atlas),
                x: back.x,
                y: back.y,
                flip: back.flip,
                animation,
                condition: back.condition.clone(),
            });
        }
        // 오브젝트 스파인(원본 `PreloadResource(ObjItem)` + `InnerLoadAnimationData`).
        for layer in &data.layers {
            for object in &layer.objects {
                if object.hide || object.light {
                    continue;
                }
                let Some(key) = object.sprite_key() else {
                    continue;
                };
                let loaded = with_resolved_node(document, &base_image, &key, |image, node| {
                    let spine_name = match node.find("spine").map(|node| &node.value) {
                        Some(WzValue::String(name)) => name.clone(),
                        _ => return None,
                    };
                    let atlas_text = match node
                        .find(&format!("{spine_name}.atlas"))
                        .map(|node| &node.value)
                    {
                        Some(WzValue::String(text)) => text.clone(),
                        _ => return None,
                    };
                    if let Some(WzValue::String(text)) = node
                        .find(&format!("{spine_name}.json"))
                        .map(|node| &node.value)
                    {
                        return SkeletonData::from_json(text)
                            .ok()
                            .map(|data| (atlas_text, data));
                    }
                    let raw = match node
                        .find(&format!("{spine_name}.skel"))
                        .map(|node| &node.value)
                    {
                        Some(WzValue::RawData(raw)) => *raw,
                        _ => return None,
                    };
                    let bytes = image.raw_data_bytes(&raw).ok()?;
                    read_skeleton_binary(&bytes).map(|data| (atlas_text, data))
                })
                .flatten();
                let Some((atlas_text, data)) = loaded else {
                    continue;
                };
                let Ok(atlas) = Atlas::parse(&atlas_text) else {
                    continue;
                };
                let animation = object
                    .spine_ani
                    .clone()
                    .filter(|name| data.animations.contains_key(name))
                    .or_else(|| data.animation_names().first().cloned());
                self.spine_items.push(SpineRuntime {
                    label: format!("오브젝트 {}/{}", object.set.as_deref().unwrap_or("-"), key),
                    key,
                    asset: SpineAsset::new(data, atlas),
                    x: object.x,
                    y: object.y,
                    flip: object.flip,
                    animation,
                    condition: object.condition.clone(),
                });
            }
        }
        if self.selected_spine >= self.spine_items.len() {
            self.selected_spine = 0;
        }
        self.chat.push(format!(
            "파티클 {}개 시스템 · 스파인 배경 {}개",
            self.particle_systems.len(),
            self.spine_items.len()
        ));
        // 채팅은 최근 200줄만 남긴다(명령 경로와 같은 상한).
        if self.chat.len() > 200 {
            let overflow = self.chat.len() - 200;
            self.chat.drain(0..overflow);
        }
    }

    /// 파티클 그림 목록(렌더 입력).
    #[must_use]
    pub fn particle_draws(&self) -> Vec<wcr_render::map::ParticleDraw> {
        let mut out = Vec::new();
        for particle in &self.particle_systems {
            let start_hidden = particle.placements.iter().any(|(_, _, hidden)| *hidden);
            if self
                .options
                .visibility
                .hides_start_hidden(start_hidden, &particle.placement_condition)
                || !self
                    .options
                    .visibility
                    .allows_particle(&particle.parent_condition, &particle.placement_condition)
            {
                continue;
            }
            for instance in particle.system.particles() {
                let key = sprite_key(&particle.base, &instance.texture);
                out.push(wcr_render::map::ParticleDraw {
                    key,
                    x: instance.x,
                    y: instance.y,
                    size: instance.size,
                    scale: instance.scale,
                    rotation: instance.rotation,
                    color: instance.color,
                    additive: instance.additive,
                });
            }
        }
        out
    }

    /// 스파인 사각형 목록(렌더 입력).
    #[must_use]
    pub fn spine_draws(&self) -> Vec<wcr_render::map::SpineDraw> {
        let mut out = Vec::new();
        let time = self.options.time_ms as f32 / 1000.0;
        for item in &self.spine_items {
            if !self.options.visibility.allows(&item.condition) {
                continue;
            }
            let pose = item
                .asset
                .pose(item.animation.as_deref(), time, Some("default"));
            for quad in pose.quads {
                // `f = 1` 배치는 좌우 뒤집기다 — 배치 x를 축으로 `x' = 2x - x`로 반전한다.
                let center = item.x as f32;
                let mut corners = quad
                    .corners
                    .map(|corner| [corner[0] + center, corner[1] + item.y as f32]);
                if item.flip {
                    // 기하만 배치 x 기준으로 반전한다 — 같은 UV를 그대로 두므로 그림도 거울이 된다.
                    for corner in &mut corners {
                        corner[0] = 2.0 * center - corner[0];
                    }
                }
                out.push(wcr_render::map::SpineDraw {
                    key: format!("{}/{}", item.key, quad.page),
                    corners,
                    uvs: quad.uvs,
                    color: quad.color,
                    additive: matches!(quad.blend, BlendMode::Additive),
                });
            }
        }
        out
    }

    /// 스파인 선택기의 애니메이션 이름 목록.
    #[must_use]
    pub fn spine_animation_names(&self) -> Vec<String> {
        self.spine_items
            .get(self.selected_spine)
            .map(|item| item.asset.animation_names())
            .unwrap_or_default()
    }

    /// 화면 좌표 근처의 포탈과 안내 문구(가장 가까운 하나).
    ///
    /// 히트 반경은 화면 픽셀이다 — 포탈 핀은 화면 좌표 `(x, y - 16)`에 그려지므로, 배율이
    /// 작아지는 `fit_all`에서도 같은 크기로 집힌다.
    #[must_use]
    pub fn portal_tooltip_at_screen(&self, screen: (f32, f32)) -> Option<(usize, String)> {
        let data = self.data.as_ref()?;
        let camera = self.camera.as_ref()?;
        let mut best: Option<(f32, usize)> = None;
        for (position, portal) in data.portals.iter().enumerate() {
            let (x, y) = camera.world_to_screen(portal.x as f32, portal.y as f32);
            let dx = x - screen.0;
            let dy = (y - PORTAL_PIN_OFFSET_Y) - screen.1;
            let distance = (dx * dx + dy * dy).sqrt();
            if distance > PORTAL_HOVER_RADIUS_PX {
                continue;
            }
            if best.is_none_or(|(nearest, _)| distance < nearest) {
                best = Some((distance, position));
            }
        }
        let (_, index) = best?;
        let hint = self.portal_hints.get(index).cloned().unwrap_or_default();
        Some((index, hint))
    }

    /// 이 맵의 이름(`String/Map.img`, 문서 안에 있을 때만).
    #[must_use]
    pub fn map_name(&self) -> Option<&str> {
        let id = self.data.as_ref()?.id?;
        self.map_names.get(&id).map(String::as_str)
    }

    /// 이 맵의 지역 이름(`AreaCode.img`).
    #[must_use]
    pub fn area_label(&self) -> Option<&str> {
        let id = self.data.as_ref()?.id?;
        area_name(&self.areas, id)
    }

    /// 미니맵 캔버스를 해석했는가(진단).
    #[must_use]
    pub fn minimap_canvas_loaded(&self) -> bool {
        self.minimap_canvas.is_some()
    }

    /// 포탈 하나의 안내 문구(테스트·진단).
    #[must_use]
    pub fn portal_hint(&self, index: usize) -> Option<&str> {
        self.portal_hints.get(index).map(String::as_str)
    }

    /// 포탈의 이동 목적지 — `tm`이 없으면 `Graph.img`의 `targetMap`을 쓴다.
    ///
    /// `sp` 포탈처럼 `tm = 999999999`(이동 없음)를 쓰는 경우는 목적지가 아니다 — 걸러 내야
    /// `Graph.img` 폴고가 쓰이고 `(999999999)` 이동 버튼이 생기지 않는다.
    #[must_use]
    pub fn portal_destination(&self, index: usize) -> Option<i32> {
        let portal = self.data.as_ref()?.portals.get(index)?;
        let valid = |id: i32| id > 0 && id != NO_DESTINATION_MAP;
        portal.to_map.filter(|id| valid(*id)).or_else(|| {
            self.graph
                .iter()
                .find(|entry| entry.portal_num == portal.index as i32)
                .map(|entry| entry.target_map)
                .filter(|id| valid(*id))
        })
    }

    /// 맵 데이터로 시뮬레이션을 (다시) 만든다. 스텝 수는 0으로 돌아간다.
    pub fn rebuild_simulation(&mut self) {
        self.simulation = self.data.as_ref().map(LifeSimulation::from_map);
        self.sim_steps = 0;
        self.dirty = true;
    }

    /// 시뮬레이션을 한 스텝 진행한다. 시뮬레이션이 없으면 만든다.
    pub fn step_simulation(&mut self, dt_ms: f32) {
        if self.simulation.is_none() {
            self.rebuild_simulation();
        }
        if let Some(simulation) = self.simulation.as_mut() {
            simulation.step(dt_ms);
            self.sim_steps = self.sim_steps.saturating_add(1);
            self.dirty = true;
        }
    }

    /// 지금 몹·NPC 자세(렌더 입력). AI를 끄면 빈 표다.
    #[must_use]
    pub fn life_poses(&self) -> std::collections::BTreeMap<u32, wcr_core::map::LifePose> {
        if !self.sim_enabled {
            return std::collections::BTreeMap::new();
        }
        self.simulation
            .as_ref()
            .map(LifeSimulation::poses)
            .unwrap_or_default()
    }

    /// 시뮬레이션 컨트롤러 수와 지금 걷는 수.
    #[must_use]
    pub fn simulation_summary(&self) -> (usize, usize) {
        match self.simulation.as_ref() {
            Some(simulation) => (simulation.controllers().len(), simulation.moving_count()),
            None => (0, 0),
        }
    }

    /// 미리보기 그림들을 렌더 입력으로 바꾼다.
    #[must_use]
    pub fn preview_placements(&self) -> Vec<PreviewPlacement> {
        self.placed_previews
            .iter()
            .map(|preview| PreviewPlacement {
                x: preview.x,
                y: preview.y,
                key: preview.key.clone(),
                flip: preview.flip,
                alpha: 255,
            })
            .collect()
    }

    /// 미리보기 하나를 놓는다(빈 키는 무시).
    pub fn place_preview(&mut self, key: &str, x: i32, y: i32) -> bool {
        let key = key.trim();
        if key.is_empty() {
            return false;
        }
        self.placed_previews.push(PlacedPreview {
            key: key.to_owned(),
            x,
            y,
            flip: false,
        });
        self.dirty = true;
        true
    }

    /// 미리보기 하나를 옮긴다.
    pub fn move_preview(&mut self, index: usize, x: i32, y: i32) {
        if let Some(preview) = self.placed_previews.get_mut(index)
            && (preview.x != x || preview.y != y)
        {
            preview.x = x;
            preview.y = y;
            self.dirty = true;
        }
    }

    /// 마지막 미리보기를 지운다.
    pub fn remove_last_preview(&mut self) -> bool {
        let removed = self.placed_previews.pop().is_some();
        if removed {
            self.preview_drag = None;
            self.dirty = true;
        }
        removed
    }

    /// 미리보기를 모두 지운다(끌고 있던 인덱스와 지난 합성의 화면 사각형까지 함께 비운다).
    ///
    /// 배치 모드(`preview_armed`)는 그대로 둔다 — 그림을 지우는 것과 다음 그림을 놓을
    /// 준비를 하는 것은 다른 일이다.
    pub fn clear_previews(&mut self) {
        self.placed_previews.clear();
        self.preview_drag = None;
        self.stats.preview_rects.clear();
        self.dirty = true;
    }

    /// 화면 좌표에서 미리보기를 집는다(맨 위/가까운 것).
    ///
    /// 마지막 합성에서 **실제로 그려진 화면 사각형**(`MapViewStats::preview_rects`)을 먼저 본다.
    /// 그림 기준점(`x`,`y`)은 스프라이트 origin에 따라 보이는 부분의 아래·가운데 어디든 될 수
    /// 있으므로, 기준점 주변 `radius`(화면 px)만 보면 큰 그림을 집을 수 없다.
    #[must_use]
    pub fn preview_at_screen(&self, screen: (f32, f32), radius: f32) -> Option<usize> {
        // 그려진 사각형(겹치면 나중에 그린 것이 위). 합성 뒤에 미리보기를 지웠을 수 있으므로
        // `index`가 지금 목록 범위 안인지 먼저 확인한다(지난 합성의 인덱스가 남아 있다).
        if let Some(index) = self
            .stats
            .preview_rects
            .iter()
            .rev()
            .filter(|(index, ..)| *index < self.placed_previews.len())
            .find(|(_, x, y, width, height)| {
                let (left, top) = (*x as f32, *y as f32);
                screen.0 >= left
                    && screen.0 <= left + *width as f32
                    && screen.1 >= top
                    && screen.1 <= top + *height as f32
            })
            .map(|(index, ..)| *index)
        {
            return Some(index);
        }
        // 화면 밖으로 나갔거나 아직 그리기 전이면 기준점 주변으로 물러난다.
        let camera = self.camera.as_ref()?;
        self.placed_previews
            .iter()
            .enumerate()
            .filter_map(|(index, preview)| {
                let (x, y) = camera.world_to_screen(preview.x as f32, preview.y as f32);
                let distance = ((x - screen.0).powi(2) + (y - screen.1).powi(2)).sqrt();
                (distance <= radius).then_some((distance, index))
            })
            .min_by(|(left, _), (right, _)| {
                left.partial_cmp(right).unwrap_or(std::cmp::Ordering::Equal)
            })
            .map(|(_, index)| index)
    }
}

/// 스프라이트 해석기(문서 + 캐시).
struct Resolver<'a> {
    document: Option<&'a Document>,
    cache: &'a mut SpriteCache,
    base_image: String,
    images: Vec<(String, Option<WzImage>)>,
}

impl<'a> Resolver<'a> {
    fn new(document: Option<&'a Document>, cache: &'a mut SpriteCache, base_image: String) -> Self {
        Self {
            document,
            cache,
            base_image,
            images: Vec::new(),
        }
    }

    /// 키 → 디코드된 그림. 실패도 캐시한다(같은 키를 반복해 열지 않는다).
    fn resolve(&mut self, key: &str) -> Option<CachedSprite> {
        if let Some(cached) = self.cache.get(key) {
            return cached;
        }
        let resolved = self.decode_key(key);
        self.cache.insert(key, resolved.clone());
        resolved
    }

    /// 키를 프레임 묶음으로 푼다. 생명체는 `stand`가 없으면 `move` → `fly`로 물러난다.
    fn decode_key(&mut self, key: &str) -> Option<CachedSprite> {
        let document = self.document?;
        let base_image = self.base_image.clone();
        let mut opener = ImageOpener::new(document, &base_image, &mut self.images);
        for candidate in key_candidates(key) {
            if let Some(sprite) = Self::decode_once(&mut opener, &base_image, &candidate) {
                return Some(sprite);
            }
        }
        None
    }

    fn decode_once(
        opener: &mut ImageOpener<'_>,
        base_image: &str,
        key: &str,
    ) -> Option<CachedSprite> {
        let (image_path, inner) = resolve_image_and_inner(opener.document, base_image, key)?;
        let (mut frames, delays, motion) = Self::collect(opener, &image_path, &inner, 0)?;
        if frames.is_empty() {
            return None;
        }
        if let Some(motion) = motion {
            for frame in &mut frames {
                frame.motion = Some(motion.clone());
            }
        }
        Some(CachedSprite {
            sequence: Arc::new(SpriteSequence::new(frames, &delays)),
        })
    }

    /// 노드 하나를 프레임 목록으로 편다(원본 `InnerLoadAnimationData`).
    ///
    /// * UOL(`../stand` 등)이면 대상 노드를 먼저 따라가 폴더/캔버스를 모두 지원한다.
    /// * 캔버스 하나면 한 장짜리(`origin`·`delay`·`a0`/`a1`·`blend`는 UOL 해석된 노드 기준).
    /// * `0` 하위가 디렉터리면 그 안이 프레임 목록이다(한 단계 더 들어간다).
    /// * `0`,`1`,… 자식이 캔버스(또는 UOL)면 그것들이 프레임이다.
    #[allow(clippy::type_complexity)]
    fn collect(
        opener: &mut ImageOpener<'_>,
        image_path: &str,
        inner: &str,
        depth: usize,
    ) -> Option<(Vec<SpriteFrame>, Vec<u32>, Option<Arc<ObjMotion>>)> {
        if depth > MAX_LINK_HOPS * 2 {
            return None;
        }
        let (resolved_path, resolved_inner) = opener.resolve_uol(image_path, inner, 0)?;

        enum NodeShape {
            SingleCanvas(FrameMeta),
            NestedZero,
            Frames,
        }

        let shape = {
            let image = opener.open(&resolved_path)?;
            let node = image.root.find_path(&resolved_inner)?;
            let linked = node.find("_outlink").is_some() || node.find("_inlink").is_some();
            if linked || matches!(node.value, WzValue::Canvas(_)) {
                NodeShape::SingleCanvas(FrameMeta::from_node(node))
            } else {
                let first = node.find("0")?;
                if !matches!(first.value, WzValue::Uol(_))
                    && matches!(
                        first.value,
                        WzValue::None | WzValue::Image(_) | WzValue::MsImage(_)
                    )
                {
                    NodeShape::NestedZero
                } else {
                    NodeShape::Frames
                }
            }
        };

        match shape {
            NodeShape::SingleCanvas(meta) => {
                let (target_path, canvas_inner) =
                    opener.target(&resolved_path, &resolved_inner, 0)?;
                let texture_image = opener.open(&target_path)?;
                let canvas_node = texture_image.root.find_path(&canvas_inner)?;
                let WzValue::Canvas(canvas) = &canvas_node.value else {
                    return None;
                };
                let sprite = frame_sprite_with_meta(texture_image, canvas, meta)?;
                Some((vec![sprite], vec![meta.delay], None))
            }
            NodeShape::NestedZero => Self::collect(
                opener,
                &resolved_path,
                &format!("{resolved_inner}/0"),
                depth + 1,
            ),
            NodeShape::Frames => {
                let mut frames = Vec::new();
                let mut delays = Vec::new();
                let mut motion = None;
                let mut index = 0_usize;
                loop {
                    let frame_inner = format!("{resolved_inner}/{index}");
                    let exists = opener
                        .open(&resolved_path)
                        .is_some_and(|image| image.root.find_path(&frame_inner).is_some());
                    if !exists {
                        break;
                    }
                    let Some((meta_path, meta_inner)) =
                        opener.resolve_uol(&resolved_path, &frame_inner, 0)
                    else {
                        break;
                    };
                    let (meta, first_motion) = {
                        let Some(meta_image) = opener.open(&meta_path) else {
                            break;
                        };
                        let Some(meta_node) = meta_image.root.find_path(&meta_inner) else {
                            break;
                        };
                        (
                            FrameMeta::from_node(meta_node),
                            (index == 0).then(|| ObjMotion::from_node(meta_node).map(Arc::new)),
                        )
                    };
                    let Some((target_path, canvas_inner)) =
                        opener.target(&meta_path, &meta_inner, 0)
                    else {
                        break;
                    };
                    let Some(frame_image) = opener.open(&target_path) else {
                        break;
                    };
                    let Some(canvas_node) = frame_image.root.find_path(&canvas_inner) else {
                        break;
                    };
                    let WzValue::Canvas(canvas) = &canvas_node.value else {
                        break;
                    };
                    let Some(sprite) = frame_sprite_with_meta(frame_image, canvas, meta) else {
                        break;
                    };
                    if let Some(m) = first_motion.flatten() {
                        motion = Some(m);
                    }
                    frames.push(sprite);
                    delays.push(meta.delay);
                    index = index.saturating_add(1);
                }
                if frames.is_empty() {
                    return None;
                }
                Some((frames, delays, motion))
            }
        }
    }

    /// 해석한 그림 한 장(미니맵 canvas 등 0프레임만 필요할 때).
    fn image_for(&mut self, key: &str) -> Option<Arc<RasterImage>> {
        self.resolve(key)?.sequence.pick(0).map(|frame| frame.image)
    }
}

/// `.skel` 바이너리를 버전에 맞는 판독기로 읽는다.
///
/// 4.1은 [`binary::read`], 2.x는 [`binary_v2::read`]다(레이아웃이 달라 한 판독기가 둘을
/// 읽지 못한다). 2.x 파일은 4.x 판독기에서 `UnsupportedVersion`이 아니라 길이·범위 오류로
/// 끝나는 일이 흔해서(헤더 해시가 고정 8바이트가 아니다) **어떤 오류든** 2.x 판독기를
/// 시도한다 — 2.x 판독기는 `version`이 2.x가 아니면 바로 거부하므로 오탐이 없다.
fn read_skeleton_binary(bytes: &[u8]) -> Option<SkeletonData> {
    binary::read(bytes)
        .ok()
        .or_else(|| binary_v2::read(bytes).ok())
}

/// 프레임 메타데이터(UOL 대상 노드 또는 `_inlink`/`_outlink` 소유 노드에서 읽는다).
#[derive(Clone, Copy)]
struct FrameMeta {
    origin: (i32, i32),
    z: i32,
    alpha: u8,
    alpha_to: u8,
    blend: bool,
    delay: u32,
}

impl FrameMeta {
    fn from_node(node: &WzNode) -> Self {
        let alpha = int_of(node.find("a0"))
            .map(|value| value.clamp(0, 255) as u8)
            .unwrap_or(255);
        let alpha_to = int_of(node.find("a1"))
            .map(|value| value.clamp(0, 255) as u8)
            .unwrap_or(alpha);
        Self {
            origin: vector_of(node.find("origin")).unwrap_or((0, 0)),
            z: int_of(node.find("z")).unwrap_or(0),
            alpha,
            alpha_to,
            blend: flag_of(node.find("blend")),
            delay: frame_delay(node),
        }
    }
}

/// `.img` 오픈 캐시(실패도 캐시해 누락 몹당 3회 재파싱을 막는다).
struct ImageOpener<'a> {
    document: &'a Document,
    base_image: &'a str,
    cache: &'a mut Vec<(String, Option<WzImage>)>,
}

/// 링크(UOL·`_outlink`·`_inlink`)를 따라간 결과.
enum TargetStep {
    /// 같은 이미지 안의 다른 노드.
    Same(String),
    /// 다른 이미지(경로, 이미지 안 경로).
    Other((String, String)),
}

impl<'a> ImageOpener<'a> {
    /// 캐시를 붙인 해석기.
    fn new(
        document: &'a Document,
        base_image: &'a str,
        cache: &'a mut Vec<(String, Option<WzImage>)>,
    ) -> Self {
        Self {
            document,
            base_image,
            cache,
        }
    }

    /// 이미지 하나(이미 시도한 경로는 성공·실패 모두 재사용한다). 캐시는 최근 16개까지.
    fn open(&mut self, path: &str) -> Option<&WzImage> {
        if let Some(position) = self.cache.iter().position(|(cached, _)| cached == path) {
            return self.cache[position].1.as_ref();
        }
        let image = self.document.open_image_by_path(path).ok();
        if self.cache.len() >= 16 {
            self.cache.remove(0);
        }
        self.cache.push((path.to_owned(), image));
        self.cache.last().and_then(|(_, image)| image.as_ref())
    }

    /// UOL 노드를 대상 노드까지 따라간다(폴더 대상 UOL·교차 이미지 깊이 보존).
    fn resolve_uol(&mut self, path: &str, inner: &str, depth: usize) -> Option<(String, String)> {
        if depth > MAX_LINK_HOPS {
            return None;
        }
        let step = {
            let image = self.open(path)?;
            let node = image.root.find_path(inner)?;
            let WzValue::Uol(target) = &node.value else {
                return Some((path.to_owned(), inner.to_owned()));
            };
            let parent = inner.rfind('/').map_or("", |index| &inner[..index]);
            match WzNode::normalize_path(parent, target) {
                Some(next) if image.root.find_path(&next).is_some() => TargetStep::Same(next),
                _ => {
                    let full_parent = if parent.is_empty() {
                        path.to_owned()
                    } else {
                        format!("{path}/{parent}")
                    };
                    let candidate = join_relative(&full_parent, target)?;
                    TargetStep::Other(split_at_image(&candidate)?)
                }
            }
        };
        match step {
            TargetStep::Same(next) => self.resolve_uol(path, &next, depth + 1),
            TargetStep::Other((next_path, next_inner)) => {
                self.resolve_uol(&next_path, &next_inner, depth + 1)
            }
        }
    }

    /// 프레임 노드가 가리키는 픽셀 캔버스 `(이미지 경로, 이미지 안 경로)`를 찾는다.
    fn target(&mut self, path: &str, inner: &str, depth: usize) -> Option<(String, String)> {
        if depth > MAX_LINK_HOPS {
            return None;
        }
        let step =
            {
                let image = self.open(path)?;
                let node = image.root.find_path(inner)?;
                if matches!(node.value, WzValue::Uol(_)) {
                    return self.resolve_uol(path, inner, depth).and_then(
                        |(next_path, next_inner)| self.target(&next_path, &next_inner, depth + 1),
                    );
                } else if let Some(outlink) = text_of(node.find("_outlink")) {
                    TargetStep::Other(resolve_image_and_inner(
                        self.document,
                        self.base_image,
                        &normalize_link(&outlink),
                    )?)
                } else if let Some(inlink) = text_of(node.find("_inlink")) {
                    TargetStep::Same(normalize_link(&inlink))
                } else {
                    // 그림이 있는 캔버스면 여기가 끝이다.
                    return matches!(node.value, WzValue::Canvas(_))
                        .then(|| (path.to_owned(), inner.to_owned()));
                }
            };
        match step {
            TargetStep::Same(next) => self.target(path, &next, depth + 1),
            TargetStep::Other((next_path, next_inner)) => {
                self.target(&next_path, &next_inner, depth + 1)
            }
        }
    }
}

/// 링크 경로의 `\`를 `/`로 바꾼다(`_inlink`에 `\` 구분으로 오는 데이터가 있다).
fn normalize_link(path: &str) -> String {
    path.trim_matches('/').replace('\\', "/")
}

/// `dir` 기준 상대경로(`.`/`..` 포함)를 `/` 경로로 만든다(이미지 밖으로 나가는 UOL).
fn join_relative(dir: &str, relative: &str) -> Option<String> {
    let mut parts: Vec<&str> = dir.split('/').filter(|part| !part.is_empty()).collect();
    for segment in relative.split('/') {
        match segment {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            other => parts.push(other),
        }
    }
    (!parts.is_empty()).then(|| parts.join("/"))
}

/// 키를 (이미지 경로, 이미지 안 경로)로 바꾼다. 문서 배치에 따라 앞 조각을 떼어 본다.
pub(crate) fn resolve_image_and_inner(
    document: &Document,
    base_image: &str,
    key: &str,
) -> Option<(String, String)> {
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
    if !base_image.is_empty() {
        return Some((base_image.to_owned(), normalized));
    }
    None
}

/// 생명체 그림 키의 후보(원본 상태 머신의 기본 상태 순서).
///
/// `Mob|Npc/<id>.img/stand/0`이 없으면 `move/0`, `fly/0`을 차례로 본다. 다른 키는 그대로다.
fn key_candidates(key: &str) -> Vec<String> {
    let mut candidates = vec![key.to_owned()];
    if let Some(base) = key.strip_suffix("/stand/0") {
        candidates.push(format!("{base}/move/0"));
        candidates.push(format!("{base}/fly/0"));
    }
    candidates
}

/// 프레임 캔버스를 미리 읽은 메타데이터와 합쳐 스프라이트로 만든다.
fn frame_sprite_with_meta(
    image: &WzImage,
    canvas: &wcr_wz::WzCanvas,
    meta: FrameMeta,
) -> Option<SpriteFrame> {
    let decoded = image.decode_canvas(canvas).ok()?;
    let raster = RasterImage::from_rgba8(decoded.width, decoded.height, decoded.rgba8)?;
    Some(
        SpriteFrame::new(Arc::new(raster), meta.origin)
            .with_z(meta.z)
            .with_alpha(meta.alpha, meta.alpha_to)
            .with_blend(meta.blend),
    )
}

/// 프레임 `delay`(ms). 원본은 절댓값을 쓰고, 0이면 120이다.
fn frame_delay(node: &WzNode) -> u32 {
    int_of(node.find("delay"))
        .map(|value| value.unsigned_abs())
        .filter(|value| *value > 0)
        .unwrap_or(DEFAULT_FRAME_DELAY)
}

impl SpriteSource for Resolver<'_> {
    fn frame(&mut self, key: &str, time_ms: u32) -> Option<SpriteFrame> {
        self.resolve(key)?.sequence.pick(time_ms)
    }
}

/// 파티클 텍스처 참조 → 해석기 키.
fn sprite_key(base_image: &str, reference: &wcr_core::map::SpriteRef) -> String {
    match reference {
        wcr_core::map::SpriteRef::Outlink(path) => path.clone(),
        wcr_core::map::SpriteRef::Inlink(path) if path.is_empty() => base_image.to_owned(),
        wcr_core::map::SpriteRef::Inlink(path) => format!("{base_image}/{path}"),
    }
}

/// 키 하나를 노드까지 열어 값을 만든다(파티클·스파인 로딩).
fn with_resolved_node<T>(
    document: &Document,
    base_image: &str,
    key: &str,
    read: impl FnOnce(&WzImage, &WzNode) -> T,
) -> Option<T> {
    for candidate in key_candidates(key) {
        let Some((image_path, inner)) = resolve_image_and_inner(document, base_image, &candidate)
        else {
            continue;
        };
        let Ok(image) = document.open_image_by_path(&image_path) else {
            continue;
        };
        let Some(node) = image.root.find_path(&inner) else {
            continue;
        };
        return Some(read(&image, node));
    }
    None
}

/// 배치마다 이미터를 만든다 — 맵을 읽을 때와 [`MapRenderState::reset_animation`]이 같이 쓴다.
///
/// 원본은 `startHidden` 배치도 시뮬레이션하고 그리기만 막는다(`GetMeshParticle`). 태그를 켜면
/// 바로 드러나야 하므로 숨김 배치도 늘 발생시키고 [`MapRenderState::particle_draws`]가 거른다.
fn spawn_particle_system(
    desc: ParticleDesc,
    seed: u64,
    placements: &[(f32, f32, bool)],
) -> ParticleSystem {
    let mut system = ParticleSystem::new(desc, seed);
    for (x, y, _start_hidden) in placements {
        system.add_placement(*x, *y, false);
    }
    system
}

/// `/tag` — 인자 없으면 목록, `<이름> on|off|reset`, `reset`은 전부 기본값으로.
fn tag_command(
    visibility: &mut PatchVisibility,
    map_tags: &[String],
    args: &[&str],
) -> Result<String, String> {
    const USAGE: &str = "사용법: /tag · /tag <이름> on|off|reset · /tag reset";
    match args {
        [] => {
            if map_tags.is_empty() {
                return Ok("이 맵에는 태그가 없다".to_owned());
            }
            let listed = map_tags
                .iter()
                .map(|tag| {
                    let mark = if visibility.is_tag_visible(tag) {
                        "on"
                    } else {
                        "off"
                    };
                    format!("{tag}={mark}")
                })
                .collect::<Vec<_>>()
                .join(" ");
            Ok(format!("태그: {listed}"))
        }
        ["reset"] => {
            visibility.reset_tags();
            Ok("태그를 모두 기본값으로".to_owned())
        }
        [tag, "on"] => {
            visibility.set_tag_visible(*tag, true);
            Ok(format!("태그 {tag} 보임"))
        }
        [tag, "off"] => {
            visibility.set_tag_visible(*tag, false);
            Ok(format!("태그 {tag} 숨김"))
        }
        [tag, "reset"] => {
            visibility.reset_tags_of([*tag]);
            Ok(format!("태그 {tag} 기본값"))
        }
        _ => Err(USAGE.to_owned()),
    }
}

/// `/quest <ID> <상태>` — 상태 `-1`은 어떤 상태든 보인다(원본 `-1`).
fn quest_command(visibility: &mut PatchVisibility, args: &[&str]) -> Result<String, String> {
    const USAGE: &str = "사용법: /quest <퀘스트ID> <상태(0·1·2, -1=모두)>";
    let [id, state] = args else {
        return Err(USAGE.to_owned());
    };
    let (Ok(id), Ok(state)) = (id.parse::<i32>(), state.parse::<i32>()) else {
        return Err(USAGE.to_owned());
    };
    visibility.set_quest(id, state);
    Ok(format!("퀘스트 {id} 상태 {state}"))
}

/// `/questex <ID> <키|-> <상태>` — 키 `-`는 키 없는 조건.
fn quest_ex_command(visibility: &mut PatchVisibility, args: &[&str]) -> Result<String, String> {
    const USAGE: &str = "사용법: /questex <퀘스트ID> <키 또는 -> <상태>";
    let [id, key, state] = args else {
        return Err(USAGE.to_owned());
    };
    let (Ok(id), Ok(state)) = (id.parse::<i32>(), state.parse::<i32>()) else {
        return Err(USAGE.to_owned());
    };
    let key = (*key != "-").then(|| (*key).to_owned());
    let shown = key.clone().unwrap_or_else(|| "-".to_owned());
    visibility.set_quest_ex(id, key, state);
    Ok(format!("퀘스트 {id} 키 {shown} 상태 {state}"))
}

/// NPC 이미지의 `info/hide`가 켜진 life를 지우고 지운 개수를 돌려준다.
///
/// 원본은 링크(`info/link`)를 따르기 전 자기 ID로 판정한다. 이미지를 못 찾으면 남긴다.
fn remove_hidden_npcs(document: &Document, base_image: &str, data: &mut MapData) -> usize {
    let mut verdicts: HashMap<i32, bool> = HashMap::new();
    let before = data.life.len();
    data.life.retain(|life| {
        let Some(path) = life.npc_image_path() else {
            return true;
        };
        let hidden = *verdicts.entry(life.id).or_insert_with(|| {
            with_resolved_node(document, base_image, &path, |_image, node| {
                NpcDisplayInfo::from_npc_image(node).hide
            })
            .unwrap_or(false)
        });
        !hidden
    });
    before - data.life.len()
}

/// `A/B.img/inner/path` → (`A/B.img`, `inner/path`).
pub(crate) fn split_at_image(path: &str) -> Option<(String, String)> {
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

fn flag_of(node: Option<&WzNode>) -> bool {
    int_of(node).is_some_and(|value| value != 0)
}

fn vector_of(node: Option<&WzNode>) -> Option<(i32, i32)> {
    match node.map(|node| &node.value) {
        Some(WzValue::Vector { x, y }) => Some((*x, *y)),
        _ => None,
    }
}

/// 이미지 경로 후보(문서 배치에 따라 앞 조각을 떼어 본다).
fn image_path_candidates(path: &str) -> Vec<String> {
    let normalized = path.trim_matches('/').replace('\\', "/");
    let mut candidates = vec![normalized.clone()];
    let mut rest = normalized.clone();
    while let Some(position) = rest.find('/') {
        rest = rest[position + 1..].to_owned();
        if !rest.is_empty() {
            candidates.push(rest.clone());
        }
    }
    candidates.push(format!("Map/{normalized}"));
    candidates
}

/// 후보 중 실제로 열리는 첫 이미지.
fn open_first_image(document: &Document, path: &str) -> Option<WzImage> {
    for candidate in image_path_candidates(path) {
        let is_image = matches!(
            document.node_by_path(&candidate).map(|node| &node.value),
            Some(WzValue::Image(_) | WzValue::MsImage(_))
        );
        if is_image && let Ok(image) = document.open_image_by_path(&candidate) {
            return Some(image);
        }
    }
    None
}

/// 문서 안의 `String/Map.img`에서 목적지 맵 이름을 찾는다(DATA 루트를 열었을 때만 있다).
fn load_map_names(document: &Document, ids: &[i32]) -> HashMap<i32, String> {
    let mut names = HashMap::new();
    let Some(image) = open_first_image(document, "String/Map.img") else {
        return names;
    };
    for id in ids {
        // 실제 `String/Map.img`는 `<지역그룹>/<맵ID9>/mapName>` 2단계다
        // (`crates/wcr-core/src/string_linker.rs`의 `Map.img` 처리와 같다). 1단계 픽스처도
        // 받도록 아래에 폴백을 둔다.
        let node = image
            .root
            .children
            .iter()
            .find_map(|group| group.find(&format!("{id:09}"))?.find("mapName"))
            .or_else(|| image.root.find_path(&format!("{id:09}/mapName")))
            .or_else(|| image.root.find_path(&format!("{id}/mapName")));
        if let Some(text) = text_of(node) {
            names.insert(*id, text);
        }
    }
    names
}

/// 목적지 맵을 사람이 읽는 꼬리표로(`이름` 또는 `지역`).
fn describe_map(id: i32, names: &HashMap<i32, String>, areas: &[(i32, String)]) -> String {
    if let Some(name) = names.get(&id) {
        return format!(" ({name})");
    }
    match area_name(areas, id) {
        Some(area) => format!(" ({area})"),
        None => String::new(),
    }
}

/// 포탈 하나의 안내 문구(원본 `PortalItem.Tooltip` + `GraphTargetMap`).
fn hint_for(
    portal: &Portal,
    graph: &[PortalGraph],
    names: &HashMap<i32, String>,
    areas: &[(i32, String)],
) -> String {
    let mut parts = vec![
        format!(
            "#{} {}",
            portal.index,
            portal.name.as_deref().unwrap_or("?")
        ),
        portal.kind.label(),
    ];
    match portal.to_map {
        // `999999999`는 목적지 없음 센티널이다(`sp`·스크립트 전용 포탈). "마을 귀환"이 아니다.
        Some(NO_DESTINATION_MAP) | None => {}
        Some(id) => parts.push(format!("→ {id:09}{}", describe_map(id, names, areas))),
    }
    if let Some(script) = portal.script.as_deref().filter(|script| !script.is_empty()) {
        parts.push(format!("script:{script}"));
    }
    let mut targets: Vec<i32> = graph
        .iter()
        .filter(|entry| entry.portal_num == portal.index as i32)
        .map(|entry| entry.target_map)
        .filter(|target| Some(*target) != portal.to_map)
        .collect();
    targets.sort_unstable();
    targets.dedup();
    if !targets.is_empty() {
        let text = targets
            .iter()
            .map(|target| format!("{target:09}{}", describe_map(*target, names, areas)))
            .collect::<Vec<_>>()
            .join(", ");
        parts.push(format!("Graph: {text}"));
    }
    parts.join(" · ")
}

impl crate::state::AppState {
    /// 채팅 한 줄을 남긴다(최근 200줄).
    pub fn map_chat_push(&mut self, message: impl Into<String>) {
        self.maprender.chat.push(message.into());
        if self.maprender.chat.len() > 200 {
            let overflow = self.maprender.chat.len() - 200;
            self.maprender.chat.drain(0..overflow);
        }
    }

    /// 채팅 입력을 명령으로 실행한다(MAP-10 — 원본 `/map`, `/minimap`, `/spine`, `/help`).
    pub fn run_map_chat_command(&mut self) {
        let command = self.maprender.chat_input.trim().to_owned();
        self.maprender.chat_input.clear();
        if command.is_empty() {
            return;
        }
        self.map_chat_push(format!("> {command}"));
        let mut parts = command.split_whitespace();
        let name = parts.next().unwrap_or_default();
        match name {
            "/help" | "/도움말" => {
                self.map_chat_push("/map <ID> 맵 이동 · /minimap 미니맵 · /spine 스파인 · /light 라이트맵 · /water 물 · /reset 시간 초기화");
                self.map_chat_push("/tag [이름 on|off|reset] 태그 · /quest <ID> <상태|-1> 퀘스트 · /questex <ID> <키> <상태> 퀘스트 키");
            }
            "/map" | "/이동" => {
                let Some(id) = parts.next().and_then(|text| text.parse::<i32>().ok()) else {
                    self.map_chat_push("사용법: /map 100000000");
                    return;
                };
                match self.teleport_to_map(id) {
                    Ok(()) => self.map_chat_push(format!("맵 {id}로 이동")),
                    Err(error) => self.map_chat_push(error),
                }
            }
            "/minimap" => {
                self.maprender.options.show_minimap = !self.maprender.options.show_minimap;
                self.maprender.mark_dirty();
                self.map_chat_push(format!(
                    "미니맵 {}",
                    if self.maprender.options.show_minimap {
                        "켬"
                    } else {
                        "끔"
                    }
                ));
            }
            "/spine" => {
                // 선택기는 상단 컨트롤 바에 있다(옵션 창이 아니다).
                self.map_chat_push(format!(
                    "스파인 배경 {}개 — 위쪽 '스파인' 컨트롤에서 고르세요",
                    self.maprender.spine_items.len()
                ));
            }
            "/light" | "/조명" => {
                self.maprender.lightmap_enabled = !self.maprender.lightmap_enabled;
                self.maprender.mark_dirty();
                self.map_chat_push(format!(
                    "라이트맵 {}",
                    if self.maprender.lightmap_enabled {
                        "켬"
                    } else {
                        "끔"
                    }
                ));
            }
            "/water" | "/물" => {
                self.maprender.water_enabled = !self.maprender.water_enabled;
                self.maprender.mark_dirty();
                self.map_chat_push(format!(
                    "물 오버레이 {}",
                    if self.maprender.water_enabled {
                        "켬"
                    } else {
                        "끔"
                    }
                ));
            }
            "/reset" => {
                self.maprender.reset_animation();
                self.map_chat_push("시각·파티클을 처음으로");
            }
            "/tag" | "/태그" | "/quest" | "/퀘스트" | "/questex" => {
                let args: Vec<&str> = parts.collect();
                let visibility = &mut self.maprender.options.visibility;
                let reply = match name {
                    "/tag" | "/태그" => tag_command(visibility, &self.maprender.map_tags, &args),
                    "/questex" => quest_ex_command(visibility, &args),
                    _ => quest_command(visibility, &args),
                };
                match reply {
                    Ok(message) => {
                        self.maprender.mark_dirty();
                        self.map_chat_push(message);
                    }
                    Err(usage) => self.map_chat_push(usage),
                }
            }
            other => self.map_chat_push(format!("모르는 명령: {other} (/help)")),
        }
    }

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

        // 키에 `document.revision()`을 넣지 않는다 — 트리에서 무관한 `.img`를 펼치거나 LRU가
        // 축출되기만 해도 오르기 때문이다(그때마다 맵을 다시 읽어 캐시·카메라·재생이 초기화됐다).
        let key = LoadedKey::new(document.path(), &image_path.key());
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
    fn load_map(&mut self, image_path: &crate::path::NodePath, image_name: &str, key: &LoadedKey) {
        // 같은 문서 안에서 다른 맵을 고를 때도 여기를 지난다 — [`MapRenderState::clear`]가
        // 시뮬레이션·미리보기(놓은 그림·끌기·배치)·통계를 함께 비우므로, 이전 맵의 미리보기가
        // 새 맵에 남지 않는다.
        self.maprender.clear();
        self.maprender.loaded_key = Some(key.clone());
        let Some(document) = self.document.as_ref() else {
            return;
        };
        // 스프라이트 키 해석의 기준 이미지 — `NodePath::key()`(`이름#색인`)가 아니라 `/` 경로다
        // (`open_image_by_path`는 이름 경로를 받는다).
        let path_text = image_path.name_path();
        self.maprender.base_image = path_text.clone();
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
            let mut loaded = false;
            for candidate in MapData::linked_image_candidates(link) {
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
                        // 링크로 다른 맵을 열었으면 그 맵의 `.img`가 기준이다 — `SpriteRef::Inlink`
                        // (미니맵 canvas 등)가 실제 링크 맵 안에서 풀려야 한다.
                        self.maprender.base_image = candidate.clone();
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

        // 미니맵 canvas(`_outlink` 포함)를 해석한다.
        let mini_reference = data.mini_map.as_ref().and_then(|mini| mini.canvas.clone());
        self.maprender.minimap_canvas = mini_reference.and_then(|reference| {
            let base_image = self.maprender.base_image.clone();
            let sprite = match &reference {
                SpriteRef::Outlink(path) => path.clone(),
                SpriteRef::Inlink(inner) => format!("{base_image}/{inner}"),
            };
            let mut cache = SpriteCache::default();
            let mut resolver = Resolver::new(Some(document), &mut cache, base_image);
            resolver.image_for(&sprite)
        });
        match (&data.mini_map, &self.maprender.minimap_canvas) {
            (Some(mini), Some(canvas)) => note.push_str(&format!(
                " · 미니맵 {}×{} ({}×{} 해석)",
                mini.width,
                mini.height,
                canvas.width(),
                canvas.height()
            )),
            (Some(_), None) => note.push_str(" · 미니맵 canvas 해석 실패"),
            (None, _) => {}
        }

        // 포탈 안내(Graph.img · AreaCode.img · 문서 안 String/Map.img).
        let (hints, areas, names, graph) = self.collect_portal_hints(document, &data);
        self.maprender.areas = areas;
        self.maprender.map_names = names;
        self.maprender.portal_hints = hints;
        self.maprender.graph = graph;
        if !self.maprender.portal_hints.is_empty() {
            note.push_str(&format!(" · 포탈 {}개", self.maprender.portal_hints.len()));
        }

        // `Npc/<id>.img/info/hide`가 켜진 NPC는 통째로 건너뛴다(원본 `MapData.cs` life 읽기).
        let hidden = remove_hidden_npcs(document, &self.maprender.base_image, &mut data);
        if hidden > 0 {
            note.push_str(&format!(" · 숨김 NPC {hidden}개 제외"));
        }

        self.maprender.map_tags = data.condition_tags();
        self.maprender.load_effects(document, &data);
        self.maprender.cache.clear();
        self.maprender.error = None;
        self.maprender.note = Some(note);
        self.maprender.data = Some(data);
        self.maprender.camera = None;
        self.maprender.rebuild_simulation();
        self.maprender.dirty = true;
    }

    /// 포탈 안내 문구와 보조 표(지역 이름·맵 이름)를 만든다.
    #[allow(clippy::type_complexity)]
    fn collect_portal_hints(
        &self,
        document: &Document,
        data: &MapData,
    ) -> (
        Vec<String>,
        Vec<(i32, String)>,
        HashMap<i32, String>,
        Vec<PortalGraph>,
    ) {
        let map_id = data.id.unwrap_or(0);
        let mut graph = Vec::new();
        if let Some(image) = open_first_image(document, "Map/Map/Graph.img") {
            graph = graph_portals(&image.root, map_id);
        }
        let areas = open_first_image(document, "Map/Map/AreaCode.img")
            .map(|image| area_codes(&image.root))
            .unwrap_or_default();
        let mut ids: Vec<i32> = data
            .portals
            .iter()
            .filter_map(|portal| portal.to_map)
            .collect();
        if let Some(id) = data.id {
            ids.push(id);
        }
        ids.extend(graph.iter().map(|entry| entry.target_map));
        ids.retain(|id| *id > 0 && *id != NO_DESTINATION_MAP);
        ids.sort_unstable();
        ids.dedup();
        let names = if ids.is_empty() {
            HashMap::new()
        } else {
            load_map_names(document, &ids)
        };
        let hints = data
            .portals
            .iter()
            .map(|portal| hint_for(portal, &graph, &names, &areas))
            .collect();
        (hints, areas, names, graph)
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
        let mut options = self.maprender.options.clone();
        options.life_poses = self.maprender.life_poses();
        options.previews = self.maprender.preview_placements();
        options.particles = self.maprender.particle_draws();
        options.spine = self.maprender.spine_draws();
        options.apply_light = self.maprender.lightmap_enabled && data.light.is_some();
        options.water = self
            .maprender
            .water_enabled
            .then(wcr_render::shader::WaterSettings::default);

        let mut resolver = Resolver::new(
            self.document.as_ref(),
            &mut self.maprender.cache,
            self.maprender.base_image.clone(),
        );
        let (frame, stats) = render_map(&data, &camera, &mut resolver, &options);
        let image = Arc::new(frame);
        let texture = ctx.load_texture(
            format!("{TEXTURE_PREFIX}{width}x{height}"),
            egui::ColorImage::from_rgba_unmultiplied(
                [width as usize, height as usize],
                image.pixels(),
            ),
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
        // 미니맵은 보일 때만, 그리고 입력(맵·카메라·캔버스·출력 크기)이 실제로 바뀌었을 때만
        // 다시 합성한다. 예전에는 `show_minimap == false`에서도, 카메라가 멈춰 있어도 매 프레임
        // 다시 만들어 텍스처를 올렸다.
        if self.maprender.options.show_minimap {
            self.compose_minimap(ctx);
        }
    }

    /// 미니맵 오버레이를 지금 카메라 사각형으로 다시 합성한다.
    ///
    /// 입력이 지난번과 같으면 아무것도 하지 않는다(재생 중 매 프레임 재작업 방지).
    fn compose_minimap(&mut self, ctx: &egui::Context) {
        let Some(data) = self.maprender.data.as_ref() else {
            self.maprender.minimap = None;
            self.maprender.minimap_key = None;
            return;
        };
        let Some(mini) = data.mini_map.as_ref() else {
            self.maprender.minimap = None;
            self.maprender.minimap_key = None;
            return;
        };
        let camera_rect = self
            .maprender
            .camera
            .as_ref()
            .map(MapCamera::visible_world)
            .unwrap_or_else(|| data.bounds());
        let canvas = self.maprender.minimap_canvas.clone();
        let native = canvas
            .as_ref()
            .map(|canvas| (canvas.width().max(1), canvas.height().max(1)))
            .or_else(|| {
                mini.map_region().map(|region| {
                    (
                        u32::try_from(region.width()).unwrap_or(1).max(1),
                        u32::try_from(region.height()).unwrap_or(1).max(1),
                    )
                })
            })
            .unwrap_or((MINIMAP_MAX_WIDTH, MINIMAP_MAX_HEIGHT));
        let scale = (MINIMAP_MAX_WIDTH as f32 / native.0 as f32)
            .min(MINIMAP_MAX_HEIGHT as f32 / native.1 as f32)
            .min(1.0);
        let width = (native.0 as f32 * scale).round().max(1.0) as u32;
        let height = (native.1 as f32 * scale).round().max(1.0) as u32;
        let key = MinimapKey {
            map: data.id,
            viewport: self.maprender.viewport,
            camera: camera_rect,
            canvas: canvas
                .as_ref()
                .map(|canvas| (canvas.width(), canvas.height())),
            size: (width, height),
        };
        if self.maprender.minimap_key.as_ref() == Some(&key)
            && self
                .maprender
                .minimap
                .as_ref()
                .is_some_and(|minimap| minimap.width == width && minimap.height == height)
        {
            return;
        }
        let image = Arc::new(render_minimap(
            mini,
            canvas.as_deref(),
            camera_rect,
            &MinimapOptions::new(width, height),
        ));
        let texture = ctx.load_texture(
            format!("{MINIMAP_TEXTURE_PREFIX}{width}x{height}"),
            egui::ColorImage::from_rgba_unmultiplied(
                [width as usize, height as usize],
                image.pixels(),
            ),
            egui::TextureOptions::NEAREST,
        );
        self.maprender.minimap = Some(MapMinimap {
            handle: texture,
            width,
            height,
            image,
        });
        self.maprender.minimap_key = Some(key);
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
        let target = crate::export_path::unique_export_path(&self.export_dir, &name);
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

    /// 시뮬레이션을 실제 시간만큼 진행한다(고정 33ms 스텝, 한 번에 100ms까지).
    pub fn advance_map_simulation(&mut self, dt_ms: f32) {
        if !self.maprender.sim_playing || !(dt_ms.is_finite() && dt_ms > 0.0) {
            return;
        }
        self.maprender.sim_accumulator_ms += dt_ms.min(100.0);
        while self.maprender.sim_accumulator_ms >= SIM_STEP_MS {
            self.maprender.sim_accumulator_ms -= SIM_STEP_MS;
            self.maprender.step_simulation(SIM_STEP_MS);
        }
    }

    /// 시뮬레이션 한 스텝(버튼).
    pub fn map_sim_step(&mut self) {
        self.maprender.step_simulation(SIM_STEP_MS);
    }

    /// 시뮬레이션을 처음 상태로 되돌린다.
    pub fn map_sim_reset(&mut self) {
        self.maprender.rebuild_simulation();
        self.maprender.sim_accumulator_ms = 0.0;
    }

    /// 재생/일시정지를 바꿑다(처음 누르면 시뮬레이션을 만든다).
    pub fn map_sim_toggle(&mut self) {
        if self.maprender.simulation.is_none() {
            self.maprender.rebuild_simulation();
        }
        self.maprender.sim_playing = !self.maprender.sim_playing;
        self.maprender.sim_accumulator_ms = 0.0;
    }

    /// 화면 좌표에 미리보기를 놓는다(배치 모드). 월드 좌표로 바꿔 저장한다.
    pub fn map_place_preview_at_screen(&mut self, screen: (f32, f32)) -> bool {
        let Some(camera) = self.maprender.camera.as_ref() else {
            return false;
        };
        let (x, y) = camera.screen_to_world(screen.0, screen.1);
        let key = self.maprender.preview_key.clone();
        let placed = self
            .maprender
            .place_preview(&key, x.round() as i32, y.round() as i32);
        if placed {
            self.maprender.preview_armed = false;
        }
        placed
    }

    /// 미리보기 끌기를 시작한다(없으면 `false`).
    pub fn map_begin_preview_drag(&mut self, screen: (f32, f32)) -> bool {
        let hit = self.maprender.preview_at_screen(screen, 14.0);
        self.maprender.preview_drag = hit;
        hit.is_some()
    }

    /// 끌고 있는 미리보기를 화면 좌표로 옮긴다.
    pub fn map_drag_preview_to(&mut self, screen: (f32, f32)) {
        let Some(index) = self.maprender.preview_drag else {
            return;
        };
        let Some(camera) = self.maprender.camera.as_ref() else {
            return;
        };
        let (x, y) = camera.screen_to_world(screen.0, screen.1);
        self.maprender
            .move_preview(index, x.round() as i32, y.round() as i32);
    }

    /// 미리보기 끌기를 끝낸다(놓는다).
    pub fn map_end_preview_drag(&mut self) {
        self.maprender.preview_drag = None;
    }

    /// 지도 전체를 PNG로 저장한다(MAP-14).
    ///
    /// 원본 `FrmMapRender2.Capture`는 화면 크기(4096) 블록으로 나누어 1:1로 그린 뒤 이어 붙인다.
    /// 여기도 같은 방식이고, 픽셀 수가 `CAPTURE_MAX_PIXELS`를 넘으면 전체를 같은 비율로 줄여
    /// 한 장으로 그린다(메모리 보호). 배경은 원본 기본값과 같이 불투명 검정이다.
    ///
    /// # Errors
    ///
    /// 맵이 없거나, 경계가 비었거나, PNG 인코드·저장이 실패하면 메시지.
    pub fn export_map_full_png(&mut self) -> Result<PathBuf, String> {
        let (pixels, width, height) = self.render_map_full()?;
        let bytes = wcr_core::encode_rgba8(width, height, &pixels)
            .map_err(|error| format!("PNG를 만들지 못했다: {error}"))?;
        let name = self.map_full_png_name();
        std::fs::create_dir_all(&self.export_dir)
            .map_err(|error| format!("저장 폴더를 만들지 못했다: {error}"))?;
        let target = crate::export_path::unique_export_path(&self.export_dir, &name);
        std::fs::write(&target, &bytes)
            .map_err(|error| format!("PNG를 저장하지 못했다: {error}"))?;
        self.maprender.last_full_png = Some(target.clone());
        self.last_export = Some(target.clone());
        self.status = format!(
            "맵 전체를 저장했다: {} ({}×{}, {}바이트)",
            target.display(),
            width,
            height,
            bytes.len()
        );
        Ok(target)
    }

    /// 전체 맵을 그려 RGBA8을 돌려준다(MAP-14).
    ///
    /// 블록 카메라를 쓰므로 **시차 배경 기준점**(`parallax_center`)을 맵 전체의 중심으로 한 번만
    /// 정한다 — 원본 `FrmMapRender2.Capture`가 `Camera.Center`를 고정한 체 `WorldRect`만
    /// 옮기는 것과 같다. 이렇게 해야 블록마다 배경이 다시 놓이지 않는다.
    ///
    /// # Errors
    ///
    /// 맵이 없거나 경계가 비었으면 메시지.
    pub fn render_map_full(&mut self) -> Result<(Vec<u8>, u32, u32), String> {
        let Some(data) = self.maprender.data.take() else {
            return Err("맵 데이터가 없다".to_owned());
        };
        let result = self.render_full_map(&data);
        self.maprender.data = Some(data);
        result
    }

    /// 전체 맵을 그려 RGBA8을 돌려준다(블록 이어 붙이기 포함).
    fn render_full_map(&mut self, data: &MapData) -> Result<(Vec<u8>, u32, u32), String> {
        let world = data.bounds();
        if world.is_empty() {
            return Err("맵 경계가 비어 있다".to_owned());
        }
        let (out_w, out_h, zoom) = full_capture_layout(world);
        let mut options = self.maprender.options.clone();
        options.life_poses = self.maprender.life_poses();
        options.previews = self.maprender.preview_placements();
        options.particles = self.maprender.particle_draws();
        options.spine = self.maprender.spine_draws();
        options.apply_light = self.maprender.lightmap_enabled && data.light.is_some();
        options.water = self
            .maprender
            .water_enabled
            .then(wcr_render::shader::WaterSettings::default);
        // 캡처 전체를 한 화면처럼 본다 — 시차 배경 기준점을 맵 중심 하나로 고정한다.
        options.parallax_center = Some((
            world.left as f32 + world.width() as f32 / 2.0,
            world.top as f32 + world.height() as f32 / 2.0,
        ));
        options.background = wcr_core::Color {
            r: 0,
            g: 0,
            b: 0,
            a: 255,
        };
        // 축소 캡처는 한 번에 그린다(블록 카메라의 월드 범위가 겹치면 안 된다).
        let (blocks_x, blocks_y) = if zoom < 1.0 {
            (1, 1)
        } else {
            (out_w.div_ceil(CAPTURE_BLOCK), out_h.div_ceil(CAPTURE_BLOCK))
        };
        let mut resolver = Resolver::new(
            self.document.as_ref(),
            &mut self.maprender.cache,
            self.maprender.base_image.clone(),
        );
        if blocks_x == 1 && blocks_y == 1 {
            let center = (
                world.left as f32 + (out_w as f32 / 2.0) / zoom,
                world.top as f32 + (out_h as f32 / 2.0) / zoom,
            );
            let camera = MapCamera::new_unclamped(center, zoom, out_w, out_h, world);
            let (block_image, _) = render_map(data, &camera, &mut resolver, &options);
            return Ok((block_image.into_pixels(), out_w, out_h));
        }

        let mut image = RasterImage::new(out_w, out_h);
        for by in 0..blocks_y {
            for bx in 0..blocks_x {
                let left = bx * CAPTURE_BLOCK;
                let top = by * CAPTURE_BLOCK;
                let width = (out_w - left).min(CAPTURE_BLOCK);
                let height = (out_h - top).min(CAPTURE_BLOCK);
                // 블록의 **월드** 중심. `left`/`width`는 출력 픽셀이라, 축소 캡처(`zoom < 1.0`)에서는
                // 그대로 더하면 월드 중심이 아니라 축소된 화면의 절반이 된다(오른쪽·아래가 잘리고
                // 왼쪽·위에 검은 여백이 생긴다). 화면 픽셀을 배율로 나눠 월드로 환산한다
                // — `zoom == 1.0`(`(left + width/2) / 1.0`)이면 예전과 같은 값이다.
                let center = (
                    world.left as f32 + (left as f32 + width as f32 / 2.0) / zoom,
                    world.top as f32 + (top as f32 + height as f32 / 2.0) / zoom,
                );
                let camera = MapCamera::new_unclamped(center, zoom, width, height, world);
                let (block_image, _) = render_map(data, &camera, &mut resolver, &options);
                image.copy_from(&block_image, left as i32, top as i32);
            }
        }
        Ok((image.into_pixels(), out_w, out_h))
    }

    fn map_full_png_name(&self) -> String {
        let stem = self
            .maprender
            .data
            .as_ref()
            .and_then(|data| data.id.map(|id| format!("{id:09}")))
            .unwrap_or_else(|| "map".to_owned());
        format!("map-{stem}-full.png")
    }
}

/// 전체 맵 캡처의 출력 치수 `(width, height, zoom)`을 픽셀 예산 안에서 고른다.
fn full_capture_layout(world: wcr_core::map::MapRect) -> (u32, u32, f32) {
    let world_w = world.width().max(1) as u64;
    let world_h = world.height().max(1) as u64;
    let total = world_w.saturating_mul(world_h);
    let (mut out_w, mut out_h, mut zoom) = if total > CAPTURE_MAX_PIXELS {
        let scale = (CAPTURE_MAX_PIXELS as f64 / (world_w as f64 * world_h as f64)).sqrt();
        (
            ((world_w as f64 * scale).floor() as u64).max(1),
            ((world_h as f64 * scale).floor() as u64).max(1),
            scale,
        )
    } else {
        (world_w, world_h, 1.0_f64)
    };
    if out_w.saturating_mul(out_h) > CAPTURE_MAX_PIXELS {
        if out_w >= out_h {
            out_w = (CAPTURE_MAX_PIXELS / out_h).max(1);
            zoom = out_w as f64 / world_w as f64;
        } else {
            out_h = (CAPTURE_MAX_PIXELS / out_w).max(1);
            zoom = out_h as f64 / world_h as f64;
        }
    }
    let out_w = u32::try_from(out_w.min(u64::from(u32::MAX))).unwrap_or(u32::MAX);
    let out_h = u32::try_from(out_h.min(u64::from(u32::MAX))).unwrap_or(u32::MAX);
    let zoom = (zoom as f32).max(f32::MIN_POSITIVE);
    (out_w, out_h, zoom)
}

#[cfg(test)]
mod tests {
    use super::{MapRenderState, describe_map, hint_for, key_candidates};
    use std::collections::HashMap;
    use wcr_core::map::{Portal, PortalKind};

    /// 선택한 맵을 그린 상태 — 리비전 변화가 맵을 다시 읽지 않는지 본다.
    #[test]
    fn unrelated_revision_change_keeps_camera_and_sprite_cache() {
        use crate::{AppState, NodePath};

        let dir = std::env::temp_dir().join(format!("wcr-reload-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("임시 폴더");
        let path = dir.join("Map.wz");
        std::fs::write(&path, wcr_wz::testkit::sample_maprender_slice2_bytes())
            .expect("픽스처 쓰기");
        let mut state = AppState::empty();
        state.open_path(&path).expect("픽스처 열기");
        state.expand_all();
        state.ensure_tree_rows();
        let images: Vec<NodePath> = state
            .tree
            .rows()
            .iter()
            .filter(|row| {
                state
                    .document()
                    .is_some_and(|document| document.is_image_node(&row.path))
            })
            .map(|row| row.path.clone())
            .collect();
        for path in images {
            state.toggle(&path);
        }
        while state.ensure_expanded_images() {}
        state.expand_all();
        state.ensure_tree_rows();
        let row = state
            .tree
            .rows()
            .iter()
            .map(|row| row.path.clone())
            .find(|candidate| {
                state
                    .document()
                    .and_then(|document| document.node(candidate))
                    .is_some_and(|node| node.name == "100000001.img")
            })
            .expect("맵 이미지 행");
        state.select(&row);
        let context = egui::Context::default();
        state.refresh_maprender(&context, (40.0, 30.0));

        // 기준 이미지는 `/` 경로다(`NodePath::key()`의 `이름#색인`이 아니다).
        assert_eq!(state.maprender.base_image, "Map/Map1/100000001.img");
        let cached = state.maprender.cache.len();
        assert!(cached > 0);
        // `맞춤` 상태에서는 월드가 화면보다 작아 중심이 고정된다. 확대한 뒤 옮겨 둔다.
        {
            let camera = state.maprender.camera.as_mut().expect("카메라");
            camera.set_zoom(2.0);
            camera.set_center(10.0, 10.0);
        }
        state.maprender.playing = true;
        state.maprender.mark_dirty();

        // 무관한 이미지를 펼치거나 LRU가 축출된 것과 같은 리비전 변화.
        state.bump_document_revision();
        state.refresh_maprender(&context, (40.0, 30.0));

        // 맵을 다시 읽지 않았다: 카메라·재생·스프라이트 캐시가 그대로다.
        // (다시 읽으면 `load_map`이 카메라를 지워 `fit_all`(중심 30,20)로 돌아간다.)
        assert_eq!(
            state.maprender.camera.as_ref().expect("카메라").center(),
            (10.0, 10.0)
        );
        assert!((state.maprender.camera.as_ref().expect("카메라").zoom() - 2.0).abs() < 1e-6);
        assert!(state.maprender.playing);
        assert_eq!(state.maprender.cache.len(), cached);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn life_keys_fall_back_to_move_and_fly() {
        assert_eq!(
            key_candidates("Mob/0100100.img/stand/0"),
            vec![
                "Mob/0100100.img/stand/0".to_owned(),
                "Mob/0100100.img/move/0".to_owned(),
                "Mob/0100100.img/fly/0".to_owned(),
            ]
        );
        // 다른 키는 그대로 하나만 본다.
        assert_eq!(
            key_candidates("Map/Tile/ts.img/bsc/0"),
            vec!["Map/Tile/ts.img/bsc/0".to_owned()]
        );
    }

    #[test]
    fn portal_destination_falls_back_to_graph() {
        let portal = Portal {
            index: 3,
            name: Some("pt3".to_owned()),
            kind: PortalKind::Visible,
            x: 10,
            y: 20,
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
        };
        let state = MapRenderState {
            data: Some(wcr_core::map::MapData {
                portals: vec![portal],
                ..wcr_core::map::MapData::default()
            }),
            graph: vec![wcr_core::map::PortalGraph {
                portal_num: 3,
                target_map: 100_000_001,
            }],
            ..MapRenderState::default()
        };
        assert_eq!(state.portal_destination(0), Some(100_000_001));
        assert_eq!(state.portal_destination(1), None);
    }

    #[test]
    fn portal_hint_lists_destination_and_graph_targets() {
        let portal = Portal {
            index: 3,
            name: Some("pt3".to_owned()),
            kind: PortalKind::Visible,
            x: 10,
            y: 20,
            horizontal_impact: 0,
            vertical_impact: 0,
            h_range: 0,
            v_range: 0,
            to_map: Some(100_000_001),
            to_name: None,
            script: None,
            image: 0,
            enchant_portal: false,
            shown_at_minimap: false,
        };
        let mut names = HashMap::new();
        names.insert(100_000_001, "헤네시스".to_owned());
        let graph = vec![
            wcr_core::map::PortalGraph {
                portal_num: 3,
                target_map: 100_000_001,
            },
            wcr_core::map::PortalGraph {
                portal_num: 3,
                target_map: 100_000_002,
            },
            wcr_core::map::PortalGraph {
                portal_num: 4,
                target_map: 100_000_003,
            },
        ];
        let hint = hint_for(&portal, &graph, &names, &[]);
        assert!(hint.contains("#3 pt3"), "{hint}");
        assert!(hint.contains("→ 100000001 (헤네시스)"), "{hint}");
        // 이미 목적지인 맵은 Graph 목록에서 빼고, 다른 포탈의 연결은 넣지 않는다.
        assert!(hint.contains("Graph: 100000002"), "{hint}");
        assert!(!hint.contains("100000003"), "{hint}");

        // `999999999`는 목적지 없음 센티널이다(`sp`·스크립트 전용 포탈) — "마을 귀환"이 아니다.
        let mut sentinel = portal.clone();
        sentinel.to_map = Some(999_999_999);
        let hint = hint_for(&sentinel, &[], &names, &[]);
        assert!(!hint.contains("마을 귀환"), "{hint}");
        assert!(!hint.contains("→"), "{hint}");
        // 스크립트 전용 포탈은 스크립트만 남는다.
        let mut script = sentinel.clone();
        script.script = Some("pt_open".to_owned());
        let hint = hint_for(&script, &[], &names, &[]);
        assert!(hint.contains("script:pt_open"), "{hint}");

        // `Graph:` 대상에도 맵 이름을 붙인다(숫자만 보여 주지 않는다).
        let mut named = HashMap::new();
        named.insert(100_000_002, "커닝시티".to_owned());
        let hint = hint_for(&portal, &graph, &named, &[]);
        assert!(hint.contains("Graph: 100000002 (커닝시티)"), "{hint}");
    }

    #[test]
    fn area_name_is_the_fallback_for_unknown_maps() {
        let names = HashMap::new();
        let areas = vec![(100, "헤네시스".to_owned())];
        assert_eq!(describe_map(100_000_005, &names, &areas), " (헤네시스)");
        assert_eq!(describe_map(200_000_000, &names, &areas), "");
    }

    #[test]
    fn extreme_aspect_full_capture_never_exceeds_pixel_budget() {
        let wide = wcr_core::map::MapRect::new(0, 0, 2_000_000_000, 1);
        let (w, h, zoom) = super::full_capture_layout(wide);
        assert!(u64::from(w) * u64::from(h) <= super::CAPTURE_MAX_PIXELS);
        assert_eq!(h, 1);
        assert_eq!(w as u64, super::CAPTURE_MAX_PIXELS);
        assert!(zoom > 0.0 && zoom < 0.02);

        let tall = wcr_core::map::MapRect::new(0, 0, 1, 2_000_000_000);
        let (w, h, zoom) = super::full_capture_layout(tall);
        assert!(u64::from(w) * u64::from(h) <= super::CAPTURE_MAX_PIXELS);
        assert_eq!(w, 1);
        assert_eq!(h as u64, super::CAPTURE_MAX_PIXELS);
        assert!(zoom > 0.0 && zoom < 0.02);
    }

    #[test]
    fn uol_resolution_keeps_target_meta_and_supports_folder_and_cross_image_uol() {
        use super::{ImageOpener, Resolver};
        use crate::Document;
        use wcr_wz::{WzNode, WzValue};

        let dir = std::env::temp_dir().join(format!("wcr-map-uol-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("임시 폴더");
        let path = dir.join("Map.wz");
        std::fs::write(&path, wcr_wz::testkit::sample_maprender_slice2_bytes()).expect("쓰기");
        let document = Document::open(&path).expect("열기");

        let base_img = document
            .open_image_by_path("Map/Map1/_Canvas/100000001.img")
            .expect("샘플 캔버스 이미지");
        let sample_canvas = base_img
            .root
            .find_path("miniMap/canvas")
            .expect("canvas")
            .value
            .clone();

        let mut img_a = base_img.clone();
        img_a.name = "TestA.img".to_owned();
        img_a.root = WzNode::directory("TestA.img");

        let mut sub = WzNode::directory("sub");
        let mut target = WzNode::new("target", sample_canvas.clone());
        target.push(WzNode::new("origin", WzValue::Vector { x: 7, y: 9 }));
        target.push(WzNode::int("delay", 250));
        target.push(WzNode::int("z", 3));
        target.push(WzNode::int("a0", 200));
        target.push(WzNode::int("a1", 50));
        target.push(WzNode::int("blend", 1));
        sub.push(target);
        sub.push(WzNode::new("link", WzValue::Uol("target".to_owned())));
        img_a.root.push(sub);

        let mut stand = WzNode::directory("stand");
        let mut stand0 = WzNode::new("0", sample_canvas.clone());
        stand0.push(WzNode::int("delay", 180));
        stand.push(stand0);
        img_a.root.push(stand);
        img_a
            .root
            .push(WzNode::new("move", WzValue::Uol("stand".to_owned())));

        let mut cross = WzNode::directory("cross");
        let mut nested = WzNode::directory("nested");
        nested.push(WzNode::new(
            "0",
            WzValue::Uol("../../../TestB.img/deep/0".to_owned()),
        ));
        cross.push(nested);
        img_a.root.push(cross);

        let mut img_b = base_img;
        img_b.name = "TestB.img".to_owned();
        img_b.root = WzNode::directory("TestB.img");
        let mut deep = WzNode::directory("deep");
        let mut deep0 = WzNode::new("0", sample_canvas);
        deep0.push(WzNode::int("delay", 310));
        deep.push(deep0);
        img_b.root.push(deep);

        let mut cache = vec![
            ("Map/Map1/TestA.img".to_owned(), Some(img_a)),
            ("Map/Map1/TestB.img".to_owned(), Some(img_b)),
        ];
        let mut opener = ImageOpener {
            document: &document,
            base_image: "Map/Map1/100000001.img",
            cache: &mut cache,
        };

        // 1. 프레임 UOL은 대상 노드의 origin·delay·z·a0·a1·blend를 보존한다.
        let (frames, delays, _) =
            Resolver::collect(&mut opener, "Map/Map1/TestA.img", "sub/link", 0)
                .expect("프레임 UOL");
        assert_eq!(delays, vec![250]);
        assert_eq!(frames[0].origin, (7, 9));
        assert_eq!(frames[0].z, 3);
        assert_eq!(frames[0].alpha, 200);
        assert_eq!(frames[0].alpha_to, 50);
        assert!(frames[0].blend);

        // 2. 폴더 UOL(move -> stand)도 프레임 시퀀스를 푼다.
        let (_, move_delays, _) =
            Resolver::collect(&mut opener, "Map/Map1/TestA.img", "move", 0).expect("폴더 UOL");
        assert_eq!(move_delays, vec![180]);

        // 3. 다른 이미지 UOL은 이미지 내부 깊이(cross/nested)를 유지한다.
        let (resolved_path, resolved_inner) = opener
            .resolve_uol("Map/Map1/TestA.img", "cross/nested/0", 0)
            .expect("교차 UOL");
        assert_eq!(resolved_path, "Map/Map1/TestB.img");
        assert_eq!(resolved_inner, "deep/0");

        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn collect_portal_hints_includes_map_id_and_skips_invalid_targets() {
        use crate::AppState;

        let dir = std::env::temp_dir().join(format!("wcr-map-hints-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("임시 폴더");
        let path = dir.join("Map.wz");
        std::fs::write(&path, wcr_wz::testkit::sample_maprender_slice2_bytes()).expect("쓰기");
        let mut state = AppState::empty();
        state.open_path(&path).expect("열기");
        let document = state.document().expect("문서");

        let make_portal = |index, to_map| Portal {
            index,
            name: None,
            kind: PortalKind::Visible,
            x: 0,
            y: 0,
            horizontal_impact: 0,
            vertical_impact: 0,
            h_range: 0,
            v_range: 0,
            to_map,
            to_name: None,
            script: None,
            image: 0,
            enchant_portal: false,
            shown_at_minimap: false,
        };
        let data = wcr_core::map::MapData {
            id: Some(100_000_000),
            portals: vec![
                make_portal(0, Some(0)),
                make_portal(1, Some(-5)),
                make_portal(2, Some(super::NO_DESTINATION_MAP)),
            ],
            ..wcr_core::map::MapData::default()
        };
        let (_hints, _areas, names, _graph) = state.collect_portal_hints(document, &data);
        assert_eq!(
            names.get(&100_000_000).map(String::as_str),
            Some("헤네시스")
        );
        assert!(!names.contains_key(&0));
        assert!(!names.contains_key(&-5));
        assert!(!names.contains_key(&super::NO_DESTINATION_MAP));

        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn render_full_map_handles_oversized_world_below_min_zoom() {
        use crate::AppState;

        let mut state = AppState::empty();
        let data = wcr_core::map::MapData {
            vrect: wcr_core::map::MapRect::new(-100_000, -100_000, 100_000, 100_000),
            ..wcr_core::map::MapData::default()
        };
        let (pixels, out_w, out_h) = state.render_full_map(&data).expect("전체 맵 렌더");
        assert!(out_w > 0 && out_h > 0);
        assert!(u64::from(out_w) * u64::from(out_h) <= super::CAPTURE_MAX_PIXELS);
        assert_eq!(pixels.len(), out_w as usize * out_h as usize * 4);
    }
}
