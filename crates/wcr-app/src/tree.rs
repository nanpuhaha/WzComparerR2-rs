//! WZ 트리 평탄화 + 가상화(SRCH-02/APP-01).
//!
//! # 왜 평탄화하는가
//!
//! 예전 트리는 재귀 `CollapsingHeader` 렌더러였다. 프레임마다 **보이는 행 전부**를 다시
//! 만들고 `NodePath::key()` 문자열도 매번 새로 만들었다. `.ms` 하나에 노드 3백만 개가
//! 들어가므로(실측: `Mob_00000.ms` 3,611,549노드) 이 방식은 스크롤 한 번에 수백 ms가 든다.
//!
//! 그래서 두 단계로 나눈다.
//!
//! 1. **평탄화**([`VisibleTree`]) — 펼침·검색어·문서가 바뀔 때만 `Vec<TreeRow>`를 만든다.
//!    경로·표시 이름·배지·오류 표시를 행에 미리 담아 두므로 프레임마다 문자열을 만들지 않는다.
//! 2. **가상화**([`show`]) — `ScrollArea::show_rows`로 뷰포트에 걸친 행만 그린다.
//!
//! # 상태
//!
//! 펼침은 [`NodePath`]로 관리한다(중복 이름 구분). 평탄화는 [`TreeSource`]만 알면 되므로
//! 단위 테스트는 실제 WZ 파일 없이 합성 트리로 수만 노드를 만든다.

use std::collections::HashSet;

use egui::{Color32, RichText, Ui};
use wcr_wz::{WzNode, WzValue};

use crate::access;
use crate::document::Document;
use crate::path::NodePath;

/// 한 단계 들여쓰기(px).
const INDENT: f32 = 16.0;
/// 토글 화살표가 차지하는 폭(px). 자식이 없는 행도 같은 폭을 비워 열을 맞춘다.
const TOGGLE_WIDTH: f32 = 18.0;

/// 평탄화에 필요한 최소 정보(문서 또는 합성 트리).
pub trait TreeSource {
    /// 루트 노드.
    fn root(&self) -> &WzNode;
    /// 이미지 노드의 (열린) 자식 목록.
    fn image_children(&self, path: &NodePath) -> Option<&[WzNode]>;
    /// 이미지 열기 실패 메시지.
    fn image_error(&self, path: &NodePath) -> Option<&str>;
}

impl TreeSource for Document {
    fn root(&self) -> &WzNode {
        Document::root(self)
    }

    fn image_children(&self, path: &NodePath) -> Option<&[WzNode]> {
        self.children(path)
    }

    fn image_error(&self, path: &NodePath) -> Option<&str> {
        Document::image_error(self, path)
    }
}

/// 이미지 없는 순수 노드 트리(테스트·벤치·미리보기용).
#[derive(Debug, Clone, Copy)]
pub struct NodeTree<'a> {
    /// 루트 노드.
    pub root: &'a WzNode,
}

impl<'a> NodeTree<'a> {
    /// 루트 하나로 소스를 만든다.
    #[must_use]
    pub const fn new(root: &'a WzNode) -> Self {
        Self { root }
    }
}

impl TreeSource for NodeTree<'_> {
    fn root(&self) -> &WzNode {
        self.root
    }

    fn image_children(&self, _path: &NodePath) -> Option<&[WzNode]> {
        None
    }

    fn image_error(&self, _path: &NodePath) -> Option<&str> {
        None
    }
}

/// 펼침 판정. `HashSet` 대신 "전부 펼침"을 쓸 수 있게 트레이트로 둔다(벤치·모두 펼치기).
pub trait Expansion {
    /// 이 경로가 펼쳐져 있는가.
    fn is_expanded(&self, path: &NodePath) -> bool;
}

impl Expansion for HashSet<NodePath> {
    fn is_expanded(&self, path: &NodePath) -> bool {
        self.contains(path)
    }
}

impl Expansion for &HashSet<NodePath> {
    fn is_expanded(&self, path: &NodePath) -> bool {
        (*self).contains(path)
    }
}

/// `true`면 모든 노드가 펼쳐진 것으로 본다(합성 트리 벤치·"모두 펼치기" 검증).
impl Expansion for bool {
    fn is_expanded(&self, _path: &NodePath) -> bool {
        *self
    }
}

/// 행의 종류.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowKind {
    /// 트리 노드.
    Node,
    /// 이미지를 열지 못했거나 안쪽을 볼 수 없을 때의 안내 행.
    Note,
}

/// 평탄화된 트리 행 하나.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TreeRow {
    /// 노드 경로(안내 행은 부모 이미지 경로).
    pub path: NodePath,
    /// 행 종류.
    pub kind: RowKind,
    /// 화면에 보이는 이름(중복 이름은 `dup [0]`).
    pub label: String,
    /// 들여쓰기 단계.
    pub depth: usize,
    /// 토글이 있으면 `Some(펼쳐짐)`, 없으면 `None`.
    pub toggle: Option<bool>,
    /// 값 종류 배지(디렉터리는 빈 문자열).
    pub badge: &'static str,
    /// 이 행의 이미지 열기가 실패했는가(빨간 배지).
    pub image_error: bool,
    /// 안내 행을 오류 색으로 그릴지.
    pub note_error: bool,
}

impl TreeRow {
    fn node(
        path: NodePath,
        label: String,
        depth: usize,
        toggle: Option<bool>,
        badge: &'static str,
        image_error: bool,
    ) -> Self {
        Self {
            path,
            kind: RowKind::Node,
            label,
            depth,
            toggle,
            badge,
            image_error,
            note_error: false,
        }
    }

    fn note(path: NodePath, depth: usize, message: String, error: bool) -> Self {
        Self {
            path,
            kind: RowKind::Note,
            label: message,
            depth,
            toggle: None,
            badge: "",
            image_error: false,
            note_error: error,
        }
    }

    fn placeholder(path: NodePath, depth: usize) -> Self {
        Self::node(path, String::new(), depth, None, "", false)
    }
}

/// 평탄화 캐시.
#[derive(Debug, Default)]
pub struct VisibleTree {
    rows: Vec<TreeRow>,
    filter: String,
    expanded_rev: u64,
    document_rev: u64,
    initialized: bool,
    builds: u64,
    last_build: std::time::Duration,
}

impl VisibleTree {
    /// 캐시된 행.
    #[must_use]
    pub fn rows(&self) -> &[TreeRow] {
        &self.rows
    }

    /// 행 수.
    #[must_use]
    pub fn len(&self) -> usize {
        self.rows.len()
    }

    /// 행이 없는가.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    /// 지금 조건과 캐시가 맞는가.
    #[must_use]
    pub fn is_current(&self, filter: &str, expanded_rev: u64, document_rev: u64) -> bool {
        self.initialized
            && self.filter == filter
            && self.expanded_rev == expanded_rev
            && self.document_rev == document_rev
    }

    /// 재평탄화 횟수(진단·테스트용).
    #[must_use]
    pub fn builds(&self) -> u64 {
        self.builds
    }

    /// 마지막 평탄화에 걸린 시간(진단·벤치용).
    #[must_use]
    pub fn last_build(&self) -> std::time::Duration {
        self.last_build
    }

    /// 캐시가 맞지 않으면 다시 만든다.
    pub fn ensure(
        &mut self,
        source: &impl TreeSource,
        expanded: &impl Expansion,
        filter: &str,
        expanded_rev: u64,
        document_rev: u64,
    ) {
        if self.is_current(filter, expanded_rev, document_rev) {
            return;
        }
        self.rebuild(source, expanded, filter, expanded_rev, document_rev);
    }

    /// 조건과 무관하게 다시 만든다.
    pub fn rebuild(
        &mut self,
        source: &impl TreeSource,
        expanded: &impl Expansion,
        filter: &str,
        expanded_rev: u64,
        document_rev: u64,
    ) {
        let started = std::time::Instant::now();
        let normalized = filter.trim().to_lowercase();
        let mut walker = Walker {
            source,
            expanded,
            filtering: !normalized.is_empty(),
            filter: normalized,
            rows: Vec::new(),
        };
        let root = source.root();
        walker.walk(root, &NodePath::root(), 0, root.name.clone());
        self.rows = walker.rows;
        self.filter = filter.to_owned();
        self.expanded_rev = expanded_rev;
        self.document_rev = document_rev;
        self.initialized = true;
        self.builds += 1;
        self.last_build = started.elapsed();
    }

    /// 렌더링 동안 행 목록을 꺼낸다(대여 충돌 회피 — 복제하지 않는다).
    pub fn take_rows(&mut self) -> Vec<TreeRow> {
        std::mem::take(&mut self.rows)
    }

    /// 꺼낸 행 목록을 되돌린다.
    pub fn restore_rows(&mut self, rows: Vec<TreeRow>) {
        self.rows = rows;
    }

    /// 이 경로의 행 위치(없으면 `None`).
    #[must_use]
    pub fn index_of(&self, path: &NodePath) -> Option<usize> {
        self.rows
            .iter()
            .position(|row| row.kind == RowKind::Node && &row.path == path)
    }
}

struct Walker<'a, S: TreeSource, E: Expansion> {
    source: &'a S,
    expanded: &'a E,
    filtering: bool,
    filter: String,
    rows: Vec<TreeRow>,
}

impl<S: TreeSource, E: Expansion> Walker<'_, S, E> {
    /// 노드 하나를 (필요하면 자식까지) 평탄화한다. 이 노드나 보이는 하위 트리가 검색어와
    /// 맞으면 `true`.
    fn walk(&mut self, node: &WzNode, path: &NodePath, depth: usize, label: String) -> bool {
        let start = self.rows.len();
        self.rows.push(TreeRow::placeholder(path.clone(), depth));

        let is_image = matches!(node.value, WzValue::Image(_) | WzValue::MsImage(_));
        let children: Option<&[WzNode]> = if is_image {
            self.source.image_children(path)
        } else {
            Some(node.children.as_slice())
        };
        let has_children = children.is_some_and(|children| !children.is_empty());
        // 루트와 필터링으로 강제 펼쳐진 컨테이너는 접을 수 없으므로 토글을 숨긴다.
        let forced_open = depth == 0 || (self.filtering && has_children);
        let has_toggle = (has_children || is_image) && !forced_open;
        let open = forced_open || self.expanded.is_expanded(path);

        let mut any_child = false;
        if open {
            match children {
                Some(children) => {
                    // 형제 이름 중복은 부모에서 한 번만 센다(행마다 형제를 훑으면 O(n²)).
                    let duplicates = duplicate_names(children);
                    for (index, child) in children.iter().enumerate() {
                        let child_path = path.join(index, child.name.clone());
                        let label = if duplicates[index] {
                            format!("{} [{}]", child.name, index)
                        } else {
                            child.name.clone()
                        };
                        any_child |= self.walk(child, &child_path, depth + 1, label);
                    }
                }
                None if is_image => {
                    let (message, error) = match self.source.image_error(path) {
                        Some(error) => (format!("이 이미지에서 실패: {error}"), true),
                        None => ("이미지를 열지 못해 안쪽을 볼 수 없다".to_owned(), false),
                    };
                    self.rows
                        .push(TreeRow::note(path.clone(), depth + 1, message, error));
                }
                None => {}
            }
        }

        let self_match = !self.filtering || self.matches(node);
        if self.filtering && !self_match && !any_child {
            self.rows.truncate(start);
            return false;
        }

        self.rows[start] = TreeRow::node(
            path.clone(),
            label,
            depth,
            has_toggle.then_some(open),
            type_badge(node),
            self.source.image_error(path).is_some(),
        );
        true
    }

    fn matches(&self, node: &WzNode) -> bool {
        if node.name.to_lowercase().contains(&self.filter) {
            return true;
        }
        if let WzValue::String(text) = &node.value
            && text.to_lowercase().contains(&self.filter)
        {
            return true;
        }
        false
    }
}

/// 형제 목록에서 이름이 겹치는 자리를 표시한다(`true`면 `이름 [색인]`으로 보인다).
fn duplicate_names(children: &[WzNode]) -> Vec<bool> {
    if children.len() < 2 {
        return vec![false; children.len()];
    }
    let mut counts: std::collections::HashMap<&str, usize> = std::collections::HashMap::new();
    for child in children {
        *counts.entry(child.name.as_str()).or_default() += 1;
    }
    children
        .iter()
        .map(|child| counts.get(child.name.as_str()).copied().unwrap_or(1) > 1)
        .collect()
}

/// 화면에 보이는 이름. 같은 이름 형제가 있으면 색인을 붙여 구분한다.
///
/// 평탄화는 이 함수 대신 부모에서 중복을 한 번만 센다(거대한 디렉터리에서 O(n²) 방지).
#[must_use]
pub fn display_name(node: &WzNode, siblings: &[WzNode]) -> String {
    let duplicates = siblings
        .iter()
        .filter(|sibling| sibling.name == node.name)
        .count();
    if duplicates > 1 {
        let index = siblings
            .iter()
            .position(|sibling| std::ptr::eq(sibling, node))
            .unwrap_or(0);
        format!("{} [{}]", node.name, index)
    } else {
        node.name.clone()
    }
}

/// 값 종류 배지(디렉터리는 빈 문자열).
#[must_use]
pub fn type_badge(node: &WzNode) -> &'static str {
    match node.value {
        WzValue::None => "",
        WzValue::Image(_) => "이미지",
        WzValue::MsImage(_) => "MS 이미지",
        WzValue::Canvas(_) => "canvas",
        WzValue::Sound(_) => "sound",
        WzValue::Uol(_) => "uol",
        WzValue::String(_) => "string",
        WzValue::RawData(_) => "rawdata",
        WzValue::Video(_) => "video",
        WzValue::Lua(_) => "lua",
        _ => "",
    }
}

/// 렌더링 결과로 올라온 사용자 동작(상태 변경은 호출자가 한다).
#[derive(Debug, Default)]
pub struct RowAction {
    /// 클릭한 노드.
    pub clicked: Option<NodePath>,
    /// 토글한 노드.
    pub toggled: Option<NodePath>,
}

/// 행 높이(px). `show_rows`는 균일 높이를 요구한다.
fn row_height(ui: &Ui) -> f32 {
    // `show_rows`는 균일 높이를 가정한다. 선택 라벨의 실제 높이(interact_size)에 맞춘다.
    ui.text_style_height(&egui::TextStyle::Body)
        .max(ui.spacing().interact_size.y)
        .max(16.0)
}

/// 뷰포트에 걸친 행만 그린다.
///
/// `jump`는 첫 행의 색인으로, 주어지면 그 행이 보이도록 스크롤 위치를 맞춘다(검색 결과 점프).
#[must_use]
pub fn show(
    ui: &mut Ui,
    rows: &[TreeRow],
    selected: Option<&NodePath>,
    jump: Option<usize>,
) -> RowAction {
    let height = row_height(ui);
    let spacing = ui.spacing().item_spacing.y;
    let mut action = RowAction::default();

    let mut area = egui::ScrollArea::vertical()
        .id_salt("wz-tree-scroll")
        .auto_shrink([false, false]);
    if let Some(index) = jump {
        area = area.vertical_scroll_offset(index as f32 * (height + spacing));
    }

    area.show_rows(ui, height, rows.len(), |ui, range| {
        for index in range {
            let Some(row) = rows.get(index) else {
                continue;
            };
            ui.horizontal(|ui| {
                ui.set_min_height(height);
                ui.add_space(row.depth as f32 * INDENT);
                match row.kind {
                    RowKind::Note => {
                        let text = RichText::new(&row.label).small();
                        if row.note_error {
                            ui.colored_label(Color32::RED, text);
                        } else {
                            ui.weak(text);
                        }
                    }
                    RowKind::Node => {
                        let row_label = if row.label.is_empty() {
                            "(이름 없음)"
                        } else {
                            row.label.as_str()
                        };
                        if let Some(open) = row.toggle {
                            let arrow = if open { "\u{25BC}" } else { "\u{25B6}" };
                            let label =
                                format!("{row_label} {}", if open { "접기" } else { "펼치기" });
                            if access::icon_button(ui, arrow, &label).clicked() {
                                action.toggled = Some(row.path.clone());
                            }
                        } else {
                            ui.add_space(TOGGLE_WIDTH);
                        }
                        let is_selected = selected == Some(&row.path);
                        if ui.selectable_label(is_selected, row_label).clicked() {
                            action.clicked = Some(row.path.clone());
                        }
                        if !row.badge.is_empty() {
                            ui.weak(row.badge);
                        }
                        if row.image_error {
                            ui.colored_label(
                                Color32::RED,
                                RichText::new("\u{26A0} 이미지 오류").small(),
                            );
                        }
                    }
                }
            });
        }
    });

    action
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use kittest::Queryable as _;
    use wcr_wz::WzNode;

    use super::{NodeTree, VisibleTree, display_name, show};
    use crate::path::NodePath;

    fn sample_tree() -> WzNode {
        let mut root = WzNode::directory("Root");
        let mut mob = WzNode::directory("Mob");
        mob.push(WzNode::string("name", "달팽이"));
        mob.push(WzNode::int("level", 3));
        root.push(mob);
        root.push(WzNode::string("top", "값"));
        root.push(WzNode::int("dup", 1));
        root.push(WzNode::int("dup", 2));
        root
    }

    fn flatten(tree: &WzNode, expanded: &impl super::Expansion, filter: &str) -> VisibleTree {
        let mut visible = VisibleTree::default();
        visible.rebuild(&NodeTree::new(tree), expanded, filter, 1, 1);
        visible
    }

    #[test]
    fn collapsed_tree_shows_only_root_children() {
        let tree = sample_tree();
        let visible = flatten(&tree, &false, "");
        // 루트 + Mob + top + dup + dup (Mob 안은 접혀 있다)
        assert_eq!(visible.len(), 5);
        assert_eq!(visible.rows()[0].label, "Root");
        assert_eq!(visible.rows()[0].depth, 0);
        // 루트는 언제나 펼쳐져 있고 접을 수 없으므로 토글을 숨긴다. 하위 디렉터리는 접혀 있다.
        assert_eq!(visible.rows()[0].toggle, None);
        assert_eq!(visible.rows()[1].toggle, Some(false));
    }

    #[test]
    fn expanded_tree_includes_children_with_depths() {
        let tree = sample_tree();
        let visible = flatten(&tree, &true, "");
        assert_eq!(visible.len(), 7);
        assert_eq!(visible.rows()[1].label, "Mob");
        assert_eq!(visible.rows()[1].depth, 1);
        assert_eq!(visible.rows()[2].label, "name");
        assert_eq!(visible.rows()[2].depth, 2);
        assert!(visible.rows()[2].badge == "string");
    }

    #[test]
    fn filter_keeps_matching_subtrees_and_auto_opens_directories() {
        let tree = sample_tree();
        let visible = flatten(&tree, &HashSet::new(), "달팽");
        // 루트 → Mob → name 만 남는다(디렉터리는 검색 중 자동으로 열린다).
        let labels: Vec<&str> = visible
            .rows()
            .iter()
            .map(|row| row.label.as_str())
            .collect();
        assert_eq!(labels, vec!["Root", "Mob", "name"]);
    }

    #[test]
    fn filter_matches_string_values_too() {
        let tree = sample_tree();
        let visible = flatten(&tree, &HashSet::new(), "값");
        let labels: Vec<&str> = visible
            .rows()
            .iter()
            .map(|row| row.label.as_str())
            .collect();
        assert_eq!(labels, vec!["Root", "top"]);
    }

    #[test]
    fn cache_is_reused_until_inputs_change() {
        let tree = sample_tree();
        let mut visible = VisibleTree::default();
        let source = NodeTree::new(&tree);
        visible.ensure(&source, &true, "", 1, 1);
        let builds = visible.builds();
        visible.ensure(&source, &true, "", 1, 1);
        assert_eq!(visible.builds(), builds, "같은 조건이면 다시 만들지 않는다");
        visible.ensure(&source, &true, "", 2, 1);
        assert_eq!(visible.builds(), builds + 1, "펼침 변경은 재평탄화");
        visible.ensure(&source, &true, "name", 2, 1);
        assert_eq!(visible.builds(), builds + 2, "검색어 변경은 재평탄화");
        visible.ensure(&source, &true, "name", 2, 2);
        assert_eq!(visible.builds(), builds + 3, "문서 변경은 재평탄화");
    }

    #[test]
    fn duplicate_names_show_indexes_and_paths_stay_distinct() {
        let tree = sample_tree();
        let visible = flatten(&tree, &false, "");
        let dups: Vec<&super::TreeRow> = visible
            .rows()
            .iter()
            .filter(|row| row.path.last().is_some_and(|step| step.name == "dup"))
            .collect();
        assert_eq!(dups.len(), 2);
        assert_ne!(dups[0].path.key(), dups[1].path.key());
        let labels: Vec<&str> = dups.iter().map(|row| row.label.as_str()).collect();
        assert_eq!(labels, vec!["dup [2]", "dup [3]"]);
    }

    #[test]
    fn index_of_finds_rows_for_jump() {
        let tree = sample_tree();
        let visible = flatten(&tree, &true, "");
        let path = NodePath::root().join(0, "Mob").join(0, "name");
        let index = visible.index_of(&path).expect("행 색인");
        assert_eq!(visible.rows()[index].label, "name");
        assert!(
            visible
                .index_of(&NodePath::root().join(0, "없음"))
                .is_none()
        );
    }

    #[test]
    fn display_name_uses_sibling_index() {
        let siblings = [
            WzNode::int("dup", 1),
            WzNode::int("other", 2),
            WzNode::int("dup", 3),
        ];
        assert_eq!(display_name(&siblings[1], &siblings), "other");
        assert_eq!(display_name(&siblings[2], &siblings), "dup [2]");
    }

    /// 수만 노드 트리에서 평탄화가 한 번에 끝나고, 렌더링은 뷰포트 행만 그리는지 본다.
    #[test]
    fn huge_tree_flattens_once_and_renders_only_viewport_rows() {
        // 200 디렉터리 × 250 자식 = 50,200노드 + 루트.
        let mut root = WzNode::directory("Root");
        for group in 0..200 {
            let mut directory = WzNode::directory(format!("group{group:03}"));
            for index in 0..250 {
                directory.push(WzNode::int(format!("node{index:03}"), index));
            }
            root.push(directory);
        }
        assert!(root.node_count() > 50_000);

        let source = NodeTree::new(&root);
        let mut visible = VisibleTree::default();
        let started = std::time::Instant::now();
        visible.rebuild(&source, &true, "", 1, 1);
        let elapsed = started.elapsed();
        assert_eq!(visible.len(), root.node_count());
        assert!(
            elapsed < std::time::Duration::from_secs(2),
            "평탄화가 너무 느리다: {elapsed:?}"
        );
        // 캐시가 맞으면 두 번째 호출은 아무 일도 하지 않는다.
        let builds = visible.builds();
        visible.ensure(&source, &true, "", 1, 1);
        assert_eq!(visible.builds(), builds);

        let mut harness = egui_kittest::Harness::builder()
            .with_size(egui::vec2(400.0, 300.0))
            .allow_missing_glyphs()
            .build_ui(|ui| {
                let _ = show(ui, visible.rows(), None, None);
            });
        harness.run();
        // 뷰포트(300px)에 들어가는 행만 접근성 트리에 있다.
        let rendered = harness.query_all_by_label_contains("group0").count();
        assert!(rendered < 50, "행이 가상화되지 않았다: {rendered}");
        assert!(harness.query_by_label_contains("group199").is_none());
    }

    #[test]
    fn jump_scrolls_to_requested_row() {
        let mut root = WzNode::directory("Root");
        for index in 0..500 {
            root.push(WzNode::int(format!("row{index:03}"), index));
        }
        let source = NodeTree::new(&root);
        let mut visible = VisibleTree::default();
        visible.rebuild(&source, &true, "", 1, 1);
        let target = NodePath::root().join(400, "row400");
        let index = visible.index_of(&target).expect("행");

        let mut harness = egui_kittest::Harness::builder()
            .with_size(egui::vec2(400.0, 300.0))
            .allow_missing_glyphs()
            .build_ui(|ui| {
                let _ = show(ui, visible.rows(), Some(&target), Some(index));
            });
        harness.run();
        assert!(
            harness.query_by_label("row400").is_some(),
            "점프한 행이 화면에 없다"
        );
        assert!(harness.query_by_label("row000").is_none());
    }

    #[test]
    fn default_tree_is_not_current_until_rebuilt_and_filter_hides_toggles() {
        let mut tree = VisibleTree::default();
        assert!(!tree.is_current("", 0, 0));

        let mut root = WzNode::directory("Data.wz");
        let mut mob = WzNode::directory("Mob");
        mob.push(WzNode::int("0100100", 1));
        root.push(mob);

        let expanded = HashSet::from([NodePath::root()]);
        tree.rebuild(&NodeTree::new(&root), &expanded, "", 0, 0);
        assert!(tree.is_current("", 0, 0));

        tree.rebuild(&NodeTree::new(&root), &expanded, "0100100", 1, 0);
        let mob_row = tree
            .rows()
            .iter()
            .find(|row| row.label == "Mob")
            .expect("Mob 행");
        assert_eq!(
            mob_row.toggle, None,
            "필터링 중 강제 펼침 컨테이너는 토글을 숨긴다"
        );
    }
}
