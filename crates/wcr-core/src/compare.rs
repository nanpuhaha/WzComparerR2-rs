//! WZ 트리 비교 (CMP-01).
//!
//! 원본 `Comparer/WzFileComparer.cs`는 `CompareDifference` 스트림을 만들어
//! HTML 리포트·툴팁 비교·CLI가 **같은 스트림을 소비**하게 한다. 여기서도 같은 형태로
//! `(path, kind, old, new)` 레코드 목록을 돌려준다.
//!
//! # 이식 지점
//!
//! * 다중 이름(같은 이름 자식이 2개 이상) 처리, 스킵 노드(`SelectedNodes`), PNG 픽셀 비교는 CMP-01/CMP-02.
//! * 지금은 이름 기준 매칭 + 값 비교만 한다(가장 흔한 경우를 정확히).
//!
//! 트리 비교(CMP-01)와 별개로, CharaSim 모델끼리의 차이(EasyComparer)는 [`chara`]에 있다.

pub mod chara;

pub use chara::{
    ChangeKind, CharaDiff, CharaKind, DiffCounts, Field, FieldChange, diff_fields, diff_gear,
    diff_item, diff_mob, diff_npc, diff_skill, diff_skill_levels,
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
}

/// 차이 레코드 하나.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Difference {
    /// `root/a/b` 형태의 경로.
    pub path: String,
    /// 차이 종류.
    pub kind: DifferenceKind,
    /// 이전 값 요약(추가된 항목이면 `None`).
    pub old: Option<String>,
    /// 새 값 요약(삭제된 항목이면 `None`).
    pub new: Option<String>,
}

/// 두 트리를 비교해 차이 목록을 만든다.
///
/// 순서: 이전 트리의 자식 순서를 따라가며(Removed/Changed/재귀), 마지막에 새 트리에만 있는
/// 자식을 추가한다. 같은 부모 아래 중복 이름은 첫 번째 일치만 사용한다(CMP-01에서 개선).
#[must_use]
pub fn diff(old: &WzNode, new: &WzNode) -> Vec<Difference> {
    let mut out = Vec::new();

    // 루트 자체의 값이 다르면 루트 경로로 기록한다(예: 버전 문자열 노드).
    if old.value != new.value {
        out.push(Difference {
            path: old.name.clone(),
            kind: DifferenceKind::Changed,
            old: Some(summary(&old.value)),
            new: Some(summary(&new.value)),
        });
    }

    diff_children(old, new, &old.name, &mut out);
    out
}

fn diff_children(old: &WzNode, new: &WzNode, path: &str, out: &mut Vec<Difference>) {
    for old_child in &old.children {
        let child_path = old_child.path(path);
        match new.find(&old_child.name) {
            None => out.push(Difference {
                path: child_path,
                kind: DifferenceKind::Removed,
                old: Some(summary(&old_child.value)),
                new: None,
            }),
            Some(new_child) => {
                if old_child.value != new_child.value {
                    out.push(Difference {
                        path: child_path.clone(),
                        kind: DifferenceKind::Changed,
                        old: Some(summary(&old_child.value)),
                        new: Some(summary(&new_child.value)),
                    });
                }
                diff_children(old_child, new_child, &child_path, out);
            }
        }
    }

    for new_child in &new.children {
        if old.find(&new_child.name).is_none() {
            out.push(Difference {
                path: new_child.path(path),
                kind: DifferenceKind::Added,
                old: None,
                new: Some(summary(&new_child.value)),
            });
        }
    }
}

/// 값을 짧은 문자열로 요약한다(리포트·로그용).
#[must_use]
pub fn summary(value: &WzValue) -> String {
    match value {
        WzValue::None => "<dir>".to_owned(),
        WzValue::Null => "<null>".to_owned(),
        WzValue::Short(v) => v.to_string(),
        WzValue::Int(v) => v.to_string(),
        WzValue::UInt(v) => v.to_string(),
        WzValue::Long(v) => v.to_string(),
        WzValue::Bool(v) => v.to_string(),
        WzValue::Float(v) => v.to_string(),
        WzValue::Double(v) => v.to_string(),
        WzValue::String(v) => format!("\"{v}\""),
        WzValue::Vector { x, y } => format!("({x}, {y})"),
        WzValue::Convex { points } => format!("<convex {} points>", points.len()),
        WzValue::Uol(v) => format!("uol:{v}"),
        WzValue::Raw(bytes) => format!("<raw {} bytes>", bytes.len()),
        WzValue::Image(image) => {
            format!("<image {} bytes @ {}>", image.size, image.offset)
        }
        WzValue::MsImage(image) => format!("<ms image {} bytes @ {}>", image.size, image.offset),
        WzValue::Canvas(canvas) => {
            format!(
                "<canvas {}x{} format {}>",
                canvas.width, canvas.height, canvas.format
            )
        }
        WzValue::Sound(sound) => {
            format!("<sound {}ms {:?}>", sound.duration_ms, sound.sound_type())
        }
        WzValue::RawData(data) => format!("<rawdata {} bytes>", data.data_length),
        WzValue::Video(video) => format!("<video {} bytes>", video.data_length),
        WzValue::Lua(code) => format!("<lua {} bytes>", code.len()),
        WzValue::Pixels { width, height, .. } => format!("<pixels {width}x{height}>"),
    }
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
        assert_eq!(differences[0].path, "Item.img/1");
        assert_eq!(differences[0].kind, DifferenceKind::Changed);
        assert_eq!(differences[0].old.as_deref(), Some("10"));
        assert_eq!(differences[0].new.as_deref(), Some("11"));

        assert_eq!(differences[1].path, "Item.img/2");
        assert_eq!(differences[1].kind, DifferenceKind::Removed);

        assert_eq!(differences[2].path, "Item.img/3");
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
        assert_eq!(differences[0].path, "Mob.img/100100/level");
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
    }
}
