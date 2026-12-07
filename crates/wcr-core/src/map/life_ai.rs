//! 몹·NPC AI 상태 머신 (MAP-07) — 원본 `BehaviorController.cs`(2,191줄)의 결정적 부분.
//!
//! 원본은 리젠·피격·공격·추격·비행 타겟·스킬까지 한 컨트롤러에 담는다. 뷰어에 필요한 것은
//! **맵 위를 걷고 서고 떨어지는 모습**이므로, 그중 다음을 옮겼다:
//!
//! * 서기·걷기(`BaseState.Idle` + `HorizontalState`) — 2.5±2초마다 랜덤하게 방향을 고른다.
//! * 경사 이동 속도(`UpdateGroundSpeed`) — `Walk_Force`/`Walk_Drag`/급경사 미끄러짐.
//! * 발판 경계 처리 — 이어진 발판(`prev`/`next`)으로 넘어가고, 끝이면 점프·낙하·반전.
//! * 점프·낙하·중력·착지(`MoveOnFloating` + `CollisionTest`) — 벽 충돌, 아래 발판 착지.
//! * 수동/랜덤 점프(`DecideJump`/`RandomJump`).
//!
//! # 원본과 다른 점
//!
//! * 난수는 `AiRandom`(xorshift64 확산)로 **결정적**이다(같은 시드 → 같은 궤적). 원본은
//!   `System.Random`이라 실행마다 다르다 — 뷰어에서는 반복 재생이 같아야 골든이 된다.
//! * 리젠/피격/공격/추격/비행 타겟은 옮기지 않았다(사용자 입력·데미지가 없으면 관찰할 수 없다).
//!   `fly` 모션만 있는 몹은 서 있는 그림으로 표시한다(`LifeMotion::can_fly` — Slice 4).
//! * `MaxFrameRate`(33ms) 클램프와 `MaxMoveSteps`(64)는 원본과 같다.
//! * `life/cy`가 없으면 `y`를 기준 높이로 쓴다. 원본은 0을 그대로 써서 발판을 찾지
//!   못하고 `Fixed`가 되는데, 실제 배포본은 항상 `cy`를 채우므로 이 폴백은 없던 데이터용이다.

use std::collections::{BTreeMap, HashSet};
use std::sync::Arc;

use super::foothold::{FootholdGraph, blocking_contact};
use super::{Foothold, Life, LifeKind, MapData, MapRect};

const WALK_FORCE: f32 = 1400.0;
const WALK_DRAG: f32 = 800.0;
const SLIP_FORCE: f32 = 600.0;
const SLIP_SPEED_BASE: f32 = 120.0;
const SLIP_SLOPE_THRESHOLD: f32 = 0.9;
const SPEED_BASE: f32 = 125.0;
const MAX_FALL_SPEED: f32 = 670.0;
const JUMP_SPEED: f32 = 555.0;
const GRAVITY: f32 = 2000.0;
const RANDOM_JUMP_PROB: f32 = 0.003;
const JUMP_TRIGGER_RANGE: f32 = 7.0;
const MAX_DOWN_JUMP_HEIGHT: f32 = 75.0;
const RANDOM_REST_BASE: f32 = 2.5;
const RANDOM_REST_RANGE: f32 = 2.0;
const POS_GUARD_MARGIN: f32 = 500.0;
const MOVE_X_LIMIT_MARGIN: f32 = 20.0;
const MAX_MOVE_STEPS: usize = 64;
const COLLISION_TOLERANCE: f32 = 0.000_01;
const MAX_FRAME_MS: f32 = 33.0;

/// 몹·NPC가 지금 보여 줄 그림(원본 `MobBehaviorBinding`의 상태 → 애니메이션 이름).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum LifeAnimation {
    /// 서 있기(`stand`).
    #[default]
    Stand,
    /// 걷기(`move`, 없으면 `fly`).
    Move,
    /// 점프·낙하(`jump` → `fly` → `stand` → `move`).
    Jump,
    /// 낙하(그림은 `jump`와 같다 — 원본도 같은 애니메이션을 쓴다).
    Fall,
    /// 비행(`fly`).
    Fly,
}

impl LifeAnimation {
    /// WZ 폴더 이름(`stand`/`move`/`jump`/`fly`).
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Stand => "stand",
            Self::Move => "move",
            Self::Jump | Self::Fall => "jump",
            Self::Fly => "fly",
        }
    }

    /// 그림이 없을 때 물러날 순서(원본 `Prefer(...)`).
    #[must_use]
    pub const fn fallbacks(self) -> &'static [&'static str] {
        match self {
            Self::Stand => &["stand", "fly"],
            Self::Move => &["move", "fly"],
            Self::Jump | Self::Fall => &["jump", "fly", "stand", "move"],
            Self::Fly => &["fly", "stand", "move"],
        }
    }

    /// 상태 이름(사람이 읽는 값·골든).
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Stand => "stand",
            Self::Move => "move",
            Self::Jump => "jump",
            Self::Fall => "fall",
            Self::Fly => "fly",
        }
    }
}

/// 한 생명체의 지금 모습(렌더 입력).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LifePose {
    /// 월드 x.
    pub x: f32,
    /// 월드 y(발이 닿는 높이).
    pub y: f32,
    /// 좌우 뒤집힘.
    pub flip: bool,
    /// 보여 줄 그림.
    pub animation: LifeAnimation,
}

/// 생명체가 할 수 있는 움직임(원본 `SetAnimationList`의 `hasMoveMotion` 등).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LifeMotion {
    /// `move` 애니메이션이 있는가 — 걷는다.
    pub can_move: bool,
    /// `jump` 애니메이션이 있는가.
    pub can_jump: bool,
    /// `fly` 애니메이션이 있는가.
    pub can_fly: bool,
}

impl Default for LifeMotion {
    fn default() -> Self {
        Self {
            can_move: true,
            can_jump: true,
            can_fly: false,
        }
    }
}

/// 걸음 방향(원본 `HorizontalState`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Horizontal {
    #[default]
    Stop,
    Left,
    Right,
}

/// 수직 상태(원본 `VerticalState`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Vertical {
    #[default]
    Stop,
    Jump,
    Fall,
}

/// 결정적 난수(xorshift64\*).
///
/// 원본 `IRandom`의 `NextVar`/`NextPercent`와 같은 분포를 쓴다: `NextVar`는 `base ± range`
/// 균등, `NextPercent`는 `[0,1)` 균등이다.
#[derive(Debug, Clone)]
struct AiRandom {
    state: u64,
}

impl AiRandom {
    fn new(seed: u64) -> Self {
        Self { state: seed.max(1) }
    }

    fn next_u64(&mut self) -> u64 {
        let mut value = self.state;
        value ^= value << 13;
        value ^= value >> 7;
        value ^= value << 17;
        self.state = value;
        value
    }

    /// `[0, 1)` 균등.
    fn unit(&mut self) -> f32 {
        let value = self.next_u64() >> 40;
        (value as f32) / ((1_u32 << 24) as f32)
    }

    /// `[0, max)` 정수(원본 `Random.Next(max)`).
    fn next(&mut self, max: u32) -> u32 {
        if max == 0 {
            return 0;
        }
        (self.next_u64() % u64::from(max)) as u32
    }

    /// `base ± range`(원본 `NextVar`).
    fn next_var(&mut self, base: f32, range: f32) -> f32 {
        if range == 0.0 {
            return base;
        }
        base + (self.unit() * 2.0 - 1.0) * range
    }

    /// 확률(원본 `NextPercent`).
    fn next_percent(&mut self, percent: f32) -> bool {
        self.unit() < percent
    }
}

/// 몹·NPC 하나의 결정적 상태 머신.
#[derive(Debug, Clone)]
pub struct LifeController {
    /// `MapData::life` 인덱스(렌더가 [`LifePose`]로 맞춘다).
    index: usize,
    /// 몹/NPC ID.
    id: i32,
    /// 종류.
    kind: LifeKind,
    /// 기준 위치(원본 `basePos` = `(x, cy)`).
    base: (f32, f32),
    /// 기준 위치에서의 변위(원본 `relPos`).
    rel: (f32, f32),
    /// 처음 뒤집힘.
    base_flip: bool,
    /// 지금 뒤집힘.
    flip: bool,
    /// 수평 상태.
    horizontal: Horizontal,
    /// 수직 상태.
    vertical: Vertical,
    /// 수평 속도(px/s).
    h_speed: f32,
    /// 수직 속도(px/s, 아래가 +).
    v_speed: f32,
    /// 지금 붙어 있는 발판.
    cur_foothold: Option<usize>,
    /// 지금 발판의 그룹.
    cur_group: Option<usize>,
    /// 다음 상태 결정까지 남은 시간(초).
    rest: f32,
    /// 걷기 속도 상한(원본 `speed`).
    speed: f32,
    /// 미끄러짐 속도(원본 `slipSpeed`).
    slip_speed: f32,
    /// 이동 가능 x 범위.
    min_x: f32,
    /// 이동 가능 x 범위.
    max_x: f32,
    /// 처음 이동 범위(복원용).
    base_min_x: f32,
    /// 처음 이동 범위(복원용).
    base_max_x: f32,
    /// 처음 그룹(복원용).
    base_group: Option<usize>,
    /// 처음 발판(복원용).
    base_foothold: Option<usize>,
    /// 감속 중인가(원본 `deceleratingToStop`).
    decelerating: bool,
    /// 아래 점프 시작 높이(원본 `downJumpStartY`).
    down_jump_start_y: Option<f32>,
    /// 아래 점프를 시작한 발판.
    down_jump_foothold: Option<usize>,
    /// 떨어지기 시작한 발판(착지 후보에서 뺀다).
    fall_start_foothold: Option<usize>,
    /// 마지막으로 부딪힌 수직 벽.
    last_vertical_wall: Option<usize>,
    /// 점프를 시작한 x(발판 끝인지 기록).
    jump_start_x: f32,
    /// 0: 기록 없음, 1: x1, 2: x2.
    jump_start_index: u8,
    /// 할 수 있는 움직임.
    motion: LifeMotion,
    /// 움직이는가(NPC는 거짓).
    enabled: bool,
    /// 난수.
    random: AiRandom,
    /// 맵 전체 사각형(원본 `availableArea`).
    available: MapRect,
    /// 사이클 방지용 방문 표시(탐색마다 비운다).
    visited: HashSet<usize>,
    /// 그래프 — 맵 하나를 모든 컨트롤러가 **공유**한다(개체마다 복제하지 않는다).
    graph: Arc<FootholdGraph>,
    /// 현재 위치.
    pos: (f32, f32),
    /// 아래 점프가 가능한가(원본 `DownJumpEnabled` 기본 거짓).
    down_jump_enabled: bool,
}

impl LifeController {
    /// 생명체 하나로 컨트롤러를 만든다(원본 생성자 + `InitCurFoothold` + `InitMoveXLimit`).
    ///
    /// `graph`는 [`Arc`]로 받는다 — 맵의 발판 그래프는 몹·NPC 수만큼 복제할 이유가 없다
    /// ([`LifeSimulation::from_map`]).
    #[must_use]
    pub fn new(life: &Life, graph: Arc<FootholdGraph>) -> Self {
        let base = (life.x as f32, life.cy.unwrap_or(life.y) as f32);
        let available = graph.area();
        let enabled = life.kind == LifeKind::Mob && !life.hide;
        let motion = if enabled {
            LifeMotion::default()
        } else {
            LifeMotion {
                can_move: false,
                can_jump: false,
                can_fly: false,
            }
        };
        let seed = 0x9E37_79B9_7F4A_7C15_u64
            ^ (life.index as u64 + 1).wrapping_mul(0xBF58_476D_1CE4_E5B9)
            ^ (u64::from(life.id.unsigned_abs()) << 1);
        let mut controller = Self {
            index: life.index as usize,
            id: life.id,
            kind: life.kind,
            base,
            rel: (0.0, 0.0),
            base_flip: life.flip,
            flip: life.flip,
            horizontal: Horizontal::Stop,
            vertical: Vertical::Stop,
            h_speed: 0.0,
            v_speed: 0.0,
            cur_foothold: None,
            cur_group: None,
            rest: 0.0,
            speed: SPEED_BASE,
            slip_speed: SLIP_SPEED_BASE,
            min_x: available.left as f32,
            max_x: available.right as f32,
            base_min_x: available.left as f32,
            base_max_x: available.right as f32,
            base_group: None,
            base_foothold: None,
            decelerating: false,
            down_jump_start_y: None,
            down_jump_foothold: None,
            fall_start_foothold: None,
            last_vertical_wall: None,
            jump_start_x: 0.0,
            jump_start_index: 0,
            motion,
            enabled,
            random: AiRandom::new(seed),
            available,
            visited: HashSet::new(),
            graph,
            pos: base,
            down_jump_enabled: false,
        };
        controller.init_cur_foothold(base);
        // `init_cur_foothold`가 발판을 못 찾았을 때 `life/fh`가 가리키는 발판을 폴백으로 쓴다.
        if controller.cur_foothold.is_none()
            && life.foothold != 0
            && let Some(index) = controller.graph.index_of(life.foothold)
            && controller.graph.get(index).is_some_and(|fh| !fh.is_wall())
        {
            controller.set_cur_foothold(Some(index));
            controller.vertical = Vertical::Stop;
        }
        if controller.cur_foothold.is_none() {
            controller.vertical = Vertical::Stop;
        }
        controller.init_move_x_limit(life);
        controller.base_group = controller.cur_group;
        controller.base_foothold = controller.cur_foothold;
        controller.base_min_x = controller.min_x;
        controller.base_max_x = controller.max_x;
        let ground = controller.rel_on_foothold(controller.pos.0, controller.base.1);
        controller.rel = (0.0, ground);
        controller.refresh_pos();
        controller
    }

    /// 이 컨트롤러가 그리는 `life` 인덱스.
    #[must_use]
    pub const fn index(&self) -> usize {
        self.index
    }

    /// 몹/NPC ID.
    #[must_use]
    pub const fn id(&self) -> i32 {
        self.id
    }

    /// 종류.
    #[must_use]
    pub const fn kind(&self) -> LifeKind {
        self.kind
    }

    /// 지금 위치.
    #[must_use]
    pub const fn position(&self) -> (f32, f32) {
        self.pos
    }

    /// 지금 붙어 있는 발판 id(없으면 -1).
    #[must_use]
    pub fn foothold(&self) -> i32 {
        self.cur_foothold
            .and_then(|index| self.graph.get(index))
            .map_or(-1, |foothold| foothold.id)
    }

    /// 좌우 뒤집힘.
    #[must_use]
    pub const fn flip(&self) -> bool {
        self.flip
    }

    /// 지금 보여 줄 그림.
    #[must_use]
    pub fn animation(&self) -> LifeAnimation {
        match self.vertical {
            Vertical::Jump => LifeAnimation::Jump,
            Vertical::Fall => LifeAnimation::Fall,
            Vertical::Stop => {
                if self.horizontal == Horizontal::Stop {
                    LifeAnimation::Stand
                } else {
                    LifeAnimation::Move
                }
            }
        }
    }

    /// 지금 모습(렌더 입력).
    #[must_use]
    pub fn pose(&self) -> LifePose {
        LifePose {
            x: self.pos.0,
            y: self.pos.1,
            flip: self.flip,
            animation: self.animation(),
        }
    }

    /// 한 프레임 진행한다. `dt_ms`는 실제 경과(ms)이고 33ms로 자른다(원본 `MaxFrameRate`).
    pub fn step(&mut self, dt_ms: f32) {
        if !self.enabled || (self.cur_foothold.is_none() && self.vertical == Vertical::Stop) {
            return;
        }
        if !(dt_ms.is_finite() && dt_ms > 0.0) {
            return;
        }
        let elapsed = dt_ms.min(MAX_FRAME_MS) / 1000.0;
        self.advance(elapsed);
        // 어떤 데이터에서도 좌표가 NaN/무한이 되면 시작 위치로 돌린다(그림이 사라지지 않게).
        if !self.pos.0.is_finite() || !self.pos.1.is_finite() {
            self.rel = (0.0, 0.0);
            self.refresh_pos();
            self.h_speed = 0.0;
            self.v_speed = 0.0;
            self.set_cur_foothold(self.base_foothold);
            self.horizontal = Horizontal::Stop;
            self.set_vertical(Vertical::Stop);
            self.reset_auxiliary_state();
        }
        // 원본은 이동 뒤에 남은 시간을 깎고, 떠 있으면 상태를 바꾸지 않는다.
        self.rest -= elapsed;
        if self.rest <= 0.0 && self.vertical == Vertical::Stop {
            self.decide_state();
            self.rest = self.random.next_var(RANDOM_REST_BASE, RANDOM_REST_RANGE);
        }
    }

    /// 기준 위치 + 변위(원본 `CurPos`).
    fn pos(&self) -> (f32, f32) {
        self.pos
    }

    fn refresh_pos(&mut self) {
        self.pos = (self.base.0 + self.rel.0, self.base.1 + self.rel.1);
    }

    fn advance(&mut self, elapsed: f32) {
        let leftover = self.move_on_ground(elapsed);
        self.move_on_floating(leftover);
        self.decide_jump();
        self.random_jump();
        self.pos_guard();
    }

    fn decide_state(&mut self) {
        if self.vertical != Vertical::Stop {
            return;
        }
        if !self.motion.can_move {
            return;
        }
        let coef = self.random.next(4);
        match coef {
            0 => {
                self.set_horizontal(Horizontal::Left);
                self.flip = false;
            }
            1 => {
                self.set_horizontal(Horizontal::Right);
                self.flip = true;
            }
            _ => self.set_horizontal(Horizontal::Stop),
        }
    }

    fn set_horizontal(&mut self, state: Horizontal) {
        if self.horizontal == state {
            return;
        }
        let previous = self.horizontal;
        self.decelerating = state == Horizontal::Stop
            && matches!(previous, Horizontal::Left | Horizontal::Right)
            && self.vertical == Vertical::Stop
            && self.h_speed != 0.0;
        self.horizontal = state;
    }

    fn set_vertical(&mut self, state: Vertical) {
        if state != Vertical::Stop {
            self.decelerating = false;
        }
        self.vertical = state;
    }

    fn current_foothold(&self) -> Option<&Foothold> {
        self.cur_foothold.and_then(|index| self.graph.get(index))
    }

    /// `x`에서 현재 발판의 높이와 `y`의 차이(원본 `GetRelYOnFoothold`).
    fn rel_on_foothold(&self, x: f32, y: f32) -> f32 {
        match self.current_foothold() {
            Some(foothold) if !foothold.is_vertical() => self.graph.y_on(foothold, x) as f32 - y,
            _ => 0.0,
        }
    }

    fn snap_to_ground(&mut self) {
        let y = self.rel_on_foothold(self.pos.0, self.base.1);
        self.rel.1 = y;
        self.refresh_pos();
    }

    fn set_cur_foothold(&mut self, next: Option<usize>) {
        if self.cur_foothold == next {
            return;
        }
        let previous_group = self.cur_group;
        self.cur_foothold = next;
        self.cur_group = next.and_then(|index| self.graph.group_of(index));
        if self.cur_group != previous_group && self.cur_group.is_some() {
            self.update_move_x_limit();
        }
    }

    fn init_cur_foothold(&mut self, pos: (f32, f32)) {
        if !pos.0.is_finite() || !pos.1.is_finite() {
            return;
        }
        let mut below: Option<(i32, usize)> = None;
        let mut upper: Option<(i32, usize)> = None;
        for group in self.graph.groups_at_x(pos.0.round() as i32) {
            for index in self.graph.group_members(group) {
                let Some(foothold) = self.graph.get(*index) else {
                    continue;
                };
                if foothold.is_wall() {
                    continue;
                }
                let area = foothold.area();
                if !(area.left as f32..=area.right as f32).contains(&pos.0) {
                    continue;
                }
                let value = self.graph.y_on(foothold, pos.0);
                if f64::from(value) >= f64::from(pos.1) {
                    if below.is_none_or(|(best, _)| value < best) {
                        below = Some((value, *index));
                    }
                } else if upper.is_none_or(|(best, _)| value > best) {
                    upper = Some((value, *index));
                }
            }
        }
        let selected = match (below, upper) {
            (Some((_, below_index)), Some((upper_y, upper_index))) => {
                if pos.1 - upper_y as f32 <= 15.0 {
                    Some(upper_index)
                } else {
                    Some(below_index)
                }
            }
            (Some((_, index)), None) | (None, Some((_, index))) => Some(index),
            (None, None) => None,
        };
        if let Some(index) = selected {
            self.set_cur_foothold(Some(index));
            self.rel.1 = self.rel_on_foothold(pos.0, self.base.1);
            self.refresh_pos();
        }
    }

    fn init_move_x_limit(&mut self, life: &Life) {
        let area = self.available;
        self.min_x = life
            .rx0
            .map_or(area.left as f32, |value| value as f32)
            .max(area.left as f32);
        self.max_x = life
            .rx1
            .map_or(area.right as f32, |value| value as f32)
            .min(area.right as f32);
        // `rx0 > rx1`이거나 `rx1 < available.left`인 발판에서는 두 한계가 뒤집혀
        // `min_x > max_x`가 될 수 있다. 그대로 두면 궤적 판정의 `clamp(min_x, max_x)`가
        // `min <= max` 단언에 걸려 패닉하므로 **둘 다** 기준 위치를 포함하게 넓힌다.
        self.min_x = self.min_x.min(self.base.0);
        self.max_x = self.max_x.max(self.base.0);
        // 평평한 발판 묶음의 끝에서 ±20px까지 넓힌다(원본 주석의 실데이터 근거).
        if let Some(foothold) = self.current_foothold()
            && foothold.is_flat()
        {
            let mut min = foothold.area().left as f32 + MOVE_X_LIMIT_MARGIN;
            let mut max = foothold.area().right as f32 - MOVE_X_LIMIT_MARGIN;
            let mut cursor = self.cur_foothold;
            self.visited.clear();
            while let Some(index) = cursor {
                if !self.visited.insert(index) {
                    break;
                }
                let Some(prev) = self.graph.prev_of(index) else {
                    break;
                };
                let Some(prev_fh) = self.graph.get(prev) else {
                    break;
                };
                if !prev_fh.is_flat() || prev_fh.is_wall() {
                    break;
                }
                min = prev_fh.area().left as f32 + MOVE_X_LIMIT_MARGIN;
                cursor = Some(prev);
            }
            let mut cursor = self.cur_foothold;
            self.visited.clear();
            while let Some(index) = cursor {
                if !self.visited.insert(index) {
                    break;
                }
                let Some(next) = self.graph.next_of(index) else {
                    break;
                };
                let Some(next_fh) = self.graph.get(next) else {
                    break;
                };
                if !next_fh.is_flat() || next_fh.is_wall() {
                    break;
                }
                max = next_fh.area().right as f32 - MOVE_X_LIMIT_MARGIN;
                cursor = Some(next);
            }
            self.min_x = self.min_x.min(min);
            self.max_x = self.max_x.max(max);
        }
    }

    fn update_move_x_limit(&mut self) {
        self.min_x = self.base_min_x;
        self.max_x = self.base_max_x;
        if self.cur_group != self.base_group
            && let Some(area) = self
                .cur_group
                .and_then(|group| self.graph.group_area(group))
        {
            let margin = move_limit_margin(area);
            self.min_x = self.min_x.min(area.left as f32 + margin);
            self.max_x = self.max_x.max(area.right as f32 - margin);
        }
        self.min_x = self.min_x.min(self.pos.0.floor());
        self.max_x = self.max_x.max(self.pos.0.ceil());
    }

    fn end_of_range(&self, x: f32) -> bool {
        x < self.min_x || x > self.max_x
    }

    fn next_foothold(&self, dir: i32) -> Option<usize> {
        let current_index = self.cur_foothold?;
        let current = self.graph.get(current_index)?;
        let next_index = if dir < 0 {
            self.graph.prev_of(current_index)
        } else {
            self.graph.next_of(current_index)
        }?;
        let next = self.graph.get(next_index)?;
        if next.is_wall() {
            return None;
        }
        let contiguous = if dir < 0 {
            next.x2 == current.x1 && next.y2 == current.y1
        } else {
            next.x1 == current.x2 && next.y1 == current.y2
        };
        contiguous.then_some(next_index)
    }

    fn is_last_foothold(&self, dir: i32) -> bool {
        let Some(current) = self.cur_foothold else {
            return true;
        };
        if dir < 0 {
            self.graph.prev_of(current).is_none()
        } else {
            self.graph.next_of(current).is_none()
        }
    }

    fn is_floating(&self) -> bool {
        matches!(self.vertical, Vertical::Jump | Vertical::Fall)
    }

    fn force_move_stop(&self) -> bool {
        false
    }

    // ---------------------------------------------------------------------
    // 수평 이동(원본 `MoveOnGround` + `UpdateGroundSpeed`)
    // ---------------------------------------------------------------------

    fn update_ground_speed(&mut self, dt: f32) -> (f32, f32, f32) {
        let (slope, normal) = self.current_foothold().map_or((0.0, 1.0), |fh| {
            (fh.slope_factor(), fh.slope_normal_factor())
        });
        let input = match self.horizontal {
            Horizontal::Stop => 0.0,
            Horizontal::Left => -1.0,
            Horizontal::Right => 1.0,
        };
        let steep = slope.abs() > SLIP_SLOPE_THRESHOLD;
        let slip_scale = if input * slope < 0.0 { 0.5 } else { 1.0 };
        let slip_force = if steep {
            SLIP_FORCE * slope * slip_scale
        } else {
            0.0
        };
        let force = input * WALK_FORCE * normal + slip_force;
        let drag = WALK_DRAG * normal;
        let old_speed = self.h_speed;
        let dir = if old_speed != 0.0 {
            old_speed.signum()
        } else {
            force.signum()
        };
        let slip_limit = if steep {
            self.slip_speed.max(0.0) * slope.abs() * normal * slip_scale
        } else {
            0.0
        };
        let mut limit = self.speed.max(0.0) * normal;
        if dir * slope > 0.0 {
            if steep {
                limit += slip_limit;
            } else {
                limit *= 1.0 + slope * slope;
            }
        }
        if input == 0.0 && steep {
            limit = limit.max(slip_limit);
            if dir * slope > 0.0 {
                limit = limit.min(old_speed.abs().max(slip_limit));
            }
        }

        let start_speed = old_speed.clamp(-limit, limit);
        let mut acceleration = if start_speed == 0.0 {
            force.signum() * (force.abs() - drag).max(0.0)
        } else {
            force - start_speed.signum() * drag
        };
        let mut move_time = dt;
        let stopping = start_speed * acceleration < 0.0;
        let mut reaching_limit = false;
        if stopping {
            move_time = move_time.min(-start_speed / acceleration);
        } else if dir * acceleration > 0.0 {
            if start_speed.abs() >= limit {
                acceleration = 0.0;
            } else {
                let limit_time = (limit - start_speed.abs()) / acceleration.abs();
                reaching_limit = limit_time <= move_time;
                move_time = move_time.min(limit_time);
            }
        }
        self.h_speed = start_speed + acceleration * move_time;
        if stopping && move_time >= -start_speed / acceleration {
            self.h_speed = 0.0;
        } else if reaching_limit {
            self.h_speed = dir * limit;
        }
        self.decelerating = self.decelerating && stopping && self.h_speed != 0.0;
        (move_time, start_speed, acceleration)
    }

    /// 지면 이동. 남든 시간(초)을 돌려준다(원본 `verticalElapsedTime`).
    fn move_on_ground(&mut self, elapsed: f32) -> f32 {
        let mut remaining = elapsed;
        if self.down_jump_start_y.is_some() || self.force_move_stop() {
            self.h_speed = 0.0;
            return remaining;
        }
        if self.is_floating() {
            return remaining;
        }
        for _ in 0..MAX_MOVE_STEPS {
            if remaining <= 0.0 {
                break;
            }
            let previous_speed = self.h_speed;
            let current = self.cur_foothold;
            let (move_time, start_speed, acceleration) = self.update_ground_speed(remaining);
            let mut delta_x = start_speed * move_time + 0.5 * acceleration * move_time * move_time;
            if delta_x == 0.0 {
                remaining = (remaining - move_time).max(0.0);
                continue;
            }
            let dir = if delta_x < 0.0 { -1 } else { 1 };
            let mut crossing = false;
            let mut boundary_x = 0.0;
            if let Some(index) = current
                && let Some(foothold) = self.graph.get(index)
            {
                boundary_x = if dir < 0 {
                    foothold.x1 as f32
                } else {
                    foothold.x2 as f32
                };
                let distance = (dir as f32 * (boundary_x - self.pos.0)).max(0.0);
                if dir as f32 * delta_x > distance {
                    crossing = true;
                    let speed = dir as f32 * start_speed;
                    let end_speed = (speed * speed + 2.0 * dir as f32 * acceleration * distance)
                        .max(0.0)
                        .sqrt();
                    let denominator = speed + end_speed;
                    let mut segment_time = move_time;
                    if denominator > 0.0 {
                        segment_time = segment_time.min(2.0 * distance / denominator);
                    }
                    self.h_speed = start_speed + acceleration * segment_time;
                    delta_x = dir as f32 * distance;
                    remaining = (remaining - segment_time).max(0.0);
                }
            }
            let new_rel_x = if crossing {
                boundary_x - self.base.0
            } else {
                self.rel.0 + delta_x
            };
            let decelerating =
                self.h_speed.abs() < previous_speed.abs() || previous_speed * self.h_speed < 0.0;
            if self.end_of_range(self.base.0 + new_rel_x) {
                if decelerating || self.horizontal == Horizontal::Stop {
                    self.h_speed = 0.0;
                    return remaining;
                }
                self.do_flip_x();
                self.h_speed = 0.0;
                return remaining;
            }
            self.rel.0 = new_rel_x;
            self.refresh_pos();
            if !crossing {
                remaining = (remaining - move_time).max(0.0);
                continue;
            }
            self.snap_to_ground();
            let next = self.next_foothold(dir);
            if next.is_some() {
                self.set_cur_foothold(next);
                continue;
            }
            // 이어진 발판의 끝 — 점프·낙하·반전(원본 `MoveOnGround`의 분기).
            let mut can_jump_or_fall = self.motion.can_jump;
            if can_jump_or_fall {
                let Some(foothold) = self.current_foothold().cloned() else {
                    self.h_speed = 0.0;
                    return remaining;
                };
                if self.is_last_foothold(dir) {
                    let jump_speed_x = if foothold.slope_normal_factor() > 0.0 {
                        self.h_speed / foothold.slope_normal_factor()
                    } else {
                        self.h_speed
                    };
                    can_jump_or_fall = self.has_possible_foothold(
                        self.pos(),
                        dir,
                        1000.0,
                        -80.0,
                        1500.0,
                        jump_speed_x,
                        -JUMP_SPEED,
                        false,
                        None,
                    );
                    if can_jump_or_fall {
                        self.do_jump();
                    }
                } else {
                    let next_neighbour = if dir < 0 {
                        self.graph.prev_of(self.cur_foothold.unwrap_or(0))
                    } else {
                        self.graph.next_of(self.cur_foothold.unwrap_or(0))
                    };
                    can_jump_or_fall = next_neighbour
                        .and_then(|index| self.graph.get(index))
                        .is_some_and(|neighbour| {
                            let start_y = if dir < 0 { foothold.y1 } else { foothold.y2 };
                            let end_y = if dir < 0 { neighbour.y1 } else { neighbour.y2 };
                            start_y <= end_y
                        });
                    let fall_pos = self.pos();
                    can_jump_or_fall = can_jump_or_fall
                        && !self.end_of_range(fall_pos.0)
                        && self.has_possible_foothold(
                            fall_pos,
                            dir,
                            1000.0,
                            0.0,
                            1500.0,
                            self.h_speed,
                            0.0,
                            false,
                            self.cur_foothold,
                        );
                    if can_jump_or_fall {
                        self.do_fall();
                    }
                }
            }
            if !can_jump_or_fall {
                if self.horizontal != Horizontal::Stop {
                    self.do_flip_x();
                }
                self.h_speed = 0.0;
                return remaining;
            }
            if self.is_floating() {
                return remaining;
            }
        }
        if remaining > 0.0 {
            self.h_speed = 0.0;
        }
        remaining
    }

    fn do_flip_x(&mut self) {
        self.decelerating = false;
        self.horizontal = match self.horizontal {
            Horizontal::Left => Horizontal::Right,
            _ => Horizontal::Left,
        };
        self.flip = !self.flip;
    }

    // ---------------------------------------------------------------------
    // 점프·낙하(원본 `MoveOnFloating` + `CollisionTest`)
    // ---------------------------------------------------------------------

    fn move_on_floating(&mut self, elapsed: f32) {
        if self.vertical == Vertical::Stop && !self.force_move_stop() {
            self.snap_to_ground();
            return;
        }
        // 떨어지는 중 현재 발판 위로 다시 올라오면 착지한다(원본의 `curFoothold` 보정).
        if self.vertical == Vertical::Fall
            && let Some(foothold) = self.current_foothold()
            && !foothold.is_wall()
            && self.pos.0 >= foothold.x1 as f32
            && self.pos.0 <= foothold.x2 as f32
            && self.pos.1 >= self.graph.y_on(foothold, self.pos.0) as f32
        {
            self.snap_to_ground();
            self.v_speed = 0.0;
            self.jump_start_index = 0;
            self.set_vertical(Vertical::Stop);
            return;
        }
        let mut remaining = elapsed;
        let mut apply_gravity = true;
        for _ in 0..MAX_MOVE_STEPS {
            if remaining <= 0.0 {
                break;
            }
            if self.vertical == Vertical::Stop {
                remaining = self.move_on_ground(remaining);
                if self.vertical == Vertical::Stop {
                    self.snap_to_ground();
                    return;
                }
                apply_gravity = true;
            }
            if apply_gravity {
                self.v_speed = (self.v_speed + GRAVITY * remaining).min(MAX_FALL_SPEED);
            }
            if self.v_speed > 0.0 {
                self.set_vertical(Vertical::Fall);
            }
            let prev = self.pos();
            let mut horizontal_speed = self.h_speed;
            if self.down_jump_start_y.is_some() || self.force_move_stop() {
                self.h_speed = 0.0;
                horizontal_speed = 0.0;
            } else if self.end_of_range(prev.0 + horizontal_speed * remaining) {
                if self.horizontal != Horizontal::Stop {
                    self.do_flip_x();
                }
                self.h_speed = 0.0;
                horizontal_speed = 0.0;
            }
            let next = (
                prev.0 + horizontal_speed * remaining,
                prev.1 + self.v_speed * remaining,
            );
            let collision = self.collision_test(prev, next, remaining);
            match collision {
                None => {
                    self.rel = (next.0 - self.base.0, next.1 - self.base.1);
                    self.refresh_pos();
                    break;
                }
                Some((time, ceiling)) => {
                    remaining *= 1.0 - time;
                    apply_gravity = ceiling;
                }
            }
        }
    }

    /// 이동 선분의 충돌(원본 `CollisionTest`의 벽 + 착지).
    ///
    /// 충돌한 시점의 진행도(0..1)와 천장 여부를 돌려준다. 충돌하면 위치·속도·발판을 갱신한다.
    fn collision_test(
        &mut self,
        prev: (f32, f32),
        next: (f32, f32),
        dt: f32,
    ) -> Option<(f32, bool)> {
        let wall = self.h_collision_test(prev, next);
        let mut landing: Option<(f32, f32, usize)> = None; // (time, x, index)
        if self.is_floating() {
            let rect = FootholdGraph::motion_rect(prev, next, 20);
            for group in self.graph.group_indices() {
                if !self.graph.candidate_group(group, rect) {
                    continue;
                }
                for index in self.graph.group_members(group) {
                    let Some(foothold) = self.graph.get(*index) else {
                        continue;
                    };
                    if foothold.is_wall() {
                        continue;
                    }
                    if Some(*index) == self.fall_start_foothold {
                        continue;
                    }
                    if !self.graph.candidate_foothold(*index, rect) {
                        continue;
                    }
                    let Some(time) = blocking_contact(foothold, prev, next) else {
                        continue;
                    };
                    let landing_x = prev.0 + (next.0 - prev.0) * time;
                    if self.is_excluded_jump_endpoint(foothold, landing_x) {
                        continue;
                    }
                    let landing_y = prev.1 + (next.1 - prev.1) * time;
                    if let Some(start_y) = self.down_jump_start_y
                        && (Some(*index) == self.down_jump_foothold || landing_y <= start_y)
                    {
                        continue;
                    }
                    let wall_index = wall
                        .filter(|(time_wall, index_wall)| {
                            self.graph
                                .get(*index_wall)
                                .is_some_and(|fh| fh.is_vertical())
                                && (time_wall - time).abs() <= COLLISION_TOLERANCE
                        })
                        .map(|(_, index_wall)| index_wall)
                        .or(self.last_vertical_wall);
                    if let Some(wall_index) = wall_index
                        && let Some(wall_fh) = self.graph.get(wall_index)
                        && (landing_x - wall_fh.x1 as f32).abs() <= 0.0001
                    {
                        let valid_side = if wall_fh.is_left_wall() {
                            (foothold.x2 as f32) > wall_fh.x1 as f32
                        } else {
                            (foothold.x1 as f32) < wall_fh.x1 as f32
                        };
                        if !valid_side {
                            continue;
                        }
                    }
                    if landing.is_none_or(|(best, _, _)| time < best) {
                        landing = Some((time, landing_x, *index));
                    }
                }
            }
        }
        let wall_time = wall.map_or(f32::INFINITY, |(time, _)| time);
        let landing_time = landing.map_or(f32::INFINITY, |(time, _, _)| time);
        let collision_time = wall_time.min(landing_time);
        if !collision_time.is_finite() {
            return None;
        }
        let contact = (
            prev.0 + (next.0 - prev.0) * collision_time,
            prev.1 + (next.1 - prev.1) * collision_time,
        );
        self.rel = (contact.0 - self.base.0, contact.1 - self.base.1);
        self.refresh_pos();
        let wall_contact =
            wall.filter(|(time, _)| (*time - collision_time).abs() <= COLLISION_TOLERANCE);
        let mut ceiling = false;
        if let Some((_, index)) = wall_contact
            && let Some(foothold) = self.graph.get(index)
        {
            let vertical = foothold.is_vertical();
            let reversed = foothold.is_reversed();
            let wall_x = foothold.x1 as f32;
            if vertical {
                self.last_vertical_wall = Some(index);
            }
            self.set_horizontal(Horizontal::Stop);
            self.h_speed = 0.0;
            self.rel.0 = if vertical {
                wall_x - self.base.0
            } else {
                prev.0 - self.base.0
            };
            if reversed {
                self.rel.1 = contact.1 - self.base.1;
                self.v_speed = 0.0;
                self.set_vertical(Vertical::Fall);
            }
            ceiling = reversed;
            self.refresh_pos();
        }
        if let Some((time, landing_x, index)) = landing
            && (time - collision_time).abs() <= COLLISION_TOLERANCE
            && let Some(foothold) = self.graph.get(index)
        {
            let x = landing_x.clamp(
                foothold.x1.min(foothold.x2) as f32,
                foothold.x1.max(foothold.x2) as f32,
            );
            self.rel = (
                x - self.base.0,
                self.graph.y_on(foothold, x) as f32 - self.base.1,
            );
            self.refresh_pos();
            self.down_jump_start_y = None;
            self.down_jump_foothold = None;
            self.fall_start_foothold = None;
            self.last_vertical_wall = None;
            self.jump_start_index = 0;
            self.set_cur_foothold(Some(index));
            self.apply_landing_velocity(dt * (1.0 - collision_time));
            if wall_contact.is_some() {
                self.h_speed = 0.0;
            }
            self.v_speed = 0.0;
            self.set_vertical(Vertical::Stop);
        }
        Some((collision_time, ceiling))
    }

    /// 수평 충돌(원본 `HCollisionTest`) — (진행도, 벽 인덱스).
    fn h_collision_test(&mut self, prev: (f32, f32), next: (f32, f32)) -> Option<(f32, usize)> {
        let use_group = self.cur_group.filter(|group| {
            self.graph
                .raycast_in_group(*group, prev.0, prev.1)
                .is_some()
        });
        let ray = if let Some(group) = use_group {
            self.graph.raycast_in_group(group, prev.0, prev.1)
        } else {
            self.graph.raycast(prev.0, prev.1)
        };
        let group = ray
            .and_then(|index| self.graph.group_of(index))
            .or(use_group);
        let dir = if prev.0 > next.0 { -1 } else { 1 };
        let ydir = if prev.1 > next.1 { -1 } else { 1 };
        let rect = FootholdGraph::motion_rect(prev, next, 20);
        let mut selected: Option<(f32, usize)> = None;
        if let Some(group) = group {
            for index in self.graph.group_members(group) {
                let Some(foothold) = self.graph.get(*index) else {
                    continue;
                };
                let candidate = foothold.is_vertical() || (ydir < 0 && foothold.is_reversed());
                if !candidate {
                    continue;
                }
                if !self.graph.candidate_foothold(*index, rect) {
                    continue;
                }
                if let Some(time) = blocking_contact(foothold, prev, next)
                    && selected.is_none_or(|(best, _)| time < best)
                {
                    selected = Some((time, *index));
                }
            }
        }
        // 기준 발판에서 이동 방향으로 이어진 다른 그룹의 벽.
        if let Some(ray) = ray
            && prev.0 != next.0
        {
            let mut cursor = if dir < 0 {
                self.graph.prev_of(ray)
            } else {
                self.graph.next_of(ray)
            };
            self.visited.clear();
            self.visited.insert(ray);
            while let Some(index) = cursor {
                if !self.visited.insert(index) {
                    break;
                }
                let Some(foothold) = self.graph.get(index) else {
                    break;
                };
                let different_group = self.graph.group_of(index) != group;
                let candidate = foothold.is_vertical() || (ydir < 0 && foothold.is_reversed());
                if different_group
                    && candidate
                    && self.graph.candidate_foothold(index, rect)
                    && let Some(time) = blocking_contact(foothold, prev, next)
                    && selected.is_none_or(|(best, _)| time < best)
                {
                    selected = Some((time, index));
                }
                cursor = if dir < 0 {
                    self.graph.prev_of(index)
                } else {
                    self.graph.next_of(index)
                };
            }
        }
        selected
    }

    fn apply_landing_velocity(&mut self, dt: f32) {
        let Some(foothold) = self.current_foothold().cloned() else {
            return;
        };
        if foothold.is_wall() || foothold.is_flat() {
            return;
        }
        let slope = foothold.slope_factor();
        let normal = foothold.slope_normal_factor();
        let mut tangent = self.h_speed * normal + self.v_speed * slope;
        let input = match self.horizontal {
            Horizontal::Stop => 0.0,
            Horizontal::Left => -1.0,
            Horizontal::Right => 1.0,
        };
        if input * tangent < 0.0 {
            tangent = 0.0;
        } else {
            tangent *= 0.5;
        }
        let mut landing = tangent * normal;
        let steep = slope.abs() > SLIP_SLOPE_THRESHOLD;
        let slip_scale = if input * slope < 0.0 { 0.5 } else { 1.0 };
        let slip_limit = if steep {
            self.slip_speed.max(0.0) * slope.abs() * normal * slip_scale
        } else {
            0.0
        };
        let mut limit = self.speed.max(0.0) * normal;
        if landing * slope > 0.0 {
            if steep {
                limit += slip_limit;
            } else {
                limit *= 1.0 + slope * slope;
            }
        }
        if input == 0.0 && steep {
            limit = limit.max(slip_limit);
        }
        landing = landing.clamp(-limit, limit);
        if self.end_of_range(self.pos.0 + landing * dt) {
            self.h_speed = 0.0;
            return;
        }
        self.h_speed = landing;
    }

    fn is_excluded_jump_endpoint(&self, foothold: &Foothold, x: f32) -> bool {
        if self.jump_start_index == 0
            || foothold.is_wall()
            || (x - self.jump_start_x).abs() > 0.0001
        {
            return false;
        }
        if self.jump_start_index == 1 {
            (foothold.x2 as f32 - self.jump_start_x).abs() <= 0.0001
        } else {
            (foothold.x1 as f32 - self.jump_start_x).abs() <= 0.0001
        }
    }

    fn mark_jump_endpoint(&mut self) {
        self.jump_start_index = 0;
        let x = self.pos.0;
        if let Some(foothold) = self.current_foothold()
            && !foothold.is_wall()
        {
            if (x - foothold.x1 as f32).abs() <= 0.0001 {
                self.jump_start_x = foothold.x1 as f32;
                self.jump_start_index = 1;
            } else if (x - foothold.x2 as f32).abs() <= 0.0001 {
                self.jump_start_x = foothold.x2 as f32;
                self.jump_start_index = 2;
            }
        }
    }

    fn do_jump(&mut self) {
        self.mark_jump_endpoint();
        let normal = self
            .current_foothold()
            .map_or(1.0, Foothold::slope_normal_factor);
        if self.vertical == Vertical::Stop && normal > 0.0 {
            self.h_speed /= normal;
        }
        self.v_speed = -JUMP_SPEED;
        self.cur_foothold = None;
        self.cur_group = None;
        self.set_vertical(Vertical::Jump);
    }

    fn do_fall(&mut self) {
        self.jump_start_index = 0;
        self.fall_start_foothold = self.cur_foothold;
        self.cur_foothold = None;
        self.cur_group = None;
        self.set_vertical(Vertical::Fall);
    }

    fn random_jump(&mut self) {
        if self.decelerating && self.horizontal == Horizontal::Stop && self.h_speed != 0.0 {
            return;
        }
        if self.motion.can_jump
            && self.vertical == Vertical::Stop
            && self.cur_foothold.is_some()
            && self.random.next_percent(RANDOM_JUMP_PROB)
        {
            if self.down_jump_enabled && self.random.next_percent(0.5) {
                self.do_down_jump();
            } else {
                self.do_jump();
            }
        }
    }

    fn do_down_jump(&mut self) {
        self.mark_jump_endpoint();
        let pos = self.pos();
        let start_y = self
            .current_foothold()
            .map_or(pos.1, |foothold| self.graph.y_on(foothold, pos.0) as f32);
        let below = self.cur_group.is_some_and(|group| {
            self.graph.group_members(group).iter().any(|index| {
                self.graph.get(*index).is_some_and(|foothold| {
                    !foothold.is_wall()
                        && pos.0 >= foothold.area().left as f32
                        && pos.0 <= foothold.area().right as f32
                        && !self.is_excluded_jump_endpoint(foothold, pos.0)
                        && {
                            let value = self.graph.y_on(foothold, pos.0) as f32;
                            value >= start_y + 1.0 && value <= start_y + MAX_DOWN_JUMP_HEIGHT
                        }
                })
            })
        });
        if !below {
            self.do_jump();
            return;
        }
        self.h_speed = 0.0;
        self.down_jump_start_y = Some(start_y);
        self.down_jump_foothold = self.cur_foothold;
        self.v_speed = -JUMP_SPEED * 0.5;
        self.cur_foothold = None;
        self.cur_group = None;
        self.set_vertical(Vertical::Jump);
    }

    /// 점프 전에 발판 끝이 가까우면 자동으로 뛴다(원본 `DecideJump`의 축약).
    fn decide_jump(&mut self) {
        if self.vertical != Vertical::Stop
            || !self.motion.can_jump
            || self.horizontal == Horizontal::Stop
            || self.h_speed == 0.0
        {
            return;
        }
        let dir = if self.h_speed < 0.0 { -1 } else { 1 };
        if self.next_foothold(dir).is_some() {
            return;
        }
        let trigger = self.h_speed.abs() * 0.28;
        let Some(foothold) = self.current_foothold() else {
            return;
        };
        let distance = if dir < 0 {
            (self.pos.0 - foothold.x1 as f32).abs()
        } else {
            (foothold.x2 as f32 - self.pos.0).abs()
        };
        if !(trigger - JUMP_TRIGGER_RANGE..=trigger + JUMP_TRIGGER_RANGE).contains(&distance) {
            return;
        }
        let limit_x = if dir < 0 {
            (self.min_x - self.pos.0).clamp(-100.0, 0.0).abs()
        } else {
            (self.max_x - self.pos.0).clamp(0.0, 100.0)
        };
        let jump_speed_x = if foothold.slope_normal_factor() > 0.0 {
            self.h_speed / foothold.slope_normal_factor()
        } else {
            self.h_speed
        };
        if self.has_possible_foothold(
            self.pos(),
            dir,
            limit_x,
            -80.0,
            0.0,
            jump_speed_x,
            -JUMP_SPEED,
            true,
            self.cur_foothold,
        ) {
            self.do_jump();
        }
    }

    /// 이 궤적이 발판에 닿는가(원본 `HasPossibleFoothold`의 결정적 시뮬레이션).
    #[allow(clippy::too_many_arguments)]
    fn has_possible_foothold(
        &self,
        pos: (f32, f32),
        dir: i32,
        limit_x: f32,
        min_limit_y: f32,
        max_limit_y: f32,
        horizontal_speed: f32,
        start_v_speed: f32,
        same_group: bool,
        ignored: Option<usize>,
    ) -> bool {
        if !(pos.0.is_finite()
            && pos.1.is_finite()
            && limit_x.is_finite()
            && min_limit_y.is_finite()
            && max_limit_y.is_finite()
            && horizontal_speed.is_finite()
            && start_v_speed.is_finite())
        {
            return false;
        }
        if limit_x <= 0.0 || max_limit_y - min_limit_y <= 0.0 {
            return false;
        }
        let min_y = pos.1 + min_limit_y;
        let max_y = pos.1 + max_limit_y;
        let min_x = if dir < 0 { pos.0 - limit_x } else { pos.0 };
        let max_x = if dir < 0 { pos.0 } else { pos.0 + limit_x };
        let excluded = ignored.or(self.fall_start_foothold);
        let h_speed = horizontal_speed;
        let mut v_speed = start_v_speed;
        // 여기서 쓰는 `clamp`는 `min <= max`를 요구한다(위반하면 패닉). 위 호출부들이
        // `min_x <= max_x`를 지키지만, 라이브러리가 어떤 데이터에서도 패닉하지 않도록
        // 넘친 경우에는 순서를 바로잡아 한 점으로 좁힌다.
        let (clamp_min, clamp_max) = if self.min_x <= self.max_x {
            (self.min_x, self.max_x)
        } else {
            (self.max_x, self.min_x)
        };
        let dt = 1.0 / 30.0;
        let ascent_steps = if start_v_speed < 0.0 {
            ((-start_v_speed) / (GRAVITY * dt)).ceil()
        } else {
            0.0
        };
        let accel_steps = (MAX_FALL_SPEED / (GRAVITY * dt)).ceil();
        let vertical_steps = ascent_steps
            + accel_steps
            + ((max_limit_y - min_limit_y) / (MAX_FALL_SPEED * dt)).ceil();
        let horizontal_steps = if h_speed.abs() > 1e-4 {
            (limit_x / (h_speed.abs() * dt)).ceil()
        } else {
            0.0
        };
        let steps = (vertical_steps.max(horizontal_steps).max(1.0) as usize).min(2048);
        let rect = FootholdGraph::motion_rect((min_x, min_y), (max_x, max_y), 20);
        let mut floor_candidates = Vec::new();
        let mut wall_candidates = Vec::new();
        for group in self.graph.group_indices() {
            if !self.graph.candidate_group(group, rect) {
                continue;
            }
            let allow_floor = !same_group || Some(group) == self.cur_group;
            for &index in self.graph.group_members(group) {
                let Some(foothold) = self.graph.get(index) else {
                    continue;
                };
                if !self.graph.candidate_foothold(index, rect) {
                    continue;
                }
                if foothold.is_vertical() || foothold.is_reversed() {
                    wall_candidates.push(index);
                }
                if allow_floor && !foothold.is_wall() && Some(index) != excluded {
                    floor_candidates.push(index);
                }
            }
        }
        let mut previous;
        let mut next = pos;
        for _ in 0..steps {
            previous = next;
            let h = (next.0 + h_speed * dt).clamp(clamp_min, clamp_max);
            v_speed = (v_speed + GRAVITY * dt).min(MAX_FALL_SPEED);
            let v = next.1 + v_speed * dt;
            next = (h, v);
            let mut wall_time = f32::INFINITY;
            for &index in &wall_candidates {
                if let Some(foothold) = self.graph.get(index)
                    && let Some(time) = blocking_contact(foothold, previous, next)
                    && time < wall_time
                {
                    wall_time = time;
                }
            }
            if v_speed < 0.0 {
                if wall_time.is_finite() || next.0 < min_x || next.0 > max_x {
                    break;
                }
                continue;
            }
            let mut landing = f32::INFINITY;
            for &index in &floor_candidates {
                if let Some(foothold) = self.graph.get(index)
                    && let Some(time) = blocking_contact(foothold, previous, next)
                    && time < landing
                {
                    let hit_x = previous.0 + (next.0 - previous.0) * time;
                    let hit_y = previous.1 + (next.1 - previous.1) * time;
                    if (min_x - COLLISION_TOLERANCE..=max_x + COLLISION_TOLERANCE).contains(&hit_x)
                        && (min_y - COLLISION_TOLERANCE..=max_y + COLLISION_TOLERANCE)
                            .contains(&hit_y)
                    {
                        landing = time;
                    }
                }
            }
            if landing.is_finite() && landing <= wall_time + COLLISION_TOLERANCE {
                return true;
            }
            if wall_time.is_finite() || next.0 < min_x || next.0 > max_x || next.1 > max_y {
                break;
            }
        }
        false
    }

    fn pos_guard(&mut self) {
        if !self.enabled {
            return;
        }
        let pos = self.pos();
        if pos.0 < self.available.left as f32 - POS_GUARD_MARGIN
            || pos.0 > self.available.right as f32 + POS_GUARD_MARGIN
            || pos.1 < self.available.top as f32 - POS_GUARD_MARGIN
            || pos.1 > self.available.bottom as f32 + POS_GUARD_MARGIN
        {
            // 원본은 `Died`로 되살림을 기다린다. 뷰어에는 데미지가 없으므로 시작 위치로 되돌린다.
            self.h_speed = 0.0;
            self.v_speed = 0.0;
            self.rel = (0.0, 0.0);
            self.refresh_pos();
            self.set_cur_foothold(self.base_foothold);
            self.flip = self.base_flip;
            self.horizontal = Horizontal::Stop;
            self.set_vertical(Vertical::Stop);
            self.reset_auxiliary_state();
        }
    }

    /// 위치를 시작 지점으로 되돌릴 때 함께 버려야 하는 **점프·낙하 보조 상태**.
    ///
    /// 이것들이 남으면 복구 뒤에도 예전 발판·높이를 기준으로 판단한다. 특히
    /// `down_jump_start_y`가 `Some`인 채 남으면 `move_on_ground`가 매 프레임 조기 반환해
    /// 영원히 서 있게 된다.
    fn reset_auxiliary_state(&mut self) {
        self.down_jump_start_y = None;
        self.down_jump_foothold = None;
        self.fall_start_foothold = None;
        self.last_vertical_wall = None;
        self.jump_start_index = 0;
    }
}

fn move_limit_margin(area: MapRect) -> f32 {
    let width = area.width() as f32;
    MOVE_X_LIMIT_MARGIN.min((width - MOVE_X_LIMIT_MARGIN).max(0.0) / 2.0)
}

/// 맵 하나의 생명체 컨트롤러 묶음.
#[derive(Debug, Clone, Default)]
pub struct LifeSimulation {
    /// `MapData::life` 순서의 컨트롤러.
    controllers: Vec<LifeController>,
}

impl LifeSimulation {
    /// 맵의 몹·NPC로 만든다.
    ///
    /// 발판 그래프는 맵마다 하나만 만들고 [`Arc`]로 모든 컨트롤러가 함께 쓴다(예전에는 이동하지
    /// 않는 NPC까지 컨트롤러마다 그래프를 통째로 복제했다).
    #[must_use]
    pub fn from_map(data: &MapData) -> Self {
        let graph = Arc::new(FootholdGraph::build(&data.footholds));
        let controllers = data
            .life
            .iter()
            .map(|life| LifeController::new(life, Arc::clone(&graph)))
            .collect();
        Self { controllers }
    }

    /// 컨트롤러들.
    #[must_use]
    pub fn controllers(&self) -> &[LifeController] {
        &self.controllers
    }

    /// 한 프레임 진행한다.
    pub fn step(&mut self, dt_ms: f32) {
        for controller in &mut self.controllers {
            controller.step(dt_ms);
        }
    }

    /// 지금 모습(`life` 인덱스 → 자세). 렌더의 `life_poses`가 이 값이다.
    #[must_use]
    pub fn poses(&self) -> BTreeMap<u32, LifePose> {
        self.controllers
            .iter()
            .filter(|controller| controller.enabled)
            .map(|controller| (controller.index as u32, controller.pose()))
            .collect()
    }

    /// 움직이는 컨트롤러 수(진단).
    #[must_use]
    pub fn moving_count(&self) -> usize {
        self.controllers
            .iter()
            .filter(|controller| controller.animation() == LifeAnimation::Move)
            .count()
    }
}

#[cfg(test)]
mod tests {
    use super::{AiRandom, Horizontal, LifeAnimation, LifeController, LifeMotion, LifeSimulation};
    use crate::map::{Foothold, FootholdGroup, Life, LifeKind, MapData};

    /// 테스트용 공유 그래프(`LifeController::new`는 `Arc<FootholdGraph>`를 받는다).
    fn test_graph(data: &MapData) -> std::sync::Arc<super::FootholdGraph> {
        std::sync::Arc::new(super::FootholdGraph::build(&data.footholds))
    }

    fn foothold(id: i32, x1: i32, y1: i32, x2: i32, y2: i32, prev: i32, next: i32) -> Foothold {
        Foothold {
            id,
            x1,
            y1,
            x2,
            y2,
            prev,
            next,
            piece: 0,
            layer: 0,
            group: 0,
        }
    }

    fn flat_map() -> MapData {
        let mut data = MapData {
            name: "999999999.img".to_owned(),
            id: Some(999_999_999),
            vrect: crate::map::MapRect::new(0, 0, 200, 120),
            ..MapData::default()
        };
        data.layers = (0..8)
            .map(|level| crate::map::Layer {
                level,
                ..crate::map::Layer::default()
            })
            .collect();
        data.footholds = vec![FootholdGroup {
            index: 0,
            layer: 0,
            footholds: vec![
                foothold(1, 0, 100, 100, 100, 0, 2),
                foothold(2, 100, 100, 200, 100, 1, 0),
            ],
        }];
        data
    }

    fn mob(_data: &MapData, index: u32) -> Life {
        Life {
            index,
            kind: LifeKind::Mob,
            id: 100_100,
            x: 50,
            y: 80,
            foothold: 1,
            cy: Some(100),
            rx0: Some(10),
            rx1: Some(190),
            ..Life::default()
        }
    }

    #[test]
    fn deterministic_random_matches_its_seed() {
        let mut left = AiRandom::new(42);
        let mut right = AiRandom::new(42);
        for _ in 0..16 {
            assert_eq!(left.next(4), right.next(4));
            assert!((left.unit() - right.unit()).abs() < f32::EPSILON * 4.0);
        }
    }

    #[test]
    fn mob_stands_on_its_foothold_and_steps_within_bounds() {
        let data = flat_map();
        let life = mob(&data, 0);
        let mut controller = LifeController::new(&life, test_graph(&data));
        assert_eq!(controller.foothold(), 1);
        assert!((controller.position().1 - 100.0).abs() < 0.001);
        let start = controller.position().0;
        for _ in 0..600 {
            controller.step(33.0);
        }
        let pos = controller.position();
        assert!(pos.0 >= 0.0 && pos.0 <= 200.0, "{pos:?}");
        assert!((pos.1 - 100.0).abs() < 1.0, "{pos:?}");
        assert!(pos.0 != start || controller.foothold() != 0);
    }

    #[test]
    fn npc_is_fixed() {
        let data = flat_map();
        let life = Life {
            kind: LifeKind::Npc,
            id: 901_0000,
            x: 30,
            y: 90,
            foothold: 1,
            cy: Some(100),
            ..Life::default()
        };
        let mut controller = LifeController::new(&life, test_graph(&data));
        let before = controller.position();
        for _ in 0..100 {
            controller.step(33.0);
        }
        assert_eq!(controller.position(), before);
        assert_eq!(controller.animation(), LifeAnimation::Stand);
    }

    #[test]
    fn simulation_poses_follow_controllers() {
        let mut data = flat_map();
        data.life = vec![mob(&data, 0), mob(&data, 1)];
        let mut simulation = LifeSimulation::from_map(&data);
        assert_eq!(simulation.controllers().len(), 2);
        let poses = simulation.poses();
        assert_eq!(poses.len(), 2);
        simulation.step(33.0);
        assert_eq!(simulation.poses().len(), 2);
    }

    #[test]
    fn deterministic_trace_covers_stand_move_and_stays_on_foothold() {
        let data = flat_map();
        let life = mob(&data, 0);
        let graph = test_graph(&data);
        let mut first = LifeController::new(&life, std::sync::Arc::clone(&graph));
        let mut second = LifeController::new(&life, graph);
        let mut states = Vec::new();
        let mut mirror = Vec::new();
        let mut trace = Vec::new();
        for _ in 0..900 {
            first.step(33.0);
            second.step(33.0);
            states.push(first.animation());
            mirror.push(second.animation());
            trace.push((
                first.position().0.round() as i32,
                first.position().1.round() as i32,
            ));
        }
        assert_eq!(states, mirror, "같은 시드인데 궤적이 다르다");
        assert!(states.contains(&LifeAnimation::Stand), "서는 상태가 없다");
        assert!(states.contains(&LifeAnimation::Move), "걷는 상태가 없다");
        assert!(
            trace.iter().any(|(x, _)| *x < 90),
            "왼쪽으로 걷지 않았다: {trace:?}"
        );
        assert!(
            trace.iter().any(|(x, _)| *x > 110),
            "오른쪽으로 걷지 않았다: {trace:?}"
        );
        for (x, y) in &trace {
            assert!((9..=191).contains(x), "x 범위 밖: {x}");
            // 점프 중에는 발판 위로 올라간다(최대 약 77px). 발판 아래로는 내려가지 않는다.
            assert!((20..=101).contains(y), "y가 발판을 크게 벗어났다: {y}");
        }
        let (_, last_y) = trace.last().copied().unwrap_or((0, 0));
        assert!(last_y <= 101, "마지막 y: {last_y}");
    }

    #[test]
    fn walks_across_linked_footholds() {
        let data = flat_map();
        let life = mob(&data, 0);
        let mut controller = LifeController::new(&life, test_graph(&data));
        controller.set_horizontal(Horizontal::Right);
        controller.rest = 100.0;
        for _ in 0..240 {
            controller.step(33.0);
        }
        assert!(
            controller.position().0 > 100.0,
            "{:?}",
            controller.position()
        );
        assert_eq!(controller.foothold(), 2);
        assert!((controller.position().1 - 100.0).abs() < 1.0);
    }

    #[test]
    fn falls_to_a_lower_foothold_when_the_chain_ends() {
        let mut data = flat_map();
        // 100에서 끝나는 위 발판과, 떨어져 있는(110,140) 아래 발판을 `next`로 이어 둔다 —
        // 연속된 발판이 아니므로 끝에서 `do_fall()`로 떨어져 아래 발판에 착지해야 한다.
        data.footholds = vec![FootholdGroup {
            index: 0,
            layer: 0,
            footholds: vec![
                foothold(1, 0, 80, 100, 80, 0, 2),
                foothold(2, 110, 140, 200, 140, 1, 0),
            ],
        }];
        let life = Life {
            index: 0,
            kind: LifeKind::Mob,
            id: 100_100,
            x: 75,
            y: 80,
            foothold: 1,
            cy: Some(80),
            rx0: Some(0),
            rx1: Some(200),
            ..Life::default()
        };
        let mut controller = LifeController::new(&life, test_graph(&data));
        controller.set_horizontal(Horizontal::Right);
        controller.rest = 100.0;
        controller.motion = LifeMotion {
            can_move: true,
            can_jump: true,
            can_fly: false,
        };
        let mut saw_jump_before_fall = false;
        let mut fell_from_ledge = false;
        let mut landed_lower = false;
        for _ in 0..300 {
            controller.step(33.0);
            if !fell_from_ledge && controller.animation() == LifeAnimation::Jump {
                saw_jump_before_fall = true;
            }
            if controller.animation() == LifeAnimation::Fall && controller.foothold() == -1 {
                fell_from_ledge = true;
            }
            if fell_from_ledge
                && controller.foothold() == 2
                && (controller.position().1 - 140.0).abs() < 1.5
            {
                landed_lower = true;
                break;
            }
        }
        assert!(!saw_jump_before_fall, "낙하 전에 점프로 건너뛰면 안 된다");
        assert!(fell_from_ledge, "절벽 끝에서 do_fall()이 실행되지 않았다");
        assert!(
            landed_lower,
            "아래 발판에 착지하지 못했다: {:?}",
            controller.position()
        );
    }

    #[test]
    fn motion_without_move_keeps_standing() {
        let data = flat_map();
        let life = mob(&data, 0);
        let mut controller = LifeController::new(&life, test_graph(&data));
        controller.motion = LifeMotion {
            can_move: false,
            can_jump: false,
            can_fly: false,
        };
        for _ in 0..100 {
            controller.step(33.0);
        }
        assert_eq!(controller.animation(), LifeAnimation::Stand);
    }

    // -----------------------------------------------------------------------
    // 교차 리뷰 회귀(2026-12-05): 이동 범위 뒤집힘·복구 보조 상태·그래프 공유
    // -----------------------------------------------------------------------

    /// 경사 발판 + `rx0 > rx1` — `min_x > max_x`로 남으면 궤적 판정의 `clamp`가 패닉한다.
    #[test]
    fn sloped_foothold_with_inverted_rx_keeps_move_limits_ordered() {
        let mut data = flat_map();
        // x=0,y=100 → x=100,y=60 인 경사 발판 하나.
        data.footholds = vec![FootholdGroup {
            index: 0,
            layer: 0,
            footholds: vec![foothold(1, 0, 100, 100, 60, 0, 0)],
        }];
        let life = Life {
            index: 0,
            kind: LifeKind::Mob,
            id: 100_100,
            x: 60,
            y: 80,
            foothold: 1,
            cy: Some(80),
            rx0: Some(150),
            rx1: Some(50),
            ..Life::default()
        };
        let mut controller = LifeController::new(&life, test_graph(&data));
        assert!(
            controller.min_x <= controller.max_x,
            "이동 범위가 뒤집혔다: {:?}..{:?}",
            controller.min_x,
            controller.max_x
        );
        assert!(
            controller.min_x <= controller.base.0 && controller.base.0 <= controller.max_x,
            "기준 위치가 범위 밖이다: {:?}",
            controller.base
        );
        controller.motion = LifeMotion {
            can_move: true,
            can_jump: true,
            can_fly: false,
        };
        for _ in 0..600 {
            controller.step(33.0);
            let pos = controller.position();
            assert!(pos.0.is_finite() && pos.1.is_finite(), "{pos:?}");
        }
    }

    /// `rx1 < available.left` — `rx1`을 지도 경계로 자르면 `max_x < base.0`이 된다.
    #[test]
    fn rx_below_map_bounds_keeps_move_limits_ordered() {
        let mut data = flat_map();
        // 지도 경계(=발판 영역)가 20부터 시작하는 경사 발판 — 평지 넓힘(±20px)이 적용되지 않는다.
        data.footholds = vec![FootholdGroup {
            index: 0,
            layer: 0,
            footholds: vec![foothold(1, 20, 100, 100, 60, 0, 0)],
        }];
        let life = Life {
            index: 0,
            kind: LifeKind::Mob,
            id: 100_100,
            x: 0,
            y: 80,
            foothold: 1,
            cy: Some(80),
            rx0: Some(-100),
            rx1: Some(-50),
            ..Life::default()
        };
        let mut controller = LifeController::new(&life, test_graph(&data));
        assert!(
            controller.min_x <= controller.max_x,
            "이동 범위가 뒤집혔다: {:?}..{:?}",
            controller.min_x,
            controller.max_x
        );
        assert!(controller.min_x <= controller.base.0);
        assert!(controller.max_x >= controller.base.0);
        controller.motion = LifeMotion {
            can_move: true,
            can_jump: true,
            can_fly: false,
        };
        for _ in 0..600 {
            controller.step(33.0);
            let pos = controller.position();
            assert!(pos.0.is_finite() && pos.1.is_finite(), "{pos:?}");
        }
    }

    /// 뒤집힌 범위가 남아 있어도 궤적 판정(`clamp(min_x, max_x)`)이 패닉하지 않는다.
    #[test]
    fn jump_trajectory_with_inverted_limits_does_not_panic() {
        let data = flat_map();
        let life = mob(&data, 0);
        let mut controller = LifeController::new(&life, test_graph(&data));
        // 어떤 데이터에서도 라이브러리 패닉은 없다 — 범위를 직접 뒤집어 확인한다.
        controller.min_x = 150.0;
        controller.max_x = 50.0;
        controller.h_speed = 100.0;
        controller.set_horizontal(Horizontal::Right);
        let reached = controller.has_possible_foothold(
            controller.position(),
            1,
            40.0,
            -80.0,
            0.0,
            100.0,
            -300.0,
            false,
            None,
        );
        // 값은 데이터에 달라지지만, 패닉 없이 끝나고 범위도 그대로 유지된다.
        let _ = reached;
        assert_eq!(controller.min_x, 150.0);
        assert_eq!(controller.max_x, 50.0);
    }

    /// `pos_guard`가 시작 위치로 되돌릴 때 점프·낙하 보조 상태도 비운다.
    #[test]
    fn pos_guard_clears_jump_and_fall_auxiliary_state() {
        let data = flat_map();
        let life = mob(&data, 0);
        let mut controller = LifeController::new(&life, test_graph(&data));
        controller.down_jump_start_y = Some(10.0);
        controller.down_jump_foothold = Some(0);
        controller.fall_start_foothold = Some(0);
        controller.last_vertical_wall = Some(0);
        controller.jump_start_index = 1;
        // 지도 밖(POS_GUARD_MARGIN 500px 초과)으로 밀어 복구를 일으킨다.
        controller.rel = (9000.0, 0.0);
        controller.refresh_pos();
        controller.step(33.0);
        assert_eq!(controller.position(), controller.base);
        assert_eq!(controller.down_jump_start_y, None);
        assert_eq!(controller.down_jump_foothold, None);
        assert_eq!(controller.fall_start_foothold, None);
        assert_eq!(controller.last_vertical_wall, None);
        assert_eq!(controller.jump_start_index, 0);
    }

    /// NaN 복구에서도 같은 보조 상태를 비운다(남으면 `move_on_ground`가 영원히 멈춘다).
    #[test]
    fn nan_recovery_clears_jump_and_fall_auxiliary_state() {
        let data = flat_map();
        let life = mob(&data, 0);
        let mut controller = LifeController::new(&life, test_graph(&data));
        controller.down_jump_start_y = Some(10.0);
        controller.down_jump_foothold = Some(0);
        controller.fall_start_foothold = Some(0);
        controller.last_vertical_wall = Some(0);
        controller.jump_start_index = 1;
        controller.rel = (f32::NAN, 0.0);
        controller.refresh_pos();
        assert!(!controller.position().0.is_finite());
        controller.step(33.0);
        assert!(controller.position().0.is_finite());
        assert_eq!(controller.position(), controller.base);
        assert_eq!(controller.down_jump_start_y, None);
        assert_eq!(controller.down_jump_foothold, None);
        assert_eq!(controller.fall_start_foothold, None);
        assert_eq!(controller.last_vertical_wall, None);
        assert_eq!(controller.jump_start_index, 0);
    }

    /// 시뮬레이션의 모든 컨트롤러가 발판 그래프 하나를 공유한다(개체별 복제 없음).
    #[test]
    fn simulation_shares_one_foothold_graph() {
        let mut data = flat_map();
        data.life = vec![mob(&data, 0), mob(&data, 1), mob(&data, 2)];
        let simulation = LifeSimulation::from_map(&data);
        let controllers = simulation.controllers();
        assert_eq!(controllers.len(), 3);
        let first = std::sync::Arc::as_ptr(&controllers[0].graph);
        for controller in &controllers[1..] {
            assert_eq!(std::sync::Arc::as_ptr(&controller.graph), first);
        }
    }

    #[test]
    fn explicit_zero_rx_and_cy_are_respected_not_treated_as_missing() {
        let mut data = flat_map();
        data.footholds = vec![FootholdGroup {
            index: 0,
            layer: 0,
            footholds: vec![
                // 경사 발판으로 평지 넓힘(±20) 없이 rx0/rx1 경계를 그대로 검증한다.
                foothold(1, -200, 50, 200, 0, 0, 0),
                // y=100에 발판이 하나 더 있어도 cy=Some(0)이면 y=0 근처 발판(1번)에 스폰돼야 한다.
                foothold(2, -200, 100, 200, 100, 0, 0),
            ],
        }];
        let life = Life {
            index: 0,
            kind: LifeKind::Mob,
            id: 100_100,
            x: 100,
            y: 100,
            foothold: 2,
            cy: Some(0),
            rx0: Some(0),
            rx1: Some(150),
            ..Life::default()
        };
        let controller = LifeController::new(&life, test_graph(&data));
        assert_eq!(controller.min_x, 0.0);
        assert_eq!(controller.max_x, 150.0);
        assert_eq!(controller.foothold(), 1);
    }

    #[test]
    fn cliff_wall_at_ledge_end_triggers_real_do_fall() {
        let mut data = flat_map();
        // 위 발판(0..100, y=80) → 수직 절벽 벽(100, 80..140) → 아래 발판(100..200, y=140)
        data.footholds = vec![FootholdGroup {
            index: 0,
            layer: 0,
            footholds: vec![
                foothold(1, 0, 80, 100, 80, 0, 3),
                foothold(3, 100, 80, 100, 140, 1, 2),
                foothold(2, 100, 140, 200, 140, 3, 0),
            ],
        }];
        let life = Life {
            index: 0,
            kind: LifeKind::Mob,
            id: 100_100,
            x: 80,
            y: 80,
            foothold: 1,
            cy: Some(80),
            rx0: Some(0),
            rx1: Some(200),
            ..Life::default()
        };
        let mut controller = LifeController::new(&life, test_graph(&data));
        controller.set_horizontal(Horizontal::Right);
        controller.rest = 100.0;
        let mut saw_fall = false;
        let mut landed = false;
        for _ in 0..200 {
            controller.step(33.0);
            if controller.animation() == LifeAnimation::Fall && controller.foothold() == -1 {
                saw_fall = true;
            }
            if saw_fall && controller.foothold() == 2 {
                landed = true;
                break;
            }
        }
        assert!(saw_fall, "절벽 끝에서 Fall 상태로 진입하지 않았다");
        assert!(landed, "절벽 아래 발판(2)에 착지하지 못했다");
    }

    #[test]
    fn has_possible_foothold_handles_max_limit_y_zero_short_limit_x_and_zero_h_speed() {
        let mut data = flat_map();
        data.footholds = vec![FootholdGroup {
            index: 0,
            layer: 0,
            footholds: vec![
                foothold(1, 0, 100, 100, 100, 0, 0),
                foothold(2, 110, 100, 220, 100, 0, 0),
                foothold(3, 40, 220, 120, 220, 0, 0),
            ],
        }];
        let life = Life {
            index: 0,
            kind: LifeKind::Mob,
            id: 100_100,
            x: 80,
            y: 100,
            foothold: 1,
            cy: Some(100),
            rx0: Some(0),
            rx1: Some(220),
            ..Life::default()
        };
        let controller = LifeController::new(&life, test_graph(&data));
        // max_limit_y = 0.0 (same height) across a gap: crosses y=100 on landing step
        assert!(controller.has_possible_foothold(
            (80.0, 100.0),
            1,
            100.0,
            -80.0,
            0.0,
            125.0,
            -super::JUMP_SPEED,
            true,
            None,
        ));
        // short limit_x (20px) where horizontal_steps alone was < ascent steps
        let mut bounded_data = flat_map();
        bounded_data.footholds = vec![FootholdGroup {
            index: 0,
            layer: 0,
            footholds: vec![foothold(1, 0, 100, 100, 99, 0, 0)],
        }];
        let bounded_life = Life {
            index: 0,
            kind: LifeKind::Mob,
            id: 100_100,
            x: 80,
            y: 100,
            foothold: 1,
            cy: Some(100),
            rx0: Some(0),
            rx1: Some(100),
            ..Life::default()
        };
        let bounded_controller = LifeController::new(&bounded_life, test_graph(&bounded_data));
        assert!(bounded_controller.has_possible_foothold(
            (80.0, 100.0),
            1,
            20.0,
            -80.0,
            0.0,
            125.0,
            -super::JUMP_SPEED,
            true,
            None,
        ));
        // h_speed == 0.0 vertical drop to lower foothold
        assert!(controller.has_possible_foothold(
            (80.0, 100.0),
            1,
            1000.0,
            0.0,
            1500.0,
            0.0,
            0.0,
            false,
            Some(0),
        ));
    }

    #[test]
    fn hidden_mob_is_disabled_and_excluded_from_simulation_poses() {
        let mut data = flat_map();
        let mut hidden = mob(&data, 0);
        hidden.hide = true;
        let visible = mob(&data, 1);
        data.life = vec![hidden, visible];
        let mut simulation = LifeSimulation::from_map(&data);
        let before = simulation.controllers()[0].position();
        for _ in 0..100 {
            simulation.step(33.0);
        }
        assert_eq!(simulation.controllers()[0].position(), before);
        let poses = simulation.poses();
        assert!(!poses.contains_key(&0));
        assert!(poses.contains_key(&1));
    }

    #[test]
    fn cyclic_footholds_terminate_in_init_limits_and_h_collision_test() {
        let mut data = flat_map();
        // 의도적으로 순환하는 prev/next 발판 사슬
        data.footholds = vec![FootholdGroup {
            index: 0,
            layer: 0,
            footholds: vec![
                foothold(1, 0, 100, 100, 100, 2, 2),
                foothold(2, 100, 100, 200, 100, 1, 1),
            ],
        }];
        let life = mob(&data, 0);
        let mut controller = LifeController::new(&life, test_graph(&data));
        let _ = controller.h_collision_test((50.0, 90.0), (150.0, 90.0));
        assert!(controller.min_x <= controller.max_x);
    }
}
