//! 맵 배경·타일·오브젝트 (MAP-02) — 원본 `Patches2/{BackItem,TileItem,ObjItem}.cs`.
//!
//! 여기서는 **배치 정보와 스프라이트 키**만 만든다. 원본 `LoadFromNode`가 읽는 값을 그대로 옮겼고,
//! 그림 해석(`Map/Back|Tile|Obj/<세트>.img/...`)은 앱이, 합성은 `wcr-render::map`이 맡는다.
//!
//! # 원본과 같은 점
//!
//! * `no`는 정수로 저장된 맵도 있어 문자열로 바꿔 쓴다(원본 `GetValueEx<string>`의 변환).
//! * `back`의 `type`(0~7)을 [`TileMode`]로 옮긴 규칙(4·5는 한 방향 + 스크롤, 6·7은 양방향 + 스크롤).
//! * `back`의 투명도 기본값 255(`a`), `front`/`f`는 0이 아니면 참.
//! * `obj`의 `z`는 같은 층 안 그리기 순서다(낮을수록 먼저).

use wcr_wz::WzNode;

use super::{flag_of, int_of, text_of};

/// 배경 타일 모드(원본 `TileMode`).
///
/// 원본은 `[Flags]` 열거형이고, 여기서는 같은 비트를 갖는 뉴타입이다.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TileMode(u8);

impl TileMode {
    /// 타일하지 않음.
    pub const NONE: Self = Self(0);
    /// 가로 반복.
    pub const HORIZONTAL: Self = Self(1);
    /// 세로 반복.
    pub const VERTICAL: Self = Self(2);
    /// 가로·세로 반복.
    pub const BOTH: Self = Self(3);
    /// 가로 스크롤(카메라와 무관하게 흐른다).
    pub const SCROLL_HORIZONTAL: Self = Self(4);
    /// 세로 스크롤.
    pub const SCROLL_VERTICAL: Self = Self(8);

    /// 원본 `BackItem.GetBackTileMode` — `type` 0~7.
    #[must_use]
    pub const fn from_type(kind: i32) -> Self {
        match kind {
            0 => Self::NONE,
            1 => Self::HORIZONTAL,
            2 => Self::VERTICAL,
            3 => Self::BOTH,
            4 => Self(Self::HORIZONTAL.0 | Self::SCROLL_HORIZONTAL.0),
            5 => Self(Self::VERTICAL.0 | Self::SCROLL_VERTICAL.0),
            6 => Self(Self::BOTH.0 | Self::SCROLL_HORIZONTAL.0),
            7 => Self(Self::BOTH.0 | Self::SCROLL_VERTICAL.0),
            _ => Self::NONE,
        }
    }

    /// 비트가 켜졌는가.
    #[must_use]
    pub const fn has(self, flag: Self) -> bool {
        self.0 & flag.0 != 0
    }

    /// 가로 반복인가.
    #[must_use]
    pub const fn horizontal(self) -> bool {
        self.has(Self::HORIZONTAL)
    }

    /// 세로 반복인가.
    #[must_use]
    pub const fn vertical(self) -> bool {
        self.has(Self::VERTICAL)
    }

    /// 가로 스크롤인가.
    #[must_use]
    pub const fn scroll_horizontal(self) -> bool {
        self.has(Self::SCROLL_HORIZONTAL)
    }

    /// 세로 스크롤인가.
    #[must_use]
    pub const fn scroll_vertical(self) -> bool {
        self.has(Self::SCROLL_VERTICAL)
    }

    /// 아무 타일도 하지 않는가.
    #[must_use]
    pub const fn is_none(self) -> bool {
        self.0 == 0
    }
}

/// 배경 하나(원본 `BackItem`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Back {
    /// 목록에서의 순서(원본 `Index` — 뒤쪽은 이 순서로 그린다).
    pub index: u32,
    /// `bS` — 배경 세트 이름(`Map/Back/<bS>.img`).
    pub set: Option<String>,
    /// `no`(정수로 저장된 맵도 있다).
    pub no: Option<String>,
    /// `ani` — 0: `back`, 1: `ani`, 2: `spine<no>`.
    pub ani: i32,
    /// `spineNo`.
    pub spine_no: Option<i32>,
    /// `spineAni`.
    pub spine_ani: Option<String>,
    /// `x`.
    pub x: i32,
    /// `y`.
    pub y: i32,
    /// `cx` — 가로 타일 간격(0이면 그림 폭).
    pub cx: i32,
    /// `cy` — 세로 타일 간격(0이면 그림 높이).
    pub cy: i32,
    /// `rx` — 가로 시차 비율(%).
    pub rx: i32,
    /// `ry` — 세로 시차 비율(%).
    pub ry: i32,
    /// `w` — `wx`/`wy`를 절대 거리로 해석하는가.
    pub absolute_distance: bool,
    /// `wx`.
    pub wx: i32,
    /// `wy`.
    pub wy: i32,
    /// `flowX` — 흐르는 애니메이션 속도(없으면 시차 이동).
    pub flow_x: Option<i32>,
    /// `flowY`.
    pub flow_y: Option<i32>,
    /// `a` — 투명도(0~255).
    pub alpha: u8,
    /// `type` → [`TileMode`].
    pub tile_mode: TileMode,
    /// `screenMode` — 해상도별 표시 조건(0이면 항상).
    pub screen_mode: i32,
    /// `f` — 좌우 뒤집기.
    pub flip: bool,
    /// `front` — 층보다 나중에 그리는 배경.
    pub is_front: bool,
}

impl Default for Back {
    fn default() -> Self {
        Self {
            index: 0,
            set: None,
            no: None,
            ani: 0,
            spine_no: None,
            spine_ani: None,
            x: 0,
            y: 0,
            cx: 0,
            cy: 0,
            rx: 0,
            ry: 0,
            absolute_distance: false,
            wx: 0,
            wy: 0,
            flow_x: None,
            flow_y: None,
            alpha: 255,
            tile_mode: TileMode::NONE,
            screen_mode: 0,
            flip: false,
            is_front: false,
        }
    }
}

impl Back {
    /// 노드 하나를 읽는다.
    #[must_use]
    pub fn from_node(node: &WzNode, sequence: usize) -> Self {
        let index = node.name.parse().ok().unwrap_or(sequence as u32);
        Self {
            index,
            set: text_of(node.find("bS")),
            no: text_of(node.find("no")),
            ani: int_of(node.find("ani")).unwrap_or(0),
            spine_no: int_of(node.find("spineNo")),
            spine_ani: text_of(node.find("spineAni")),
            x: int_of(node.find("x")).unwrap_or(0),
            y: int_of(node.find("y")).unwrap_or(0),
            cx: int_of(node.find("cx")).unwrap_or(0),
            cy: int_of(node.find("cy")).unwrap_or(0),
            rx: int_of(node.find("rx")).unwrap_or(0),
            ry: int_of(node.find("ry")).unwrap_or(0),
            absolute_distance: flag_of(node.find("w")),
            wx: int_of(node.find("wx")).unwrap_or(0),
            wy: int_of(node.find("wy")).unwrap_or(0),
            flow_x: int_of(node.find("flowX")),
            flow_y: int_of(node.find("flowY")),
            alpha: u8::try_from(int_of(node.find("a")).unwrap_or(255)).unwrap_or(255),
            tile_mode: TileMode::from_type(int_of(node.find("type")).unwrap_or(0)),
            screen_mode: int_of(node.find("screenMode")).unwrap_or(0),
            flip: flag_of(node.find("f")),
            is_front: flag_of(node.find("front")),
        }
    }

    /// 그림이 들어 있는 폴더(`back`/`ani`/`spine<no>`, 원본 `PreloadResource(BackItem)`).
    #[must_use]
    pub fn view_dir(&self) -> Option<String> {
        match self.ani {
            0 => Some("back".to_owned()),
            1 => Some("ani".to_owned()),
            2 => Some(format!("spine{}", self.spine_no?)),
            _ => None,
        }
    }

    /// 스프라이트 키(`Map/Back/<bS>.img/<back|ani|spineN>/<no>`).
    ///
    /// 세트 이름이나 번호가 비어 있으면(실데이터 `000000000.img`처럼 `bS`가 빈 문자열) `None`이다
    /// — 원본도 그런 배경은 그림을 찾지 못한다.
    #[must_use]
    pub fn sprite_key(&self) -> Option<String> {
        let set = self.set.as_deref().filter(|set| !set.is_empty())?;
        let no = self.no.as_deref().filter(|no| !no.is_empty())?;
        Some(format!("Map/Back/{set}.img/{}/{no}", self.view_dir()?))
    }

    /// 가로 타일 간격(그림 폭을 모르면 `None`).
    #[must_use]
    pub fn tile_step_x(&self, image_width: u32) -> Option<u32> {
        if !self.tile_mode.horizontal() {
            return None;
        }
        let step = if self.cx > 0 {
            u32::try_from(self.cx).ok()?
        } else {
            image_width
        };
        (step > 0).then_some(step)
    }

    /// 세로 타일 간격(그림 높이를 모르면 `None`).
    #[must_use]
    pub fn tile_step_y(&self, image_height: u32) -> Option<u32> {
        if !self.tile_mode.vertical() {
            return None;
        }
        let step = if self.cy > 0 {
            u32::try_from(self.cy).ok()?
        } else {
            image_height
        };
        (step > 0).then_some(step)
    }
}

/// 타일 하나(원본 `TileItem`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tile {
    /// 목록에서의 순서(같은 그리기 z에서의 순서).
    pub index: u32,
    /// `u` — 타일 종류(`bsc`, `enH1` …).
    pub u: Option<String>,
    /// `no`.
    pub no: Option<String>,
    /// `x`.
    pub x: i32,
    /// `y`.
    pub y: i32,
    /// `zM` — 원본 `TileItem`은 읽지 않는다(참고용으로 남긴다).
    pub z_m: Option<i32>,
}

impl Tile {
    /// 노드 하나를 읽는다.
    #[must_use]
    pub fn from_node(node: &WzNode, sequence: usize) -> Self {
        Self {
            index: node.name.parse().ok().unwrap_or(sequence as u32),
            u: text_of(node.find("u")),
            no: text_of(node.find("no")),
            x: int_of(node.find("x")).unwrap_or(0),
            y: int_of(node.find("y")).unwrap_or(0),
            z_m: int_of(node.find("zM")),
        }
    }
}

/// 오브젝트 하나(원본 `ObjItem`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Obj {
    /// 목록에서의 순서(같은 z에서의 순서).
    pub index: u32,
    /// `oS` — 오브젝트 세트(`Map/Obj/<oS>.img`).
    pub set: Option<String>,
    /// `l0`.
    pub l0: Option<String>,
    /// `l1`.
    pub l1: Option<String>,
    /// `l2`.
    pub l2: Option<String>,
    /// `x`.
    pub x: i32,
    /// `y`.
    pub y: i32,
    /// `z` — 층 안 그리기 순서.
    pub z: i32,
    /// `f` — 좌우 뒤집기.
    pub flip: bool,
    /// `hide`.
    pub hide: bool,
    /// `light` — 조명 오브젝트(원본은 일반 오브젝트로 그리지 않는다).
    pub light: bool,
    /// `spineAni`.
    pub spine_ani: Option<String>,
}

impl Obj {
    /// 노드 하나를 읽는다.
    #[must_use]
    pub fn from_node(node: &WzNode, sequence: usize) -> Self {
        Self {
            index: node.name.parse().ok().unwrap_or(sequence as u32),
            set: text_of(node.find("oS")),
            l0: text_of(node.find("l0")),
            l1: text_of(node.find("l1")),
            l2: text_of(node.find("l2")),
            x: int_of(node.find("x")).unwrap_or(0),
            y: int_of(node.find("y")).unwrap_or(0),
            z: int_of(node.find("z")).unwrap_or(0),
            flip: flag_of(node.find("f")),
            hide: flag_of(node.find("hide")),
            light: flag_of(node.find("light")),
            spine_ani: text_of(node.find("spineAni")),
        }
    }

    /// 스프라이트 키(`Map/Obj/<oS>.img/<l0>/<l1>/<l2>`).
    #[must_use]
    pub fn sprite_key(&self) -> Option<String> {
        let set = self.set.as_deref().filter(|set| !set.is_empty())?;
        let l0 = self.l0.as_deref().filter(|part| !part.is_empty())?;
        let l1 = self.l1.as_deref().filter(|part| !part.is_empty())?;
        let l2 = self.l2.as_deref().filter(|part| !part.is_empty())?;
        Some(format!("Map/Obj/{set}.img/{l0}/{l1}/{l2}"))
    }
}

#[cfg(test)]
mod tests {
    use wcr_wz::WzNode;

    use super::{Back, Obj, Tile, TileMode};

    #[test]
    fn tile_mode_follows_upstream_type_table() {
        assert!(TileMode::from_type(0).is_none());
        assert!(TileMode::from_type(1).horizontal());
        assert!(!TileMode::from_type(1).vertical());
        assert!(TileMode::from_type(2).vertical());
        assert!(TileMode::from_type(3).horizontal() && TileMode::from_type(3).vertical());
        assert!(TileMode::from_type(4).horizontal());
        assert!(TileMode::from_type(4).scroll_horizontal());
        assert!(!TileMode::from_type(4).scroll_vertical());
        assert!(TileMode::from_type(5).scroll_vertical());
        assert!(TileMode::from_type(6).horizontal() && TileMode::from_type(6).vertical());
        assert!(TileMode::from_type(6).scroll_horizontal());
        assert!(TileMode::from_type(7).scroll_vertical());
        assert!(TileMode::from_type(99).is_none());
    }

    #[test]
    fn back_reads_numeric_no_and_alpha_default() {
        let mut node = WzNode::directory("4");
        node.push(WzNode::string("bS", "grassySoil"));
        node.push(WzNode::int("no", 8));
        node.push(WzNode::int("type", 4));
        node.push(WzNode::int("front", 1));
        let back = Back::from_node(&node, 0);
        assert_eq!(back.index, 4);
        assert_eq!(
            back.sprite_key().as_deref(),
            Some("Map/Back/grassySoil.img/back/8")
        );
        assert_eq!(back.alpha, 255);
        assert!(back.is_front);
        assert_eq!(back.tile_step_x(100), Some(100));
        assert_eq!(back.tile_step_y(100), None);
    }

    #[test]
    fn back_with_spine_and_broken_ani() {
        let mut node = WzNode::directory("0");
        node.push(WzNode::string("bS", "x"));
        node.push(WzNode::int("ani", 2));
        node.push(WzNode::int("spineNo", 3));
        node.push(WzNode::string("no", "1"));
        let back = Back::from_node(&node, 0);
        assert_eq!(
            back.sprite_key().as_deref(),
            Some("Map/Back/x.img/spine3/1")
        );

        let mut broken = WzNode::directory("0");
        broken.push(WzNode::string("bS", "x"));
        broken.push(WzNode::int("ani", 9));
        broken.push(WzNode::string("no", "1"));
        assert_eq!(Back::from_node(&broken, 0).sprite_key(), None);
    }

    #[test]
    fn empty_set_names_have_no_sprite() {
        let mut back = WzNode::directory("0");
        back.push(WzNode::string("bS", ""));
        back.push(WzNode::int("no", 0));
        assert_eq!(Back::from_node(&back, 0).sprite_key(), None);

        let mut obj = WzNode::directory("0");
        obj.push(WzNode::string("oS", ""));
        obj.push(WzNode::string("l0", ""));
        obj.push(WzNode::string("l1", ""));
        obj.push(WzNode::string("l2", ""));
        assert_eq!(Obj::from_node(&obj, 0).sprite_key(), None);
    }

    #[test]
    fn tile_and_obj_keys_need_all_components() {
        let mut tile = WzNode::directory("7");
        tile.push(WzNode::string("u", "bsc"));
        tile.push(WzNode::int("no", 2));
        tile.push(WzNode::int("zM", 7));
        let tile = Tile::from_node(&tile, 0);
        assert_eq!(tile.no.as_deref(), Some("2"));
        assert_eq!(tile.z_m, Some(7));

        let mut obj = WzNode::directory("1");
        obj.push(WzNode::string("oS", "houseGS"));
        obj.push(WzNode::string("l0", "house6"));
        obj.push(WzNode::string("l1", "deco"));
        obj.push(WzNode::string("l2", "0"));
        obj.push(WzNode::int("z", 4));
        obj.push(WzNode::int("f", 1));
        let obj = Obj::from_node(&obj, 0);
        assert_eq!(
            obj.sprite_key().as_deref(),
            Some("Map/Obj/houseGS.img/house6/deco/0")
        );
        assert_eq!(obj.z, 4);
        assert!(obj.flip);

        let empty = WzNode::directory("2");
        assert_eq!(Obj::from_node(&empty, 0).sprite_key(), None);
    }
}
