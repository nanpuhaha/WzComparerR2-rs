//! 특수 오브젝트·맵 이벤트·툴팁·지역 BGM·NPC 표시 정보 (MAP-02, 이슈 #38 S1, ADR 0017).
//!
//! 맵 이미지 안의 `skyWhale`·`illuminantCluster`·`ToolTip`·`effect`는 [`super::MapData::from_node`]가
//! 읽는다. 맵 이미지 **밖**의 데이터는 앱이 노드를 찾아 넘긴다(`wcr-core`는 WZ 경로를 열지 않는다):
//!
//! * `String/ToolTipHelp.img/Mapobject/<맵ID>` → [`super::MapData::attach_tooltip_texts`]
//! * `Etc/MinigameClient.img/{DimensionTower,reverseDimensionTower}/fieldList/<맵ID>/bgmRegions`
//!   → [`super::MapData::attach_bgm_regions`]
//! * `Npc/<id:07>.img` → [`NpcDisplayInfo::from_npc_image`]
//!
//! 이름으로 자식을 찾을 때는 원본 `Nodes[name]`처럼 같은 이름 중 **마지막**을 쓰고(`find_last`),
//! 정수는 원본 `GetValueEx<int>`처럼 실수도 짝수 반올림으로 받는다.
//!
//! 툴팁 설명과 지역 BGM은 **링크 전 원래 맵 ID**로 찾는다(원본 `LoadIDOrName`·`LoadBgmRegions`가
//! `info/link`를 따라가기 전에 돈다).

use std::collections::HashMap;

use wcr_wz::{WzNode, WzValue};

use crate::chara::value::{read_f64_ex, read_i64, read_int_ex, read_vector};

use super::condition::{QuestCondition, convert_to_int32, parse_net_int};
use super::{MapRect, flag_of, text_of};

/// 하늘 고래 경로(원본 `SkyWhaleItem`) — `skyWhale/*` 전부.
#[derive(Debug, Clone, PartialEq)]
pub struct SkyWhale {
    /// 노드 이름.
    pub name: String,
    /// `start`(벡터가 아니면 (0,0)).
    pub start: (i32, i32),
    /// `end`.
    pub end: (i32, i32),
    /// `width`.
    pub width: i32,
    /// `speed`.
    pub speed: f64,
    /// `fixSpeedShoe`.
    pub fix_speed_shoe: f64,
    /// `vrate`.
    pub vrate: f64,
    /// `applyTerm`.
    pub apply_term: i32,
}

impl SkyWhale {
    /// 노드 하나를 읽는다(원본 `SkyWhaleItem.LoadFromNode`).
    #[must_use]
    pub fn from_node(node: &WzNode) -> Self {
        Self {
            name: node.name.clone(),
            start: vector_of(node.find_last("start")),
            end: vector_of(node.find_last("end")),
            width: int_ex(node.find_last("width")).unwrap_or(0),
            speed: f64_of(node.find_last("speed")),
            fix_speed_shoe: f64_of(node.find_last("fixSpeedShoe")),
            vrate: f64_of(node.find_last("vrate")),
            apply_term: int_ex(node.find_last("applyTerm")).unwrap_or(0),
        }
    }
}

/// 조명 군집(원본 `IlluminantClusterItem`) — `illuminantCluster/*` 중 자식이 있는 노드만.
#[derive(Debug, Clone, PartialEq)]
pub struct IlluminantCluster {
    /// 노드 이름.
    pub name: String,
    /// `start`.
    pub start: (i32, i32),
    /// `end`.
    pub end: (i32, i32),
    /// `size`.
    pub size: i32,
    /// `speed`.
    pub speed: f64,
    /// `particle`.
    pub particle: i32,
    /// `startPoint`.
    pub start_point: i32,
    /// `endPoint`.
    pub end_point: i32,
}

impl IlluminantCluster {
    /// 노드 하나를 읽는다(원본 `IlluminantClusterItem.LoadFromNode`).
    #[must_use]
    pub fn from_node(node: &WzNode) -> Self {
        Self {
            name: node.name.clone(),
            start: vector_of(node.find_last("start")),
            end: vector_of(node.find_last("end")),
            size: int_ex(node.find_last("size")).unwrap_or(0),
            speed: f64_of(node.find_last("speed")),
            particle: int_ex(node.find_last("particle")).unwrap_or(0),
            start_point: int_ex(node.find_last("startPoint")).unwrap_or(0),
            end_point: int_ex(node.find_last("endPoint")).unwrap_or(0),
        }
    }
}

/// 맵 툴팁 영역(원본 `TooltipItem`) — `ToolTip/<i>`, `ToolTip/<i>char`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tooltip {
    /// 번호 i(설명 노드 이름과 같다).
    pub index: u32,
    /// `<i>/{x1,y1,x2,y2}`(없는 좌표는 0).
    pub rect: MapRect,
    /// `<i>char` — 캐릭터 판정 영역(없으면 `None`, 원본 `Rectangle.Empty`).
    pub char_rect: Option<MapRect>,
    /// 설명 — [`super::MapData::attach_tooltip_texts`]가 채운다.
    pub text: Option<TooltipText>,
}

/// 툴팁 문구(`String/ToolTipHelp.img/Mapobject/<맵ID>/<i>`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TooltipText {
    /// `Title`.
    pub title: Option<String>,
    /// `Desc`.
    pub desc: Option<String>,
    /// `ItemEU`.
    pub item_eu: Option<String>,
}

impl Tooltip {
    /// `ToolTip` 노드를 읽는다 — 0부터 연속 번호, **처음 빈 번호에서 멈춘다**(원본 `LoadTooltip`).
    #[must_use]
    pub fn list_from_node(node: &WzNode) -> Vec<Self> {
        // 자식을 한 번만 색인한다 — 번호마다 `find`로 훑으면 자식 n개에 O(n²)이다.
        // 같은 이름은 뒤의 것이 이긴다(원본 `Nodes[name]`).
        let by_name: HashMap<&str, &WzNode> = node
            .children
            .iter()
            .map(|child| (child.name.as_str(), child))
            .collect();
        let mut out = Vec::new();
        for index in 0_u32.. {
            let Some(rect) = by_name.get(index.to_string().as_str()) else {
                break;
            };
            out.push(Self {
                index,
                rect: rect_of(rect),
                char_rect: by_name
                    .get(format!("{index}char").as_str())
                    .map(|node| rect_of(node)),
                text: None,
            });
        }
        out
    }
}

/// 맵 이벤트 종류(원본 `MapEventType`, `Enum.TryParse` 규칙).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MapEventKind {
    /// 모르는 이름·정의 밖 숫자·없음.
    #[default]
    Unknown,
    /// 바뀐 애니메이션을 한 번 틀고 기본으로 돌아간다.
    SetAnimationOnceAndReturn,
}

impl MapEventKind {
    /// 대소문자 구분, 앞뒤 공백 무시, 숫자 문자열(`"1"`) 허용 — .NET `Enum.TryParse`와 같다.
    ///
    /// `,`로 이은 이름(플래그 조합)은 실데이터에 없어 `Unknown`으로 둔다.
    #[must_use]
    pub fn parse(text: Option<&str>) -> Self {
        let Some(text) = text.map(str::trim).filter(|text| !text.is_empty()) else {
            return Self::Unknown;
        };
        if text.starts_with(|c: char| c.is_ascii_digit() || c == '+' || c == '-') {
            return match parse_net_int(text) {
                Some(1) => Self::SetAnimationOnceAndReturn,
                _ => Self::Unknown,
            };
        }
        match text {
            "SetAnimationOnceAndReturn" => Self::SetAnimationOnceAndReturn,
            _ => Self::Unknown,
        }
    }
}

/// 맵 이벤트(원본 `MapEvent`) — `effect/<index>`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MapEvent {
    /// 노드 이름 — [`super::ObjEvent::action_keys`]가 가리킨다.
    pub index: String,
    /// 종류.
    pub kind: MapEventKind,
    /// `type` 원문(진단용).
    pub raw_type: Option<String>,
    /// `defaultAnimation`.
    pub default_animation: Option<String>,
    /// `changedAnimation`.
    pub changed_animation: Option<String>,
    /// 대상 태그 **한 개**(나누지 않는다). `None`이면 이벤트를 보낸 오브젝트 자신.
    pub tags: Option<String>,
}

impl MapEvent {
    /// `effect` 노드의 자식들을 파일 순서대로 읽는다(원본 `LoadMapEvents`).
    #[must_use]
    pub fn list_from_node(node: &WzNode) -> Vec<Self> {
        node.children
            .iter()
            .map(|event| {
                let raw_type = text_of(event.find_last("type"));
                Self {
                    index: event.name.clone(),
                    kind: MapEventKind::parse(raw_type.as_deref()),
                    raw_type,
                    default_animation: text_of(event.find_last("defaultAnimation")),
                    changed_animation: text_of(event.find_last("changedAnimation")),
                    tags: text_of(event.find_last("tags")),
                }
            })
            .collect()
    }
}

/// 지역 BGM(원본 `MapData.BgmRegion`) — 차원의 탑 맵 전용.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BgmRegion {
    /// `lt`(없으면 (0,0)).
    pub lt: (i32, i32),
    /// `rb`.
    pub rb: (i32, i32),
    /// `bgm`(노드가 없으면 `Bgm00/Silence`).
    pub bgm: String,
}

impl BgmRegion {
    /// 노드가 없을 때의 BGM.
    pub const SILENCE: &'static str = "Bgm00/Silence";

    /// `bgmRegions` 노드의 모든 자식을 읽는다.
    #[must_use]
    pub fn list_from_node(node: &WzNode) -> Vec<Self> {
        node.children
            .iter()
            .map(|region| Self {
                lt: vector_of(region.find_last("lt")),
                rb: vector_of(region.find_last("rb")),
                bgm: text_of(region.find_last("bgm")).unwrap_or_else(|| Self::SILENCE.to_owned()),
            })
            .collect()
    }

    /// 점이 영역 안인가(경계 포함, 원본 `pos.X >= LT.X && pos.X <= RB.X …`).
    #[must_use]
    pub fn contains(&self, x: i32, y: i32) -> bool {
        x >= self.lt.0 && x <= self.rb.0 && y >= self.lt.1 && y <= self.rb.1
    }
}

/// `yyyyMMddHHmm` 정수 기간(경계 포함).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DateRange {
    /// `dateStart`(없으면 0).
    pub start: i64,
    /// `dateEnd`(없으면 0).
    pub end: i64,
}

/// NPC 조건부 표시 한 묶음(`Npc/<id>.img/condition*`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NpcCondition {
    /// 노드 이름(`condition`, `condition0` …).
    pub name: String,
    /// 숫자 이름 자식(값이 있는 것만) — 퀘스트 상태.
    pub quests: Vec<QuestCondition>,
    /// `dateStart`/`dateEnd` 중 하나라도 있으면 기간.
    pub date: Option<DateRange>,
    /// 그 밖의 자식 이름 — 조건이 맞을 때 쓰는 액션 애니메이션.
    pub actions: Vec<String>,
}

/// NPC 이미지에서 읽는 맵 표시 정보(맵 이미지 밖).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct NpcDisplayInfo {
    /// `info/hide` — 맵에 배치하지 않는다(원본은 link를 따르지 않은 자기 ID로 본다).
    pub hide: bool,
    /// `info/hideName`.
    pub hide_name: bool,
    /// `info/link` — 조건은 이 NPC 이미지에서 읽어야 한다(한 번만 따라간다).
    pub link: Option<i32>,
    /// `condition*` 목록(파일 순서 — 처음 맞는 것이 이긴다).
    pub conditions: Vec<NpcCondition>,
}

impl NpcDisplayInfo {
    /// `Npc/<id>.img` 루트 노드를 읽는다. `link`는 따라가지 않는다 — 앱이 `link`가 있으면 그
    /// 이미지로 [`npc_conditions`]를 다시 읽어 `conditions`를 바꾸고, `hide`는 이 값을 쓴다.
    #[must_use]
    pub fn from_npc_image(npc_image: &WzNode) -> Self {
        let info = npc_image.find_last("info");
        Self {
            hide: flag_of(info.and_then(|info| info.find_last("hide"))),
            hide_name: flag_of(info.and_then(|info| info.find_last("hideName"))),
            link: int_ex(info.and_then(|info| info.find_last("link"))),
            conditions: npc_conditions(npc_image),
        }
    }
}

/// `condition*` 자식만 읽는다(원본 `LifeItem.LoadFromNode`·`MapData.CreateSMAnimator`).
#[must_use]
pub fn npc_conditions(npc_image: &WzNode) -> Vec<NpcCondition> {
    npc_image
        .children
        .iter()
        .filter(|node| node.name.starts_with("condition"))
        .map(|node| {
            let mut quests = Vec::new();
            let mut actions = Vec::new();
            for child in &node.children {
                if let Some(id) = parse_net_int(&child.name) {
                    if !matches!(child.value, WzValue::None)
                        && let Some(state) = convert_to_int32(child)
                    {
                        quests.push(QuestCondition { id, state });
                    }
                } else if child.name != "dateStart" && child.name != "dateEnd" {
                    actions.push(child.name.clone());
                }
            }
            let start = node.find_last("dateStart");
            let end = node.find_last("dateEnd");
            let date = (start.is_some() || end.is_some()).then(|| DateRange {
                start: i64_of(start),
                end: i64_of(end),
            });
            NpcCondition {
                name: node.name.clone(),
                quests,
                date,
                actions,
            }
        })
        .collect()
}

/// 원본 `GetValueEx<int>` — 정수·숫자 문자열·실수(짝수 반올림).
fn int_ex(node: Option<&WzNode>) -> Option<i32> {
    node.and_then(read_int_ex)
}

fn rect_of(node: &WzNode) -> MapRect {
    let coord = |name: &str| int_ex(node.find_last(name)).unwrap_or(0);
    MapRect::new(coord("x1"), coord("y1"), coord("x2"), coord("y2"))
}

fn vector_of(node: Option<&WzNode>) -> (i32, i32) {
    node.and_then(read_vector).unwrap_or((0, 0))
}

fn f64_of(node: Option<&WzNode>) -> f64 {
    node.and_then(read_f64_ex)
        .filter(|value| value.is_finite())
        .unwrap_or(0.0)
}

/// 원본 `GetValueEx<long>(0)` — 정수 타입 또는 숫자 문자열.
fn i64_of(node: Option<&WzNode>) -> i64 {
    node.and_then(|node| read_i64(node).or_else(|| text_of(Some(node))?.trim().parse().ok()))
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use wcr_wz::{WzNode, WzValue};

    use super::{
        BgmRegion, DateRange, IlluminantCluster, MapEvent, MapEventKind, NpcDisplayInfo,
        QuestCondition, SkyWhale, Tooltip,
    };
    use crate::map::MapRect;

    fn rect(name: &str, x1: i32, y1: i32, x2: i32, y2: i32) -> WzNode {
        let mut node = WzNode::directory(name);
        node.push(WzNode::int("x1", x1));
        node.push(WzNode::int("y1", y1));
        node.push(WzNode::int("x2", x2));
        node.push(WzNode::int("y2", y2));
        node
    }

    #[test]
    fn tooltips_stop_at_first_missing_index() {
        let mut node = WzNode::directory("ToolTip");
        node.push(rect("0", -10, -20, 30, 40));
        node.push(rect("0char", 0, 0, 5, 5));
        node.push(rect("1", 0, 0, 2, 2));
        node.push(rect("3", 0, 0, 1, 1));
        node.push(rect("2char", 0, 0, 1, 1));
        // 같은 이름이 둘이면 뒤의 것(원본 인덱서).
        node.push(rect("1", 5, 5, 1, 9));
        let tooltips = Tooltip::list_from_node(&node);
        assert_eq!(tooltips.len(), 2);
        assert_eq!(tooltips[0].rect, MapRect::new(-10, -20, 30, 40));
        assert_eq!(tooltips[0].char_rect, Some(MapRect::new(0, 0, 5, 5)));
        assert_eq!(tooltips[1].char_rect, None);
        assert_eq!(tooltips[1].rect.width(), 0, "x2 < x1 이면 폭 0");
    }

    #[test]
    fn map_event_kind_follows_enum_try_parse() {
        for text in [
            "SetAnimationOnceAndReturn",
            " SetAnimationOnceAndReturn ",
            "1",
            "+1",
        ] {
            assert_eq!(
                MapEventKind::parse(Some(text)),
                MapEventKind::SetAnimationOnceAndReturn,
                "{text}"
            );
        }
        for text in ["setAnimationOnceAndReturn", "0", "2", "", "abc", "-1"] {
            assert_eq!(
                MapEventKind::parse(Some(text)),
                MapEventKind::Unknown,
                "{text}"
            );
        }
        assert_eq!(MapEventKind::parse(None), MapEventKind::Unknown);
    }

    #[test]
    fn map_events_keep_tags_unsplit_and_distinguish_empty() {
        let mut node = WzNode::directory("effect");
        let mut first = WzNode::directory("ev0");
        first.push(WzNode::int("type", 1));
        first.push(WzNode::string("defaultAnimation", "idle"));
        first.push(WzNode::string("changedAnimation", "hit"));
        first.push(WzNode::string("tags", "a,b"));
        node.push(first);
        let mut second = WzNode::directory("ev1");
        second.push(WzNode::string("tags", ""));
        node.push(second);
        node.push(WzNode::directory("ev2"));
        let events = MapEvent::list_from_node(&node);
        assert_eq!(events[0].kind, MapEventKind::SetAnimationOnceAndReturn);
        assert_eq!(events[0].raw_type.as_deref(), Some("1"));
        assert_eq!(events[0].tags.as_deref(), Some("a,b"));
        assert_eq!(events[1].tags.as_deref(), Some(""));
        assert_eq!(events[2].tags, None);
        assert_eq!(events[2].kind, MapEventKind::Unknown);
    }

    #[test]
    fn special_objects_read_vectors_and_floats() {
        let mut node = WzNode::directory("w0");
        node.push(WzNode::new("start", WzValue::Vector { x: -5, y: 7 }));
        node.push(WzNode::int("end", 3));
        node.push(WzNode::new("speed", WzValue::Double(1.5)));
        node.push(WzNode::string("vrate", "0.25"));
        node.push(WzNode::new("width", WzValue::Double(120.4)));
        let whale = SkyWhale::from_node(&node);
        assert_eq!(whale.start, (-5, 7));
        assert_eq!(whale.end, (0, 0), "벡터가 아니면 (0,0)");
        assert!((whale.speed - 1.5).abs() < f64::EPSILON);
        assert!((whale.vrate - 0.25).abs() < f64::EPSILON);
        assert_eq!(whale.width, 120);

        let mut cluster = WzNode::directory("c0");
        cluster.push(WzNode::int("size", 4));
        cluster.push(WzNode::int("particle", 2));
        let cluster = IlluminantCluster::from_node(&cluster);
        assert_eq!((cluster.size, cluster.particle), (4, 2));
    }

    #[test]
    fn bgm_regions_default_to_silence_only_when_missing() {
        let mut node = WzNode::directory("bgmRegions");
        let mut a = WzNode::directory("0");
        a.push(WzNode::new("lt", WzValue::Vector { x: -100, y: -50 }));
        a.push(WzNode::new("rb", WzValue::Vector { x: 100, y: 50 }));
        a.push(WzNode::string("bgm", "Bgm99/Tower"));
        node.push(a);
        node.push(WzNode::directory("1"));
        let mut c = WzNode::directory("2");
        c.push(WzNode::string("bgm", ""));
        node.push(c);
        let regions = BgmRegion::list_from_node(&node);
        assert_eq!(regions[0].bgm, "Bgm99/Tower");
        assert!(regions[0].contains(100, -50));
        assert!(!regions[0].contains(101, 0));
        assert_eq!(regions[1].bgm, BgmRegion::SILENCE);
        assert_eq!(regions[1].lt, (0, 0));
        assert_eq!(regions[2].bgm, "");
    }

    #[test]
    fn npc_conditions_keep_order_and_long_dates() {
        let mut image = WzNode::directory("9010000.img");
        let mut info = WzNode::directory("info");
        info.push(WzNode::int("hide", 1));
        info.push(WzNode::int("link", 9010001));
        image.push(info);
        let mut c1 = WzNode::directory("condition1");
        c1.push(WzNode::int("1000", 2));
        c1.push(WzNode::directory("1001"));
        c1.push(WzNode::string("1002", "1"));
        c1.push(WzNode::directory("say"));
        c1.push(WzNode::new("dateEnd", WzValue::Long(202_412_312_359)));
        image.push(c1);
        image.push(WzNode::directory("cond"));
        let mut c0 = WzNode::directory("condition");
        c0.push(WzNode::string("dateStart", "202401010000"));
        image.push(c0);
        let info = NpcDisplayInfo::from_npc_image(&image);
        assert!(info.hide);
        assert!(!info.hide_name);
        assert_eq!(info.link, Some(9_010_001));
        assert_eq!(info.conditions.len(), 2);
        let first = &info.conditions[0];
        assert_eq!(first.name, "condition1");
        assert_eq!(
            first.quests,
            vec![
                QuestCondition { id: 1000, state: 2 },
                QuestCondition { id: 1002, state: 1 },
            ]
        );
        assert_eq!(first.actions, vec!["say"]);
        assert_eq!(
            first.date,
            Some(DateRange {
                start: 0,
                end: 202_412_312_359,
            })
        );
        assert_eq!(
            info.conditions[1].date,
            Some(DateRange {
                start: 202_401_010_000,
                end: 0,
            })
        );
    }
}
