//! 발판·포탈·사다리·생명체 (MAP-02) — 원본 `FootholdItem`, `PortalItem`, `LadderRopeItem`, `LifeItem`.
//!
//! 발판의 파생 값(수직/수평/뒤집힘/기울기)은 원본 `FootholdItem.LoadFromNode`가 만드는 그대로다.
//! 충돌·이동(`FootholdManager`, MAP-07)은 Slice 2이고, 여기서는 **그리기와 진단에 필요한 값**만 둔다.

use wcr_wz::WzNode;

use super::MapRect;
use super::{flag_of, int_of, text_of};

/// 발판 하나(원본 `FootholdItem`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Foothold {
    /// `id` — 발판 번호(같은 맵에서 `prev`/`next`/`life/fh`가 이 값을 가리킨다).
    pub id: i32,
    /// `x1`.
    pub x1: i32,
    /// `y1`.
    pub y1: i32,
    /// `x2`.
    pub x2: i32,
    /// `y2`.
    pub y2: i32,
    /// `prev` — 앞 발판 id(0이면 없다).
    pub prev: i32,
    /// `next` — 다음 발판 id.
    pub next: i32,
    /// `piece`.
    pub piece: i32,
    /// 소속 층(0~7).
    pub layer: u8,
    /// 소속 그룹 번호.
    pub group: u32,
}

impl Foothold {
    /// 노드 하나를 읽는다.
    #[must_use]
    pub fn from_node(node: &WzNode, layer: u8, group: u32) -> Self {
        Self {
            id: node.name.parse().unwrap_or(0),
            x1: int_of(node.find("x1")).unwrap_or(0),
            y1: int_of(node.find("y1")).unwrap_or(0),
            x2: int_of(node.find("x2")).unwrap_or(0),
            y2: int_of(node.find("y2")).unwrap_or(0),
            prev: int_of(node.find("prev")).unwrap_or(0),
            next: int_of(node.find("next")).unwrap_or(0),
            piece: int_of(node.find("piece")).unwrap_or(0),
            layer,
            group,
        }
    }

    /// 수직(벽)인가 — 원본 `Vertical`/`Reversed`를 합친 `IsWall`(x1 >= x2).
    #[must_use]
    pub const fn is_wall(&self) -> bool {
        self.x1 >= self.x2
    }

    /// 수평인가(원본 `Flat`).
    #[must_use]
    pub const fn is_flat(&self) -> bool {
        self.y1 == self.y2
    }

    /// 수직선인가(원본 `Vertical`).
    #[must_use]
    pub const fn is_vertical(&self) -> bool {
        self.x1 == self.x2
    }

    /// 뒤집혔는가(원본 `Reversed`, x1 > x2).
    #[must_use]
    pub const fn is_reversed(&self) -> bool {
        self.x1 > self.x2
    }

    /// 왼쪽 벽인가(원본 `LeftWall`).
    #[must_use]
    pub const fn is_left_wall(&self) -> bool {
        self.is_wall() && self.y1 <= self.y2
    }

    /// 오른쪽 벽인가(원본 `RightWall`).
    #[must_use]
    pub const fn is_right_wall(&self) -> bool {
        self.is_wall() && self.y1 >= self.y2
    }

    /// 기울기(높이/길이, 벽이면 0 — 원본 `SlopeFactor`).
    #[must_use]
    pub fn slope_factor(&self) -> f32 {
        if self.is_wall() {
            return 0.0;
        }
        let dx = (self.x2 - self.x1) as f32;
        let dy = (self.y2 - self.y1) as f32;
        let length = (dx * dx + dy * dy).sqrt();
        if length > 0.0 { dy / length } else { 0.0 }
    }

    /// 기울기 법선 계수(원본 `SlopeNormalFactor`).
    #[must_use]
    pub fn slope_normal_factor(&self) -> f32 {
        if self.is_wall() {
            return 1.0;
        }
        let dx = (self.x2 - self.x1) as f32;
        let dy = (self.y2 - self.y1) as f32;
        let length = (dx * dx + dy * dy).sqrt();
        if length > 0.0 { dx.abs() / length } else { 1.0 }
    }

    /// 발판이 차지하는 사각형(원본 `FootholdArea`).
    #[must_use]
    pub fn area(&self) -> MapRect {
        MapRect::new(
            self.x1.min(self.x2),
            self.y1.min(self.y2),
            self.x1.max(self.x2),
            self.y1.max(self.y2),
        )
    }
}

/// 같은 층의 이어진 발판 묶음(원본 `FootholdGroup`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FootholdGroup {
    /// 그룹 번호(맵 전체에서 0부터).
    pub index: u32,
    /// 층(0~7).
    pub layer: u8,
    /// 그룹 안 발판(파일 순서).
    pub footholds: Vec<Foothold>,
}

impl FootholdGroup {
    /// 그룹의 사각형.
    #[must_use]
    pub fn area(&self) -> MapRect {
        self.footholds
            .iter()
            .fold(MapRect::default(), |rect, fh| rect.union(fh.area()))
    }
}

/// 포탈 종류(원본 `PortalItem.PortalTypes`).
///
/// 원본은 `string[]`에서 `pt` 값으로 찾고 범위를 벗어나면 예외다. 여기서는 표 밖 값을
/// [`PortalKind::Unknown`]으로 받아 이름 없이 그린다.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PortalKind {
    /// `sp` — 시작 지점.
    StartPoint,
    /// `pi` — 보이는 포탈.
    Invisible,
    /// `pv` — 보이는 포탈(이미지).
    Visible,
    /// `pc` — 닿으면 이동.
    Collision,
    /// `pg` — 스크립트.
    Script,
    /// `tp` — 마을 이동.
    TownPortal,
    /// `ps` — 스테이지 시작.
    StageStart,
    /// `pgi`, `psi`, `pcs`, `ph`, `psh`, `pcj`, `pci`, `pci2`, `pcig`, `pshg`, `pcc`, `pcir`.
    Other(u8),
    /// 표에 없는 값.
    Unknown(u8),
}

impl PortalKind {
    /// `pt` 값 → 종류(원본 `PortalTypes` 순서).
    #[must_use]
    pub const fn from_code(code: i32) -> Self {
        match code {
            0 => Self::StartPoint,
            1 => Self::Invisible,
            2 => Self::Visible,
            3 => Self::Collision,
            4 => Self::Script,
            5 => Self::TownPortal,
            6 => Self::StageStart,
            7..=18 => Self::Other(code as u8),
            _ => Self::Unknown(if code < 0 {
                0
            } else if code > 255 {
                255
            } else {
                code as u8
            }),
        }
    }

    /// 원본 `PortalTypes` 표의 이름(`pt` 값이 표 밖이면 `None`).
    #[must_use]
    pub const fn name(self) -> Option<&'static str> {
        const NAMES: [&str; 19] = [
            "sp", "pi", "pv", "pc", "pg", "tp", "ps", "pgi", "psi", "pcs", "ph", "psh", "pcj",
            "pci", "pci2", "pcig", "pshg", "pcc", "pcir",
        ];
        match self {
            Self::StartPoint => Some(NAMES[0]),
            Self::Invisible => Some(NAMES[1]),
            Self::Visible => Some(NAMES[2]),
            Self::Collision => Some(NAMES[3]),
            Self::Script => Some(NAMES[4]),
            Self::TownPortal => Some(NAMES[5]),
            Self::StageStart => Some(NAMES[6]),
            Self::Other(code) => {
                let index = code as usize;
                if index < NAMES.len() {
                    Some(NAMES[index])
                } else {
                    None
                }
            }
            Self::Unknown(_) => None,
        }
    }

    /// 사람이 읽는 이름(표 밖이면 `pt` 값).
    #[must_use]
    pub fn label(self) -> String {
        match self.name() {
            Some(name) => name.to_owned(),
            None => match self {
                Self::Other(code) | Self::Unknown(code) => format!("pt{code}"),
                _ => "?".to_owned(),
            },
        }
    }
}

/// 포탈 하나(원본 `PortalItem`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Portal {
    /// 목록에서의 순서(원본 `Index`).
    pub index: u32,
    /// `pn` — 포탈 이름(`sp`, `pt0` …).
    pub name: Option<String>,
    /// `pt` → [`PortalKind`].
    pub kind: PortalKind,
    /// `x`.
    pub x: i32,
    /// `y`.
    pub y: i32,
    /// `horizontalImpact` — 스프링 가로 힘.
    pub horizontal_impact: i32,
    /// `verticalImpact` — 스프링 세로 힘(원본은 `pt == 12`면 1000으로 바꾼다).
    pub vertical_impact: i32,
    /// `hRange`.
    pub h_range: i32,
    /// `vRange`.
    pub v_range: i32,
    /// `tm` — 이동할 맵 ID.
    pub to_map: Option<i32>,
    /// `tn` — 이동할 포탈 이름.
    pub to_name: Option<String>,
    /// `script`.
    pub script: Option<String>,
    /// `image` — 포탈 그림 번호(0이면 `default`).
    pub image: i32,
    /// `enchantPortal`.
    pub enchant_portal: bool,
    /// `shownAtMinimap`.
    pub shown_at_minimap: bool,
}

impl Portal {
    /// 노드 하나를 읽는다.
    #[must_use]
    pub fn from_node(node: &WzNode, sequence: usize) -> Self {
        let kind = PortalKind::from_code(int_of(node.find("pt")).unwrap_or(0));
        let mut vertical_impact = int_of(node.find("verticalImpact")).unwrap_or(0);
        if matches!(kind, PortalKind::Other(12)) {
            vertical_impact = 1000;
        }
        Self {
            index: node.name.parse().ok().unwrap_or(sequence as u32),
            name: text_of(node.find("pn")),
            kind,
            x: int_of(node.find("x")).unwrap_or(0),
            y: int_of(node.find("y")).unwrap_or(0),
            horizontal_impact: int_of(node.find("horizontalImpact")).unwrap_or(0),
            vertical_impact,
            h_range: int_of(node.find("hRange")).unwrap_or(0),
            v_range: int_of(node.find("vRange")).unwrap_or(0),
            to_map: int_of(node.find("tm")),
            to_name: text_of(node.find("tn")).filter(|name| !name.is_empty()),
            script: text_of(node.find("script")),
            image: int_of(node.find("image")).unwrap_or(0),
            enchant_portal: flag_of(node.find("enchantPortal")),
            shown_at_minimap: flag_of(node.find("shownAtMinimap")),
        }
    }

    /// 스프링 포탈인가(원본 `IsSpring`).
    #[must_use]
    pub const fn is_spring(&self) -> bool {
        self.horizontal_impact != 0 || self.vertical_impact != 0
    }

    /// 포탈 그림 폴더 이름(`default` 또는 번호 — 원본 `PreloadResource(PortalItem)`).
    #[must_use]
    pub fn image_name(&self) -> String {
        if self.image == 0 {
            "default".to_owned()
        } else {
            self.image.to_string()
        }
    }
}

/// 사다리·줄(원본 `LadderRopeItem`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LadderRope {
    /// 목록에서의 순서.
    pub index: u32,
    /// `x`.
    pub x: i32,
    /// `y1`.
    pub y1: i32,
    /// `y2`.
    pub y2: i32,
    /// `l` — 사다리 여부(1이면 사다리, 0이면 줄).
    pub is_ladder: bool,
    /// `uf` — 위로 가는 사다리인가.
    pub up: bool,
    /// `page`.
    pub page: i32,
}

impl LadderRope {
    /// 노드 하나를 읽는다.
    #[must_use]
    pub fn from_node(node: &WzNode, sequence: usize) -> Self {
        Self {
            index: node.name.parse().ok().unwrap_or(sequence as u32),
            x: int_of(node.find("x")).unwrap_or(0),
            y1: int_of(node.find("y1")).unwrap_or(0),
            y2: int_of(node.find("y2")).unwrap_or(0),
            is_ladder: int_of(node.find("l")).unwrap_or(0) != 0,
            up: int_of(node.find("uf")).unwrap_or(0) != 0,
            page: int_of(node.find("page")).unwrap_or(0),
        }
    }

    /// 길이(절댓값).
    #[must_use]
    pub fn length(&self) -> i32 {
        (self.y2 - self.y1).abs()
    }
}

/// 생명체 종류(원본 `LifeItem.LifeType`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LifeKind {
    /// 몹(`type == "m"`).
    Mob,
    /// NPC(`type == "n"`).
    Npc,
    /// 알 수 없는 종류.
    Unknown,
}

impl LifeKind {
    /// 사람이 읽는 이름.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Mob => "몹",
            Self::Npc => "NPC",
            Self::Unknown => "알 수 없음",
        }
    }
}

/// 몹·NPC 배치 하나(원본 `LifeItem`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Life {
    /// 목록에서의 순서(같은 z에서의 순서).
    pub index: u32,
    /// 종류.
    pub kind: LifeKind,
    /// `id` — 몹/NPC ID(문자열로 저장된 맵이 많다).
    pub id: i32,
    /// `x`.
    pub x: i32,
    /// `y`.
    pub y: i32,
    /// `fh` — 붙은 발판 id(0이면 공중).
    pub foothold: i32,
    /// `hide`.
    pub hide: bool,
    /// `f` — 좌우 뒤집기.
    pub flip: bool,
    /// `mobTime` — 리스폰 주기(ms).
    pub mob_time: i32,
    /// `cy`.
    pub cy: i32,
    /// `rx0` — 이동 범위 왼쪽.
    pub rx0: i32,
    /// `rx1` — 이동 범위 오른쪽.
    pub rx1: i32,
}

impl Life {
    /// 노드 하나를 읽는다.
    #[must_use]
    pub fn from_node(node: &WzNode, sequence: usize) -> Self {
        let kind = match text_of(node.find("type")).as_deref() {
            Some("m") => LifeKind::Mob,
            Some("n") => LifeKind::Npc,
            _ => LifeKind::Unknown,
        };
        Self {
            index: node.name.parse().ok().unwrap_or(sequence as u32),
            kind,
            id: int_of(node.find("id")).unwrap_or(0),
            x: int_of(node.find("x")).unwrap_or(0),
            y: int_of(node.find("y")).unwrap_or(0),
            foothold: int_of(node.find("fh")).unwrap_or(0),
            hide: flag_of(node.find("hide")),
            flip: flag_of(node.find("f")),
            mob_time: int_of(node.find("mobTime")).unwrap_or(0),
            cy: int_of(node.find("cy")).unwrap_or(0),
            rx0: int_of(node.find("rx0")).unwrap_or(0),
            rx1: int_of(node.find("rx1")).unwrap_or(0),
        }
    }
}

#[cfg(test)]
mod tests {
    use wcr_wz::WzNode;

    use super::{Foothold, LadderRope, Life, LifeKind, Portal, PortalKind};

    #[test]
    fn foothold_derived_values_match_upstream() {
        let mut node = WzNode::directory("5");
        node.push(WzNode::int("x1", 0));
        node.push(WzNode::int("y1", 0));
        node.push(WzNode::int("x2", 100));
        node.push(WzNode::int("y2", 100));
        node.push(WzNode::int("prev", 4));
        node.push(WzNode::int("next", 6));
        let flat = Foothold::from_node(&node, 0, 2);
        assert_eq!(flat.id, 5);
        assert_eq!(flat.prev, 4);
        assert_eq!(flat.next, 6);
        assert!(!flat.is_wall());
        assert!(!flat.is_flat());
        assert!((flat.slope_factor() - std::f32::consts::FRAC_1_SQRT_2).abs() < 1e-6);
        assert!((flat.slope_normal_factor() - std::f32::consts::FRAC_1_SQRT_2).abs() < 1e-6);

        let mut wall = WzNode::directory("6");
        wall.push(WzNode::int("x1", 50));
        wall.push(WzNode::int("y1", 10));
        wall.push(WzNode::int("x2", 50));
        wall.push(WzNode::int("y2", 90));
        let wall = Foothold::from_node(&wall, 1, 3);
        assert!(wall.is_wall());
        assert!(wall.is_vertical());
        assert!(wall.is_left_wall());
        assert!(!wall.is_right_wall());
        assert_eq!(wall.slope_factor(), 0.0);
        assert_eq!(wall.slope_normal_factor(), 1.0);
    }

    #[test]
    fn portal_kind_table_and_spring_rule() {
        assert_eq!(PortalKind::from_code(0).name(), Some("sp"));
        assert_eq!(PortalKind::from_code(12).name(), Some("pcj"));
        assert_eq!(PortalKind::from_code(19).name(), None);
        assert_eq!(PortalKind::from_code(99).label(), "pt99");

        let mut node = WzNode::directory("3");
        node.push(WzNode::string("pn", "pt3"));
        node.push(WzNode::int("pt", 12));
        node.push(WzNode::int("verticalImpact", 0));
        node.push(WzNode::int("horizontalImpact", 30));
        let portal = Portal::from_node(&node, 0);
        assert_eq!(portal.index, 3);
        assert_eq!(portal.vertical_impact, 1000);
        assert!(portal.is_spring());
        assert_eq!(portal.image_name(), "default");
    }

    #[test]
    fn ladder_rope_and_life_read_string_ids() {
        let mut rope = WzNode::directory("2");
        rope.push(WzNode::int("x", 10));
        rope.push(WzNode::int("y1", 300));
        rope.push(WzNode::int("y2", 100));
        rope.push(WzNode::int("l", 1));
        let rope = LadderRope::from_node(&rope, 0);
        assert_eq!(rope.length(), 200);
        assert!(rope.is_ladder);

        let mut npc = WzNode::directory("1");
        npc.push(WzNode::string("type", "n"));
        npc.push(WzNode::string("id", "9010000"));
        npc.push(WzNode::int("x", 5));
        npc.push(WzNode::int("y", 6));
        npc.push(WzNode::int("fh", 44));
        let life = Life::from_node(&npc, 0);
        assert_eq!(life.kind, LifeKind::Npc);
        assert_eq!(life.id, 9_010_000);
        assert_eq!(life.foothold, 44);
        assert_eq!(life.kind.label(), "NPC");
    }
}
