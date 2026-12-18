//! 맵 데이터 모델 (MAP-02) — 원본 `MapData.cs`(1,780줄)의 읽기 부분.
//!
//! `Map/Map{0..9}/<9자리>.img` 한 장을 [`MapData::from_node`]로 읽는다. 스프라이트(그림)는 여기서
//! 읽지 않고 **참조 키**만 만든다([`items::Back::sprite_key`] 등). 실제 픽셀 해석은 앱이
//! WZ에서 캔버스를 열어 하고(`_outlink`/`_inlink` 포함), 합성은 `wcr-render::map`이 한다.
//!
//! ```text
//! MapData
//!   info   VRLeft·VRTop·VRRight·VRBottom, bgm, link, town, fly, swim, mapMark, fieldLimit …
//!   miniMap  canvas(_outlink) · width · height · centerX · centerY · mag
//!   back    bS · ani · no · x,y · cx,cy · rx,ry · type · front · f · a · screenMode …
//!   0..7    info/tS · tile(u,no,x,y,zM) · obj(oS,l0,l1,l2,x,y,z,f,hide,light)
//!   foothold <층>/<그룹>/<id>  x1,y1,x2,y2 · prev · next · piece
//!   life    type(m/n) · id · x,y · fh · f · hide · mobTime · cy · rx0,rx1
//!   portal  pn · pt · x,y · tm · tn · script · image · horizontalImpact …
//!   ladderRope x · y1,y2 · l · uf · page
//! ```
//!
//! # 원본과 같은 점
//!
//! * `info`가 없는 맵은 빈 모델 + 경고다(원본은 예외를 던진다 — 앱이 죽지 않게 바꿨다).
//! * `info/link`가 있으면 그 맵을 대신 읽어야 한다는 사실만 남기고, 따라가는 일은 호출자 몫이다
//!   ([`MapData::linked_image_path`]가 경로를 만든다).
//! * 층(`0..7`)마다 `tile`은 `info/tS`가 있을 때만 읽는다(원본 `LoadLayer`와 같다).
//! * 발판 좌표는 x1==x2면 수직, y1==y2면 수평, x1>x2면 뒤집힘이다(원본 `FootholdItem`).
//! * VR 사각형이 비어 있으면(0,0,0,0) 발판·사다리를 합쳐 지도 크기를 만든다
//!   (원본 `CalcMapSize`: 위로 250, 아래로 200 여유).
//!
//! # 조건부 표시·특수 데이터 (이슈 #38 S1, ADR 0017)
//!
//! `back/backTags`, `obj/{tags,quest,questex,event}`, `particle/{tags,quest}`는 항목마다
//! [`DisplayCondition`]·[`ObjEvent`]로, `skyWhale`·`illuminantCluster`·`ToolTip`·`effect`는
//! [`MapData`]의 목록으로 읽는다. 맵 이미지 밖의 툴팁 설명·지역 BGM·NPC 조건은 앱이 노드를 넘긴다
//! ([`MapData::attach_tooltip_texts`]·[`MapData::attach_bgm_regions`]·[`NpcDisplayInfo`]).
//! 판정은 [`PatchVisibility`](S2a, ADR 0018)가 한다. 원본은 `seat`·`rectInfo`를 읽지 않으므로 여기서도 읽지 않는다.

pub mod condition;
pub mod field;
pub mod foothold;
pub mod graph;
pub mod items;
pub mod life_ai;
pub mod minimap;
pub mod particle;
pub mod special;
pub mod visibility;
pub mod worldmap;

use wcr_wz::{WzImage, WzNode, WzValue};

pub use condition::{DisplayCondition, QuestCondition, QuestExCondition};
pub use field::{
    Foothold, FootholdGroup, LadderRope, Life, LifeKind, Light2D, MapLight, Particle,
    ParticlePlacement, Portal, PortalKind, Reactor,
};
pub use foothold::{FootholdGraph, LadderExit, LadderRide, blocking_contact, intersection_time};
pub use graph::{PortalGraph, area_code_of, area_codes, area_name, graph_portals};
pub use items::{Back, Obj, ObjEvent, ObjMotion, ObjMoveNode, Tile, TileMode};
pub use life_ai::{LifeAnimation, LifeController, LifeMotion, LifePose, LifeSimulation};
pub use minimap::{MiniMapInfo, SpriteRef};
pub use particle::{ParticleDesc, ParticleInstance, ParticleSystem};
pub use special::{
    BgmRegion, DateRange, IlluminantCluster, MapEvent, MapEventKind, NpcCondition, NpcDisplayInfo,
    SkyWhale, Tooltip, TooltipText, npc_conditions,
};
pub use visibility::{ANY_QUEST_STATE, PatchVisibility};
pub use worldmap::{WorldMapImage, WorldMapLink, WorldMapSpot};

use crate::chara::value::{read_int, value_text};

/// 월드 좌표 사각형(원본 `Microsoft.Xna.Framework.Rectangle`에 대응).
///
/// 원본은 `Rectangle`을 쓰지만 여기서는 경계를 명시한 `left/top/right/bottom`으로 둔다
/// (음수 폭 사고를 구조로 막는다).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct MapRect {
    /// 왼쪽 x.
    pub left: i32,
    /// 위쪽 y.
    pub top: i32,
    /// 오른쪽 x(경계 포함).
    pub right: i32,
    /// 아래쪽 y(경계 포함).
    pub bottom: i32,
}

impl MapRect {
    /// 사각형을 만든다.
    #[must_use]
    pub const fn new(left: i32, top: i32, right: i32, bottom: i32) -> Self {
        Self {
            left,
            top,
            right,
            bottom,
        }
    }

    /// 폭(음수면 0).
    #[must_use]
    pub fn width(self) -> i32 {
        self.right.saturating_sub(self.left).max(0)
    }

    /// 높이(음수면 0).
    #[must_use]
    pub fn height(self) -> i32 {
        self.bottom.saturating_sub(self.top).max(0)
    }

    /// 폭과 높이가 모두 0인가(원본 `Rectangle.IsEmpty` = `width == 0 && height == 0`).
    ///
    /// 수평 발판(`y1 == y2`)은 높이가 0이지만 **비어 있지 않다** — 합집합에서 빠지면 지도
    /// 크기가 발판 하나로 줄어든다.
    #[must_use]
    pub fn is_empty(self) -> bool {
        self.width() == 0 && self.height() == 0
    }

    /// 중심.
    #[must_use]
    pub fn center(self) -> (f32, f32) {
        (
            (self.left as f32 + self.right as f32) / 2.0,
            (self.top as f32 + self.bottom as f32) / 2.0,
        )
    }

    /// 두 사각형을 합친다(빈 사각형은 무시).
    #[must_use]
    pub fn union(self, other: Self) -> Self {
        if self.is_empty() {
            return other;
        }
        if other.is_empty() {
            return self;
        }
        Self {
            left: self.left.min(other.left),
            top: self.top.min(other.top),
            right: self.right.max(other.right),
            bottom: self.bottom.max(other.bottom),
        }
    }

    /// 점을 포함하는가.
    #[must_use]
    pub fn contains(self, x: i32, y: i32) -> bool {
        x >= self.left && x <= self.right && y >= self.top && y <= self.bottom
    }
}

/// 한 층(`0..7`)의 타일·오브젝트.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Layer {
    /// 층 번호(0~7).
    pub level: u8,
    /// 타일 세트 이름(`info/tS`).
    pub tile_set: Option<String>,
    /// 타일.
    pub tiles: Vec<Tile>,
    /// 오브젝트.
    pub objects: Vec<Obj>,
}

impl Layer {
    /// 타일의 스프라이트 키(`Map/Tile/<tS>.img/<u>/<no>`).
    ///
    /// 타일 세트 이름이 없으면 타일도 렌더하지 않는다(원본 `LoadLayer`가 `tS` 없이 타일을
    /// 읽지 않는 것과 같은 결과).
    #[must_use]
    pub fn tile_sprite_key(&self, tile: &Tile) -> Option<String> {
        let set = self.tile_set.as_deref().filter(|set| !set.is_empty())?;
        let u = tile.u.as_deref().filter(|u| !u.is_empty())?;
        let no = tile.no.as_deref().filter(|no| !no.is_empty())?;
        Some(format!("Map/Tile/{set}.img/{u}/{no}"))
    }
}

/// 맵 하나(원본 `MapData`의 기본 정보 + 씬 구성).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct MapData {
    /// 맵 ID(이미지 이름 `123456789.img`에서 읽는다).
    pub id: Option<i32>,
    /// 이미지 이름(원본 `Name`).
    pub name: String,
    /// `info/link` — 이 ID의 맵 데이터를 대신 읽어야 한다.
    pub link: Option<i32>,
    /// `VRLeft/VRTop/VRRight/VRBottom`(없으면 빈 사각형).
    pub vrect: MapRect,
    /// `info/bgm`.
    pub bgm: Option<String>,
    /// `info/mapMark`.
    pub map_mark: Option<String>,
    /// `info/town`.
    pub town: bool,
    /// `info/fly`.
    pub can_fly: bool,
    /// `info/swim`.
    pub can_swim: bool,
    /// `info/returnMap`.
    pub return_map: Option<i32>,
    /// `info/forcedReturn`.
    pub forced_return: Option<i32>,
    /// `info/hideMinimap`.
    pub hide_minimap: bool,
    /// `info/fieldLimit`.
    pub field_limit: i32,
    /// `info/fieldScript`.
    pub field_script: Option<String>,
    /// 미니맵(없으면 `None`).
    pub mini_map: Option<MiniMapInfo>,
    /// 배경(앞·뒤 모두 — [`Back::is_front`]로 가른다).
    pub backs: Vec<Back>,
    /// 층 8개(항상 8개 — 없는 층은 빈 층).
    pub layers: Vec<Layer>,
    /// 발판 그룹.
    pub footholds: Vec<FootholdGroup>,
    /// 몹·NPC 배치.
    pub life: Vec<Life>,
    /// 포탈.
    pub portals: Vec<Portal>,
    /// 사다리·줄.
    pub ladder_ropes: Vec<LadderRope>,
    /// 반응기.
    pub reactors: Vec<Reactor>,
    /// 파티클 배치.
    pub particles: Vec<Particle>,
    /// 조명(없으면 `None`).
    pub light: Option<MapLight>,
    /// `skyWhale/*`.
    pub sky_whales: Vec<SkyWhale>,
    /// `illuminantCluster/*`(자식이 있는 노드만).
    pub illuminant_clusters: Vec<IlluminantCluster>,
    /// `ToolTip/<i>`(설명은 [`MapData::attach_tooltip_texts`]가 붙인다).
    pub tooltips: Vec<Tooltip>,
    /// `effect/*` 맵 이벤트.
    pub map_events: Vec<MapEvent>,
    /// 지역 BGM — `from_node`는 비워 두고 [`MapData::attach_bgm_regions`]가 채운다.
    pub bgm_regions: Vec<BgmRegion>,
    /// 파싱 중 남긴 진단(정보 없음, 이상한 값).
    pub warnings: Vec<String>,
}

impl MapData {
    /// 이미지 노드 하나를 읽는다. 실패해도 기본값 + 경고를 돌려준다(앱이 죽지 않게).
    #[must_use]
    pub fn from_node(node: &WzNode) -> Self {
        let mut data = Self {
            name: node.name.clone(),
            vrect: MapRect::default(),
            layers: (0..8)
                .map(|level| Layer {
                    level,
                    ..Layer::default()
                })
                .collect(),
            ..Self::default()
        };
        data.id = parse_map_id(&node.name);

        let Some(info) = node.find("info") else {
            data.warnings
                .push("info 노드가 없다 — 맵 정보 없이 지도만 읽는다".to_owned());
            data.read_world(node);
            return data;
        };
        data.read_info(info);
        data.read_world(node);
        data
    }

    /// 열어 둔 이미지 하나를 읽는다.
    #[must_use]
    pub fn from_image(image: &WzImage) -> Self {
        Self::from_node(&image.root)
    }

    fn read_info(&mut self, info: &WzNode) {
        self.vrect = MapRect::new(
            int_of(info.find("VRLeft")).unwrap_or(0),
            int_of(info.find("VRTop")).unwrap_or(0),
            int_of(info.find("VRRight")).unwrap_or(0),
            int_of(info.find("VRBottom")).unwrap_or(0),
        );
        self.bgm = text_of(info.find("bgm"));
        self.map_mark = text_of(info.find("mapMark"));
        self.link = int_of(info.find("link"));
        self.town = flag_of(info.find("town"));
        self.can_fly = flag_of(info.find("fly"));
        self.can_swim = flag_of(info.find("swim"));
        self.return_map = int_of(info.find("returnMap"));
        self.forced_return = int_of(info.find("forcedReturn"));
        self.hide_minimap = flag_of(info.find("hideMinimap"));
        self.field_limit = int_of(info.find("fieldLimit")).unwrap_or(0);
        self.field_script = text_of(info.find("fieldScript"));
    }

    fn read_world(&mut self, node: &WzNode) {
        if let Some(mini) = node.find("miniMap") {
            self.mini_map = Some(MiniMapInfo::from_node(mini));
        }
        if let Some(back) = node.find("back") {
            for (sequence, item) in back.children.iter().enumerate() {
                self.backs.push(Back::from_node(item, sequence));
            }
        }
        for level in 0..8_u8 {
            let Some(layer_node) = node.find(&level.to_string()) else {
                continue;
            };
            let layer = &mut self.layers[usize::from(level)];
            layer.tile_set = layer_node
                .find("info")
                .and_then(|info| text_of(info.find("tS")))
                .filter(|set| !set.is_empty());
            if let Some(tile_node) = layer_node.find("tile")
                && layer.tile_set.is_some()
            {
                for (sequence, item) in tile_node.children.iter().enumerate() {
                    layer.tiles.push(Tile::from_node(item, sequence));
                }
            }
            if let Some(obj_node) = layer_node.find("obj") {
                for (sequence, item) in obj_node.children.iter().enumerate() {
                    layer.objects.push(Obj::from_node(item, sequence));
                }
            }
        }
        if let Some(foothold) = node.find("foothold") {
            let mut layers: Vec<(u8, &WzNode)> = Vec::new();
            for layer_node in &foothold.children {
                match layer_node.name.parse::<u8>() {
                    Ok(level) => layers.push((level, layer_node)),
                    Err(_) => self.warnings.push(format!(
                        "foothold 층 이름이 올바른 숫자가 아니다: {}",
                        layer_node.name
                    )),
                }
            }
            layers.sort_by_key(|(level, _)| *level);
            let mut group_index = 0_u32;
            for (level, layer_node) in layers {
                for group in &layer_node.children {
                    let mut footholds = Vec::new();
                    for item in &group.children {
                        footholds.push(Foothold::from_node(item, level, group_index));
                    }
                    self.footholds.push(FootholdGroup {
                        index: group_index,
                        layer: level,
                        footholds,
                    });
                    group_index = group_index.saturating_add(1);
                }
            }
        }
        if let Some(life) = node.find("life") {
            // 최신 데이터는 `isCategory`로 한 단계 더 감싼다(원본 `LoadLife`).
            let is_category = int_of(life.find("isCategory")).unwrap_or(0) != 0;
            let mut sequence = 0_usize;
            let is_metadata =
                |item: &WzNode| item.name == "isCategory" || !matches!(item.value, WzValue::None);
            if is_category {
                for category in &life.children {
                    if is_metadata(category) {
                        continue;
                    }
                    for item in &category.children {
                        if is_metadata(item) {
                            continue;
                        }
                        let mut entry = Life::from_node(item, sequence);
                        entry.index = u32::try_from(sequence).unwrap_or(u32::MAX);
                        self.life.push(entry);
                        sequence = sequence.saturating_add(1);
                    }
                }
            } else {
                for item in &life.children {
                    if is_metadata(item) {
                        continue;
                    }
                    self.life.push(Life::from_node(item, sequence));
                    sequence = sequence.saturating_add(1);
                }
            }
        }
        if let Some(reactor) = node.find("reactor") {
            for (sequence, item) in reactor.children.iter().enumerate() {
                self.reactors.push(Reactor::from_node(item, sequence));
            }
        }
        if let Some(particle) = node.find("particle") {
            for item in &particle.children {
                self.particles.push(Particle::from_node(item));
            }
        }
        if let Some(light) = node.find("light") {
            self.light = Some(MapLight::from_node(light));
        }
        if let Some(portal) = node.find("portal") {
            for (sequence, item) in portal.children.iter().enumerate() {
                self.portals.push(Portal::from_node(item, sequence));
            }
        }
        if let Some(ladder) = node.find("ladderRope") {
            for (sequence, item) in ladder.children.iter().enumerate() {
                self.ladder_ropes
                    .push(LadderRope::from_node(item, sequence));
            }
        }
        if let Some(whales) = node.find_last("skyWhale") {
            self.sky_whales = whales.children.iter().map(SkyWhale::from_node).collect();
        }
        if let Some(clusters) = node.find_last("illuminantCluster") {
            self.illuminant_clusters = clusters
                .children
                .iter()
                .filter(|cluster| !cluster.children.is_empty())
                .map(IlluminantCluster::from_node)
                .collect();
        }
        if let Some(tooltips) = node.find_last("ToolTip") {
            self.tooltips = Tooltip::list_from_node(tooltips);
        }
        if let Some(effect) = node.find_last("effect") {
            self.map_events = MapEvent::list_from_node(effect);
        }
    }

    /// 툴팁 설명 노드 경로 — **링크 전 원래 맵 ID**, 0 채움 없음
    /// (원본 `"String/ToolTipHelp.img/Mapobject/" + this.ID`).
    #[must_use]
    pub fn tooltip_text_path(map_id: i32) -> String {
        format!("String/ToolTipHelp.img/Mapobject/{map_id}")
    }

    /// `Mapobject/<맵ID>` 노드의 `<i>/{Title,Desc,ItemEU}`를 같은 번호의 툴팁에 붙인다.
    pub fn attach_tooltip_texts(&mut self, mapobject: &WzNode) {
        for tooltip in &mut self.tooltips {
            tooltip.text =
                mapobject
                    .find_last(&tooltip.index.to_string())
                    .map(|desc| TooltipText {
                        title: text_of(desc.find_last("Title")),
                        desc: text_of(desc.find_last("Desc")),
                        item_eu: text_of(desc.find_last("ItemEU")),
                    });
        }
    }

    /// 지역 BGM을 쓰는 맵인가(원본 `ID / 100 == 9932670` — 차원의 탑).
    #[must_use]
    pub const fn uses_bgm_regions(map_id: i32) -> bool {
        map_id / 100 == 9_932_670
    }

    /// 지역 BGM 노드 후보 경로(앞에서부터 찾는다). 해당 맵이 아니면 빈 목록.
    #[must_use]
    pub fn bgm_region_paths(map_id: i32) -> Vec<String> {
        if !Self::uses_bgm_regions(map_id) {
            return Vec::new();
        }
        ["DimensionTower", "reverseDimensionTower"]
            .iter()
            .map(|tower| format!("Etc/MinigameClient.img/{tower}/fieldList/{map_id}/bgmRegions"))
            .collect()
    }

    /// `bgmRegions` 노드를 읽어 [`MapData::bgm_regions`]를 바꾼다.
    pub fn attach_bgm_regions(&mut self, bgm_regions: &WzNode) {
        self.bgm_regions = BgmRegion::list_from_node(bgm_regions);
    }

    /// 지도 경계 — VR 사각형이 있으면 그것, 없으면 발판·사다리로 계산한다
    /// (원본 `CalcMapSize`).
    #[must_use]
    pub fn bounds(&self) -> MapRect {
        if self.vrect.width() > 0 && self.vrect.height() > 0 {
            return self.vrect;
        }
        let mut rect = MapRect::default();
        for group in &self.footholds {
            for foothold in &group.footholds {
                rect = rect.union(foothold.area());
            }
        }
        if !rect.is_empty() {
            rect.top = rect.top.saturating_sub(250);
            rect.bottom = rect.bottom.saturating_add(200);
        }
        for rope in &self.ladder_ropes {
            rect = rect.union(MapRect::new(
                rope.x,
                rope.y1.min(rope.y2),
                rope.x.saturating_add(1),
                rope.y1.max(rope.y2),
            ));
        }
        rect
    }

    /// `info/link`가 가리키는 맵 이미지의 경로(`Map/Map{0..9}/<9자리>.img`).
    ///
    /// 문서를 `DATA/Map` 폴더로 연 경우의 경로다. 원본 `FindMapByID`는 `DATA` 루트 기준으로
    /// `Map/Map/Map{0..9}/<9자리>.img`를 찾으므로, 실제로는 [`MapData::linked_image_candidates`]로
    /// 문서 배치에 맞는 것을 고른다.
    #[must_use]
    pub fn linked_image_path(id: i32) -> String {
        let directory = id / 100_000_000;
        format!("Map/Map{directory}/{id:09}.img")
    }

    /// `info/link` 대상의 후보 경로(문서를 어디서 열었는지에 따라 앞부분이 다르다).
    ///
    /// 원본 `FindMapByID`는 WZ 루트(`DATA`) 기준 `Map/Map/Map{d}/<id>.img`를 찾는다. 우리 앱은
    /// `DATA/Map` 폴더, 맵 그룹 폴더(`Map/Map/Map1`)를 문서 루트로 열 수도 있으므로 앞 조각을
    /// 하나씩 떼어 본다(스프라이트 키 해석기와 같은 규칙 — ADR 0015 D4).
    #[must_use]
    pub fn linked_image_candidates(id: i32) -> Vec<String> {
        if id < 0 {
            return Vec::new();
        }
        let directory = id / 100_000_000;
        vec![
            format!("Map/Map/Map{directory}/{id:09}.img"),
            format!("Map/Map{directory}/{id:09}.img"),
            format!("Map{directory}/{id:09}.img"),
            format!("{id:09}.img"),
        ]
    }

    /// 배경 중 뒤쪽(층보다 먼저 그리는 것).
    pub fn back_backs(&self) -> impl Iterator<Item = &Back> {
        self.backs.iter().filter(|back| !back.is_front)
    }

    /// 배경 중 앞쪽(층보다 나중에 그리는 것).
    pub fn front_backs(&self) -> impl Iterator<Item = &Back> {
        self.backs.iter().filter(|back| back.is_front)
    }

    /// 배경·오브젝트·파티클(부모와 배치)의 표시 조건을 모두 돈다(조건 없는 항목 포함).
    pub fn conditions(&self) -> impl Iterator<Item = &DisplayCondition> {
        self.backs
            .iter()
            .map(|back| &back.condition)
            .chain(
                self.layers
                    .iter()
                    .flat_map(|layer| layer.objects.iter().map(|obj| &obj.condition)),
            )
            .chain(self.particles.iter().flat_map(|particle| {
                std::iter::once(&particle.condition).chain(
                    particle
                        .placements
                        .iter()
                        .map(|placement| &placement.condition),
                )
            }))
    }

    /// 이 맵에 쓰인 태그 이름(정렬·중복 제거) — 옵션 창의 태그 토글 목록.
    #[must_use]
    pub fn condition_tags(&self) -> Vec<String> {
        let tags: std::collections::BTreeSet<&str> = self
            .conditions()
            .flat_map(|condition| condition.tags.iter().map(String::as_str))
            .filter(|tag| !tag.is_empty())
            .collect();
        tags.into_iter().map(str::to_owned).collect()
    }

    /// 사람이 읽는 요약(진단·골든).
    #[must_use]
    pub fn summary_lines(&self) -> Vec<String> {
        let mut lines = Vec::new();
        lines.push(format!(
            "name={} id={:?} link={:?}",
            self.name, self.id, self.link
        ));
        lines.push(format!(
            "vrect={:?} bounds={:?} town={} fly={} swim={} bgm={:?} mark={:?}",
            self.vrect,
            self.bounds(),
            self.town,
            self.can_fly,
            self.can_swim,
            self.bgm,
            self.map_mark
        ));
        match &self.mini_map {
            Some(mini) => lines.push(format!(
                "minimap={}x{} center=({},{}) mag={} canvas={:?}",
                mini.width, mini.height, mini.center_x, mini.center_y, mini.mag, mini.canvas
            )),
            None => lines.push("minimap=none".to_owned()),
        }
        let back_total = self.backs.len();
        let front_total = self.front_backs().count();
        lines.push(format!(
            "back={back_total}(front={front_total}) portals={} life={} foothold_groups={} footholds={} ladder_ropes={} reactors={} particles={} lights={}",
            self.portals.len(),
            self.life.len(),
            self.footholds.len(),
            self.footholds.iter().map(|g| g.footholds.len()).sum::<usize>(),
            self.ladder_ropes.len(),
            self.reactors.len(),
            self.particles.iter().map(|p| p.placements.len()).sum::<usize>(),
            self.light.as_ref().map_or(0, |light| light.lights.len())
        ));
        for layer in &self.layers {
            if layer.tiles.is_empty() && layer.objects.is_empty() {
                continue;
            }
            lines.push(format!(
                "layer{}: tS={:?} tiles={} objs={}",
                layer.level,
                layer.tile_set,
                layer.tiles.len(),
                layer.objects.len()
            ));
        }
        // 새 데이터가 있을 때만 한 줄 — 기존 맵 요약 골든을 바꾸지 않는다.
        let conditioned = self
            .conditions()
            .filter(|condition| !condition.is_empty())
            .count();
        let obj_events: usize = self
            .layers
            .iter()
            .flat_map(|layer| layer.objects.iter())
            .map(|obj| obj.events.len())
            .sum();
        if conditioned
            + obj_events
            + self.sky_whales.len()
            + self.illuminant_clusters.len()
            + self.tooltips.len()
            + self.map_events.len()
            + self.bgm_regions.len()
            > 0
        {
            lines.push(format!(
                "specials: conditioned={conditioned} obj_events={obj_events} whales={} clusters={} tooltips={} map_events={} bgm_regions={}",
                self.sky_whales.len(),
                self.illuminant_clusters.len(),
                self.tooltips.len(),
                self.map_events.len(),
                self.bgm_regions.len()
            ));
        }
        for warning in &self.warnings {
            lines.push(format!("warning: {warning}"));
        }
        lines
    }
}

/// 이미지 이름에서 맵 ID를 읽는다(원본 `LoadIDOrName`의 `(\d{9})\.img`).
#[must_use]
pub fn parse_map_id(name: &str) -> Option<i32> {
    let stem = name.strip_suffix(".img").unwrap_or(name);
    if stem.len() != 9 || !stem.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    stem.parse().ok()
}

/// 정수(정수 타입이거나 숫자 문자열 — 원본 `GetValueEx<int>`의 문자열 변환).
#[must_use]
pub(crate) fn int_of(node: Option<&WzNode>) -> Option<i32> {
    let node = node?;
    read_int(node).or_else(|| text_of(Some(node))?.trim().parse().ok())
}

/// 실수(실수 타입이거나 숫자 문자열 — 원본 `GetValueEx<float>`).
///
/// 문자열은 정수만이 아니라 `"0.75"` 같은 소수도 받는다(원본은 `float.Parse`를 쓴다).
#[must_use]
pub(crate) fn float_of(node: Option<&WzNode>) -> Option<f32> {
    let node = node?;
    let value = match &node.value {
        WzValue::Float(value) => Some(*value),
        WzValue::Double(value) => Some(*value as f32),
        _ => text_of(Some(node))
            .and_then(|text| text.trim().parse::<f32>().ok())
            .or_else(|| int_of(Some(node)).map(|value| value as f32)),
    }?;
    value.is_finite().then_some(value)
}

/// 부호 없는 32비트 정수 — ARGB 색처럼 알파가 `>= 0x80`인 값을 `i32`를 거치지 않고 읽는다.
///
/// `int_of`(`i32`)로 읽으면 `0x8000_0000..=0xFFFF_FFFF` 범위의 `UInt`/`Long`/10진 문자열이
/// 변환 실패로 조용히 버려진다(원본 `GetValueEx<uint>`는 그대로 받는다).
#[must_use]
pub(crate) fn uint_of(node: Option<&WzNode>) -> Option<u32> {
    let node = node?;
    match &node.value {
        WzValue::Int(value) => Some(*value as u32),
        WzValue::Short(value) => Some(i32::from(*value) as u32),
        WzValue::UInt(value) => Some(*value),
        WzValue::Long(value) => u32::try_from(*value)
            .ok()
            .or_else(|| i32::try_from(*value).ok().map(|signed| signed as u32)),
        WzValue::Bool(value) => Some(u32::from(*value)),
        WzValue::String(text) => parse_uint_text(text),
        _ => None,
    }
}

/// 숫자 문자열을 `u32`로 읽는다(10진·`0x` 16진, 음수는 2의 보수로 본다).
fn parse_uint_text(text: &str) -> Option<u32> {
    let text = text.trim();
    if let Some(hex) = text.strip_prefix("0x").or_else(|| text.strip_prefix("0X")) {
        return u32::from_str_radix(hex, 16).ok();
    }
    text.parse::<u32>().ok().or_else(|| {
        text.parse::<i64>()
            .ok()
            .and_then(|value| i32::try_from(value).ok())
            .map(|signed| signed as u32)
    })
}

/// 문자열(정수·실수도 원본 `GetValueEx<string>`처럼 문자열로 바꾼다).
#[must_use]
pub(crate) fn text_of(node: Option<&WzNode>) -> Option<String> {
    let node = node?;
    if matches!(
        node.value,
        WzValue::None | WzValue::Image(_) | WzValue::MsImage(_)
    ) {
        return None;
    }
    value_text(node)
}

/// 불리언(원본 `GetValueEx<bool>`; 정수·문자열도 받는다).
#[must_use]
pub(crate) fn flag_of(node: Option<&WzNode>) -> bool {
    let Some(node) = node else {
        return false;
    };
    match &node.value {
        WzValue::Bool(value) => *value,
        _ => int_of(Some(node)).is_some_and(|value| value != 0),
    }
}

#[cfg(test)]
mod tests {
    use wcr_wz::WzNode;

    use super::{MapData, MapEventKind, MapRect, parse_map_id};

    fn synthetic_map() -> WzNode {
        let mut root = WzNode::directory("");
        let mut info = WzNode::directory("info");
        info.push(WzNode::int("VRLeft", -100));
        info.push(WzNode::int("VRTop", -50));
        info.push(WzNode::int("VRRight", 900));
        info.push(WzNode::int("VRBottom", 400));
        info.push(WzNode::string("bgm", "Bgm00/GoPicnic"));
        info.push(WzNode::int("town", 1));
        info.push(WzNode::string("mapMark", "henesys"));
        root.push(info);

        let mut mini = WzNode::directory("miniMap");
        mini.push(WzNode::int("width", 100));
        mini.push(WzNode::int("height", 60));
        mini.push(WzNode::int("centerX", 10));
        mini.push(WzNode::int("centerY", -20));
        mini.push(WzNode::int("mag", 4));
        let mut canvas = WzNode::new("canvas", wcr_wz::WzValue::Canvas(canvas_stub()));
        canvas.push(WzNode::string(
            "_outlink",
            "Map/Map/Map1/_Canvas/1.img/miniMap/canvas",
        ));
        mini.push(canvas);
        root.push(mini);

        let mut back = WzNode::directory("back");
        let mut back0 = WzNode::directory("0");
        back0.push(WzNode::string("bS", "grassySoil"));
        back0.push(WzNode::string("no", "3"));
        back0.push(WzNode::int("type", 1));
        back0.push(WzNode::int("x", -48));
        back0.push(WzNode::int("y", -109));
        back0.push(WzNode::int("rx", -1));
        back0.push(WzNode::int("ry", -2));
        back0.push(WzNode::int("cx", 1200));
        back0.push(WzNode::int("a", 200));
        back.push(back0);
        let mut front = WzNode::directory("9");
        front.push(WzNode::string("bS", "tree"));
        front.push(WzNode::int("no", 2));
        front.push(WzNode::int("front", 1));
        back.push(front);
        root.push(back);

        let mut layer0 = WzNode::directory("0");
        let mut layer_info = WzNode::directory("info");
        layer_info.push(WzNode::string("tS", "woodMarble"));
        layer0.push(layer_info);
        let mut tile = WzNode::directory("tile");
        let mut tile0 = WzNode::directory("3");
        tile0.push(WzNode::int("x", 100));
        tile0.push(WzNode::int("y", 200));
        tile0.push(WzNode::string("u", "bsc"));
        tile0.push(WzNode::int("no", 1));
        tile.push(tile0);
        layer0.push(tile);
        let mut obj = WzNode::directory("obj");
        let mut obj0 = WzNode::directory("0");
        obj0.push(WzNode::string("oS", "acc1"));
        obj0.push(WzNode::string("l0", "grassySoil"));
        obj0.push(WzNode::string("l1", "artificiality"));
        obj0.push(WzNode::string("l2", "3"));
        obj0.push(WzNode::int("x", 1499));
        obj0.push(WzNode::int("y", 309));
        obj0.push(WzNode::int("z", 1));
        obj0.push(WzNode::int("f", 1));
        obj.push(obj0);
        layer0.push(obj);
        root.push(layer0);
        root.push(WzNode::directory("7"));

        let mut foothold = WzNode::directory("foothold");
        let mut fh_layer = WzNode::directory("0");
        let mut group = WzNode::directory("44");
        let mut fh = WzNode::directory("1");
        fh.push(WzNode::int("x1", 10));
        fh.push(WzNode::int("y1", 20));
        fh.push(WzNode::int("x2", 110));
        fh.push(WzNode::int("y2", 20));
        fh.push(WzNode::int("prev", 0));
        fh.push(WzNode::int("next", 2));
        group.push(fh);
        fh_layer.push(group);
        foothold.push(fh_layer);
        root.push(foothold);

        let mut life = WzNode::directory("life");
        let mut npc = WzNode::directory("1");
        npc.push(WzNode::string("type", "n"));
        npc.push(WzNode::string("id", "1300007"));
        npc.push(WzNode::int("x", 40));
        npc.push(WzNode::int("y", 50));
        npc.push(WzNode::int("fh", 1));
        npc.push(WzNode::int("f", 1));
        life.push(npc);
        let mut mob = WzNode::directory("2");
        mob.push(WzNode::string("type", "m"));
        mob.push(WzNode::string("id", "100100"));
        mob.push(WzNode::int("x", 60));
        mob.push(WzNode::int("y", 30));
        mob.push(WzNode::int("hide", 1));
        life.push(mob);
        root.push(life);

        let mut portal = WzNode::directory("portal");
        let mut portal0 = WzNode::directory("0");
        portal0.push(WzNode::string("pn", "sp"));
        portal0.push(WzNode::int("pt", 0));
        portal0.push(WzNode::int("x", 698));
        portal0.push(WzNode::int("y", 297));
        portal0.push(WzNode::int("tm", 999_999_999));
        portal0.push(WzNode::string("tn", ""));
        portal.push(portal0);
        root.push(portal);

        let mut ladder = WzNode::directory("ladderRope");
        let mut rope = WzNode::directory("0");
        rope.push(WzNode::int("x", 500));
        rope.push(WzNode::int("y1", 100));
        rope.push(WzNode::int("y2", 300));
        rope.push(WzNode::int("l", 1));
        rope.push(WzNode::int("uf", 0));
        rope.push(WzNode::int("page", 0));
        ladder.push(rope);
        root.push(ladder);

        root
    }

    fn canvas_stub() -> wcr_wz::WzCanvas {
        wcr_wz::WzCanvas {
            width: 1,
            height: 1,
            format: 1,
            scale: 0,
            pages: 0,
            unknown1: 0,
            data_offset: 0,
            data_length: 0,
        }
    }

    #[test]
    fn parses_real_shaped_map() {
        let mut node = synthetic_map();
        node.name = "100000000.img".to_owned();
        let map = MapData::from_node(&node);
        assert_eq!(map.id, Some(100_000_000));
        assert_eq!(map.vrect, MapRect::new(-100, -50, 900, 400));
        assert_eq!(map.bounds(), map.vrect);
        assert!(map.town);
        assert_eq!(map.bgm.as_deref(), Some("Bgm00/GoPicnic"));
        assert_eq!(map.map_mark.as_deref(), Some("henesys"));

        let mini = map.mini_map.as_ref().expect("미니맵");
        assert_eq!((mini.width, mini.height), (100, 60));
        assert_eq!((mini.center_x, mini.center_y), (10, -20));
        assert_eq!(mini.mag, 4);
        assert_eq!(
            mini.canvas,
            Some(super::SpriteRef::Outlink(
                "Map/Map/Map1/_Canvas/1.img/miniMap/canvas".to_owned()
            ))
        );

        assert_eq!(map.backs.len(), 2);
        assert_eq!(map.back_backs().count(), 1);
        assert_eq!(map.front_backs().count(), 1);
        let back = &map.backs[0];
        assert_eq!(
            back.sprite_key().as_deref(),
            Some("Map/Back/grassySoil.img/back/3")
        );
        assert_eq!(back.alpha, 200);
        assert!(back.tile_mode.horizontal());
        assert!(!back.tile_mode.vertical());
        assert!(map.backs[1].is_front);

        let layer = &map.layers[0];
        assert_eq!(layer.tile_set.as_deref(), Some("woodMarble"));
        assert_eq!(layer.tiles.len(), 1);
        assert_eq!(
            layer.tile_sprite_key(&layer.tiles[0]).as_deref(),
            Some("Map/Tile/woodMarble.img/bsc/1")
        );
        assert_eq!(layer.objects.len(), 1);
        assert_eq!(
            layer.objects[0].sprite_key().as_deref(),
            Some("Map/Obj/acc1.img/grassySoil/artificiality/3")
        );
        assert!(layer.objects[0].flip);
        assert_eq!(layer.objects[0].z, 1);

        assert_eq!(map.footholds.len(), 1);
        let foothold = &map.footholds[0].footholds[0];
        assert_eq!(foothold.id, 1);
        assert!(foothold.is_flat());
        assert!(!foothold.is_wall());
        assert_eq!(foothold.area(), MapRect::new(10, 20, 110, 20));

        assert_eq!(map.life.len(), 2);
        assert_eq!(map.life[0].kind, super::LifeKind::Npc);
        assert_eq!(map.life[0].id, 1_300_007);
        assert!(map.life[0].flip);
        assert_eq!(map.life[1].kind, super::LifeKind::Mob);
        assert!(map.life[1].hide);

        assert_eq!(map.portals.len(), 1);
        assert_eq!(map.portals[0].name.as_deref(), Some("sp"));
        assert_eq!(map.portals[0].kind, super::PortalKind::StartPoint);
        assert_eq!(map.portals[0].to_map, Some(999_999_999));

        assert_eq!(map.ladder_ropes.len(), 1);
        assert_eq!(map.ladder_ropes[0].length(), 200);
        assert_eq!(map.layers[7].level, 7);
    }

    #[test]
    fn missing_info_is_reported_not_panicked() {
        let mut node = WzNode::directory("999999999.img");
        let mut foothold = WzNode::directory("foothold");
        let mut layer = WzNode::directory("0");
        let mut group = WzNode::directory("0");
        let mut fh = WzNode::directory("1");
        fh.push(WzNode::int("x1", 0));
        fh.push(WzNode::int("y1", 0));
        fh.push(WzNode::int("x2", 0));
        fh.push(WzNode::int("y2", 100));
        group.push(fh);
        layer.push(group);
        foothold.push(layer);
        node.push(foothold);

        let map = MapData::from_node(&node);
        assert_eq!(map.id, Some(999_999_999));
        assert!(map.vrect.is_empty());
        assert_eq!(map.warnings.len(), 1);
        // 수직 벽 하나뿐이라 폭은 0이지만, 높이는 있다(원본 `Rectangle`도 폭·높이가 둘 다 0일 때만 빈 것).
        let bounds = map.bounds();
        assert_eq!(bounds.width(), 0);
        assert_eq!(bounds.top, -250);
        assert_eq!(bounds.bottom, 300);
        assert!(map.footholds[0].footholds[0].is_wall());
    }

    #[test]
    fn flat_footholds_still_grow_bounds() {
        // VR이 없는 맵: 수평 발판만 있어도 지도 폭이 나와야 한다(원본 `Rectangle.IsEmpty`는
        // 폭·높이가 **둘 다** 0일 때만 참이다).
        let mut node = WzNode::directory("999999998.img");
        node.push(WzNode::int("dummy", 0));
        let mut foothold = WzNode::directory("foothold");
        let mut layer = WzNode::directory("0");
        let mut group = WzNode::directory("0");
        let mut first = WzNode::directory("1");
        first.push(WzNode::int("x1", 0));
        first.push(WzNode::int("y1", 100));
        first.push(WzNode::int("x2", 400));
        first.push(WzNode::int("y2", 100));
        let mut second = WzNode::directory("2");
        second.push(WzNode::int("x1", 400));
        second.push(WzNode::int("y1", 60));
        second.push(WzNode::int("x2", 900));
        second.push(WzNode::int("y2", 60));
        group.push(first);
        group.push(second);
        layer.push(group);
        foothold.push(layer);
        node.push(foothold);

        let map = MapData::from_node(&node);
        let bounds = map.bounds();
        assert_eq!(bounds.left, 0);
        assert_eq!(bounds.right, 900);
        // 위로 250, 아래로 200 여유(원본 `CalcMapSize`).
        assert_eq!(bounds.top, 60 - 250);
        assert_eq!(bounds.bottom, 100 + 200);
    }

    #[test]
    fn parses_reactors_particles_and_light() {
        let mut node = WzNode::directory("100000001.img");
        let mut info = WzNode::directory("info");
        info.push(WzNode::int("VRLeft", 0));
        info.push(WzNode::int("VRTop", 0));
        info.push(WzNode::int("VRRight", 100));
        info.push(WzNode::int("VRBottom", 100));
        node.push(info);
        let mut reactor = WzNode::directory("reactor");
        let mut first = WzNode::directory("0");
        first.push(WzNode::int("id", 2_210_000));
        first.push(WzNode::int("x", 10));
        first.push(WzNode::int("y", 20));
        first.push(WzNode::int("f", 1));
        reactor.push(first);
        node.push(reactor);
        let mut particle = WzNode::directory("particle");
        let mut snow = WzNode::directory("snow");
        snow.push(WzNode::string("path", "Effect/particle.img/snow"));
        snow.push(WzNode::int("x", 5));
        snow.push(WzNode::int("y", 6));
        particle.push(snow);
        node.push(particle);
        let mut light = WzNode::directory("light");
        light.push(WzNode::int("mode", 2));
        let mut one = WzNode::directory("0");
        one.push(WzNode::int("x", 50));
        one.push(WzNode::int("y", 60));
        light.push(one);
        node.push(light);

        let map = MapData::from_node(&node);
        assert_eq!(map.reactors.len(), 1);
        assert_eq!(map.reactors[0].id, 2_210_000);
        assert!(map.reactors[0].flip);
        assert_eq!(
            map.reactors[0].sprite_key().as_deref(),
            Some("Reactor/2210000.img/0/0")
        );
        assert_eq!(map.particles.len(), 1);
        assert_eq!(map.particles[0].name, "snow");
        assert_eq!(map.particles[0].placements.len(), 1);
        let light = map.light.as_ref().expect("조명");
        assert_eq!(light.mode, 2);
        assert_eq!(light.lights.len(), 1);
        assert_eq!((light.lights[0].x, light.lights[0].y), (50, 60));
        // 요약에 개수가 드러난다.
        let summary = map.summary_lines().join("\n");
        assert!(summary.contains("reactors=1"), "{summary}");
        assert!(summary.contains("particles=1"), "{summary}");
        assert!(summary.contains("lights=1"), "{summary}");
        // 생명체 그림 키(몹/NPC)
        let mut npc = WzNode::directory("1");
        npc.push(WzNode::string("type", "n"));
        npc.push(WzNode::int("id", 9_010_000));
        let life = super::Life::from_node(&npc, 0);
        assert_eq!(
            life.sprite_key().as_deref(),
            Some("Npc/9010000.img/stand/0")
        );
    }

    #[test]
    fn map_id_needs_nine_digits() {
        assert_eq!(parse_map_id("100000000.img"), Some(100_000_000));
        assert_eq!(parse_map_id("10000000.img"), None);
        assert_eq!(parse_map_id("MapHelper.img"), None);
        assert_eq!(parse_map_id("1000000000.img"), None);
    }

    #[test]
    fn linked_image_path_uses_map_directory() {
        assert_eq!(
            MapData::linked_image_path(100_000_000),
            "Map/Map1/100000000.img"
        );
        assert_eq!(
            MapData::linked_image_path(999_999_999),
            "Map/Map9/999999999.img"
        );
    }

    #[test]
    fn linked_image_candidates_cover_every_document_root() {
        // DATA 루트(원본 `FindMapByID`) · DATA/Map 폴더 · 맵 그룹 폴더 · 맵 이미지가 루트인 문서.
        assert_eq!(
            MapData::linked_image_candidates(100_020_500),
            vec![
                "Map/Map/Map1/100020500.img".to_owned(),
                "Map/Map1/100020500.img".to_owned(),
                "Map1/100020500.img".to_owned(),
                "100020500.img".to_owned(),
            ]
        );
        assert!(MapData::linked_image_candidates(-1).is_empty());
    }

    #[test]
    fn empty_tile_set_is_ignored_and_foothold_layers_parse_dynamically() {
        let mut root = WzNode::directory("100000003.img");
        root.push(WzNode::directory("info"));

        let mut layer0 = WzNode::directory("0");
        let mut layer0_info = WzNode::directory("info");
        layer0_info.push(WzNode::string("tS", ""));
        layer0.push(layer0_info);
        let mut tile = WzNode::directory("tile");
        let mut tile0 = WzNode::directory("0");
        tile0.push(WzNode::string("u", "bsc"));
        tile0.push(WzNode::int("no", 0));
        tile.push(tile0);
        layer0.push(tile);
        root.push(layer0);

        let mut foothold = WzNode::directory("foothold");
        let mut layer10 = WzNode::directory("10");
        let mut g10 = WzNode::directory("0");
        let mut fh10 = WzNode::directory("10");
        fh10.push(WzNode::int("x1", 0));
        fh10.push(WzNode::int("y1", 200));
        fh10.push(WzNode::int("x2", 100));
        fh10.push(WzNode::int("y2", 200));
        g10.push(fh10);
        layer10.push(g10);

        let mut layer8 = WzNode::directory("8");
        let mut g8 = WzNode::directory("0");
        let mut fh8 = WzNode::directory("8");
        fh8.push(WzNode::int("x1", 0));
        fh8.push(WzNode::int("y1", 100));
        fh8.push(WzNode::int("x2", 100));
        fh8.push(WzNode::int("y2", 100));
        g8.push(fh8);
        layer8.push(g8);

        foothold.push(layer10);
        foothold.push(layer8);
        foothold.push(WzNode::directory("badLayer"));
        root.push(foothold);

        let map = MapData::from_node(&root);
        assert_eq!(map.layers[0].tile_set, None);
        assert!(map.layers[0].tiles.is_empty());
        assert_eq!(
            map.layers[0].tile_sprite_key(&super::Tile {
                index: 0,
                u: Some("bsc".to_owned()),
                no: Some("0".to_owned()),
                x: 0,
                y: 0,
                z_m: None,
            }),
            None
        );

        assert_eq!(map.footholds.len(), 2);
        assert_eq!(map.footholds[0].layer, 8);
        assert_eq!(map.footholds[1].layer, 10);
        assert!(
            map.warnings.iter().any(|w| w.contains("badLayer")),
            "{:?}",
            map.warnings
        );
    }

    #[test]
    fn life_is_category_assigns_unique_indices_and_skips_metadata() {
        let mut root = WzNode::directory("100000004.img");
        root.push(WzNode::directory("info"));

        let mut foothold = WzNode::directory("foothold");
        let mut fh_layer = WzNode::directory("0");
        let mut fh_group = WzNode::directory("0");
        let mut fh = WzNode::directory("1");
        fh.push(WzNode::int("x1", 0));
        fh.push(WzNode::int("y1", 100));
        fh.push(WzNode::int("x2", 200));
        fh.push(WzNode::int("y2", 100));
        fh_group.push(fh);
        fh_layer.push(fh_group);
        foothold.push(fh_layer);
        root.push(foothold);

        let mut life = WzNode::directory("life");
        life.push(WzNode::int("isCategory", 1));
        let mut cat0 = WzNode::directory("0");
        let mut mob0 = WzNode::directory("0");
        mob0.push(WzNode::string("type", "m"));
        mob0.push(WzNode::int("id", 100_100));
        mob0.push(WzNode::int("x", 100));
        mob0.push(WzNode::int("y", 100));
        mob0.push(WzNode::int("fh", 1));
        cat0.push(mob0);
        let mut cat1 = WzNode::directory("1");
        let mut mob1 = WzNode::directory("0");
        mob1.push(WzNode::string("type", "m"));
        mob1.push(WzNode::int("id", 100_100));
        mob1.push(WzNode::int("x", 100));
        mob1.push(WzNode::int("y", 100));
        mob1.push(WzNode::int("fh", 1));
        cat1.push(mob1);
        life.push(cat0);
        life.push(cat1);
        root.push(life);

        let map = MapData::from_node(&root);
        assert_eq!(map.life.len(), 2);
        assert_eq!(map.life[0].index, 0);
        assert_eq!(map.life[1].index, 1);

        let mut sim = super::LifeSimulation::from_map(&map);
        for _ in 0..120 {
            sim.step(33.0);
        }
        let poses = sim.poses();
        assert_eq!(poses.len(), 2);
        assert_ne!(
            poses.get(&0),
            poses.get(&1),
            "카테고리가 다른 동일 ID 몹이 같은 시드/자세를 공유했다: {poses:?}"
        );

        // isCategory = 0 일 때 메타 노드를 유령 Life로 읽지 않는다.
        let mut flat_root = WzNode::directory("100000005.img");
        flat_root.push(WzNode::directory("info"));
        let mut flat_life = WzNode::directory("life");
        flat_life.push(WzNode::int("isCategory", 0));
        let mut npc = WzNode::directory("0");
        npc.push(WzNode::string("type", "n"));
        npc.push(WzNode::int("id", 9_010_000));
        flat_life.push(npc);
        flat_root.push(flat_life);

        let flat_map = MapData::from_node(&flat_root);
        assert_eq!(flat_map.life.len(), 1);
        assert_eq!(flat_map.life[0].kind, super::LifeKind::Npc);
    }

    #[test]
    fn partial_or_inverted_vrect_falls_back_to_calc_map_size() {
        let mut root = WzNode::directory("100000006.img");
        let mut info = WzNode::directory("info");
        info.push(WzNode::int("VRLeft", 0));
        info.push(WzNode::int("VRTop", 0));
        info.push(WzNode::int("VRRight", 500));
        info.push(WzNode::int("VRBottom", 0));
        root.push(info);

        let mut foothold = WzNode::directory("foothold");
        let mut layer = WzNode::directory("0");
        let mut group = WzNode::directory("0");
        let mut fh = WzNode::directory("1");
        fh.push(WzNode::int("x1", 0));
        fh.push(WzNode::int("y1", 100));
        fh.push(WzNode::int("x2", 300));
        fh.push(WzNode::int("y2", 100));
        group.push(fh);
        layer.push(group);
        foothold.push(layer);
        root.push(foothold);

        let map = MapData::from_node(&root);
        let bounds = map.bounds();
        assert_eq!(bounds.left, 0);
        assert_eq!(bounds.right, 300);
        assert_eq!(bounds.top, 100 - 250);
        assert_eq!(bounds.bottom, 100 + 200);
    }

    #[test]
    fn reads_conditions_specials_and_attaches_outside_data() {
        let mut root = WzNode::directory("100000000.img");
        let mut back = WzNode::directory("back");
        let mut back0 = WzNode::directory("0");
        back0.push(WzNode::string("bS", "bg"));
        back0.push(WzNode::string("backTags", "3200"));
        back.push(back0);
        root.push(back);

        let mut layer = WzNode::directory("0");
        let mut obj = WzNode::directory("obj");
        let mut obj0 = WzNode::directory("0");
        obj0.push(WzNode::string("tags", "q100"));
        let mut event = WzNode::directory("event");
        let mut ev = WzNode::directory("0");
        let mut cond = WzNode::directory("condition");
        cond.push(WzNode::string("collision", "character"));
        ev.push(cond);
        let mut action = WzNode::directory("action");
        let mut play = WzNode::directory("playEffect");
        play.push(WzNode::string("0", "e0"));
        play.push(WzNode::directory("1"));
        action.push(play);
        ev.push(action);
        event.push(ev);
        obj0.push(event);
        obj.push(obj0);
        layer.push(obj);
        root.push(layer);

        let mut particle = WzNode::directory("particle");
        let mut p0 = WzNode::directory("snow");
        p0.push(WzNode::string("tags", "night"));
        let mut place0 = WzNode::directory("0");
        place0.push(WzNode::int("x", 1));
        p0.push(place0);
        let mut place1 = WzNode::directory("1");
        place1.push(WzNode::string("tags", ""));
        p0.push(place1);
        particle.push(p0);
        root.push(particle);

        let mut whale = WzNode::directory("skyWhale");
        whale.push(WzNode::directory("0"));
        root.push(whale);
        let mut clusters = WzNode::directory("illuminantCluster");
        clusters.push(WzNode::directory("empty"));
        let mut c = WzNode::directory("1");
        c.push(WzNode::int("size", 2));
        clusters.push(c);
        root.push(clusters);
        let mut tooltip = WzNode::directory("ToolTip");
        let mut t0 = WzNode::directory("0");
        t0.push(WzNode::int("x2", 10));
        tooltip.push(t0);
        root.push(tooltip);
        let mut effect = WzNode::directory("effect");
        let mut e0 = WzNode::directory("e0");
        e0.push(WzNode::string("type", "SetAnimationOnceAndReturn"));
        effect.push(e0);
        root.push(effect);

        let mut map = MapData::from_node(&root);
        assert_eq!(map.backs[0].condition.quests[0].id, 3200);
        let obj = &map.layers[0].objects[0];
        assert_eq!(obj.condition.quests[0].id, 100);
        assert_eq!(obj.events[0].collision.as_deref(), Some("character"));
        assert_eq!(obj.events[0].action_keys, vec!["e0"]);
        let snow = &map.particles[0];
        assert_eq!(
            snow.placements[0].condition.tags,
            vec!["night"],
            "부모 상속"
        );
        assert!(
            snow.placements[1].condition.tags.is_empty(),
            "빈 tags는 상속하지 않는다"
        );
        assert_eq!(
            map.condition_tags(),
            vec!["3200".to_owned(), "night".to_owned(), "q100".to_owned()],
            "옵션 창 태그 목록은 정렬·중복 제거한 모든 태그"
        );
        assert_eq!(map.sky_whales.len(), 1);
        assert_eq!(map.illuminant_clusters.len(), 1, "자식 없는 노드는 뺀다");
        assert_eq!(map.tooltips.len(), 1);
        assert_eq!(
            map.map_events[0].kind,
            MapEventKind::SetAnimationOnceAndReturn
        );
        assert!(
            map.summary_lines()
                .iter()
                .any(|line| line.starts_with("specials: conditioned=4 obj_events=1 whales=1"))
        );

        let mut desc = WzNode::directory("100000000");
        let mut d0 = WzNode::directory("0");
        d0.push(WzNode::string("Title", "안내"));
        desc.push(d0);
        map.attach_tooltip_texts(&desc);
        let text = map.tooltips[0].text.clone().unwrap_or_default();
        assert_eq!(text.title.as_deref(), Some("안내"));
        assert_eq!(text.desc, None);
        assert_eq!(
            MapData::tooltip_text_path(1000000),
            "String/ToolTipHelp.img/Mapobject/1000000"
        );

        assert!(MapData::uses_bgm_regions(993_267_000));
        assert!(MapData::uses_bgm_regions(993_267_099));
        assert!(!MapData::uses_bgm_regions(993_267_100));
        assert!(MapData::bgm_region_paths(100_000_000).is_empty());
        assert_eq!(
            MapData::bgm_region_paths(993_267_001)[1],
            "Etc/MinigameClient.img/reverseDimensionTower/fieldList/993267001/bgmRegions"
        );
    }

    #[test]
    fn plain_maps_keep_old_summary() {
        let map = MapData::from_node(&synthetic_map());
        assert!(
            !map.summary_lines()
                .iter()
                .any(|line| line.starts_with("specials:"))
        );
    }
}
