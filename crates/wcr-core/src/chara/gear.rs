//! 장비 모델 (CHR-01) 최소 골격.
//!
//! 원본 `Common/CharaSim/Gear.cs`는 1,551줄에 속성 enum 수백 개를 갖는다. 이 스타터는
//! "노드에서 읽어 모델을 만든다"는 흐름만 보여 주고, 속성 확장은 CHR-01에서 진행한다.

use wcr_wz::{WzNode, WzValue};

use crate::error::{CoreError, Result};

/// 장비 한 벌.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Gear {
    /// 아이템 ID(`info` 밖의 노드 이름 또는 호출자가 준 값).
    pub id: i32,
    /// 표시 이름(`name` 노드가 있을 때).
    pub name: Option<String>,
    /// 착용 레벨(`info/reqLevel`).
    pub required_level: Option<i32>,
    /// 업그레이드 가능 횟수(`info/tuc`).
    pub upgrade_count: Option<i32>,
}

impl Gear {
    /// `info` 디렉터리를 가진 노드에서 장비를 만든다.
    ///
    /// # Errors
    ///
    /// `info` 노드가 없으면 [`CoreError::Invalid`]를 돌려준다.
    pub fn from_node(id: i32, node: &WzNode) -> Result<Self> {
        let info = node
            .find("info")
            .ok_or_else(|| CoreError::Invalid(format!("{id}: info 노드가 없다")))?;

        Ok(Self {
            id,
            name: read_string(node.find("name")),
            required_level: read_int(info.find("reqLevel")),
            upgrade_count: read_int(info.find("tuc")),
        })
    }
}

fn read_int(node: Option<&WzNode>) -> Option<i32> {
    match node.map(|n| &n.value) {
        Some(WzValue::Int(value)) => Some(*value),
        Some(WzValue::Short(value)) => Some(i32::from(*value)),
        _ => None,
    }
}

fn read_string(node: Option<&WzNode>) -> Option<String> {
    match node.map(|n| &n.value) {
        Some(WzValue::String(value)) => Some(value.clone()),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use wcr_wz::WzNode;

    use super::Gear;
    use crate::error::CoreError;

    fn gear_node() -> WzNode {
        let mut node = WzNode::directory("01002000");
        node.push(WzNode::string("name", "빨간 모자"));
        let mut info = WzNode::directory("info");
        info.push(WzNode::int("reqLevel", 10));
        info.push(WzNode::int("tuc", 7));
        node.push(info);
        node
    }

    #[test]
    fn reads_basic_fields() {
        let gear = Gear::from_node(1002000, &gear_node()).unwrap();
        assert_eq!(gear.id, 1002000);
        assert_eq!(gear.name.as_deref(), Some("빨간 모자"));
        assert_eq!(gear.required_level, Some(10));
        assert_eq!(gear.upgrade_count, Some(7));
    }

    #[test]
    fn missing_info_is_an_error() {
        let node = WzNode::directory("01002000");
        let err = Gear::from_node(1002000, &node).unwrap_err();
        assert!(matches!(err, CoreError::Invalid(_)));
    }

    #[test]
    fn absent_optional_fields_stay_none() {
        let mut node = WzNode::directory("01002000");
        node.push(WzNode::directory("info"));
        let gear = Gear::from_node(1, &node).unwrap();
        assert_eq!(gear.name, None);
        assert_eq!(gear.required_level, None);
    }
}
