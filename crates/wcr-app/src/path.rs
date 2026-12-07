//! 경로 기반 노드 식별.
//!
//! WZ에는 **같은 이름의 자식이 실제로 여럿** 있다(원본 `WzNodeCollection`도 이름 사전과 목록을
//! 따로 둔다). 이름만으로 선택·펼침 상태를 관리하면 두 번째 `dup`을 눌렀을 때 첫 번째가 선택되고,
//! egui의 `Id`도 충돌한다. 그래서 경로의 각 조각은 이름과 함께 **부모 안에서의 색인**을 담는다.
//!
//! * [`NodePath::key`] — 상태 저장·`Id`·캐시 키에 쓰는 문자열(`이름#색인/…`). 중복 이름도 구분한다.
//! * [`NodePath::display`] — 사람이 읽는 경로(`이름/이름`). 원본과 같은 규약이다.
//! * [`NodePath::name_path`] — `WzPackage::resolve_uol`처럼 **이름 경로만** 받는 API에 넘기는 값.
//!   중복 이름이 있으면 마지막 것을 고르는 원본 규약(`find_last`)을 따른다.

use std::fmt;

/// 부모의 자식 목록 안에서의 위치(이름 + 색인).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct PathStep {
    /// 부모의 `children` 안에서의 색인(0부터).
    pub index: usize,
    /// 노드 이름.
    pub name: String,
}

impl PathStep {
    /// 조각을 만든다.
    #[must_use]
    pub fn new(index: usize, name: impl Into<String>) -> Self {
        Self {
            index,
            name: name.into(),
        }
    }
}

/// 루트(문서의 최상위 노드)부터 대상 노드까지의 경로.
///
/// 빈 경로가 곧 문서 루트다. 루트의 이름은 경로에 넣지 않는다(원본의 이미지 경로 규약과 같다).
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct NodePath {
    steps: Vec<PathStep>,
}

impl NodePath {
    /// 문서 루트.
    #[must_use]
    pub fn root() -> Self {
        Self::default()
    }

    /// 조각 목록으로 만든다(테스트·역직렬화용).
    #[must_use]
    pub fn from_steps(steps: Vec<PathStep>) -> Self {
        Self { steps }
    }

    /// 루트인가.
    #[must_use]
    pub fn is_root(&self) -> bool {
        self.steps.is_empty()
    }

    /// 조각 수(루트는 0).
    #[must_use]
    pub fn len(&self) -> usize {
        self.steps.len()
    }

    /// 조각이 없는가.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.steps.is_empty()
    }

    /// 마지막 조각(루트면 `None`).
    #[must_use]
    pub fn last(&self) -> Option<&PathStep> {
        self.steps.last()
    }

    /// 조각을 순서대로 읽는다.
    pub fn steps(&self) -> impl DoubleEndedIterator<Item = &PathStep> + ExactSizeIterator {
        self.steps.iter()
    }

    /// 자식을 덧붙인 새 경로.
    #[must_use]
    pub fn join(&self, index: usize, name: impl Into<String>) -> Self {
        let mut steps = self.steps.clone();
        steps.push(PathStep::new(index, name));
        Self { steps }
    }

    /// 부모 경로(루트면 `None`).
    #[must_use]
    pub fn parent(&self) -> Option<Self> {
        let mut steps = self.steps.clone();
        steps.pop()?;
        Some(Self { steps })
    }

    /// 앞에서 `depth`조각까지의 경로.
    #[must_use]
    pub fn prefix(&self, depth: usize) -> Self {
        Self {
            steps: self.steps.iter().take(depth).cloned().collect(),
        }
    }

    /// 앞에서 `depth`조각을 버린 나머지 경로(이미지 안쪽 경로를 만들 때).
    #[must_use]
    pub fn suffix(&self, depth: usize) -> Self {
        Self {
            steps: self.steps.iter().skip(depth).cloned().collect(),
        }
    }

    /// 상태 키·`Id`용 문자열(`이름#색인/이름#색인`). 루트는 빈 문자열이다.
    ///
    /// 이름에 `%`·`#`·`/`가 들어가도 서로 다른 경로가 같은 키로 겹치지 않도록 `%` 이스케이프한다.
    #[must_use]
    pub fn key(&self) -> String {
        self.steps
            .iter()
            .map(|step| format!("{}#{}", escape_key_segment(&step.name), step.index))
            .collect::<Vec<_>>()
            .join("/")
    }

    /// 사람이 읽는 경로(`이름/이름`).
    #[must_use]
    pub fn display(&self) -> String {
        self.steps
            .iter()
            .map(|step| step.name.as_str())
            .collect::<Vec<_>>()
            .join("/")
    }

    /// `WzPackage`/`MsFile` API에 넘길 이름 경로(루트 이름 제외, `/` 구분).
    #[must_use]
    pub fn name_path(&self) -> String {
        self.display()
    }
}

fn escape_key_segment(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    for ch in name.chars() {
        match ch {
            '%' => out.push_str("%25"),
            '#' => out.push_str("%23"),
            '/' => out.push_str("%2F"),
            other => out.push(other),
        }
    }
    out
}

impl fmt::Display for NodePath {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.display())
    }
}

#[cfg(test)]
mod tests {
    use super::NodePath;

    #[test]
    fn keys_distinguish_duplicate_names() {
        let first = NodePath::root().join(0, "dup");
        let second = NodePath::root().join(1, "dup");

        assert_eq!(first.display(), second.display());
        assert_ne!(first.key(), second.key());
        assert_eq!(second.key(), "dup#1");
    }

    #[test]
    fn keys_escape_hash_and_slash_without_collision() {
        let slashed = NodePath::root().join(0, "a/b");
        let hashed = NodePath::root().join(0, "a#1").join(0, "b");
        let nested = NodePath::root().join(0, "a#0/b");
        let nested_plain = NodePath::root().join(0, "a").join(0, "b");

        assert_ne!(slashed.key(), hashed.key());
        assert_ne!(nested.key(), nested_plain.key());
        assert_ne!(
            NodePath::root().join(0, "a#0/b").key(),
            NodePath::root().join(0, "a").join(0, "b#0").key()
        );
    }

    #[test]
    fn parent_and_prefix_agree() {
        let path = NodePath::root()
            .join(3, "String")
            .join(0, "Mob.img")
            .join(2, "dup");

        assert_eq!(
            path.parent().map(|parent| parent.display()),
            Some("String/Mob.img".to_owned())
        );
        assert_eq!(path.prefix(2).display(), "String/Mob.img");
        assert_eq!(path.suffix(2).display(), "dup");
        assert!(path.suffix(3).is_root());
        assert_eq!(path.prefix(9), path);
        assert!(NodePath::root().parent().is_none());
        assert!(NodePath::root().is_root());
        assert_eq!(path.len(), 3);
        assert_eq!(path.last().map(|step| step.name.as_str()), Some("dup"));
    }

    #[test]
    fn name_path_has_no_root_name_and_slash_separators() {
        let path = NodePath::root().join(0, "Mob.img").join(1, "icon");
        assert_eq!(path.name_path(), "Mob.img/icon");
        assert_eq!(NodePath::root().name_path(), "");
    }
}
