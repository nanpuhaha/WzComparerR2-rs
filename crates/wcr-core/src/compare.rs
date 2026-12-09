//! WZ 트리 비교 (CMP-01~02).
//:
//! 원본 `Comparer/WzFileComparer.cs`는 `CompareDifference` 스트림을 만들어
//! HTML 리포트·툴팁 비교·CLI가 **같은 스트림을 소비**하게 한다. 여기서도 같은 형태로
//! `(path, kind, old, new)` 레코드 목록을 돌려준다([`diff`]).
//!
//! * 엔진·정렬·PNG 비교 3단계·중복 이름·스킵·`_inlink`/`_outlink` 해석은 [`tree`].
//! * HTML 리포트(CMP-03)는 [`report`].
//! * CharaSim 모델끼리의 차이(EasyComparer)는 [`chara`].
//!
//! 이미지 **안쪽**은 여기서 열지 않는다(원본도 `Wz_Image`를 열지 않고 크기·체크섬으로 비교하고,
//! 리포트가 변경된 이미지만 열어 안을 다시 비교한다). 앱은 [`tree::CompareSource`]를 문서로 구현해
//! 같은 엔진을 이미지 내부에도 쓴다.

pub mod chara;
pub mod report;
pub mod tree;

use std::collections::HashMap;

pub use chara::{
    ChangeKind, CharaDiff, CharaKind, DiffCounts, Field, FieldChange, diff_fields, diff_gear,
    diff_item, diff_mob, diff_npc, diff_skill, diff_skill_levels,
};
pub use report::{
    AssetPolicy, ColorTable, ReportFile, ReportHeader, ReportOptions, ReportOutcome, build_report,
};
pub use tree::{
    CanvasLink, CanvasValue, CompareOptions, CompareSource, DiffResult, LinkKind, NodeValue,
    PngComparison, Side, TreePair,
};

use wcr_wz::{WzNode, WzValue};

/// 차이의 종류.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DifferenceKind {
    /// 새 버전에만 있다.
    Added,
    /// 새 버전에서 사라졌다.
    Removed,
    /// 값이 바뀌었다.
    Changed,
}

impl DifferenceKind {
    /// 표시용 이름.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Added => "added",
            Self::Removed => "removed",
            Self::Changed => "changed",
        }
    }

    /// HTML 리포트의 표 행 번호(0=변경, 1=추가, 2=제거).
    #[must_use]
    pub const fn row(self) -> usize {
        match self {
            Self::Changed => 0,
            Self::Added => 1,
            Self::Removed => 2,
        }
    }

    /// 한국어 표시 이름.
    #[must_use]
    pub const fn label_ko(self) -> &'static str {
        match self {
            Self::Changed => "변경",
            Self::Added => "추가",
            Self::Removed => "제거",
        }
    }
}

/// 차이 레코드 하나.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Difference {
    /// 비교 루트 기준 `/` 구분 경로.
    pub path: String,
    /// 차이 종류.
    pub kind: DifferenceKind,
    /// 이전 값 요약(추가된 항목이면 `None`).
    pub old: Option<String>,
    /// 새 값 요약(삭제된 항목이면 `None`).
    pub new: Option<String>,
    /// 값이 WZ 이미지인가(HTML 리포트가 이미지 안을 따로 비교한다).
    pub image: bool,
    /// 경로 세그먼트별 **중복 이름 발생 순번**(0부터, 같은 부모 아래 같은 이름 중 몇 번째인가).
    ///
    /// `path`는 사람이 읽는 이름이고, 중복 이름이 있는 트리에서 값을 정확히 집으려면 이 순번이
    /// 필요하다(`dup=1`, `dup=2` 중 어느 것인가). `indices.len()`은 `path`의 세그먼트 수와 같다.
    pub indices: Vec<usize>,
}

/// 두 트리를 비교해 차이 목록을 만든다(원본 기본 옵션).
///
/// 순서는 원본 `WzFileComparer`와 같은 자연 정렬 병합 순서다. 같은 이름의 노드는
/// 나타난 순서대로 짝지어 남는 쪽을 추가/제거로 낸다.
#[must_use]
pub fn diff(old: &WzNode, new: &WzNode) -> Vec<Difference> {
    tree::diff(&TreePair::new(new, old), &CompareOptions::new()).differences
}

/// 값을 짧은 문자열로 요약한다(리포트·로그용).
#[must_use]
pub fn summary(value: &WzValue) -> String {
    NodeValue::from_wz(value).summary()
}

/// 부모 경로 아래 자식 이름별 개수(중복 이름 짝짓기 도우미).
#[must_use]
pub fn name_counts(children: &[WzNode]) -> HashMap<&str, usize> {
    let mut counts = HashMap::with_capacity(children.len());
    for child in children {
        *counts.entry(child.name.as_str()).or_insert(0) += 1;
    }
    counts
}

#[cfg(test)]
mod tests {
    use wcr_wz::WzNode;

    use super::{DifferenceKind, diff};

    #[test]
    fn detects_added_removed_changed() {
        let mut old = WzNode::directory("Item.img");
        old.push(WzNode::int("1", 10));
        old.push(WzNode::string("2", "옛 이름"));

        let mut new = WzNode::directory("Item.img");
        new.push(WzNode::int("1", 11));
        new.push(WzNode::string("3", "새 아이템"));

        let differences = diff(&old, &new);

        assert_eq!(differences.len(), 3);
        assert_eq!(differences[0].path, "1");
        assert_eq!(differences[0].kind, DifferenceKind::Changed);
        assert_eq!(differences[0].old.as_deref(), Some("10"));
        assert_eq!(differences[0].new.as_deref(), Some("11"));

        assert_eq!(differences[1].path, "2");
        assert_eq!(differences[1].kind, DifferenceKind::Removed);

        assert_eq!(differences[2].path, "3");
        assert_eq!(differences[2].kind, DifferenceKind::Added);
        assert_eq!(differences[2].new.as_deref(), Some("\"새 아이템\""));
    }

    #[test]
    fn recurses_into_children() {
        let mut old = WzNode::directory("Mob.img");
        let mut old_info = WzNode::directory("100100");
        old_info.push(WzNode::int("level", 3));
        old.push(old_info);

        let mut new = WzNode::directory("Mob.img");
        let mut new_info = WzNode::directory("100100");
        new_info.push(WzNode::int("level", 4));
        new.push(new_info);

        let differences = diff(&old, &new);
        assert_eq!(differences.len(), 1);
        assert_eq!(differences[0].path, "100100/level");
        assert_eq!(differences[0].kind, DifferenceKind::Changed);
    }

    #[test]
    fn identical_trees_produce_nothing() {
        let mut a = WzNode::directory("root");
        a.push(WzNode::directory("child"));
        assert!(diff(&a, &a.clone()).is_empty());
    }

    #[test]
    fn kind_labels() {
        assert_eq!(DifferenceKind::Added.label(), "added");
        assert_eq!(DifferenceKind::Changed.label(), "changed");
        assert_eq!(DifferenceKind::Removed.label_ko(), "제거");
        assert_eq!(DifferenceKind::Added.row(), 1);
    }

    #[test]
    fn name_counts_counts_duplicates() {
        let mut root = WzNode::directory("root");
        root.push(WzNode::int("dup", 1));
        root.push(WzNode::int("dup", 2));
        root.push(WzNode::int("one", 3));
        let counts = super::name_counts(&root.children);
        assert_eq!(counts.get("dup"), Some(&2));
        assert_eq!(counts.get("one"), Some(&1));
    }
}
