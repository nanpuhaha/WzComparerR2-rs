//! 월드맵 데이터 (MAP-08) — 원본 `UI/UIWorldMap2.cs`의 이미지 읽기 부분.
//!
//! `Map/WorldMap/<이름>.img` 한 장이 월드맵 한 판이다. 실제 배포본의 구조는 이렇다.
//!
//! ```text
//! info       WorldMap(이름) · parentMap(상위 월드맵 이름)
//! BaseImg    0 = 1×1 자리표식 + _outlink → Map/WorldMap/_Canvas/<이름>.img/BaseImg/0
//! MapList    0.. = spot(vector, 옛 형식은 x/y) · type · title · desc · townDesc
//!                  · noToolTip · noInfo · path(아이콘 캔버스) · mapNo(이동할 맵 ID 목록)
//! MapLink    0.. = toolTip · desc · link/linkMap(다른 월드맵 이름) · link/linkImg
//! ```
//!
//! 여기서는 **값과 그림 참조**만 읽는다. 그림 해석·클릭 판정·맵 전환은 앱(`wcr-app`)이,
//! 합성은 `wcr-render::map`이 맡는다. 퀘스트 제한(`QuestLimit`)은 아직 읽지 않고 경고만 남긴다
//! (원본도 월드맵 본체에는 그리지 않고 퀘스트 상태로 스팟을 가릴 때만 쓴다).
//!
//! # 원본과 같은 점
//!
//! * `MapList` 인덱스는 연속이 아닐 수 있어 **숫자 이름 순서**로 읽는다(KMST1125 이후).
//! * 옛 형식(`spot` 벡터가 없고 `x`/`y` 정수)도 읽는다(원본 `IsPreBB`).
//! * `BaseImg`가 없으면 그 월드맵은 건너뛴다(원본 `continue`). 여기서는 `None`을 돌려준다.

use wcr_wz::WzNode;

use super::{int_of, text_of};
use crate::map::{MapRect, SpriteRef};

/// 스팟 하나(원본 `MapSpot`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct WorldMapSpot {
    /// `MapList` 자식 이름(숫자).
    pub index: u32,
    /// 월드맵 기준 좌표.
    pub x: i32,
    /// 월드맵 기준 좌표.
    pub y: i32,
    /// `type`(0 = 마을·지역, 1 = 필드).
    pub kind: i32,
    /// `title`.
    pub title: Option<String>,
    /// `desc`.
    pub description: Option<String>,
    /// `townDesc`.
    pub town_description: Option<String>,
    /// `noToolTip`.
    pub no_tooltip: bool,
    /// `noInfo`.
    pub no_info: bool,
    /// `path` — 스팟 아이콘.
    pub icon: Option<SpriteRef>,
    /// `mapNo`의 맵 ID 목록(첫 값이 클릭했을 때 갈 맵).
    pub map_ids: Vec<i32>,
}

impl WorldMapSpot {
    /// 클릭했을 때 이동할 맵(원본 `spot.MapNo[0]`).
    #[must_use]
    pub fn destination(&self) -> Option<i32> {
        self.map_ids.first().copied()
    }

    /// 이 스팟에 속한 맵인가.
    #[must_use]
    pub fn contains(&self, map_id: i32) -> bool {
        self.map_ids.contains(&map_id)
    }
}

/// 다른 월드맵으로 가는 링크(원본 `MapLink`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct WorldMapLink {
    /// `MapLink` 자식 이름(숫자).
    pub index: u32,
    /// `toolTip`.
    pub tooltip: Option<String>,
    /// `desc`.
    pub description: Option<String>,
    /// `link/linkMap` — 대상 월드맵 이름.
    pub link_map: Option<String>,
    /// `link/linkImg` — 링크 그림.
    pub image: Option<SpriteRef>,
}

/// 월드맵 한 판(원본 `WorldMapInfo`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct WorldMapImage {
    /// 이미지 이름(확장자 없이).
    pub image: String,
    /// `info/WorldMap`(없으면 이미지 이름).
    pub name: String,
    /// `info/parentMap`.
    pub parent: Option<String>,
    /// `BaseImg/0` — 월드맵 본체 그림.
    pub base: Option<SpriteRef>,
    /// `BaseImg/0/origin` — 본체 그림의 기준점(보통 중심).
    pub base_origin: (i32, i32),
    /// 스팟.
    pub spots: Vec<WorldMapSpot>,
    /// 링크.
    pub links: Vec<WorldMapLink>,
    /// 읽지 못한 부분의 진단.
    pub warnings: Vec<String>,
}

impl WorldMapImage {
    /// 이미지 이름에서 만든다.
    #[must_use]
    pub fn from_name(image_name: &str) -> Self {
        let image = image_name
            .strip_suffix(".img")
            .unwrap_or(image_name)
            .to_owned();
        Self {
            name: image.clone(),
            image,
            ..Self::default()
        }
    }

    /// 노드 하나를 읽는다. `BaseImg`가 없으면 `None`(원본은 이 월드맵을 건너뛴다).
    #[must_use]
    pub fn from_node(node: &WzNode) -> Option<Self> {
        let mut map = Self::from_name(&node.name);
        if let Some(info) = node.find("info") {
            if let Some(name) = text_of(info.find("WorldMap")) {
                map.name = name;
            }
            map.parent = text_of(info.find("parentMap"));
        }
        let base = node.find("BaseImg").and_then(|base| base.find("0"));
        map.base = base.and_then(|base| child_sprite_ref_at(base, "BaseImg/0"));
        if let Some(origin) = base.and_then(|base| base.find("origin"))
            && let wcr_wz::WzValue::Vector { x, y } = origin.value
        {
            map.base_origin = (x, y);
        }
        map.base.as_ref()?;
        if let Some(list) = node.find("MapList") {
            map.spots = numbered_children(list)
                .into_iter()
                .map(|(index, spot)| read_spot(index, spot))
                .collect();
        }
        if let Some(links) = node.find("MapLink") {
            map.links = numbered_children(links)
                .into_iter()
                .map(|(index, link)| read_link(index, link))
                .collect();
        }
        if node.find("QuestLimit").is_some() {
            map.warnings
                .push("QuestLimit(퀘스트 제한)는 아직 읽지 않는다".to_owned());
        }
        Some(map)
    }

    /// 스팟 아이콘들의 그림이 차지하는 범위(없으면 `None`).
    ///
    /// 스팟 사각형은 폭·높이가 0인 점이다. `MapRect::union`은 빈 사각형을 무시하므로
    /// 좌표 최소·최대를 직접 모은다(예전에는 마지막 스팟만 돌아왔다).
    #[must_use]
    pub fn spot_bounds(&self) -> Option<MapRect> {
        let mut spots = self.spots.iter();
        let first = spots.next()?;
        let (mut left, mut top, mut right, mut bottom) = (first.x, first.y, first.x, first.y);
        for spot in spots {
            left = left.min(spot.x);
            top = top.min(spot.y);
            right = right.max(spot.x);
            bottom = bottom.max(spot.y);
        }
        Some(MapRect::new(left, top, right, bottom))
    }

    /// 줄 요약(골든·진단).
    #[must_use]
    pub fn summary_line(&self) -> String {
        format!(
            "{} [{}] parent={} base={} spots={} links={}",
            self.image,
            self.name,
            self.parent.as_deref().unwrap_or("-"),
            self.base.as_ref().map_or("-", SpriteRef::path),
            self.spots.len(),
            self.links.len()
        )
    }
}

/// 스팟 하나를 읽는다.
fn read_spot(index: u32, node: &WzNode) -> WorldMapSpot {
    let (x, y) = match node.find("spot") {
        Some(spot) => match &spot.value {
            wcr_wz::WzValue::Vector { x, y } => (*x, *y),
            _ => (
                int_of(node.find("x")).unwrap_or(0),
                int_of(node.find("y")).unwrap_or(0),
            ),
        },
        None => (
            int_of(node.find("x")).unwrap_or(0),
            int_of(node.find("y")).unwrap_or(0),
        ),
    };
    let map_ids = node
        .find("mapNo")
        .map(|map_no| {
            // `mapNo` 자식 이름은 연속이 아닐 수 있다 — 숫자 이름 순서로 읽는다.
            numbered_children(map_no)
                .into_iter()
                .filter_map(|(_, child)| match child.value {
                    wcr_wz::WzValue::Int(value) => Some(value),
                    wcr_wz::WzValue::Short(value) => Some(i32::from(value)),
                    _ => text_of(Some(child)).and_then(|text| text.parse().ok()),
                })
                .collect()
        })
        .unwrap_or_default();
    WorldMapSpot {
        index,
        x,
        y,
        kind: int_of(node.find("type")).unwrap_or(0),
        title: text_of(node.find("title")),
        description: text_of(node.find("desc")),
        town_description: text_of(node.find("townDesc")),
        no_tooltip: int_of(node.find("noToolTip")).unwrap_or(0) != 0,
        no_info: int_of(node.find("noInfo")).unwrap_or(0) != 0,
        icon: node
            .find("path")
            .and_then(|path| child_sprite_ref_at(path, &format!("MapList/{index}/path"))),
        map_ids,
    }
}

/// 링크 하나를 읽는다.
fn read_link(index: u32, node: &WzNode) -> WorldMapLink {
    let link = node.find("link");
    WorldMapLink {
        index,
        tooltip: text_of(node.find("toolTip")),
        description: text_of(node.find("desc")),
        link_map: link.and_then(|link| text_of(link.find("linkMap"))),
        image: link
            .and_then(|link| link.find("linkImg"))
            .and_then(|image| child_sprite_ref_at(image, &format!("MapLink/{index}/link/linkImg"))),
    }
}

/// 캔버스 노드의 그림 위치 — 링크가 없으면 `fallback`(이미지 안 상대 경로)을 쓴다.
///
/// `SpriteRef::Inlink("")`는 "지금 이미지의 루트"라는 뜻이 되어 잘못된 노드를 연다.
/// 인라인 캔버스는 자기 경로를 넘겨 준다.
fn child_sprite_ref_at(node: &WzNode, fallback: &str) -> Option<SpriteRef> {
    if let Some(link) = text_of(node.find("_outlink")) {
        return Some(SpriteRef::Outlink(link));
    }
    if let Some(link) = text_of(node.find("_inlink")) {
        return Some(SpriteRef::Inlink(link));
    }
    matches!(node.value, wcr_wz::WzValue::Canvas(_)).then(|| SpriteRef::Inlink(fallback.to_owned()))
}

/// 숫자 이름을 가진 자식을 숫자 순서로 돌려준다(음수·비숫자는 건너뛴다).
fn numbered_children(node: &WzNode) -> Vec<(u32, &WzNode)> {
    let mut children: Vec<(u32, &WzNode)> = node
        .children
        .iter()
        .filter_map(|child| child.name.parse::<u32>().ok().map(|index| (index, child)))
        .collect();
    children.sort_by_key(|(index, _)| *index);
    children
}

#[cfg(test)]
mod tests {
    use wcr_wz::{WzCanvas, WzNode, WzValue};

    use super::{WorldMapImage, WorldMapSpot};
    use crate::map::SpriteRef;

    fn canvas(name: &str, link: &str) -> WzNode {
        let mut node = WzNode::new(
            name,
            WzValue::Canvas(WzCanvas {
                width: 1,
                height: 1,
                format: 1,
                scale: 0,
                pages: 1,
                unknown1: 0,
                data_offset: 0,
                data_length: 0,
            }),
        );
        node.push(WzNode::string("_outlink", link));
        node
    }

    #[test]
    fn reads_base_spots_and_links() {
        let mut root = WzNode::directory("WorldMap000.img");
        let mut info = WzNode::directory("info");
        info.push(WzNode::string("WorldMap", "WorldMap000"));
        info.push(WzNode::string("parentMap", "WorldMap"));
        root.push(info);
        let mut base = WzNode::directory("BaseImg");
        base.push(canvas(
            "0",
            "Map/WorldMap/_Canvas/WorldMap000.img/BaseImg/0",
        ));
        root.push(base);
        let mut list = WzNode::directory("MapList");
        let mut spot = WzNode::directory("2");
        spot.push(WzNode::new("spot", WzValue::Vector { x: -123, y: -88 }));
        spot.push(WzNode::int("type", 1));
        spot.push(WzNode::string("title", "테스트 마을"));
        let mut map_no = WzNode::directory("mapNo");
        map_no.push(WzNode::int("0", 100000000));
        map_no.push(WzNode::int("1", 100000001));
        spot.push(map_no);
        spot.push(canvas(
            "path",
            "Map/WorldMap/_Canvas/WorldMap000.img/MapList/2/path",
        ));
        list.push(spot);
        let mut old_spot = WzNode::directory("5");
        old_spot.push(WzNode::int("x", 10));
        old_spot.push(WzNode::int("y", 20));
        old_spot.push(WzNode::int("noToolTip", 1));
        list.push(old_spot);
        root.push(list);
        let mut links = WzNode::directory("MapLink");
        let mut link = WzNode::directory("0");
        link.push(WzNode::string("toolTip", "빅토리아"));
        let mut inner = WzNode::directory("link");
        inner.push(WzNode::string("linkMap", "WorldMap"));
        link.push(inner);
        links.push(link);
        root.push(links);

        let map = WorldMapImage::from_node(&root).expect("base");
        assert_eq!(map.name, "WorldMap000");
        assert_eq!(map.parent.as_deref(), Some("WorldMap"));
        assert_eq!(
            map.base,
            Some(SpriteRef::Outlink(
                "Map/WorldMap/_Canvas/WorldMap000.img/BaseImg/0".to_owned()
            ))
        );
        assert_eq!(map.base_origin, (0, 0));
        assert_eq!(map.spots.len(), 2);
        assert_eq!(map.spots[0].index, 2);
        assert_eq!((map.spots[0].x, map.spots[0].y), (-123, -88));
        assert_eq!(map.spots[0].destination(), Some(100000000));
        assert!(map.spots[0].contains(100000001));
        assert_eq!((map.spots[1].x, map.spots[1].y), (10, 20));
        assert!(map.spots[1].no_tooltip);
        assert_eq!(map.links.len(), 1);
        assert_eq!(map.links[0].link_map.as_deref(), Some("WorldMap"));
    }

    #[test]
    fn spot_bounds_covers_every_spot() {
        let mut map = WorldMapImage::from_name("WorldMap000");
        map.spots = vec![
            WorldMapSpot {
                x: 10,
                y: 20,
                ..WorldMapSpot::default()
            },
            WorldMapSpot {
                x: -30,
                y: 5,
                ..WorldMapSpot::default()
            },
            WorldMapSpot {
                x: 40,
                y: -10,
                ..WorldMapSpot::default()
            },
        ];
        let bounds = map.spot_bounds().expect("bounds");
        assert_eq!(
            (bounds.left, bounds.top, bounds.right, bounds.bottom),
            (-30, -10, 40, 20)
        );
    }

    #[test]
    fn spot_map_numbers_are_read_in_numeric_order() {
        let mut root = WzNode::directory("WorldMap000.img");
        let mut base = WzNode::directory("BaseImg");
        base.push(canvas(
            "0",
            "Map/WorldMap/_Canvas/WorldMap000.img/BaseImg/0",
        ));
        root.push(base);
        let mut list = WzNode::directory("MapList");
        let mut spot = WzNode::directory("0");
        // 이름이 10, 2 순서로 저장돼도 숫자 순서(2 → 10)로 읽어야 한다.
        let mut map_no = WzNode::directory("mapNo");
        map_no.push(WzNode::int("10", 200000002));
        map_no.push(WzNode::int("2", 200000001));
        spot.push(map_no);
        list.push(spot);
        root.push(list);
        let map = WorldMapImage::from_node(&root).expect("map");
        assert_eq!(map.spots[0].map_ids, vec![200000001, 200000002]);
    }

    #[test]
    fn missing_base_is_skipped_like_upstream() {
        let mut root = WzNode::directory("WorldMapEmpty.img");
        let mut info = WzNode::directory("info");
        info.push(WzNode::string("WorldMap", "WorldMapEmpty"));
        root.push(info);
        assert!(WorldMapImage::from_node(&root).is_none());
    }
}
