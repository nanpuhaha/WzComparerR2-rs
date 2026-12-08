//! 패밀리어 모델 (CHR-06) — 원본 `WzComparerR2.Common/CharaSim/Familiar.cs`.
//!
//! `Character/Familiar/<ID>.img`의 `info`(FAttribute·FCategory·MobID·monsterCardID·range·skill)와
//! 그림(`stand/0`, `info/portrait`)을 읽는다.
//!
//! # 원본과 같은 점
//!
//! * `.img` 이름이 `^(\d+)\.img$`일 때만 패밀리어다.
//! * 기본값은 속성 `"N"`, 분류 `1`.
//! * `info/portrait`가 있으면 `stand/0` 그림을 덮어쓴다.
//!
//! # 원본과 다른 점(의도)
//!
//! * 픽셀은 디코드하지 않는다 — 그림이 있는지와 크기만 기록한다.

use wcr_wz::{WzNode, WzValue};

use crate::chara::link::child_int;
use crate::chara::value::{read_int_ex as read_int, read_string};

/// 패밀리어 하나(원본 `Familiar`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Familiar {
    /// 패밀리어 ID.
    pub id: i32,
    /// 몹 ID.
    pub mob_id: i32,
    /// 몬스터 카드 ID.
    pub monster_card_id: i32,
    /// 분류(기본 1).
    pub category: i32,
    /// 스킬 ID.
    pub skill_id: i32,
    /// 스킬 발동 간격(`skill/effectAfter`).
    pub skill_effect_after: i32,
    /// 사거리.
    pub range: i32,
    /// 속성(`FAttribute`, 기본 `"N"`).
    pub attribute: String,
    /// 그림 크기(`stand/0` 또는 `info/portrait`).
    pub cover_size: Option<(i32, i32)>,
    /// `info/portrait` 그림을 썼는가.
    pub portrait: bool,
}

impl Default for Familiar {
    fn default() -> Self {
        Self {
            id: -1,
            mob_id: 0,
            monster_card_id: 0,
            category: 1,
            skill_id: 0,
            skill_effect_after: 0,
            range: 0,
            attribute: "N".to_owned(),
            cover_size: None,
            portrait: false,
        }
    }
}

impl Familiar {
    /// `.img` 이름에서 패밀리어 ID를 꺼낸다(원본 `^(\d+)\.img$`).
    #[must_use]
    pub fn id_from_name(name: &str) -> Option<i32> {
        let stem = name.strip_suffix(".img")?;
        if stem.is_empty() || !stem.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        stem.parse().ok()
    }

    /// 노드에서 패밀리어를 만든다(원본 `Familiar.CreateFromNode`).
    #[must_use]
    pub fn from_node(node: &WzNode) -> Option<Self> {
        let id = Self::id_from_name(&node.name)?;
        let mut familiar = Self {
            id,
            ..Self::default()
        };
        familiar.cover_size = canvas_size(node.find("stand").and_then(|stand| stand.find("0")));
        familiar.portrait = false;

        if let Some(info) = node.find("info") {
            for prop in &info.children {
                match prop.name.as_str() {
                    "FAttribute" => {
                        if let Some(text) = read_string(prop) {
                            familiar.attribute = text;
                        }
                    }
                    "FCategory" => familiar.category = read_int(prop).unwrap_or(1),
                    "MobID" => familiar.mob_id = read_int(prop).unwrap_or(0),
                    "monsterCardID" => {
                        familiar.monster_card_id = read_int(prop).unwrap_or(0);
                    }
                    "range" => familiar.range = read_int(prop).unwrap_or(0),
                    "skill" => {
                        familiar.skill_id = child_int(Some(prop), "id", 0);
                        familiar.skill_effect_after = child_int(Some(prop), "effectAfter", 0);
                    }
                    "portrait" => {
                        // 원본은 `portrait` 노드로 그림을 무조건 덮어쓴다. 다만 그 노드가
                        // 캐버스가 아니면(UOL·Null·Dir) 크기를 잃어 `stand/0`의 크기를
                        // 지우므로, 크기를 얻었을 때만 바꿔 둔다.
                        if let Some(size) = canvas_size(Some(prop)) {
                            familiar.cover_size = Some(size);
                        }
                        familiar.portrait = true;
                    }
                    _ => {}
                }
            }
        }
        Some(familiar)
    }
}

fn canvas_size(node: Option<&WzNode>) -> Option<(i32, i32)> {
    match &node?.value {
        WzValue::Canvas(canvas) => Some((canvas.width, canvas.height)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use wcr_wz::{WzCanvas, WzNode, WzValue};

    use super::Familiar;

    fn canvas(width: i32, height: i32) -> WzNode {
        WzNode::new(
            "0",
            WzValue::Canvas(WzCanvas {
                width,
                height,
                format: 1,
                scale: 0,
                pages: 0,
                unknown1: 0,
                data_offset: 0,
                data_length: 0,
            }),
        )
    }

    #[test]
    fn parses_defaults_and_info() {
        let node = WzNode::directory("1000.img");
        let familiar = Familiar::from_node(&node).expect("familiar");
        assert_eq!(familiar.id, 1000);
        assert_eq!(familiar.attribute, "N");
        assert_eq!(familiar.category, 1);
        assert!(!familiar.portrait);
    }

    #[test]
    fn reads_info_skill_and_cover() {
        let mut node = WzNode::directory("1000.img");
        let mut stand = WzNode::directory("stand");
        stand.push(canvas(48, 48));
        node.push(stand);
        let mut info = WzNode::directory("info");
        info.push(WzNode::string("FAttribute", "B"));
        info.push(WzNode::int("FCategory", 2));
        info.push(WzNode::int("MobID", 100_100));
        info.push(WzNode::int("monsterCardID", 2_380_000));
        info.push(WzNode::int("range", 300));
        let mut skill = WzNode::directory("skill");
        skill.push(WzNode::int("id", 800_000));
        skill.push(WzNode::int("effectAfter", 12));
        info.push(skill);
        node.push(info);

        let familiar = Familiar::from_node(&node).expect("familiar");
        assert_eq!(familiar.attribute, "B");
        assert_eq!(familiar.category, 2);
        assert_eq!(familiar.mob_id, 100_100);
        assert_eq!(familiar.monster_card_id, 2_380_000);
        assert_eq!(familiar.range, 300);
        assert_eq!(familiar.skill_id, 800_000);
        assert_eq!(familiar.skill_effect_after, 12);
        assert_eq!(familiar.cover_size, Some((48, 48)));
        assert!(!familiar.portrait);
    }

    /// 회귀(교차 리뷰 M11): 캐버스가 아닌 `info/portrait`(UOL·Null)가 `stand/0`의 크기를 지우지 않는다.
    #[test]
    fn non_canvas_portrait_keeps_the_stand_size() {
        let mut node = WzNode::directory("1000.img");
        let mut stand = WzNode::directory("stand");
        stand.push(canvas(48, 48));
        node.push(stand);
        let mut info = WzNode::directory("info");
        let mut portrait = WzNode::directory("portrait");
        portrait.value = WzValue::String("../../stand/0".to_owned());
        info.push(portrait);
        node.push(info);

        let familiar = Familiar::from_node(&node).expect("familiar");
        assert!(familiar.portrait);
        assert_eq!(familiar.cover_size, Some((48, 48)));
    }

    #[test]
    fn portrait_overrides_cover() {
        let mut node = WzNode::directory("1000.img");
        let mut stand = WzNode::directory("stand");
        stand.push(canvas(48, 48));
        node.push(stand);
        let mut info = WzNode::directory("info");
        // 원본은 `info/portrait` **노드 자체**를 BitmapOrigin으로 만든다.
        let mut portrait = canvas(200, 160);
        portrait.name = "portrait".to_owned();
        info.push(portrait);
        node.push(info);
        let familiar = Familiar::from_node(&node).expect("familiar");
        assert!(familiar.portrait);
        assert_eq!(familiar.cover_size, Some((200, 160)));
    }

    #[test]
    fn non_numeric_names_are_not_familiars() {
        assert!(Familiar::from_node(&WzNode::directory("info")).is_none());
        assert_eq!(Familiar::id_from_name("1000.img"), Some(1000));
    }
}
