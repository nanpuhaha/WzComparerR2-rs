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

use super::condition::DisplayCondition;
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
    /// `backTags` 태그·퀘스트 조건(이슈 #38 S1).
    pub condition: DisplayCondition,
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
            condition: DisplayCondition::default(),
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
            alpha: int_of(node.find("a")).unwrap_or(255).clamp(0, 255) as u8,
            tile_mode: TileMode::from_type(int_of(node.find("type")).unwrap_or(0)),
            screen_mode: int_of(node.find("screenMode")).unwrap_or(0),
            flip: flag_of(node.find("f")),
            is_front: flag_of(node.find("front")),
            condition: DisplayCondition::from_back(node),
        }
    }

    /// 그림이 들어 있는 폴더(`back`/`ani`/`spine<no>`, 원본 `PreloadResource(BackItem)`).
    #[must_use]
    pub fn view_dir(&self) -> Option<String> {
        match self.ani {
            0 => Some("back".to_owned()),
            1 => Some("ani".to_owned()),
            2 => Some(match self.spine_no {
                Some(number) => format!("spine{number}"),
                // `spineNo`가 없는 배경은 폴더 이름이 `spine`이다(원본 `$"spine{null}"` = "spine").
                None => "spine".to_owned(),
            }),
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

/// 오브젝트 이동 한 구간(원본 `MoveNode`).
///
/// 실제 데이터는 오브젝트 그림 세트(`Map/Obj/<oS>.img/<l0>/<l1>/<l2>/0`)의 자식에 있다.
/// 그래서 [`Obj`]가 아니라 [`ObjMotion`]이 따로 들고, 앱이 그림을 해석할 때 함께 읽는다.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ObjMoveNode {
    /// `moveW` — 가로 진폭(또는 이동 거리).
    pub move_w: i32,
    /// `moveH` — 세로 진폭.
    pub move_h: i32,
    /// `moveP` — 한 주기(ms, 기본 5000).
    pub move_p: i32,
    /// `moveDelay` — 시작 전 대기(ms).
    pub move_delay: i32,
    /// 이 구간의 시작 위치(앞 구간 누적, 원본 `StartPos`).
    pub start_pos: (i32, i32),
    /// 이 구간의 시작 시각(앞 구간 누적, 원본 `StartTime`).
    pub start_time: i32,
    /// 마지막 구간인가(원본 `IsLastNode` — 알파 페이드아웃에 쓴다).
    pub is_last: bool,
}

impl ObjMoveNode {
    /// 구간 길이(대기 포함).
    #[must_use]
    pub const fn total_period(&self) -> i32 {
        self.move_p.saturating_add(self.move_delay)
    }

    /// 첫 구간인가(원본 `IsFirstNode` = `StartTime == 0`).
    #[must_use]
    pub const fn is_first(&self) -> bool {
        self.start_time == 0
    }
}

/// 오브젝트 이동(원본 `ObjItem.MoveType` + `MoveNode[]`).
///
/// `moveType`별 이동식은 원본 `FrmMapRender2.GetMovingObjPos` 그대로다.
///
/// | `moveType` | 움직임 |
/// |---|---|
/// | 1, 2 | 직선(`w·cos`, `h·cos`) |
/// | 3 | 원(`w·cos`, `h·sin`) |
/// | 6 | 편도(대기 → 이동, 처음/끝 알파 페이드) |
/// | 7 | 왕복(이동 후 되돌아온다) |
/// | 8 | 왕복 + 되돌아올 때 좌우 뒤집기 |
///
/// `moveR`은 원본 렌더가 읽지 않아 값만 보존한다(`zM`과 같은 처리).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ObjMotion {
    /// `moveType`(0이면 움직이지 않는다).
    pub move_type: i32,
    /// `moveR` — 원본 렌더 미사용(보존만).
    pub move_r: i32,
    /// 이동 구간.
    pub nodes: Vec<ObjMoveNode>,
}

impl ObjMotion {
    /// 그림 노드(프레임 0) 하나에서 이동 정보를 읽는다.
    ///
    /// 원본 `ObjItem.LoadFromNode`는 `Map/Obj/.../<l2>/0`에서 `moveType`·`moveNode`·
    /// `moveW`/`moveH`/`moveP`/`moveDelay`를 읽는다. `moveType`이 없으면 `None`이다.
    #[must_use]
    pub fn from_node(node: &WzNode) -> Option<Self> {
        let move_type = int_of(node.find("moveType"))?;
        if move_type <= 0 {
            return None;
        }
        let move_r = int_of(node.find("moveR")).unwrap_or(0);
        let mut nodes = Vec::new();
        match node.find("moveNode") {
            Some(move_node) => {
                // `moveNode` 자식 이름은 숫자다. 파일 순서를 그대로 누적하면 `"10"`이 `"2"` 앞에
                // 올 수 있어 `StartPos`/`StartTime`이 뒤바뀐다. 숫자 순서로 정렬한 뒤 누적한다.
                let mut children: Vec<(i64, &WzNode)> = move_node
                    .children
                    .iter()
                    .filter_map(|child| child.name.parse::<i64>().ok().map(|index| (index, child)))
                    .collect();
                children.sort_by_key(|(index, _)| *index);
                let mut start_pos = (0_i32, 0_i32);
                let mut start_time = 0_i32;
                for (_, child) in children {
                    let node = ObjMoveNode {
                        move_w: int_of(child.find("moveW")).unwrap_or(0),
                        move_h: int_of(child.find("moveH")).unwrap_or(0),
                        move_p: int_of(child.find("moveP")).unwrap_or(5000),
                        move_delay: int_of(child.find("moveDelay")).unwrap_or(0),
                        start_pos,
                        start_time,
                        is_last: false,
                    };
                    start_pos.0 = start_pos.0.saturating_add(node.move_w);
                    start_pos.1 = start_pos.1.saturating_add(node.move_h);
                    start_time = start_time.saturating_add(node.total_period().max(0));
                    nodes.push(node);
                }
            }
            None => nodes.push(ObjMoveNode {
                move_w: int_of(node.find("moveW")).unwrap_or(0),
                move_h: int_of(node.find("moveH")).unwrap_or(0),
                move_p: int_of(node.find("moveP")).unwrap_or(5000),
                move_delay: int_of(node.find("moveDelay")).unwrap_or(0),
                start_pos: (0, 0),
                start_time: 0,
                is_last: false,
            }),
        }
        if nodes.is_empty() {
            return None;
        }
        if let Some(last) = nodes.last_mut() {
            last.is_last = true;
        }
        Some(Self {
            move_type,
            move_r,
            nodes,
        })
    }

    /// 전체 주기(ms) — 0이면 움직이지 않는다.
    #[must_use]
    pub fn total_period(&self) -> i32 {
        self.nodes
            .last()
            .map(|node| node.start_time.saturating_add(node.total_period().max(0)))
            .unwrap_or(0)
    }

    /// `time_ms`가 속한 구간(원본 `CurrentMoveNode`).
    fn current_node(&self, time_ms: i64) -> Option<&ObjMoveNode> {
        let total = i64::from(self.total_period());
        if total <= 0 {
            return None;
        }
        let time = time_ms.rem_euclid(total);
        self.nodes.iter().find(|node| {
            time < i64::from(node.start_time).saturating_add(i64::from(node.total_period().max(0)))
        })
    }

    /// `moveType = 7 | 8` 왕복 위상(`2 * total_period` 주기): `(구간, 되돌아가는 중인가, 구간 내 경과 ms)`.
    fn ping_pong_phase(&self, time_ms: u32) -> Option<(&ObjMoveNode, bool, f64)> {
        let total = i64::from(self.total_period());
        if total <= 0 {
            return None;
        }
        let cycle = total.checked_mul(2)?;
        let phase = i64::from(time_ms).rem_euclid(cycle);
        if phase < total {
            let node = self.nodes.iter().find(|node| {
                let duration = i64::from(node.total_period().max(0));
                duration > 0 && phase < i64::from(node.start_time).saturating_add(duration)
            })?;
            let local = phase - i64::from(node.start_time);
            Some((node, false, local as f64))
        } else {
            let return_time = phase - total;
            let node = self.nodes.iter().rev().find(|node| {
                let duration = i64::from(node.total_period().max(0));
                let rev_end = total - i64::from(node.start_time);
                duration > 0 && return_time < rev_end
            })?;
            let duration = i64::from(node.total_period().max(0));
            let rev_start = total - (i64::from(node.start_time) + duration);
            let local = return_time - rev_start;
            Some((node, true, local as f64))
        }
    }

    /// `time_ms`에서의 위치 보정(원본 `GetMovingObjPos`).
    #[must_use]
    pub fn offset(&self, time_ms: u32) -> (f32, f32) {
        if matches!(self.move_type, 7 | 8) {
            let Some((node, back, local)) = self.ping_pong_phase(time_ms) else {
                return (0.0, 0.0);
            };
            if node.move_p <= 0 {
                return (node.start_pos.0 as f32, node.start_pos.1 as f32);
            }
            let period = f64::from(node.move_p);
            let mut progress = ((local - f64::from(node.move_delay)) / period).clamp(0.0, 1.0);
            if back {
                progress = 1.0 - progress;
            }
            return (
                (f64::from(node.move_w) * progress + f64::from(node.start_pos.0)) as f32,
                (f64::from(node.move_h) * progress + f64::from(node.start_pos.1)) as f32,
            );
        }
        let Some(node) = self.current_node(i64::from(time_ms)) else {
            return (0.0, 0.0);
        };
        if node.move_p <= 0 {
            return (0.0, 0.0);
        }
        let period = f64::from(node.move_p);
        let mut time = f64::from(time_ms);
        let (w, h) = (f64::from(node.move_w), f64::from(node.move_h));
        let lerp = |from: f64, to: f64, progress: f64| from + (to - from) * progress;
        let (dx, dy) = match self.move_type {
            1 | 2 => {
                let angle = time * std::f64::consts::TAU / period;
                (w * angle.cos(), h * angle.cos())
            }
            3 => {
                let angle = time * std::f64::consts::TAU / period;
                (w * angle.cos(), h * angle.sin())
            }
            6 => {
                let total = f64::from(self.total_period());
                if total <= 0.0 {
                    return (0.0, 0.0);
                }
                time = time.rem_euclid(total) - f64::from(node.start_time);
                let progress = ((time - f64::from(node.move_delay)) / period).clamp(0.0, 1.0);
                (
                    lerp(0.0, w, progress) + f64::from(node.start_pos.0),
                    lerp(0.0, h, progress) + f64::from(node.start_pos.1),
                )
            }
            _ => (0.0, 0.0),
        };
        (dx as f32, dy as f32)
    }

    /// `time_ms`에서의 알파(원본 `GetMovingObjPos`의 `View.Alpha`).
    ///
    /// 편도(`moveType == 6`)만 처음·끝에서 페이드한다. 나머지는 255다.
    #[must_use]
    pub fn alpha(&self, time_ms: u32) -> u8 {
        if self.move_type != 6 {
            return 255;
        }
        let Some(node) = self.current_node(i64::from(time_ms)) else {
            return 255;
        };
        let total = i64::from(self.total_period());
        if total <= 0 || node.move_p <= 0 {
            return 255;
        }
        let time = f64::from(time_ms).rem_euclid(total as f64) - f64::from(node.start_time);
        let fade = (f64::from(node.move_p) * 0.1).min(300.0);
        if fade <= 0.0 {
            return 255;
        }
        let delay = f64::from(node.move_delay);
        let progress = if node.is_first() && time <= delay + fade {
            ((time - delay) / fade).clamp(0.0, 1.0)
        } else if node.is_last && time >= delay + f64::from(node.move_p) - fade {
            ((delay + f64::from(node.move_p) - time) / fade).clamp(0.0, 1.0)
        } else {
            1.0
        };
        (255.0 * progress).round().clamp(0.0, 255.0) as u8
    }

    /// `time_ms`에서의 좌우 뒤집힘(원본 `moveType == 8`의 `View.Flip`).
    #[must_use]
    pub fn flip(&self, time_ms: u32, base: bool) -> bool {
        if self.move_type != 8 {
            return base;
        }
        let Some((node, back, _)) = self.ping_pong_phase(time_ms) else {
            return base;
        };
        if node.move_p <= 0 {
            return base;
        }
        if back { !base } else { base }
    }
}

/// 오브젝트 하나(원본 `ObjItem`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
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
    /// `tags`·`quest`·`questex` 조건(이슈 #38 S1).
    pub condition: DisplayCondition,
    /// `event/<index>` — 충돌·슬롯 조건과 재생할 맵 이벤트(원본 `ItemEvent`).
    pub events: Vec<ObjEvent>,
}

/// 오브젝트 이벤트(원본 `ItemEvent`) — `event/<index>`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObjEvent {
    /// 노드 이름(원본 `Index`).
    pub index: String,
    /// `condition/collision`.
    pub collision: Option<String>,
    /// `condition/slotName` — 스파인 슬롯(히트 영역).
    pub slot_name: Option<String>,
    /// `condition/target`.
    pub target: Option<String>,
    /// `animation`(이벤트 노드 바로 아래).
    pub animation: Option<String>,
    /// `action/playEffect/*`의 값 — [`super::MapEvent::index`]를 가리킨다(문자열로 못 읽는 값은 버린다).
    pub action_keys: Vec<String>,
}

impl ObjEvent {
    /// `event` 노드의 자식들을 파일 순서대로 읽는다.
    #[must_use]
    pub fn list_from_node(node: Option<&WzNode>) -> Vec<Self> {
        let Some(node) = node else {
            return Vec::new();
        };
        node.children
            .iter()
            .map(|event| {
                let condition = event.find_last("condition");
                Self {
                    index: event.name.clone(),
                    collision: text_of(condition.and_then(|c| c.find_last("collision"))),
                    slot_name: text_of(condition.and_then(|c| c.find_last("slotName"))),
                    target: text_of(condition.and_then(|c| c.find_last("target"))),
                    animation: text_of(event.find_last("animation")),
                    action_keys: event
                        .find_last("action")
                        .and_then(|action| action.find_last("playEffect"))
                        .map(|effects| {
                            effects
                                .children
                                .iter()
                                .filter_map(|key| text_of(Some(key)))
                                .collect()
                        })
                        .unwrap_or_default(),
                }
            })
            .collect()
    }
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
            condition: DisplayCondition::from_obj(node),
            events: ObjEvent::list_from_node(node.find_last("event")),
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

    use super::{Back, Obj, ObjMotion, Tile, TileMode};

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
    fn obj_motion_reads_move_nodes_and_offsets() {
        // 원본 `ObjItem.LoadFromNode`는 프레임 0 노드에서 moveType/moveNode를 읽는다.
        let mut frame = WzNode::directory("0");
        frame.push(WzNode::int("moveType", 7));
        frame.push(WzNode::int("moveR", 3));
        let mut move_node = WzNode::directory("moveNode");
        let mut first = WzNode::directory("0");
        first.push(WzNode::int("moveW", 20));
        first.push(WzNode::int("moveH", 0));
        first.push(WzNode::int("moveP", 1000));
        first.push(WzNode::int("moveDelay", 250));
        move_node.push(first);
        frame.push(move_node);
        let motion = ObjMotion::from_node(&frame).expect("이동 정보");
        assert_eq!(motion.move_type, 7);
        assert_eq!(motion.move_r, 3);
        assert_eq!(motion.total_period(), 1250);
        assert_eq!(motion.nodes[0].total_period(), 1250);
        assert!(motion.nodes[0].is_first() && motion.nodes[0].is_last);

        // 왕복: 대기 250ms 동안 0, 이동 끝(1250ms)에 20, 되돌아온 끝(2250ms)에 0.
        assert!((motion.offset(0).0 - 0.0).abs() < 1e-3);
        assert!(
            (motion.offset(1_250).0 - 20.0).abs() < 1e-3,
            "{:?}",
            motion.offset(1_250)
        );
        // 되돌아오는 중(2250ms)에는 1/4쯤 남고, 주기 끝(2500ms)에 0으로 돌아온다.
        assert!(
            (motion.offset(2_250).0 - 5.0).abs() < 1e-3,
            "{:?}",
            motion.offset(2_250)
        );
        assert!((motion.offset(2_500).0 - 0.0).abs() < 1e-3);
        assert_eq!(motion.alpha(0), 255);
        assert!(!motion.flip(0, false));

        // moveType 8은 되돌아올 때 뒤집힌다.
        let mut frame8 = WzNode::directory("0");
        frame8.push(WzNode::int("moveType", 8));
        let mut move_node8 = WzNode::directory("moveNode");
        let mut leg = WzNode::directory("0");
        leg.push(WzNode::int("moveW", 10));
        leg.push(WzNode::int("moveP", 1000));
        move_node8.push(leg);
        frame8.push(move_node8);
        let motion8 = ObjMotion::from_node(&frame8).expect("이동 정보");
        assert!(!motion8.flip(100, false));
        assert!(motion8.flip(1_100, false));

        // moveType 6은 처음에 알파가 0에서 올라온다.
        let mut frame6 = WzNode::directory("0");
        frame6.push(WzNode::int("moveType", 6));
        let mut move_node6 = WzNode::directory("moveNode");
        let mut one_way = WzNode::directory("0");
        one_way.push(WzNode::int("moveW", 30));
        one_way.push(WzNode::int("moveP", 2000));
        one_way.push(WzNode::int("moveDelay", 100));
        move_node6.push(one_way);
        frame6.push(move_node6);
        let motion6 = ObjMotion::from_node(&frame6).expect("이동 정보");
        assert_eq!(motion6.alpha(0), 0);
        assert_eq!(motion6.alpha(300), 255);
        // 주기(대기 100 + 이동 2000) 끝에서 거의 30에 닿고, 다음 주기 시작에서 0으로 돌아간다.
        assert!(
            motion6.offset(2_099).0 > 28.0,
            "{:?}",
            motion6.offset(2_099)
        );
        assert_eq!(motion6.offset(2_100).0, 0.0);
    }

    #[test]
    fn obj_motion_absent_without_move_type() {
        let frame = WzNode::directory("0");
        assert!(ObjMotion::from_node(&frame).is_none());
        let mut still = WzNode::directory("0");
        still.push(WzNode::int("moveType", 0));
        assert!(ObjMotion::from_node(&still).is_none());
    }

    #[test]
    fn obj_motion_guards_zero_half_and_uses_each_move_node() {
        // `moveDelay`가 `-moveP`면 half == 0 — 예전에는 `rem_euclid(0.0)`으로 NaN이 나왔다.
        let mut frame = WzNode::directory("0");
        frame.push(WzNode::int("moveType", 7));
        let mut move_node = WzNode::directory("moveNode");
        let mut leg = WzNode::directory("0");
        leg.push(WzNode::int("moveW", 10));
        leg.push(WzNode::int("moveP", 1_000));
        leg.push(WzNode::int("moveDelay", -1_000));
        move_node.push(leg);
        frame.push(move_node);
        let motion = ObjMotion::from_node(&frame).expect("이동 정보");
        let (x, y) = motion.offset(500);
        assert!(x.is_finite() && y.is_finite(), "{x},{y}");
        assert!((x - 0.0).abs() < 1e-3, "{x}");
        assert!(!motion.flip(500, false));

        // 다중 moveNode: 둘째 구간은 첫 구간의 `StartTime`·`StartPos`를 이어받는다.
        let mut frame = WzNode::directory("0");
        frame.push(WzNode::int("moveType", 7));
        let mut move_node = WzNode::directory("moveNode");
        let mut first = WzNode::directory("0");
        first.push(WzNode::int("moveW", 10));
        first.push(WzNode::int("moveP", 1_000));
        let mut second = WzNode::directory("1");
        second.push(WzNode::int("moveW", 6));
        second.push(WzNode::int("moveP", 500));
        move_node.push(first);
        move_node.push(second);
        frame.push(move_node);
        let motion = ObjMotion::from_node(&frame).expect("이동 정보");
        assert_eq!(motion.total_period(), 1_500);
        assert_eq!(motion.nodes[1].start_time, 1_000);
        assert_eq!(motion.nodes[1].start_pos, (10, 0));
        // 둘째 구간 중간(1250ms): 시작 위치 10 + 6×0.5 = 13.
        assert!(
            (motion.offset(1_250).0 - 13.0).abs() < 1e-3,
            "{:?}",
            motion.offset(1_250)
        );
    }

    #[test]
    fn move_nodes_sort_numerically_not_by_file_order() {
        // 파일 순서가 `"10"` → `"2"`여도 숫자 순서로 누적해야 `StartPos`가 맞는다.
        let mut frame = WzNode::directory("0");
        frame.push(WzNode::int("moveType", 6));
        let mut move_node = WzNode::directory("moveNode");
        let mut tenth = WzNode::directory("10");
        tenth.push(WzNode::int("moveW", 100));
        tenth.push(WzNode::int("moveP", 1_000));
        let mut second = WzNode::directory("2");
        second.push(WzNode::int("moveW", 20));
        second.push(WzNode::int("moveP", 1_000));
        move_node.push(tenth);
        move_node.push(second);
        frame.push(move_node);
        let motion = ObjMotion::from_node(&frame).expect("이동 정보");
        assert_eq!(motion.nodes.len(), 2);
        assert_eq!(motion.nodes[0].move_w, 20);
        assert_eq!(motion.nodes[1].move_w, 100);
        assert_eq!(motion.nodes[1].start_pos, (20, 0));
        assert_eq!(motion.nodes[1].start_time, 1_000);
        assert!(motion.nodes.last().is_some_and(|node| node.is_last));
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

    #[test]
    fn back_alpha_clamps_negative_to_zero_and_above_to_255() {
        let mut neg = WzNode::directory("0");
        neg.push(WzNode::int("a", -5));
        assert_eq!(Back::from_node(&neg, 0).alpha, 0);

        let mut high = WzNode::directory("1");
        high.push(WzNode::int("a", 300));
        assert_eq!(Back::from_node(&high, 1).alpha, 255);
    }

    #[test]
    fn obj_motion_skips_non_numeric_move_nodes_and_clamps_negative_period() {
        let mut frame = WzNode::directory("0");
        frame.push(WzNode::int("moveType", 6));
        let mut move_node = WzNode::directory("moveNode");
        move_node.push(WzNode::directory("info"));
        let mut first = WzNode::directory("0");
        first.push(WzNode::int("moveW", 10));
        first.push(WzNode::int("moveP", 1_000));
        first.push(WzNode::int("moveDelay", -1_500));
        let mut second = WzNode::directory("1");
        second.push(WzNode::int("moveW", 20));
        second.push(WzNode::int("moveP", 500));
        move_node.push(first);
        move_node.push(second);
        frame.push(move_node);

        let motion = ObjMotion::from_node(&frame).expect("이동 정보");
        assert_eq!(motion.nodes.len(), 2);
        assert_eq!(motion.nodes[1].start_time, 0);
        assert_eq!(motion.total_period(), 500);
    }

    #[test]
    fn obj_motion_multi_leg_ping_pong_is_continuous_and_syncs_flip() {
        let mut frame = WzNode::directory("0");
        frame.push(WzNode::int("moveType", 8));
        let mut move_node = WzNode::directory("moveNode");
        let mut first = WzNode::directory("0");
        first.push(WzNode::int("moveW", 10));
        first.push(WzNode::int("moveP", 1_000));
        let mut second = WzNode::directory("1");
        second.push(WzNode::int("moveW", 6));
        second.push(WzNode::int("moveP", 500));
        move_node.push(first);
        move_node.push(second);
        frame.push(move_node);

        let motion = ObjMotion::from_node(&frame).expect("이동 정보");
        assert_eq!(motion.total_period(), 1_500);
        // 순방향(0..1500ms): flip=false, 0 -> 10 -> 16.
        assert!(!motion.flip(500, false));
        assert!((motion.offset(500).0 - 5.0).abs() < 1e-3);
        assert!(!motion.flip(1_250, false));
        assert!((motion.offset(1_250).0 - 13.0).abs() < 1e-3);

        // 역방향(1500..3000ms): flip=true, 16 -> 10 -> 0 (연속).
        assert!(motion.flip(1_500, false));
        assert!((motion.offset(1_500).0 - 16.0).abs() < 1e-3);
        assert!(motion.flip(1_750, false));
        assert!((motion.offset(1_750).0 - 13.0).abs() < 1e-3);
        assert!(motion.flip(2_000, false));
        assert!((motion.offset(2_000).0 - 10.0).abs() < 1e-3);
        assert!(motion.flip(2_500, false));
        assert!((motion.offset(2_500).0 - 5.0).abs() < 1e-3);

        // 다음 왕복 시작(3000ms): 다시 0으로 돌아가고 flip=false.
        assert!(!motion.flip(3_000, false));
        assert!((motion.offset(3_000).0 - 0.0).abs() < 1e-3);

        // move_p <= 0인 구간에서는 flip도 뒤집히지 않는다.
        let mut zero_p = WzNode::directory("0");
        zero_p.push(WzNode::int("moveType", 8));
        zero_p.push(WzNode::int("moveP", 0));
        zero_p.push(WzNode::int("moveDelay", 1_000));
        let zero_motion = ObjMotion::from_node(&zero_p).expect("이동 정보");
        assert_eq!(zero_motion.offset(750), (0.0, 0.0));
        assert!(!zero_motion.flip(750, false));
    }
}
