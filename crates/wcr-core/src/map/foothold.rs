//! 발판 그래프·충돌·사다리 (MAP-07) — 원본 `FootholdManager.cs` + `FootholdGroup`/`FootholdItem`.
//!
//! 발판은 그리기용 좌표가 아니라 **이동 가능한 바닥**이다. 같은 층(`0..7`)에서 `prev`/`next`로
//! 이어진 발판 묶음이 하나의 그룹이고, 몹 AI([`super::life_ai`])는 이 그래프로 걷고 떨어진다.
//!
//! 옮긴 것:
//!
//! * `FootholdGroup.Build` — 같은 층 사전을 먼저 보고, 없으면 맵 전체 사전에서 `prev`/`next`를 푼다.
//! * `FootholdManager.GetYOnFoothold` — 경사 발판의 x 위치 높이(수직 발판은 `min(y1,y2)`).
//! * `TryGetY`·`FindNearestFoothold`·`VRayCastingTest` — x 위치의 발판과 수직 투영.
//! * `GetCandidateGroups`/`GetCandidateFootholds`/`TryGetIntersectionTime`/`intersects` — 충돌 판정.
//! * `IsBlockingContact` — 이동 방향에서 실제로 막는 접촉만 고른다(벽의 한쪽 면, 위로 지나가는
//!   뒤집힌 발판 등).
//!
//! # 원본과 다른 점
//!
//! * 원본은 `FootholdItem` 객체끼리 서로를 가리킨다. 여기서는 `Vec` 인덱스(`usize`)로 두어
//!   순환 참조 없이 같은 탐색을 한다(결정적, `Clone` 가능).
//! * `Rectangle.Intersects`는 경계만 닿으면 거짓이다(엄격한 부등호). [`MapRect::intersects`]도 같다.
//! * 사다리·줄 탑승/하차는 원본 `FootholdManager`에 없다(플레이어 이동은 게임 클라이언트 몫).
//!   여기서는 맵 뷰어의 미리보기·디버그에 필요한 최소 상태([`LadderRide`])만 둔다.

use std::collections::HashMap;

use super::{Foothold, FootholdGroup, LadderRope, MapRect};

/// 발판 그래프(원본 `FootholdManager`).
#[derive(Debug, Clone, Default)]
pub struct FootholdGraph {
    /// 맵 순서 그대로의 발판.
    footholds: Vec<Foothold>,
    /// `id` → 인덱스(중복 id는 마지막 것이 이긴다 — 원본 `AllFootholdByID[fh.ID] = fh`).
    by_id: HashMap<i32, usize>,
    /// 각 발판의 `prev`가 가리키는 인덱스(같은 층 우선).
    prev_of: Vec<Option<usize>>,
    /// 각 발판의 `next`가 가리키는 인덱스(같은 층 우선).
    next_of: Vec<Option<usize>>,
    /// 각 발판이 속한 그룹(입력 `groups`의 인덱스).
    group_of: Vec<usize>,
    /// 그룹 사각형.
    group_areas: Vec<MapRect>,
    /// 그룹의 층.
    group_layers: Vec<u8>,
    /// 그룹 안 발판 인덱스(파일 순서).
    group_members: Vec<Vec<usize>>,
}

impl FootholdGraph {
    /// 그룹 목록에서 그래프를 만든다.
    #[must_use]
    pub fn build(groups: &[FootholdGroup]) -> Self {
        let mut footholds = Vec::new();
        let mut group_of = Vec::new();
        let mut group_areas = Vec::with_capacity(groups.len());
        let mut group_layers = Vec::with_capacity(groups.len());
        let mut group_members = Vec::with_capacity(groups.len());
        for (group_index, group) in groups.iter().enumerate() {
            group_areas.push(group.area());
            group_layers.push(group.layer);
            let mut members = Vec::with_capacity(group.footholds.len());
            for foothold in &group.footholds {
                members.push(footholds.len());
                footholds.push(foothold.clone());
                group_of.push(group_index);
            }
            group_members.push(members);
        }

        let by_id = footholds
            .iter()
            .enumerate()
            .map(|(index, foothold)| (foothold.id, index))
            .collect::<HashMap<_, _>>();

        // 원본 `FootholdGroup.Build`: 같은 층 사전 → 맵 전체 사전.
        let mut layer_maps: HashMap<u8, HashMap<i32, usize>> = HashMap::new();
        for (index, foothold) in footholds.iter().enumerate() {
            layer_maps
                .entry(foothold.layer)
                .or_default()
                .insert(foothold.id, index);
        }
        let mut prev_of = Vec::with_capacity(footholds.len());
        let mut next_of = Vec::with_capacity(footholds.len());
        for foothold in &footholds {
            let layer_map = layer_maps.get(&foothold.layer);
            let resolve = |id: i32| -> Option<usize> {
                if id == 0 {
                    return None;
                }
                layer_map
                    .and_then(|map| map.get(&id).copied())
                    .or_else(|| by_id.get(&id).copied())
            };
            prev_of.push(resolve(foothold.prev));
            next_of.push(resolve(foothold.next));
        }

        Self {
            footholds,
            by_id,
            prev_of,
            next_of,
            group_of,
            group_areas,
            group_layers,
            group_members,
        }
    }

    /// 발판 수.
    #[must_use]
    pub fn len(&self) -> usize {
        self.footholds.len()
    }

    /// 발판이 없는가.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.footholds.is_empty()
    }

    /// 인덱스로 발판.
    #[must_use]
    pub fn get(&self, index: usize) -> Option<&Foothold> {
        self.footholds.get(index)
    }

    /// `id`로 발판.
    #[must_use]
    pub fn get_by_id(&self, id: i32) -> Option<&Foothold> {
        self.index_of(id).and_then(|index| self.get(index))
    }

    /// `id` → 인덱스.
    #[must_use]
    pub fn index_of(&self, id: i32) -> Option<usize> {
        self.by_id.get(&id).copied()
    }

    /// `prev` 발판(같은 층 우선, 원본 `PrevFH`).
    #[must_use]
    pub fn prev_of(&self, index: usize) -> Option<usize> {
        self.prev_of.get(index).copied().flatten()
    }

    /// `next` 발판(원본 `NextFH`).
    #[must_use]
    pub fn next_of(&self, index: usize) -> Option<usize> {
        self.next_of.get(index).copied().flatten()
    }

    /// 발판이 속한 그룹.
    #[must_use]
    pub fn group_of(&self, index: usize) -> Option<usize> {
        self.group_of.get(index).copied()
    }

    /// 발판의 층.
    #[must_use]
    pub fn layer_of(&self, index: usize) -> Option<u8> {
        self.group_of(index)
            .and_then(|group| self.group_layers.get(group).copied())
    }

    /// 그룹 수.
    #[must_use]
    pub fn group_count(&self) -> usize {
        self.group_areas.len()
    }

    /// 그룹 사각형.
    #[must_use]
    pub fn group_area(&self, group: usize) -> Option<MapRect> {
        self.group_areas.get(group).copied()
    }

    /// 그룹 안 발판 인덱스들.
    #[must_use]
    pub fn group_members(&self, group: usize) -> &[usize] {
        self.group_members
            .get(group)
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }

    /// 모든 그룹을 도는 인덱스(0..group_count).
    pub fn group_indices(&self) -> impl Iterator<Item = usize> + '_ {
        0..self.group_areas.len()
    }

    /// 모든 발판의 합집합(원본 `Area`).
    #[must_use]
    pub fn area(&self) -> MapRect {
        self.group_areas
            .iter()
            .copied()
            .fold(MapRect::default(), MapRect::union)
    }

    /// 경사 발판의 `x` 위치 높이(원본 `GetYOnFoothold`).
    ///
    /// 수직 발판은 `min(y1, y2)`다. 수평·경사는 `x1..x2` 사이를 선형 보간하고, 원본처럼
    /// `(int)` 절단(0 방향)으로 내린다. `dx == 0`이면 `y1`이다.
    #[must_use]
    pub fn y_on(&self, foothold: &Foothold, x: f32) -> i32 {
        if foothold.is_vertical() {
            return foothold.y1.min(foothold.y2);
        }
        if !x.is_finite() {
            return foothold.y1;
        }
        let dx = f64::from(foothold.x2) - f64::from(foothold.x1);
        if dx == 0.0 {
            return foothold.y1;
        }
        let dy = f64::from(foothold.y2) - f64::from(foothold.y1);
        let t = (f64::from(x) - f64::from(foothold.x1)) / dx;
        let value = f64::from(foothold.y1) + dy * t;
        value as i32
    }

    /// 인덱스로 경사 높이(없으면 `None`).
    #[must_use]
    pub fn y_on_index(&self, index: usize, x: f32) -> Option<i32> {
        self.get(index).map(|foothold| self.y_on(foothold, x))
    }

    /// 그룹 안에서 x를 덮는 첫 발판의 높이(원본 `TryGetY`).
    ///
    /// 원본은 그룹 사각형 밖이면 `false`이고, 발판이 없으면 `false`다. 벽(수직·뒤집힘)은 뺀다.
    #[must_use]
    pub fn try_get_y(&self, group: usize, x: i32) -> Option<i32> {
        let area = self.group_area(group)?;
        if x < area.left || x > area.right {
            return None;
        }
        self.group_members(group).iter().find_map(|index| {
            let foothold = self.get(*index)?;
            (!foothold.is_wall() && foothold.x1 <= x && foothold.x2 >= x)
                .then(|| self.y_on(foothold, x as f32))
        })
    }

    /// x를 덮는 그룹들.
    pub fn groups_at_x(&self, x: i32) -> impl Iterator<Item = usize> + '_ {
        self.group_indices().filter(move |group| {
            self.group_area(*group)
                .is_some_and(|area| x >= area.left && x <= area.right)
        })
    }

    /// 가장 가까운 발판(원본 `FindNearestFoothold`).
    ///
    /// `y`보다 아래쪽(화면 아래) 발판 중 가장 가까운 것과 위쪽 중 가장 가까운 것 중 가까운 쪽을
    /// 고른다. 거리는 정수 y 차이이고, `threshold`를 넘으면 `None`이다. 벽(수직·뒤집힘)은 뺀다.
    #[must_use]
    pub fn nearest_foothold(&self, x: i32, y: i32, threshold: i32) -> Option<usize> {
        let Ok(limit) = u32::try_from(threshold) else {
            return None;
        };
        let mut below: Option<(i32, usize)> = None;
        let mut upper: Option<(i32, usize)> = None;
        for group in self.groups_at_x(x) {
            for index in self.group_members(group) {
                let Some(foothold) = self.get(*index) else {
                    continue;
                };
                if foothold.is_wall() {
                    continue;
                }
                let area = foothold.area();
                if x < area.left || x > area.right {
                    continue;
                }
                let value = self.y_on(foothold, x as f32);
                if value >= y {
                    if below.is_none_or(|(best, _)| value < best) {
                        below = Some((value, *index));
                    }
                } else if upper.is_none_or(|(best, _)| value > best) {
                    upper = Some((value, *index));
                }
            }
        }
        match (below, upper) {
            (Some((below_y, below_index)), Some((upper_y, upper_index))) => {
                let distance_below = below_y.abs_diff(y);
                let distance_upper = y.abs_diff(upper_y);
                if distance_below.min(distance_upper) > limit {
                    None
                } else if distance_below < distance_upper {
                    Some(below_index)
                } else {
                    Some(upper_index)
                }
            }
            (Some((below_y, below_index)), None) => {
                (below_y.abs_diff(y) <= limit).then_some(below_index)
            }
            (None, Some((upper_y, upper_index))) => {
                (y.abs_diff(upper_y) <= limit).then_some(upper_index)
            }
            (None, None) => None,
        }
    }

    /// 수직 투영(원본 `VRayCastingTest`): x에서 아래로 가장 가까운 발판, 없으면 위쪽 중 가장
    /// 아래에 있는 발판. 벽과 뒤집힌 발판은 뺀다.
    #[must_use]
    pub fn raycast(&self, x: f32, y: f32) -> Option<usize> {
        if !x.is_finite() || !y.is_finite() {
            return None;
        }
        let mut below: Option<(i32, usize)> = None;
        let mut upper: Option<(i32, usize)> = None;
        for group in self.groups_at_x(x.round() as i32) {
            for index in self.group_members(group) {
                let Some(foothold) = self.get(*index) else {
                    continue;
                };
                if foothold.is_wall() {
                    continue;
                }
                let area = foothold.area();
                if !(area.left as f32..=area.right as f32).contains(&x) {
                    continue;
                }
                let value = self.y_on(foothold, x);
                if f64::from(value) >= f64::from(y) {
                    if below.is_none_or(|(best, _)| value < best) {
                        below = Some((value, *index));
                    }
                } else if upper.is_none_or(|(best, _)| value > best) {
                    upper = Some((value, *index));
                }
            }
        }
        below.or(upper).map(|(_, index)| index)
    }

    /// 한 그룹 안에서 아래로 가장 가까운 발판(원본 `VRayCastingTestInCurGroup`).
    #[must_use]
    pub fn raycast_in_group(&self, group: usize, x: f32, y: f32) -> Option<usize> {
        if !x.is_finite() || !y.is_finite() {
            return None;
        }
        let mut below: Option<(i32, usize)> = None;
        for index in self.group_members(group) {
            let Some(foothold) = self.get(*index) else {
                continue;
            };
            if foothold.is_wall() {
                continue;
            }
            let area = foothold.area();
            if !(area.left as f32..=area.right as f32).contains(&x) {
                continue;
            }
            let value = self.y_on(foothold, x);
            if f64::from(value) >= f64::from(y) && below.is_none_or(|(best, _)| value < best) {
                below = Some((value, *index));
            }
        }
        below.map(|(_, index)| index)
    }

    /// 그룹 사각형이 `rect`와 닿는가(원본 `GetCandidateGroups`).
    #[must_use]
    pub fn candidate_group(&self, group: usize, rect: MapRect) -> bool {
        self.group_area(group)
            .is_some_and(|area| area.intersects(rect))
    }

    /// 발판 사각형이 `rect`와 닿는가(원본 `GetCandidateFootholds`).
    #[must_use]
    pub fn candidate_foothold(&self, index: usize, rect: MapRect) -> bool {
        self.get(index)
            .is_some_and(|foothold| foothold.area().intersects(rect))
    }

    /// 두 점으로 만든 이동 사각형(원본은 여백 `margin`을 더한다).
    #[must_use]
    pub fn motion_rect(from: (f32, f32), to: (f32, f32), margin: i32) -> MapRect {
        if from.0.is_nan() || from.1.is_nan() || to.0.is_nan() || to.1.is_nan() {
            return MapRect::default();
        }
        let floor_i32 = |value: f32| -> i32 {
            f64::from(value)
                .floor()
                .clamp(f64::from(i32::MIN), f64::from(i32::MAX)) as i32
        };
        let ceil_i32 = |value: f32| -> i32 {
            f64::from(value)
                .ceil()
                .clamp(f64::from(i32::MIN), f64::from(i32::MAX)) as i32
        };
        MapRect::new(
            floor_i32(from.0.min(to.0)).saturating_sub(margin),
            floor_i32(from.1.min(to.1)).saturating_sub(margin),
            ceil_i32(from.0.max(to.0)).saturating_add(margin),
            ceil_i32(from.1.max(to.1)).saturating_add(margin),
        )
    }
}

impl MapRect {
    /// 두 사각형이 겹치는가(원본 `Microsoft.Xna.Framework.Rectangle.Intersects`).
    ///
    /// 원본은 **엄격한 부등호**라 경계만 닿는(폭 0으로 접한) 사각형은 겹치지 않는다. 그래서
    /// 벽(폭 0)이 이동 사각형의 경계에 정확히 놓이면 후보에서 빠진다 — 여백(`margin`)을 두는
    /// 호출부에서는 같은 결과지만, 원본과 같은 판정을 유지한다.
    #[must_use]
    pub fn intersects(self, other: Self) -> bool {
        other.left < self.right
            && self.left < other.right
            && other.top < self.bottom
            && self.top < other.bottom
    }
}

/// 이동 선분과 발판 선분이 만나는 시점(원본 `TryGetIntersectionTime`).
///
/// `pos1 → pos2`의 진행도 `t`(0..1)를 돌려준다. 평행하거나 만나지 않으면 `None`.
#[must_use]
pub fn intersection_time(foothold: &Foothold, pos1: (f32, f32), pos2: (f32, f32)) -> Option<f32> {
    if !(pos1.0.is_finite() && pos1.1.is_finite() && pos2.0.is_finite() && pos2.1.is_finite()) {
        return None;
    }
    let dx = f64::from(pos2.0) - f64::from(pos1.0);
    let dy = f64::from(pos2.1) - f64::from(pos1.1);
    let ex = f64::from(foothold.x2) - f64::from(foothold.x1);
    let ey = f64::from(foothold.y2) - f64::from(foothold.y1);
    let denominator = dx * ey - dy * ex;
    if denominator == 0.0 || !denominator.is_finite() {
        return None;
    }
    let ox = f64::from(foothold.x1) - f64::from(pos1.0);
    let oy = f64::from(foothold.y1) - f64::from(pos1.1);
    let t = (ox * ey - oy * ex) / denominator;
    let u = (ox * dy - oy * dx) / denominator;
    const TOLERANCE: f64 = 1e-7;
    if !(-TOLERANCE..=1.0 + TOLERANCE).contains(&t) || !(-TOLERANCE..=1.0 + TOLERANCE).contains(&u)
    {
        return None;
    }
    Some(t.clamp(0.0, 1.0) as f32)
}

/// 이동 방향에서 이 발판이 실제로 막는 접촉인가(원본 `IsBlockingContact`).
///
/// 벽은 이동 방향과 마주 보는 면일 때만, 바닥은 아래로 내려오는 중일 때만(뒤집힌 발판은 위로
/// 올라갈 때) 막는다.
#[must_use]
pub fn blocking_contact(foothold: &Foothold, from: (f32, f32), to: (f32, f32)) -> Option<f32> {
    if !(from.0.is_finite() && from.1.is_finite() && to.0.is_finite() && to.1.is_finite()) {
        return None;
    }
    let delta_x = f64::from(to.0) - f64::from(from.0);
    let delta_y = f64::from(to.1) - f64::from(from.1);
    if foothold.is_vertical() {
        let wall_x = f64::from(foothold.x1);
        let from_x = f64::from(from.0);
        let blocked = if delta_x == 0.0 {
            return None;
        } else if delta_x < 0.0 {
            foothold.is_left_wall() && from_x >= wall_x
        } else {
            foothold.is_right_wall() && from_x <= wall_x
        };
        if !blocked {
            return None;
        }
    } else {
        let ex = f64::from(foothold.x2) - f64::from(foothold.x1);
        let ey = f64::from(foothold.y2) - f64::from(foothold.y1);
        let approach = ex * delta_y - ey * delta_x;
        if approach <= 0.0 || (foothold.is_reversed() && delta_y >= 0.0) {
            return None;
        }
    }
    intersection_time(foothold, from, to)
}

/// 두 선분이 교차하는가(원본 `intersects`, `onSegment` 포함).
#[must_use]
pub fn segments_intersect(a: (f32, f32), b: (f32, f32), c: (f32, f32), d: (f32, f32)) -> bool {
    if !(a.0.is_finite()
        && a.1.is_finite()
        && b.0.is_finite()
        && b.1.is_finite()
        && c.0.is_finite()
        && c.1.is_finite()
        && d.0.is_finite()
        && d.1.is_finite())
    {
        return false;
    }
    let ab_c = ccw(a, b, c);
    let ab_d = ccw(a, b, d);
    let cd_a = ccw(c, d, a);
    let cd_b = ccw(c, d, b);
    if ab_c * ab_d < 0 && cd_a * cd_b < 0 {
        return true;
    }
    (ab_c == 0 && on_segment(a, b, c))
        || (ab_d == 0 && on_segment(a, b, d))
        || (cd_a == 0 && on_segment(c, d, a))
        || (cd_b == 0 && on_segment(c, d, b))
}

fn on_segment(a: (f32, f32), b: (f32, f32), c: (f32, f32)) -> bool {
    (a.0.min(b.0)..=a.0.max(b.0)).contains(&c.0) && (a.1.min(b.1)..=a.1.max(b.1)).contains(&c.1)
}

fn ccw(a: (f32, f32), b: (f32, f32), c: (f32, f32)) -> i32 {
    let area = (f64::from(b.0) - f64::from(a.0)) * (f64::from(c.1) - f64::from(a.1))
        - (f64::from(b.1) - f64::from(a.1)) * (f64::from(c.0) - f64::from(a.0));
    if area > 0.0 {
        1
    } else if area < 0.0 {
        -1
    } else {
        0
    }
}

impl LadderRope {
    /// 위쪽 끝 y(작은 값).
    #[must_use]
    pub const fn top(&self) -> i32 {
        if self.y1 <= self.y2 { self.y1 } else { self.y2 }
    }

    /// 아래쪽 끝 y(큰 값).
    #[must_use]
    pub const fn bottom(&self) -> i32 {
        if self.y1 >= self.y2 { self.y1 } else { self.y2 }
    }

    /// 이 사다리·줄에 붙을 수 있는 위치인가(원본 클라이언트의 탑승 판정과 같은 감각).
    ///
    /// x는 `tolerance` 안, y는 위·아래 끝 사이(조금 넘어도 붙는다)여야 한다.
    #[must_use]
    pub fn can_mount(&self, x: f32, y: f32, tolerance: f32) -> bool {
        (x - self.x as f32).abs() <= tolerance
            && y >= self.top() as f32 - tolerance
            && y <= self.bottom() as f32 + tolerance
    }
}

/// 사다리·줄 타기 상태.
#[derive(Debug, Clone, PartialEq)]
pub struct LadderRide {
    /// `MapData::ladder_ropes`의 인덱스.
    pub rope: usize,
    /// 현재 위치(줄 위에서는 x가 고정된다).
    pub x: f32,
    /// 현재 높이.
    pub y: f32,
}

/// 사다리에서 내려온 결과.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LadderExit {
    /// 계속 타고 있다.
    Riding,
    /// 위쪽 끝에 닿아 내렸다(발판은 위쪽).
    Top,
    /// 아래쪽 끝에 닿아 내렸다(발판은 아래쪽).
    Bottom,
}

impl LadderRide {
    /// `(x, y)` 근처의 사다리·줄에 붙는다(가장 가까운 x).
    #[must_use]
    pub fn mount(ropes: &[LadderRope], x: f32, y: f32, tolerance: f32) -> Option<Self> {
        let (index, rope) = ropes
            .iter()
            .enumerate()
            .filter(|(_, rope)| rope.can_mount(x, y, tolerance))
            .min_by(|(_, left), (_, right)| {
                let left_distance = (left.x as f32 - x).abs();
                let right_distance = (right.x as f32 - x).abs();
                left_distance
                    .partial_cmp(&right_distance)
                    .unwrap_or(std::cmp::Ordering::Equal)
            })?;
        Some(Self {
            rope: index,
            x: rope.x as f32,
            y: y.clamp(rope.top() as f32, rope.bottom() as f32),
        })
    }

    /// 위·아래로 오른다. 끝에 닿으면 상태를 돌려준다(내리는 판단은 호출자 몫).
    ///
    /// 움직임이 유한하지 않으면(NaN·무한) 상태를 바꾸지 않는다 — `y`가 NaN이 되면 이후
    /// 비교가 모두 거짓이라 사다리에서 영영 내려올 수 없다.
    #[must_use]
    pub fn climb(&mut self, rope: &LadderRope, delta_y: f32) -> LadderExit {
        if !delta_y.is_finite() {
            return LadderExit::Riding;
        }
        let top = rope.top() as f32;
        let bottom = rope.bottom() as f32;
        let next = self.y + delta_y;
        if next <= top {
            self.y = top;
            return LadderExit::Top;
        }
        if next >= bottom {
            self.y = bottom;
            return LadderExit::Bottom;
        }
        self.y = next;
        LadderExit::Riding
    }

    /// 내린 뒤의 위치(원본 클라이언트처럼 줄 x에서 한 칸 비켜선다).
    #[must_use]
    pub fn exit_position(&self, rope: &LadderRope, exit: LadderExit) -> (f32, f32) {
        let x = if self.x < rope.x as f32 {
            self.x - 1.0
        } else {
            self.x + 1.0
        };
        match exit {
            LadderExit::Top => (x, rope.top() as f32 - 1.0),
            LadderExit::Bottom => (x, rope.bottom() as f32),
            LadderExit::Riding => (self.x, self.y),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{FootholdGraph, LadderExit, LadderRide};
    use crate::map::{Foothold, FootholdGroup, LadderRope};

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

    /// 0..100 평지 + 100..200 경사(100 → 150) + x=200 벽.
    fn graph() -> FootholdGraph {
        let group = FootholdGroup {
            index: 0,
            layer: 0,
            footholds: vec![
                foothold(1, 0, 100, 100, 100, 0, 2),
                foothold(2, 100, 100, 200, 150, 1, 0),
                foothold(3, 200, 150, 200, 50, 0, 0),
            ],
        };
        FootholdGraph::build(&[group])
    }

    #[test]
    fn resolves_prev_next_and_group_links() {
        let graph = graph();
        assert_eq!(graph.len(), 3);
        let first = graph.index_of(1).expect("발판 1");
        let second = graph.index_of(2).expect("발판 2");
        assert_eq!(graph.next_of(first), Some(second));
        assert_eq!(graph.prev_of(second), Some(first));
        assert_eq!(graph.next_of(second), None);
        assert_eq!(graph.group_of(first), Some(0));
        assert_eq!(graph.layer_of(first), Some(0));
        assert_eq!(graph.group_count(), 1);
        assert_eq!(graph.area().left, 0);
        assert_eq!(graph.area().right, 200);
    }

    #[test]
    fn y_on_interpolates_slope_and_clamps_vertical() {
        let graph = graph();
        let flat = graph.get_by_id(1).expect("발판");
        assert_eq!(graph.y_on(flat, 50.0), 100);
        let slope = graph.get_by_id(2).expect("발판");
        assert_eq!(graph.y_on(slope, 150.0), 125);
        assert_eq!(graph.y_on(slope, 199.0), 149);
        let wall = graph.get_by_id(3).expect("발판");
        assert_eq!(graph.y_on(wall, 200.0), 50);
        assert_eq!(graph.try_get_y(0, 150), Some(125));
        assert_eq!(graph.try_get_y(0, 250), None);
    }

    #[test]
    fn raycast_prefers_below_then_upper() {
        let graph = graph();
        let below = graph.raycast(50.0, 0.0).expect("아래 발판");
        assert_eq!(graph.get(below).map(|fh| fh.id), Some(1));
        // 발판보다 아래(y=150)에서 쏘면 위쪽(가장 아래) 발판이 잡힌다.
        let upper = graph.raycast(50.0, 150.0).expect("위 발판");
        assert_eq!(graph.get(upper).map(|fh| fh.id), Some(1));
        // 벽은 수직 투영에서 빠진다 — x=200에는 경사 발판 끝(2)만 잡힌다.
        assert_eq!(
            graph
                .raycast_in_group(0, 200.0, 0.0)
                .and_then(|index| graph.get(index))
                .map(|fh| fh.id),
            Some(2)
        );
    }

    #[test]
    fn nearest_foothold_respects_threshold_and_walls() {
        let graph = graph();
        assert_eq!(
            graph
                .nearest_foothold(50, 90, 20)
                .and_then(|index| graph.get(index))
                .map(|fh| fh.id),
            Some(1)
        );
        assert_eq!(graph.nearest_foothold(50, 40, 20), None);
        // 벽(x=200)은 후보에서 빠진다 — 경사 발판의 끝(200,150)만 남는다.
        assert_eq!(
            graph
                .nearest_foothold(200, 140, 20)
                .and_then(|index| graph.get(index))
                .map(|fh| fh.id),
            Some(2)
        );
    }

    #[test]
    fn intersection_time_and_blocking_contact() {
        let graph = graph();
        let flat = graph.get_by_id(1).expect("발판");
        // (50, 90) → (50, 110): y=100에서 만난다(진행도 0.5).
        let time = super::intersection_time(flat, (50.0, 90.0), (50.0, 110.0)).expect("교차");
        assert!((time - 0.5).abs() < 1e-6, "{time}");
        // 위로 지나가면 막지 않는다(approach <= 0).
        assert_eq!(
            super::blocking_contact(flat, (50.0, 110.0), (50.0, 90.0)),
            None
        );
        // 아래로 내려오면 막는다.
        assert!(super::blocking_contact(flat, (50.0, 90.0), (50.0, 110.0)).is_some());

        // 벽: (200,150)-(200,50)은 `y1 > y2`라 오른쪽 벽이다 — 왼쪽에서 오른쪽으로 가면 막고,
        // 반대 방향은 지나간다(원본 `IsBlockingContact`의 `LeftWall`/`RightWall`).
        let wall = graph.get_by_id(3).expect("벽");
        assert!(super::blocking_contact(wall, (190.0, 100.0), (210.0, 100.0)).is_some());
        assert_eq!(
            super::blocking_contact(wall, (210.0, 100.0), (190.0, 100.0)),
            None
        );
    }

    #[test]
    fn segments_intersect_handles_shared_endpoints() {
        assert!(super::segments_intersect(
            (0.0, 0.0),
            (10.0, 10.0),
            (0.0, 10.0),
            (10.0, 0.0)
        ));
        assert!(super::segments_intersect(
            (0.0, 0.0),
            (10.0, 0.0),
            (10.0, 0.0),
            (10.0, 10.0)
        ));
        assert!(!super::segments_intersect(
            (0.0, 0.0),
            (10.0, 0.0),
            (0.0, 5.0),
            (10.0, 5.0)
        ));
    }

    #[test]
    fn ladder_mount_climb_and_dismount() {
        let rope = LadderRope {
            index: 0,
            x: 100,
            y1: 50,
            y2: 150,
            is_ladder: true,
            up: true,
            page: 0,
        };
        let ropes = [rope.clone()];
        let mut ride = LadderRide::mount(&ropes, 103.0, 120.0, 4.0).expect("사다리 탑승");
        assert_eq!(ride.x, 100.0);
        assert_eq!(ride.y, 120.0);
        // 위로 100 오르면 위쪽 끝(50)에서 멈추고 Top.
        assert_eq!(ride.climb(&rope, -100.0), LadderExit::Top);
        assert_eq!(ride.y, 50.0);
        // 아래로 크게 내려가면 Bottom.
        assert_eq!(ride.climb(&rope, 500.0), LadderExit::Bottom);
        assert_eq!(ride.y, 150.0);
        // 범위 밖 x는 붙지 않는다.
        assert!(LadderRide::mount(&ropes, 120.0, 120.0, 4.0).is_none());
    }

    #[test]
    fn ladder_climb_ignores_non_finite_steps() {
        let rope = LadderRope {
            index: 0,
            x: 100,
            y1: 50,
            y2: 150,
            is_ladder: true,
            up: true,
            page: 0,
        };
        let ropes = [rope.clone()];
        let mut ride = LadderRide::mount(&ropes, 100.0, 120.0, 4.0).expect("사다리 탑승");
        // NaN/무한은 위치를 바꾸지 않는다 — 한 번 섞이면 `y`가 NaN이 되어 영영 못 내려온다.
        assert_eq!(ride.climb(&rope, f32::NAN), LadderExit::Riding);
        assert_eq!(ride.y, 120.0);
        assert_eq!(ride.climb(&rope, f32::INFINITY), LadderExit::Riding);
        assert_eq!(ride.y, 120.0);
        assert!(ride.climb(&rope, -10.0) == LadderExit::Riding);
        assert!((ride.y - 110.0).abs() < 1e-6);
        assert!(ride.y.is_finite());
    }

    #[test]
    fn rect_intersects_is_strict_like_xna() {
        let a = super::MapRect::new(0, 0, 10, 10);
        assert!(a.intersects(super::MapRect::new(9, 9, 20, 20)));
        // 경계만 닿으면 원본 `Rectangle.Intersects`는 거짓이다.
        assert!(!a.intersects(super::MapRect::new(10, 0, 20, 10)));
        assert!(!a.intersects(super::MapRect::new(0, 10, 10, 20)));
        // 폭 0인 벽도 이동 사각형이 걸치면 후보가 된다(여백 20인 실제 후보 판정).
        let wall = super::MapRect::new(100, 0, 100, 50);
        let motion = FootholdGraph::motion_rect((90.0, 10.0), (110.0, 10.0), 20);
        assert!(wall.intersects(motion));
    }

    #[test]
    fn extreme_coordinates_do_not_overflow_geometry() {
        let wide = foothold(1, -1_500_000_000, 100, 1_500_000_000, 200, 0, 0);
        let tall = foothold(2, 0, -1_500_000_000, 100, 1_500_000_000, 0, 0);
        let group = FootholdGroup {
            index: 0,
            layer: 0,
            footholds: vec![wide.clone(), tall.clone()],
        };
        let graph = FootholdGraph::build(&[group]);
        assert_eq!(graph.y_on(&wide, 0.0), 150);
        assert_eq!(graph.y_on(&tall, 50.0), 0);
        assert!(super::intersection_time(&wide, (0.0, 0.0), (0.0, 300.0)).is_some());
        assert!(super::blocking_contact(&wide, (0.0, 0.0), (0.0, 300.0)).is_some());

        let rect = FootholdGraph::motion_rect((-3e9, -3e9), (3e9, 3e9), 20);
        assert_eq!(rect.left, i32::MIN);
        assert_eq!(rect.top, i32::MIN);
        assert_eq!(rect.right, i32::MAX);
        assert_eq!(rect.bottom, i32::MAX);

        let inf_rect =
            FootholdGraph::motion_rect((f32::NEG_INFINITY, 0.0), (f32::INFINITY, 0.0), 20);
        assert_eq!(inf_rect.left, i32::MIN);
        assert_eq!(inf_rect.right, i32::MAX);
    }

    #[test]
    fn nearest_foothold_handles_i32_min_and_i32_max_threshold_sentinel() {
        let group = FootholdGroup {
            index: 0,
            layer: 0,
            footholds: vec![foothold(1, 0, 10, 100, 10, 0, 0)],
        };
        let graph = FootholdGraph::build(&[group]);
        // y = i32::MIN에서도 뺄셈 오버플로 없이 threshold 초과 시 None을 돌려준다.
        assert_eq!(graph.nearest_foothold(50, i32::MIN, 100), None);
        // 음수 threshold는 항상 None.
        assert_eq!(graph.nearest_foothold(50, 10, -1), None);

        // upper가 없고 below 거리가 정확히 i32::MAX여도 센티널 충돌로 버려지면 안 된다.
        let max_below = FootholdGroup {
            index: 0,
            layer: 0,
            footholds: vec![foothold(10, 0, i32::MAX, 100, i32::MAX, 0, 0)],
        };
        let graph_max = FootholdGraph::build(&[max_below]);
        assert_eq!(graph_max.nearest_foothold(50, 0, i32::MAX), Some(0));
    }

    #[test]
    fn non_finite_inputs_do_not_bypass_bounds_or_create_fake_hits() {
        let graph = graph();
        assert_eq!(graph.raycast(f32::NAN, 0.0), None);
        assert_eq!(graph.raycast(50.0, f32::NAN), None);
        assert_eq!(graph.raycast(f32::INFINITY, 0.0), None);
        assert_eq!(graph.raycast_in_group(0, f32::NAN, 0.0), None);
        assert_eq!(graph.raycast_in_group(0, 50.0, f32::NEG_INFINITY), None);

        let flat = graph.get_by_id(1).expect("발판 1");
        assert_eq!(graph.y_on(flat, f32::NAN), 100);
        assert_eq!(graph.y_on(flat, f32::INFINITY), 100);

        assert_eq!(
            super::intersection_time(flat, (f32::NAN, 0.0), (50.0, 200.0)),
            None
        );
        assert_eq!(
            super::blocking_contact(flat, (50.0, 0.0), (f32::NAN, 200.0)),
            None
        );
        assert!(!super::segments_intersect(
            (f32::NAN, 5.0),
            (10.0, 5.0),
            (10.0, 5.0),
            (20.0, 5.0)
        ));
        assert!(!super::segments_intersect(
            (0.0, 0.0),
            (10.0, 10.0),
            (f32::INFINITY, 5.0),
            (5.0, 5.0)
        ));
        assert_eq!(
            FootholdGraph::motion_rect((f32::NAN, 0.0), (10.0, 10.0), 20),
            super::MapRect::default()
        );
    }

    #[test]
    fn try_get_y_skips_vertical_walls_and_reversed_footholds() {
        let group = FootholdGroup {
            index: 0,
            layer: 0,
            footholds: vec![
                foothold(1, 50, 10, 50, 100, 0, 0),  // 수직 벽
                foothold(2, 100, 50, 0, 50, 0, 0),   // 뒤집힌 발판
                foothold(3, 0, 100, 100, 100, 0, 0), // 실제 바닥
            ],
        };
        let graph = FootholdGraph::build(&[group]);
        assert_eq!(graph.try_get_y(0, 50), Some(100));

        let wall_only = FootholdGroup {
            index: 0,
            layer: 0,
            footholds: vec![foothold(1, 50, 10, 50, 100, 0, 0)],
        };
        let wall_graph = FootholdGraph::build(&[wall_only]);
        assert_eq!(wall_graph.try_get_y(0, 50), None);
    }
}
