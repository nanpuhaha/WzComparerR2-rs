//! 미니맵 정보 (MAP-02/MAP-09) — 원본 `MapData.LoadMinimap` + `MiniMap.cs`.
//!
//! 실제 픽셀은 맵 이미지 안 `miniMap/canvas`가 **1×1 자리표식 + `_outlink`**이고, 진짜 그림은
//! 같은 폴더의 `_Canvas` 세트에 있다(예: `Map/Map/Map1/_Canvas/100000000.img/miniMap/canvas`).
//! 여기서는 그 경로만 남긴다.
//!
//! `canvasN`(N=1..)은 미니맵 위 추가 그림(원본 `ExtraCanvas`)이다. 실제 데이터는 대부분
//! 하나뿐이지만, 원본처럼 연속 번호를 끝까지 읽는다.

use wcr_wz::WzNode;

use super::{int_of, text_of};
use crate::map::MapRect;

/// 그림이 어디에 있는지 가리키는 참조.
///
/// 원본은 `GetLinkedSourceNode`가 `_outlink`(다른 패키지·이미지)와 `_inlink`(같은 이미지 안)를
/// 모두 따라간다. 여기서는 **어느 쪽인지**를 보존해 앱이 같은 규칙으로 해석하게 한다.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SpriteRef {
    /// `_outlink` — WZ 루트(DATA) 기준 경로.
    Outlink(String),
    /// `_inlink` — 지금 이미지 안 경로.
    Inlink(String),
}

impl SpriteRef {
    /// 원문 경로.
    #[must_use]
    pub fn path(&self) -> &str {
        match self {
            Self::Outlink(path) | Self::Inlink(path) => path,
        }
    }
}

/// 미니맵 하나(원본 `MiniMap`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct MiniMapInfo {
    /// `width`.
    pub width: i32,
    /// `height`.
    pub height: i32,
    /// `centerX`.
    pub center_x: i32,
    /// `centerY`.
    pub center_y: i32,
    /// `mag` — 축척.
    pub mag: i32,
    /// `canvas`의 그림 참조(원본 `MiniMap.Canvas`).
    pub canvas: Option<SpriteRef>,
    /// `canvas1..N`의 그림 참조(원본 `MiniMap.ExtraCanvas`).
    pub extra_canvas: Vec<SpriteRef>,
}

impl MiniMapInfo {
    /// 미니맵이 그리는 월드 영역(원본 `UIMiniMap`의 `fromRect`).
    ///
    /// `(-centerX, -centerY)`에서 `width × height`다. 둘 중 하나라도 0이면 `None`(원본은 이때
    /// 카메라의 월드 사각형을 쓴다).
    #[must_use]
    pub fn map_region(&self) -> Option<MapRect> {
        if self.width <= 0 || self.height <= 0 {
            return None;
        }
        let left = self.center_x.saturating_neg();
        let top = self.center_y.saturating_neg();
        Some(MapRect::new(
            left,
            top,
            left.saturating_add(self.width),
            top.saturating_add(self.height),
        ))
    }

    /// `miniMap` 노드를 읽는다.
    #[must_use]
    pub fn from_node(node: &WzNode) -> Self {
        let mut extra = Vec::new();
        for index in 1_u32.. {
            let Some(canvas) = node.find(&format!("canvas{index}")) else {
                break;
            };
            if let Some(reference) = sprite_ref(canvas) {
                extra.push(reference);
            }
        }
        Self {
            width: int_of(node.find("width")).unwrap_or(0),
            height: int_of(node.find("height")).unwrap_or(0),
            center_x: int_of(node.find("centerX")).unwrap_or(0),
            center_y: int_of(node.find("centerY")).unwrap_or(0),
            mag: int_of(node.find("mag")).unwrap_or(0),
            canvas: node.find("canvas").and_then(sprite_ref),
            extra_canvas: extra,
        }
    }
}

/// 캔버스 노드의 그림 위치 — `_outlink`/`_inlink` 또는 인라인 캔버스의 경로.
fn sprite_ref(node: &WzNode) -> Option<SpriteRef> {
    if let Some(link) = text_of(node.find("_outlink")).filter(|link| !link.is_empty()) {
        return Some(SpriteRef::Outlink(link));
    }
    if let Some(link) = text_of(node.find("_inlink")).filter(|link| !link.is_empty()) {
        return Some(SpriteRef::Inlink(link));
    }
    matches!(
        &node.value,
        wcr_wz::WzValue::Canvas(canvas) if canvas.width > 1 || canvas.height > 1
    )
    .then(|| SpriteRef::Inlink(format!("miniMap/{}", node.name)))
}

#[cfg(test)]
mod tests {
    use wcr_wz::{WzNode, WzValue};

    use super::{MiniMapInfo, SpriteRef};
    use crate::map::MapRect;

    fn canvas(name: &str, link: Option<&str>) -> WzNode {
        let mut node = WzNode::new(
            name,
            WzValue::Canvas(wcr_wz::WzCanvas {
                width: 1,
                height: 1,
                format: 1,
                scale: 0,
                pages: 0,
                unknown1: 0,
                data_offset: 0,
                data_length: 0,
            }),
        );
        if let Some(link) = link {
            node.push(WzNode::string("_outlink", link));
        }
        node
    }

    #[test]
    fn reads_outlink_and_extra_canvases() {
        let mut node = WzNode::directory("miniMap");
        node.push(WzNode::int("width", 5830));
        node.push(WzNode::int("height", 1170));
        node.push(WzNode::int("centerX", -370));
        node.push(WzNode::int("centerY", 506));
        node.push(WzNode::int("mag", 3));
        node.push(canvas(
            "canvas",
            Some("Map/Map/Map1/_Canvas/1.img/miniMap/canvas"),
        ));
        node.push(canvas(
            "canvas1",
            Some("Map/Map/Map1/_Canvas/1.img/miniMap/canvas1"),
        ));
        node.push(canvas("canvas2", None));

        let mini = MiniMapInfo::from_node(&node);
        assert_eq!(mini.width, 5830);
        assert_eq!(
            mini.canvas,
            Some(SpriteRef::Outlink(
                "Map/Map/Map1/_Canvas/1.img/miniMap/canvas".to_owned()
            ))
        );
        assert_eq!(mini.extra_canvas.len(), 1);
        assert_eq!(
            mini.extra_canvas[0],
            SpriteRef::Outlink("Map/Map/Map1/_Canvas/1.img/miniMap/canvas1".to_owned())
        );
        assert_eq!(mini.map_region(), Some(MapRect::new(370, -506, 6_200, 664)));
    }

    #[test]
    fn map_region_needs_size() {
        let mini = MiniMapInfo {
            center_x: 10,
            center_y: -20,
            ..MiniMapInfo::default()
        };
        assert_eq!(mini.map_region(), None);
    }

    #[test]
    fn empty_outlink_falls_back_to_inlink_and_reads_inline_and_many_extra() {
        let mut node = WzNode::directory("miniMap");
        let mut main = canvas("canvas", Some(""));
        main.push(WzNode::string("_inlink", "miniMap/real"));
        node.push(main);

        for index in 1..=18 {
            node.push(canvas(
                &format!("canvas{index}"),
                Some(&format!("Map/Map1/_Canvas/1.img/miniMap/canvas{index}")),
            ));
        }

        let mini = MiniMapInfo::from_node(&node);
        assert_eq!(
            mini.canvas,
            Some(SpriteRef::Inlink("miniMap/real".to_owned()))
        );
        assert_eq!(mini.extra_canvas.len(), 18);

        let mut inline_root = WzNode::directory("miniMap");
        inline_root.push(WzNode::new(
            "canvas",
            WzValue::Canvas(wcr_wz::WzCanvas {
                width: 64,
                height: 32,
                format: 1,
                scale: 0,
                pages: 0,
                unknown1: 0,
                data_offset: 0,
                data_length: 0,
            }),
        ));
        let inline = MiniMapInfo::from_node(&inline_root);
        assert_eq!(
            inline.canvas,
            Some(SpriteRef::Inlink("miniMap/canvas".to_owned()))
        );
    }
}
