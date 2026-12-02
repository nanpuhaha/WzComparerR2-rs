//! `StringLinker` — `string.wz` 계열 사전 결합 (CHR-07).
//!
//! 원본 `Common/StringLinker.cs`는 14개 사전(`Mob`, `Npc`, `Skill`, `Map`, `Item`, ...)을 들고
//! ID → 이름/설명을 돌려준다. 여기서는 그 구조와 병합 규칙(`_update` 노드)을 옮기기 쉽게
//! **테이블 이름을 키로 하는 2단 사전**으로 모델링한다.
//!
//! # 이식 지점
//!
//! * 14개 사전의 정확한 이름·ID 범위·`_update` 병합 규칙은 CHR-07에서 원본과 1:1로 맞춘다.
//! * 지금은 임의의 테이블 이름을 받을 수 있게 열어 두었다(고정 enum은 CHR-07에서).

use std::collections::BTreeMap;

use wcr_wz::{WzNode, WzValue};

/// 문자열 사전 묶음.
#[derive(Debug, Clone, Default)]
pub struct StringLinker {
    tables: BTreeMap<String, BTreeMap<i32, String>>,
}

impl StringLinker {
    /// 빈 링커.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// 항목 하나를 넣는다. 같은 키가 있으면 덮어쓴다(원본의 `_update` 병합과 같은 동작).
    pub fn insert(&mut self, table: &str, id: i32, value: impl Into<String>) {
        self.tables
            .entry(table.to_owned())
            .or_default()
            .insert(id, value.into());
    }

    /// 항목 하나를 조회한다.
    #[must_use]
    pub fn get(&self, table: &str, id: i32) -> Option<&str> {
        self.tables
            .get(table)
            .and_then(|entries| entries.get(&id))
            .map(String::as_str)
    }

    /// 테이블 전체 항목 수 합계.
    #[must_use]
    pub fn len(&self) -> usize {
        self.tables.values().map(BTreeMap::len).sum()
    }

    /// 항목이 하나도 없는가.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// 테이블 이름 목록(정렬됨).
    pub fn tables(&self) -> impl Iterator<Item = &str> {
        self.tables.keys().map(String::as_str)
    }

    /// `String.wz`의 하위 노드(`Mob.img/100100 -> "달팽이"`)를 한 테이블로 병합한다.
    ///
    /// 이름이 정수로 파싱되지 않거나 값이 문자열이 아닌 자식은 조용히 건너뛴다
    /// (원본도 알 수 없는 타입은 무시한다).
    pub fn merge_node(&mut self, table: &str, node: &WzNode) {
        for child in &node.children {
            let Ok(id) = child.name.parse::<i32>() else {
                continue;
            };
            if let WzValue::String(text) = &child.value {
                self.insert(table, id, text.clone());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use wcr_wz::WzNode;

    use super::StringLinker;

    #[test]
    fn insert_and_get() {
        let mut linker = StringLinker::new();
        assert!(linker.is_empty());

        linker.insert("Mob", 100100, "달팽이");
        linker.insert("Mob", 100100, "달팽이(수정)");
        linker.insert("Npc", 9010000, "빅스");

        assert_eq!(linker.get("Mob", 100100), Some("달팽이(수정)"));
        assert_eq!(linker.get("Npc", 9010000), Some("빅스"));
        assert_eq!(linker.get("Mob", 1), None);
        assert_eq!(linker.get("Unknown", 1), None);
        assert_eq!(linker.len(), 2);
        assert_eq!(linker.tables().count(), 2);
    }

    #[test]
    fn merge_node_skips_non_int_names() {
        let mut mob = WzNode::directory("Mob.img");
        mob.push(WzNode::string("100100", "달팽이"));
        mob.push(WzNode::directory("meta")); // 정수 아님 → 건너뜀
        mob.push(WzNode::int("100101", 7)); // 문자열 아님 → 건너뜀

        let mut linker = StringLinker::new();
        linker.merge_node("Mob", &mob);

        assert_eq!(linker.len(), 1);
        assert_eq!(linker.get("Mob", 100100), Some("달팽이"));
    }
}
