//! 전용 장비·에일리언 스톤·아스트라 보조무기 (CHR-06) — 원본
//! `ExclusiveEquip.cs`·`AlienStone.cs`·`AlienStoneGrade.cs`·`AstraSubWeaponInfo.cs`.
//!
//! * `ExclusiveEquip`: `Etc/ExclusiveEquip.img/<ID>`의 `info`·`item/*`·`msg`. 착용 제한 문구.
//! * `AlienStone`/`AlienStoneGrade`: 장비 잠재 슬롯(원본은 등급만 든다 — 채우는 쪽은
//!   캐릭터 시뮬레이션 `CharaEquip`).
//! * `AstraSubWeaponInfo`: `Etc/SubWeaponTransferData.img/Job/*`에서 만드는 (ID, 순서, 직업).
//!   최대 별 수([`crate::chara::Gear::max_star_with`])가 이 표를 본다.

use wcr_wz::WzNode;

use crate::chara::value::{read_int_ex as read_int, read_string, value_text};

/// 에일리언 스톤 등급(원본 `AlienStoneGrade`, 값 그대로).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub enum AlienStoneGrade {
    /// D급.
    #[default]
    Normal = 0,
    /// C급.
    Rare = 1,
    /// B급.
    Epic = 2,
    /// A급.
    Unique = 3,
    /// S급.
    Legendary = 4,
}

impl AlienStoneGrade {
    /// 값으로 찾는다(범위 밖이면 `None` — C# 캐스팅과 달리 정의되지 않은 값을 만들지 않는다).
    #[must_use]
    pub const fn from_value(value: i32) -> Option<Self> {
        match value {
            0 => Some(Self::Normal),
            1 => Some(Self::Rare),
            2 => Some(Self::Epic),
            3 => Some(Self::Unique),
            4 => Some(Self::Legendary),
            _ => None,
        }
    }
}

/// 에일리언 스톤 슬롯(원본 `AlienStone`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct AlienStone {
    /// 등급.
    pub grade: AlienStoneGrade,
}

/// 전용 장비 한 벌(원본 `ExclusiveEquip`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ExclusiveEquip {
    /// 분류 문구(`info`).
    pub info: Option<String>,
    /// 대상 아이템 ID.
    pub items: Vec<i32>,
    /// 표시 문구(`msg`).
    pub msg: Option<String>,
}

impl ExclusiveEquip {
    /// 노드에서 전용 장비를 만든다(원본 `ExclusiveEquip.CreateFromNode`).
    #[must_use]
    pub fn from_node(node: &WzNode) -> Option<Self> {
        let mut equip = Self::default();
        for sub in &node.children {
            match sub.name.as_str() {
                "info" => equip.info = value_text(sub),
                "item" => {
                    for item in &sub.children {
                        if let Some(id) = read_int(item)
                            .or_else(|| value_text(item).and_then(|text| text.trim().parse().ok()))
                        {
                            equip.items.push(id);
                        }
                    }
                }
                "msg" => equip.msg = read_string(sub),
                _ => {}
            }
        }
        Some(equip)
    }
}

/// 아스트라 보조무기 한 줄(원본 `AstraSubWeaponInfo`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct AstraSubWeaponInfo {
    /// 아이템 ID.
    pub id: i32,
    /// 순서(0·1·2 — 최대 별 15·20·30).
    pub index: i32,
    /// 직업 코드.
    pub job: i32,
}

impl AstraSubWeaponInfo {
    /// 노드에서 만든다.
    ///
    /// 원본 `CharaSimLoader`는 `SubWeaponTransferData.img/Job/<직업>.target/<n>`에서
    /// `id`·`index`·`job`을 읽는다(여기서는 인자로 받은 직업 코드를 기본값으로 쓴다).
    #[must_use]
    pub fn from_node(node: &WzNode, job: i32) -> Self {
        let id = node.find("id").and_then(read_int).unwrap_or(0);
        let index = node.find("index").and_then(read_int).unwrap_or(-1);
        let job = node.find("job").and_then(read_int).unwrap_or(job);
        Self { id, index, job }
    }
}

#[cfg(test)]
mod tests {
    use wcr_wz::WzNode;

    use super::{AlienStoneGrade, AstraSubWeaponInfo, ExclusiveEquip};

    #[test]
    fn exclusive_equip_parses_items() {
        let mut node = WzNode::directory("0");
        node.push(WzNode::string("info", "한 벌"));
        let mut items = WzNode::directory("item");
        items.push(WzNode::int("0", 1_000_000));
        items.push(WzNode::string("1", "1000001"));
        items.push(WzNode::string("2", "아이템"));
        node.push(items);
        node.push(WzNode::string("msg", "함께 착용"));
        let equip = ExclusiveEquip::from_node(&node).expect("exclusive");
        assert_eq!(equip.info.as_deref(), Some("한 벌"));
        assert_eq!(equip.items, vec![1_000_000, 1_000_001]);
        assert_eq!(equip.msg.as_deref(), Some("함께 착용"));
    }

    #[test]
    fn alien_stone_grades_are_bounded() {
        assert_eq!(
            AlienStoneGrade::from_value(0),
            Some(AlienStoneGrade::Normal)
        );
        assert_eq!(
            AlienStoneGrade::from_value(4),
            Some(AlienStoneGrade::Legendary)
        );
        assert_eq!(AlienStoneGrade::from_value(5), None);
        assert_eq!(AlienStoneGrade::from_value(-1), None);
    }

    #[test]
    fn astra_info_defaults_job_from_argument() {
        let mut node = WzNode::directory("0");
        node.push(WzNode::int("id", 1_722_000));
        node.push(WzNode::int("index", 2));
        let info = AstraSubWeaponInfo::from_node(&node, 112);
        assert_eq!(info.id, 1_722_000);
        assert_eq!(info.index, 2);
        assert_eq!(info.job, 112);
    }
}
