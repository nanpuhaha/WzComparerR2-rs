//! 도움말·수식 버전 (CHR-06) — 원본 `TooltipHelp.cs`·`FormulaVersion.cs`.
//!
//! `TooltipHelp`는 원본에서 렌더러가 만드는 작은 값 묶음(제목·설명·가변 폭)이다. 노드에서
//! 만들어지지 않으므로 `from_node`가 없다 — [`TooltipHelp::new`]로 만든다.

/// 도움말 한 장(원본 `TooltipHelp`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TooltipHelp {
    /// 제목.
    pub title: String,
    /// 설명.
    pub desc: String,
    /// 폭을 내용에 맞추는가(원본 `FlexibleWidth`).
    pub flexible_width: bool,
}

impl TooltipHelp {
    /// 제목·설명으로 만든다(폭 고정).
    #[must_use]
    pub fn new(title: impl Into<String>, desc: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            desc: desc.into(),
            flexible_width: false,
        }
    }

    /// 가변 폭을 지정해 만든다(원본 두 번째 생성자).
    #[must_use]
    pub fn with_flexible_width(
        title: impl Into<String>,
        desc: impl Into<String>,
        flexible_width: bool,
    ) -> Self {
        Self {
            title: title.into(),
            desc: desc.into(),
            flexible_width,
        }
    }

    /// 제목이나 설명이 비었는가(원본 `Empty`).
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.title.is_empty() || self.desc.is_empty()
    }
}

/// 수식 세대(원본 `FormulaVersion`).
///
/// 직업·버전별로 다른 툴팁 문구를 고르는 데 쓰는 표식이다.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub enum FormulaVersion {
    /// 빅뱅 이전(0).
    #[default]
    Bigbang = 0,
    /// 카오스 이후(1).
    Chaos = 1,
}

impl FormulaVersion {
    /// 값으로 찾는다(정의 밖은 `None`).
    #[must_use]
    pub const fn from_value(value: i32) -> Option<Self> {
        match value {
            0 => Some(Self::Bigbang),
            1 => Some(Self::Chaos),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{FormulaVersion, TooltipHelp};

    #[test]
    fn help_is_empty_when_a_side_is_blank() {
        assert!(TooltipHelp::new("", "설명").is_empty());
        assert!(TooltipHelp::new("제목", "").is_empty());
        assert!(!TooltipHelp::new("제목", "설명").is_empty());
        assert!(!TooltipHelp::with_flexible_width("제목", "설명", true).is_empty());
        assert!(TooltipHelp::with_flexible_width("제목", "설명", true).flexible_width);
    }

    #[test]
    fn formula_version_values() {
        assert_eq!(FormulaVersion::Bigbang as i32, 0);
        assert_eq!(FormulaVersion::Chaos as i32, 1);
        assert_eq!(FormulaVersion::from_value(1), Some(FormulaVersion::Chaos));
        assert_eq!(FormulaVersion::from_value(2), None);
    }
}
