//! 발판·포탈·사다리·생명체 (MAP-02) — 원본 `FootholdItem`, `PortalItem`, `LadderRopeItem`, `LifeItem`.
//!
//! 발판의 파생 값(수직/수평/뒤집힘/기울기)은 원본 `FootholdItem.LoadFromNode`가 만드는 그대로다.
//! 충돌·이동(`FootholdManager`)과 몹 AI는 [`super::foothold`]·[`super::life_ai`](MAP-07)에 있다.

use wcr_wz::WzNode;

use super::MapRect;
use super::condition::{DisplayCondition, read_quest_list, split_tags_distinct};
use super::{flag_of, float_of, int_of, text_of, uint_of};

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
        self.is_vertical() && self.y1 <= self.y2
    }

    /// 오른쪽 벽인가(원본 `RightWall`).
    #[must_use]
    pub const fn is_right_wall(&self) -> bool {
        self.is_vertical() && self.y1 >= self.y2
    }

    /// 기울기(높이/길이, 벽이면 0 — 원본 `SlopeFactor`).
    #[must_use]
    pub fn slope_factor(&self) -> f32 {
        if self.is_wall() {
            return 0.0;
        }
        let dx = f64::from(self.x2) - f64::from(self.x1);
        let dy = f64::from(self.y2) - f64::from(self.y1);
        let length = dx.hypot(dy);
        if length > 0.0 {
            (dy / length) as f32
        } else {
            0.0
        }
    }

    /// 기울기 법선 계수(원본 `SlopeNormalFactor`).
    #[must_use]
    pub fn slope_normal_factor(&self) -> f32 {
        if self.is_wall() {
            return 1.0;
        }
        let dx = f64::from(self.x2) - f64::from(self.x1);
        let dy = f64::from(self.y2) - f64::from(self.y1);
        let length = dx.hypot(dy);
        if length > 0.0 {
            (dx.abs() / length) as f32
        } else {
            1.0
        }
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
    pub const fn length(&self) -> u32 {
        self.y2.abs_diff(self.y1)
    }
}

/// 생명체 종류(원본 `LifeItem.LifeType`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LifeKind {
    /// 몹(`type == "m"`).
    Mob,
    /// NPC(`type == "n"`).
    Npc,
    /// 알 수 없는 종류.
    #[default]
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
#[derive(Debug, Clone, PartialEq, Eq, Default)]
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
    pub cy: Option<i32>,
    /// `rx0` — 이동 범위 왼쪽.
    pub rx0: Option<i32>,
    /// `rx1` — 이동 범위 오른쪽.
    pub rx1: Option<i32>,
}

impl Life {
    /// NPC 이미지 경로(`Npc/<id:07>.img`) — NPC가 아니거나 id가 0 이하면 `None`.
    ///
    /// 앱은 이 이미지를 [`super::NpcDisplayInfo::from_npc_image`]로 읽는다(이슈 #38 S1).
    #[must_use]
    pub fn npc_image_path(&self) -> Option<String> {
        (self.kind == LifeKind::Npc && self.id > 0).then(|| format!("Npc/{:07}.img", self.id))
    }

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
            cy: int_of(node.find("cy")),
            rx0: int_of(node.find("rx0")),
            rx1: int_of(node.find("rx1")),
        }
    }
    /// 스프라이트 키(`Mob|Npc/<id>.img/stand/0`).
    ///
    /// 원본은 상태 머신으로 `stand`·`move`·`fly` 중 지금 상태를 고른다. Slice 2는 정지 상태
    /// (`stand`)만 쓰고, 앱이 `stand`가 없으면 `move`, `fly` 순으로 물러난다.
    #[must_use]
    pub fn sprite_key(&self) -> Option<String> {
        let directory = match self.kind {
            LifeKind::Mob => "Mob",
            LifeKind::Npc => "Npc",
            LifeKind::Unknown => return None,
        };
        if self.id <= 0 {
            return None;
        }
        Some(format!("{directory}/{:07}.img/stand/0", self.id))
    }

    /// 상태별 스프라이트 키 후보(원본 `MobBehaviorBinding.Prefer`).
    ///
    /// 앞에서부터 시도해 **있는 그림**을 쓴다. 예: 낙하·점프는 `jump` → `fly` → `stand` →
    /// `move`, 걷기는 `move` → `fly`, 서기는 `stand` → `fly`다.
    #[must_use]
    pub fn sprite_keys_for(&self, animation: super::life_ai::LifeAnimation) -> Vec<String> {
        let directory = match self.kind {
            LifeKind::Mob => "Mob",
            LifeKind::Npc => "Npc",
            LifeKind::Unknown => return Vec::new(),
        };
        if self.id <= 0 {
            return Vec::new();
        }
        animation
            .fallbacks()
            .iter()
            .map(|name| format!("{directory}/{:07}.img/{name}/0", self.id))
            .collect()
    }
}

/// 반응기 하나(원본 `ReactorItem`).
///
/// 그림은 `Reactor/<id>.img/<단계>/0`에 있고, 단계 이동(`hit`)은 원본 `ReactorItem.Controller`의
/// 상태 머신이다. Slice 2는 처음 단계(`0`) 그림만 그린다.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Reactor {
    /// 목록에서의 순서.
    pub index: u32,
    /// `id` — 반응기 ID.
    pub id: i32,
    /// `x`.
    pub x: i32,
    /// `y`.
    pub y: i32,
    /// `f` — 좌우 뒤집기.
    pub flip: bool,
    /// `name`.
    pub name: Option<String>,
    /// `reactorTime` — 재생성 주기(ms).
    pub reactor_time: i32,
}

impl Reactor {
    /// 노드 하나를 읽는다.
    #[must_use]
    pub fn from_node(node: &WzNode, sequence: usize) -> Self {
        Self {
            index: node.name.parse().ok().unwrap_or(sequence as u32),
            id: int_of(node.find("id")).unwrap_or(0),
            x: int_of(node.find("x")).unwrap_or(0),
            y: int_of(node.find("y")).unwrap_or(0),
            flip: flag_of(node.find("f")),
            name: text_of(node.find("name")),
            reactor_time: int_of(node.find("reactorTime")).unwrap_or(0),
        }
    }

    /// 스프라이트 키(`Reactor/<id>.img/0/0`).
    ///
    /// 원본은 상태 머신으로 단계를 고르지만, 정지 화면의 기본 상태는 `0`이다.
    #[must_use]
    pub fn sprite_key(&self) -> Option<String> {
        if self.id <= 0 {
            return None;
        }
        Some(format!("Reactor/{:07}.img/0/0", self.id))
    }
}

/// 파티클 배치 하나(원본 `ParticleItem.SubParticleItem`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ParticlePlacement {
    /// `x`.
    pub x: i32,
    /// `y`.
    pub y: i32,
    /// `rx` — 가로 시차 비율(%).
    pub rx: i32,
    /// `ry`.
    pub ry: i32,
    /// `z` — 깊이(원본은 이 값으로 그리는 컨테이너를 고른다).
    pub z: i32,
    /// `path` — 다른 파티클 폴더(없으면 부모의 `path`).
    pub path: Option<String>,
    /// `startHidden`.
    pub start_hidden: bool,
    /// 배치 조건 — 태그는 자기 `tags` 노드가 있으면 그것(빈 문자열이면 빈 목록), 없으면 부모
    /// 태그. 퀘스트는 배치 자신의 `quest`(부모 `quest`는 [`Particle::condition`]).
    pub condition: DisplayCondition,
}

/// 파티클 하나(원본 `ParticleItem`).
///
/// Slice 2는 **배치 정보만** 읽고 화면에는 위치 표식을 그린다. 실제 파티클 시스템
/// (원본 `Particles/*`, MAP-06)은 Slice 4다.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Particle {
    /// 노드 이름(원본 `ParticleName`).
    pub name: String,
    /// `path` — 파티클 폴더(`Effect/particle.img/...`).
    pub path: Option<String>,
    /// `rx`(기본 -100).
    pub rx: i32,
    /// `ry`(기본 -100).
    pub ry: i32,
    /// `z`.
    pub z: i32,
    /// 배치들.
    pub placements: Vec<ParticlePlacement>,
    /// 부모 조건(`tags`·`quest`) — 퀘스트는 모든 배치에 함께 적용된다(원본 `ForPlacement`).
    pub condition: DisplayCondition,
}

impl Particle {
    /// 노드 하나를 읽는다(원본 `ParticleItem.LoadFromNode`).
    ///
    /// 숫자 이름(`0`,`1`,…) 자식이 배치이고, 없으면 노드 자체가 한 배치다. 이름이 `0,1,2…`로
    /// 연달아 있지 않아도(중간이 비었거나 `1`부터 시작해도) 숫자 순서로 끝까지 읽는다.
    #[must_use]
    pub fn from_node(node: &WzNode) -> Self {
        let path = text_of(node.find("path"));
        let rx = int_of(node.find("rx")).unwrap_or(-100);
        let ry = int_of(node.find("ry")).unwrap_or(-100);
        let z = int_of(node.find("z")).unwrap_or(0);
        let tags = read_particle_tags(node).unwrap_or_default();
        let mut placements: Vec<ParticlePlacement> = numeric_children(node)
            .into_iter()
            .map(|child| ParticlePlacement {
                x: int_of(child.find("x")).unwrap_or(0),
                y: int_of(child.find("y")).unwrap_or(0),
                rx: int_of(child.find("rx")).unwrap_or(rx),
                ry: int_of(child.find("ry")).unwrap_or(ry),
                z: int_of(child.find("z")).unwrap_or(z),
                path: text_of(child.find("path")),
                start_hidden: flag_of(child.find("startHidden")),
                condition: DisplayCondition {
                    tags: read_particle_tags(child).unwrap_or_else(|| tags.clone()),
                    quests: read_quest_list(child.find_last("quest")),
                    quest_exs: Vec::new(),
                },
            })
            .collect();
        if placements.is_empty() {
            placements.push(ParticlePlacement {
                x: int_of(node.find("x")).unwrap_or(0),
                y: int_of(node.find("y")).unwrap_or(0),
                rx,
                ry,
                z,
                path: None,
                start_hidden: flag_of(node.find("startHidden")),
                condition: DisplayCondition {
                    tags: tags.clone(),
                    ..DisplayCondition::default()
                },
            });
        }
        Self {
            name: node.name.clone(),
            path,
            rx,
            ry,
            z,
            placements,
            condition: DisplayCondition {
                tags,
                quests: read_quest_list(node.find_last("quest")),
                quest_exs: Vec::new(),
            },
        }
    }
}

/// 파티클 `tags` — 노드가 없으면 `None`(부모 상속), 있으면 빈 항목·중복을 버린 목록.
fn read_particle_tags(node: &WzNode) -> Option<Vec<String>> {
    text_of(node.find_last("tags")).map(|text| split_tags_distinct(&text))
}

/// 조명 하나(원본 `Light2D`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Light2D {
    /// `type`.
    pub kind: i32,
    /// `x`.
    pub x: i32,
    /// `y`.
    pub y: i32,
    /// `color`(ARGB 정수).
    pub color: Option<crate::Color>,
    /// `inner_radius`.
    pub inner_radius: f32,
    /// `outer_radius`.
    pub outer_radius: f32,
    /// `inner_angle`.
    pub inner_angle: f32,
    /// `outer_angle`.
    pub outer_angle: f32,
    /// `direction_angle`.
    pub direction_angle: f32,
}

/// 맵 조명(원본 `MapLight`).
///
/// 실제 빛 계산(물·빛 셰이더, MAP-05)은 Slice 4다. Slice 2는 값과 표식만 다룬다.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct MapLight {
    /// `mode`.
    pub mode: i32,
    /// `ambient_color`.
    pub ambient_color: Option<crate::Color>,
    /// `directional_light_color`.
    pub directional_light_color: Option<crate::Color>,
    /// `luminance_limit`.
    pub luminance_limit: f32,
    /// `back_color`.
    pub back_color: Option<crate::Color>,
    /// `0`,`1`,… 조명들.
    pub lights: Vec<Light2D>,
}

impl MapLight {
    /// `light` 노드를 읽는다(원본 `MapData.LoadLight`).
    ///
    /// 숫자 이름(`0`,`1`,…) 자식이 조명이다. 이름이 연달아 있지 않아도(중간이 비었거나 `1`부터
    /// 시작해도) 숫자 순서로 끝까지 읽는다.
    #[must_use]
    pub fn from_node(node: &WzNode) -> Self {
        let lights = numeric_children(node)
            .into_iter()
            .map(|child| Light2D {
                kind: int_of(child.find("type")).unwrap_or(0),
                x: int_of(child.find("x")).unwrap_or(0),
                y: int_of(child.find("y")).unwrap_or(0),
                color: argb_color(child.find("color")),
                inner_radius: float_of(child.find("inner_radius")).unwrap_or(0.0),
                outer_radius: float_of(child.find("outer_radius")).unwrap_or(0.0),
                inner_angle: float_of(child.find("inner_angle")).unwrap_or(0.0),
                outer_angle: float_of(child.find("outer_angle")).unwrap_or(0.0),
                direction_angle: float_of(child.find("direction_angle")).unwrap_or(0.0),
            })
            .collect();
        Self {
            mode: int_of(node.find("mode")).unwrap_or(0),
            ambient_color: argb_color(node.find("ambient_color")),
            directional_light_color: argb_color(node.find("directional_light_color")),
            luminance_limit: float_of(node.find("luminance_limit")).unwrap_or(0.0),
            back_color: argb_color(node.find("back_color")),
            lights,
        }
    }
}

/// ARGB 정수 하나를 색으로 읽는다(원본 `GetXnaColor`).
///
/// 알파가 `>= 0x80`이면 상위 비트가 서므로 `i32`를 거치지 않고 `u32`로 직접 읽는다(원본
/// `GetValueEx<uint>`).
fn argb_color(node: Option<&WzNode>) -> Option<crate::Color> {
    let packed = uint_of(node)?;
    Some(crate::Color {
        r: ((packed >> 16) & 0xff) as u8,
        g: ((packed >> 8) & 0xff) as u8,
        b: (packed & 0xff) as u8,
        a: ((packed >> 24) & 0xff) as u8,
    })
}

/// 숫자 이름을 가진 자식들을 이름의 수치 순서로 돌려준다(`"10"`이 `"2"` 뒤에).
///
/// 이름이 숫자가 아닌 자식(`info` 같은 설정 노드)은 건너뛴다.
fn numeric_children(node: &WzNode) -> Vec<&WzNode> {
    let mut children: Vec<(i64, &WzNode)> = node
        .children
        .iter()
        .filter_map(|child| child.name.parse::<i64>().ok().map(|index| (index, child)))
        .collect();
    children.sort_by_key(|(index, _)| *index);
    children.into_iter().map(|(_, child)| child).collect()
}

#[cfg(test)]
mod tests {
    use wcr_wz::WzNode;

    use super::{
        Foothold, LadderRope, Life, LifeKind, MapLight, Particle, Portal, PortalKind, Reactor,
    };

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
        assert_eq!(life.cy, None);
        assert_eq!(life.rx0, None);
        assert_eq!(life.rx1, None);
        assert_eq!(life.kind.label(), "NPC");
        assert_eq!(
            life.sprite_key().as_deref(),
            Some("Npc/9010000.img/stand/0")
        );

        npc.push(WzNode::int("cy", 0));
        npc.push(WzNode::int("rx0", 0));
        npc.push(WzNode::int("rx1", 0));
        let zero_coords = Life::from_node(&npc, 0);
        assert_eq!(zero_coords.cy, Some(0));
        assert_eq!(zero_coords.rx0, Some(0));
        assert_eq!(zero_coords.rx1, Some(0));
    }

    #[test]
    fn reactor_reads_node_and_sprite_key() {
        let mut node = WzNode::directory("2");
        node.push(WzNode::int("id", 221_0000));
        node.push(WzNode::int("x", 120));
        node.push(WzNode::int("y", 80));
        node.push(WzNode::int("f", 1));
        node.push(WzNode::string("name", "herb1"));
        node.push(WzNode::int("reactorTime", 9000));
        let reactor = Reactor::from_node(&node, 0);
        assert_eq!(reactor.index, 2);
        assert_eq!(reactor.id, 2_210_000);
        assert!(reactor.flip);
        assert_eq!(reactor.name.as_deref(), Some("herb1"));
        assert_eq!(
            reactor.sprite_key().as_deref(),
            Some("Reactor/2210000.img/0/0")
        );
        assert_eq!(Reactor::default().sprite_key(), None);
        // 음수 ID도 거른다(`id == 0`만 보면 `Reactor/-0000123.img/...` 같은 키가 생긴다).
        let negative = Reactor {
            id: -5,
            ..Reactor::default()
        };
        assert_eq!(negative.sprite_key(), None);
    }

    #[test]
    fn particle_reads_placements_with_inherited_values() {
        let mut node = WzNode::directory("snow");
        node.push(WzNode::string("path", "Effect/particle.img/snow"));
        node.push(WzNode::int("rx", -50));
        node.push(WzNode::int("z", 5));
        let mut first = WzNode::directory("0");
        first.push(WzNode::int("x", 10));
        first.push(WzNode::int("y", 20));
        first.push(WzNode::int("startHidden", 1));
        let mut second = WzNode::directory("1");
        second.push(WzNode::int("x", 30));
        second.push(WzNode::int("rx", -10));
        second.push(WzNode::int("z", 9));
        node.push(first);
        node.push(second);
        let particle = Particle::from_node(&node);
        assert_eq!(particle.name, "snow");
        assert_eq!(particle.placements.len(), 2);
        assert_eq!(particle.placements[0].x, 10);
        assert!(particle.placements[0].start_hidden);
        // 부모 값을 물려받는다(원본 `GetValueEx(item.Rx)` 등).
        assert_eq!(particle.placements[0].rx, -50);
        assert_eq!(particle.placements[0].z, 5);
        // 자식에 있으면 자식이 이긴다.
        assert_eq!(particle.placements[1].rx, -10);
        assert_eq!(particle.placements[1].z, 9);
    }

    #[test]
    fn particle_without_children_is_one_placement() {
        let mut node = WzNode::directory("snow");
        node.push(WzNode::int("x", 7));
        node.push(WzNode::int("y", 8));
        let particle = Particle::from_node(&node);
        assert_eq!(particle.placements.len(), 1);
        assert_eq!(particle.placements[0].x, 7);
        assert_eq!(particle.placements[0].rx, -100);
    }

    #[test]
    fn argb_color_reads_full_u32_range() {
        // 알파가 `>= 0x80`이면 `i32` 변환에서 실패해 조용히 드러냈다 — `u32`로 직접 읽는다.
        // 0xFFFF_FF00 = 알파 255, 빨강 255, 초록 255, 파랑 0.
        let mut node = WzNode::directory("light");
        node.push(WzNode::new(
            "ambient_color",
            wcr_wz::WzValue::UInt(0xFFFF_FF00),
        ));
        let light = MapLight::from_node(&node);
        let ambient = light.ambient_color.expect("환경광(UInt)");
        assert_eq!(
            (ambient.r, ambient.g, ambient.b, ambient.a),
            (255, 255, 0, 255)
        );

        // Long은 `u32` 범위까지, 그 밖은 `i32`의 2의 보수로 받는다.
        let mut node = WzNode::directory("light");
        node.push(WzNode::new(
            "back_color",
            wcr_wz::WzValue::Long(0x80FF_0000),
        ));
        let back = MapLight::from_node(&node).back_color.expect("배경색(Long)");
        assert_eq!((back.r, back.g, back.b, back.a), (255, 0, 0, 128));
        let mut node = WzNode::directory("light");
        node.push(WzNode::new(
            "back_color",
            wcr_wz::WzValue::Long(i64::from(-256_i32)),
        ));
        let back = MapLight::from_node(&node).back_color.expect("배경색(음수)");
        assert_eq!((back.r, back.g, back.b, back.a), (255, 255, 0, 255));

        // 10진·16진 문자열.
        let mut node = WzNode::directory("light");
        node.push(WzNode::string("ambient_color", "4294901760"));
        assert_eq!(
            MapLight::from_node(&node)
                .ambient_color
                .expect("10진 문자열")
                .a,
            255
        );
        let mut node = WzNode::directory("light");
        node.push(WzNode::string("ambient_color", "0x80FFFFFF"));
        let ambient = MapLight::from_node(&node)
            .ambient_color
            .expect("16진 문자열");
        assert_eq!(ambient.a, 0x80);
        assert_eq!((ambient.r, ambient.g, ambient.b), (255, 255, 255));

        // 음수 10진 문자열("-256")과 Short(-1) 부호확장.
        let mut node = WzNode::directory("light");
        node.push(WzNode::string("ambient_color", "-256"));
        let ambient = MapLight::from_node(&node)
            .ambient_color
            .expect("음수 10진 문자열");
        assert_eq!(
            (ambient.r, ambient.g, ambient.b, ambient.a),
            (255, 255, 0, 255)
        );

        let mut node = WzNode::directory("light");
        node.push(WzNode::new("back_color", wcr_wz::WzValue::Short(-1)));
        let back = MapLight::from_node(&node)
            .back_color
            .expect("Short 부호확장");
        assert_eq!((back.r, back.g, back.b, back.a), (255, 255, 255, 255));
    }

    #[test]
    fn float_of_parses_decimal_strings() {
        // 원본은 `float.Parse`라 `"0.75"`도 받는다(예전에는 `int_of`만 타 `None`이었다).
        let mut node = WzNode::directory("light");
        node.push(WzNode::string("luminance_limit", "0.75"));
        let light = MapLight::from_node(&node);
        assert!((light.luminance_limit - 0.75).abs() < 1e-6);
        let mut node = WzNode::directory("light");
        node.push(WzNode::string("luminance_limit", " 2 "));
        assert!((MapLight::from_node(&node).luminance_limit - 2.0).abs() < 1e-6);

        // NaN/Infinity는 통과하지 않는다.
        let mut node = WzNode::directory("light");
        node.push(WzNode::new(
            "luminance_limit",
            wcr_wz::WzValue::Float(f32::NAN),
        ));
        assert_eq!(MapLight::from_node(&node).luminance_limit, 0.0);
        let mut node = WzNode::directory("light");
        node.push(WzNode::string("luminance_limit", "inf"));
        assert_eq!(MapLight::from_node(&node).luminance_limit, 0.0);
    }

    #[test]
    fn numeric_children_skip_gaps_and_sort() {
        // `Particle`: 중간 번호가 비고 `1`부터 시작해도 끝까지 읽는다.
        let mut node = WzNode::directory("snow");
        let mut second = WzNode::directory("2");
        second.push(WzNode::int("x", 20));
        let mut first = WzNode::directory("1");
        first.push(WzNode::int("x", 10));
        node.push(second);
        node.push(first);
        let particle = Particle::from_node(&node);
        assert_eq!(particle.placements.len(), 2);
        assert_eq!(particle.placements[0].x, 10);
        assert_eq!(particle.placements[1].x, 20);

        // `MapLight`: `"10"`이 `"2"` 뒤에 오고, 숫자가 아닌 자식(`mode`)은 조명이 아니다.
        let mut node = WzNode::directory("light");
        node.push(WzNode::int("mode", 1));
        let mut tenth = WzNode::directory("10");
        tenth.push(WzNode::int("x", 100));
        let mut second = WzNode::directory("2");
        second.push(WzNode::int("x", 20));
        node.push(tenth);
        node.push(second);
        let light = MapLight::from_node(&node);
        assert_eq!(light.mode, 1);
        assert_eq!(light.lights.len(), 2);
        assert_eq!(light.lights[0].x, 20);
        assert_eq!(light.lights[1].x, 100);
    }

    #[test]
    fn map_light_reads_colors_and_lights() {
        let mut node = WzNode::directory("light");
        node.push(WzNode::int("mode", 1));
        // ARGB 0x80_10_20_30 = 알파 128, 빨강 16, 초록 32, 파랑 48.
        node.push(WzNode::int("ambient_color", 0x8010_2030_u32 as i32));
        node.push(WzNode::new("luminance_limit", wcr_wz::WzValue::Float(0.75)));
        let mut light = WzNode::directory("0");
        light.push(WzNode::int("type", 2));
        light.push(WzNode::int("x", 100));
        light.push(WzNode::int("y", 200));
        light.push(WzNode::int("inner_radius", 40));
        light.push(WzNode::new("outer_radius", wcr_wz::WzValue::Float(120.5)));
        node.push(light);
        let map_light = MapLight::from_node(&node);
        assert_eq!(map_light.mode, 1);
        let ambient = map_light.ambient_color.expect("환경광");
        assert_eq!(
            (ambient.r, ambient.g, ambient.b, ambient.a),
            (16, 32, 48, 128)
        );
        assert!((map_light.luminance_limit - 0.75).abs() < 1e-6);
        assert_eq!(map_light.lights.len(), 1);
        assert_eq!(map_light.lights[0].kind, 2);
        assert_eq!(map_light.lights[0].inner_radius, 40.0);
        assert!((map_light.lights[0].outer_radius - 120.5).abs() < 1e-6);
        assert!(map_light.lights[0].color.is_none());
    }

    #[test]
    fn reversed_ceiling_is_not_classified_as_vertical_wall() {
        let ceiling = Foothold {
            id: 1,
            x1: 200,
            y1: 50,
            x2: 100,
            y2: 50,
            ..Foothold::from_node(&WzNode::directory("1"), 0, 0)
        };
        assert!(ceiling.is_reversed());
        assert!(ceiling.is_wall());
        assert!(!ceiling.is_vertical());
        assert!(!ceiling.is_left_wall());
        assert!(!ceiling.is_right_wall());
    }

    #[test]
    fn slope_and_ladder_length_handle_extreme_coordinates() {
        let wide = Foothold {
            id: 1,
            x1: -1_500_000_000,
            y1: -1_500_000_000,
            x2: 1_500_000_000,
            y2: 1_500_000_000,
            ..Foothold::from_node(&WzNode::directory("1"), 0, 0)
        };
        assert!(wide.slope_factor().is_finite());
        assert!(wide.slope_normal_factor().is_finite());
        assert!(wide.slope_factor() > 0.0);
        assert!(wide.slope_normal_factor() > 0.0);

        let extreme_rope = LadderRope {
            index: 0,
            x: 0,
            y1: i32::MIN,
            y2: i32::MAX,
            is_ladder: true,
            up: false,
            page: 0,
        };
        assert_eq!(extreme_rope.length(), u32::MAX);
    }
}
