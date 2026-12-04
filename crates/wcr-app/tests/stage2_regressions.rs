//! 2단계 `/interrogate`에서 **실행으로 재현된** 결함의 회귀 테스트.
//!
//! 각 테스트는 결함 하나의 옳은 동작을 잠근다(고치기 전 구현에서는 실패한다).
//!
//! | 테스트 | 결함 |
//! |---|---|
//! | `collapsing_a_node_updates_rows_immediately` | 접기가 평탄화 캐시를 무효화하지 않았다 |
//! | `collapsing_through_the_tree_tab_hides_child_rows` | 같은 결함(UI 경로) |
//! | `expand_all_expands_containers_without_opening_images` | "모두 펼치기"가 이미지 2,000개를 한 프레임에 열었다 |
//! | `number_only_condition_starts_a_search` | 숫자 범위만 넣은 첫 검색이 "조건 없음"으로 거부됐다 |
//! | `saving_conditions_keeps_number_depth_and_limit` | "조건 저장"에서 숫자·깊이·상한이 사라졌다 |
//! | `truncated_flag_needs_a_result_that_was_actually_dropped` | 결과 수 == 상한에서 "잘림"으로 표시됐다 |
//! | `jumping_clears_a_tree_filter_that_hides_the_target` | 필터가 켜져 있으면 점프가 조용히 버려졌다 |
//! | `jumping_through_the_tree_tab_shows_the_target_row` | 같은 결함(UI 경로) |
//! | `two_exports_in_the_same_second_keep_both_files` | 같은 초에 두 번 내보내면 앞 파일을 덮어썼다 |
//!
//! 정규식·대소문자·`.wq` 공백은 `wcr-core` 단위 테스트가 잠근다(
//! `query::tests::case_sensitive_*`, `query::regex::tests::*`, `query::tests::spec_text_*`).

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::print_stdout
)]

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use egui_kittest::Harness;
use kittest::Queryable as _;
use wcr_app::{AppState, ExportFormat, NodePath, SearchPanel};
use wcr_core::query::{SearchHit, TextPattern};
use wcr_wz::testkit;

// ---------------------------------------------------------------------------
// 합성 픽스처(임시 폴더)
// ---------------------------------------------------------------------------

/// 임시 폴더 하나. 테스트가 끝나면 지운다.
struct Fixture {
    dir: PathBuf,
}

impl Fixture {
    fn new(name: &str, bytes: &[u8]) -> (Self, PathBuf) {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let sequence = COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir =
            std::env::temp_dir().join(format!("wcr-stage2-{}-{sequence}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("임시 폴더");
        let path = dir.join(name);
        std::fs::write(&path, bytes).expect("픽스처 쓰기");
        (Self { dir }, path)
    }

    fn wz() -> (Self, PathBuf) {
        Self::new(testkit::WZ_FILE_NAME, &testkit::sample_wz_bytes())
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.dir).ok();
    }
}

fn open_state(path: &std::path::Path) -> AppState {
    let mut state = AppState::empty();
    state.open_path(path).expect("픽스처 열기");
    state
}

/// 부모의 자식 중 이름이 `name`인 첫 항목의 경로.
fn child_path(state: &AppState, parent: &NodePath, name: &str) -> NodePath {
    let children = state
        .document()
        .and_then(|document| document.children(parent))
        .expect("자식 목록");
    let index = children
        .iter()
        .position(|child| child.name == name)
        .expect(name);
    parent.join(index, name)
}

/// 검색이 끝날 때까지 폴링한다(테스트 상한 20초).
fn wait(panel: &mut SearchPanel) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
    while panel.is_running() {
        panel.poll();
        assert!(
            std::time::Instant::now() < deadline,
            "검색이 끝나지 않는다: {:?}",
            panel.error
        );
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}

/// 트리 탭만 띄우는 하네스(접근성 검사는 켠 채로 둔다 — AGENTS.md §2.3).
fn tree_harness(state: AppState) -> Harness<'static, AppState> {
    Harness::builder()
        .with_size(egui::vec2(900.0, 900.0))
        .allow_missing_glyphs()
        .build_ui_state(
            |ui, state: &mut AppState| wcr_app::tabs::wz_tree::show(ui, state),
            state,
        )
}

// ---------------------------------------------------------------------------
// F1 — 개별 노드 접기가 평탄화 캐시에 반영되지 않는다
// ---------------------------------------------------------------------------

#[test]
fn collapsing_a_node_updates_rows_immediately() {
    let (_fixture, path) = Fixture::wz();
    let mut state = open_state(&path);
    let mob = child_path(&state, &NodePath::root(), "Mob.img");
    state.toggle(&mob);
    let name = child_path(&state, &mob, "name");
    state.ensure_tree_rows();
    let expanded_rows = state.tree.len();
    assert!(
        state.tree.index_of(&name).is_some(),
        "펼친 이미지의 자식 행이 없다"
    );

    state.toggle(&mob);
    let revision = state.expanded_rev;
    state.ensure_tree_rows();

    assert!(
        state.tree.len() < expanded_rows,
        "접었는데 행이 줄지 않았다"
    );
    assert!(
        state.tree.index_of(&name).is_none(),
        "접었는데 자식 행이 그대로 남았다"
    );
    assert_eq!(revision, state.expanded_rev);
}

#[test]
fn collapsing_through_the_tree_tab_hides_child_rows() {
    let (_fixture, path) = Fixture::wz();
    let mut harness = tree_harness(open_state(&path));
    harness.run();
    assert!(harness.query_by_label("name").is_none());

    harness.get_by_label("Mob.img 펼치기").click();
    harness.run();
    assert!(
        harness.query_by_label("name").is_some(),
        "펼친 이미지 안이 보이지 않는다"
    );

    harness.get_by_label("Mob.img 접기").click();
    harness.run();
    assert!(
        harness.query_by_label("name").is_none(),
        "접기 클릭 뒤에도 자식 행이 화면에 남아 있다"
    );
}

// ---------------------------------------------------------------------------
// F3 — "모두 펼치기"가 이미지 수천 개를 한 프레임에 연다
// ---------------------------------------------------------------------------

#[test]
fn expand_all_expands_containers_without_opening_images() {
    const IMAGES: usize = 2_000;
    let (_fixture, path) = Fixture::new("Wide.wz", &testkit::many_images_wz_bytes(IMAGES));
    let mut state = open_state(&path);
    assert_eq!(
        state
            .document()
            .map(|document| document.root().children.len()),
        Some(IMAGES)
    );

    let started = std::time::Instant::now();
    state.expand_all();
    let expand_time = started.elapsed();
    let synced = state.ensure_expanded_images();
    let rows_started = std::time::Instant::now();
    state.ensure_tree_rows();
    let flatten_time = rows_started.elapsed();
    println!(
        "이미지 {IMAGES}개: expand_all {expand_time:?} · ensure_expanded_images 남음 {synced} · 평탄화 {flatten_time:?} · 행 {} · 이미지 캐시 {:?}",
        state.tree.len(),
        state.image_cache_stats()
    );

    assert_eq!(
        state.image_cache_stats(),
        Some((0, 0)),
        "모두 펼치기가 이미지를 열었다(거대 파일에서 프리즈의 원인)"
    );
    assert!(!synced);
    assert_eq!(state.tree.len(), IMAGES + 1, "루트 + 이미지 행");
    assert!(
        expand_time < std::time::Duration::from_millis(200),
        "모두 펼치기가 너무 느리다: {expand_time:?}"
    );
    assert!(
        flatten_time < std::time::Duration::from_millis(500),
        "평탄화가 너무 느리다: {flatten_time:?}"
    );

    // 이미지는 사용자가 그 행을 펼칠 때만 연다(한 개만 열린다).
    let first = NodePath::root().join(0, "dup.img");
    state.toggle(&first);
    assert_eq!(
        state.image_cache_stats().map(|(images, _)| images),
        Some(1),
        "펼친 이미지 하나만 열려야 한다"
    );
}

// ---------------------------------------------------------------------------
// F5 — 숫자 범위만 넣은 첫 검색이 거부된다
// ---------------------------------------------------------------------------

#[test]
fn number_only_condition_starts_a_search() {
    let (_fixture, path) = Fixture::wz();
    let mut panel = SearchPanel {
        number_min_text: "3".to_owned(),
        ..SearchPanel::default()
    };
    panel
        .start(&path, testkit::WZ_FILE_NAME)
        .expect("숫자 범위만으로도 검색이 시작돼야 한다");
    wait(&mut panel);

    assert!(panel.error.is_none(), "{:?}", panel.error);
    assert!(
        panel
            .results
            .iter()
            .any(|hit| hit.name_path == "Mob.img/info/level" && hit.value == "3"),
        "숫자 3이 결과에 없다: {:?}",
        panel.results
    );
    assert!(
        panel
            .results
            .iter()
            .all(|hit| hit.value.parse::<f64>().is_ok_and(|value| value >= 3.0)),
        "범위 밖 결과가 섞였다: {:?}",
        panel.results
    );

    // 아무 조건도 없으면 여전히 거부한다(모든 노드가 결과가 되는 사고 방지).
    let mut empty = SearchPanel::default();
    assert!(empty.start(&path, testkit::WZ_FILE_NAME).is_err());
}

// ---------------------------------------------------------------------------
// F6 — "조건 저장"에서 화면의 숫자·깊이·상한이 사라진다
// ---------------------------------------------------------------------------

#[test]
fn saving_conditions_keeps_number_depth_and_limit() {
    let (fixture, _path) = Fixture::wz();
    let mut panel = SearchPanel::default();
    panel.spec.name = Some(TextPattern::contains("name"));
    panel.number_min_text = "3".to_owned();
    panel.number_max_text = "7.5".to_owned();
    panel.depth_text = "4".to_owned();
    panel.limit_text = "1234".to_owned();

    let file = fixture.dir.join("query.wq");
    panel.save_conditions(&file).expect("조건 저장");
    let text = std::fs::read_to_string(&file).expect("저장 파일");
    assert!(text.contains("number_min=3"), "{text}");
    assert!(text.contains("number_max=7.5"), "{text}");
    assert!(text.contains("max_depth=4"), "{text}");
    assert!(text.contains("limit=1234"), "{text}");

    let mut restored = SearchPanel::default();
    restored.load_conditions(&file).expect("조건 불러오기");
    assert_eq!(restored.spec.number_min, Some(3.0));
    assert_eq!(restored.spec.number_max, Some(7.5));
    assert_eq!(restored.spec.max_depth, Some(4));
    assert_eq!(restored.spec.result_limit, 1234);
    assert_eq!(restored.spec, panel.spec);

    // 잘못된 숫자는 저장하지 않고 알린다(파일을 반쯤 쓰지 않는다).
    let broken = fixture.dir.join("broken.wq");
    panel.number_min_text = "셋".to_owned();
    let error = panel.save_conditions(&broken).expect_err("저장 거부");
    assert!(error.contains("숫자 하한"), "{error}");
    assert!(!broken.exists(), "검증 실패인데 파일을 썼다");
}

// ---------------------------------------------------------------------------
// F8 — 결과 수가 상한과 정확히 같을 때 "잘림"으로 표시된다
// ---------------------------------------------------------------------------

#[test]
fn truncated_flag_needs_a_result_that_was_actually_dropped() {
    let (_fixture, path) = Fixture::wz();
    let mut panel = SearchPanel::default();
    panel.spec.name = Some(TextPattern::contains("dup"));
    panel
        .start(&path, testkit::WZ_FILE_NAME)
        .expect("검색 시작");
    wait(&mut panel);
    let total = panel.results.len();
    assert!(total >= 2, "중복 이름 결과가 부족하다: {total}");
    assert!(!panel.truncated, "상한에 닿지 않았는데 잘림으로 표시됐다");

    // 상한 == 결과 수: 버려진 항목이 없으므로 잘림이 아니다.
    panel.limit_text = total.to_string();
    panel
        .start(&path, testkit::WZ_FILE_NAME)
        .expect("검색 시작");
    wait(&mut panel);
    assert_eq!(panel.results.len(), total);
    assert!(
        !panel.truncated,
        "상한과 정확히 같은 결과인데 '잘림'으로 표시됐다"
    );

    // 상한 < 결과 수: 실제로 버린 항목이 있으므로 잘림이다.
    panel.limit_text = (total - 1).to_string();
    panel
        .start(&path, testkit::WZ_FILE_NAME)
        .expect("검색 시작");
    wait(&mut panel);
    assert_eq!(panel.results.len(), total - 1);
    assert!(panel.truncated, "상한을 넘는 결과가 있는데 잘림이 아니다");
}

// ---------------------------------------------------------------------------
// F9 — 트리 필터가 켜져 있으면 검색 결과 점프가 버려진다
// ---------------------------------------------------------------------------

#[test]
fn jumping_clears_a_tree_filter_that_hides_the_target() {
    let (_fixture, path) = Fixture::wz();
    let mut state = open_state(&path);
    let mob = child_path(&state, &NodePath::root(), "Mob.img");
    // 이미지 안쪽 경로는 이미지를 열어야 만들 수 있다(점프도 같은 일을 한다).
    state.toggle(&mob);
    let name = child_path(&state, &mob, "name");

    state.filter = "Mob".to_owned();
    state.jump_to(&name);
    let index = state
        .locate_jump()
        .expect("필터 뒤에서도 점프 행을 찾아야 한다");

    assert!(
        state.filter.is_empty(),
        "필터가 대상을 가리는데 풀지 않았다"
    );
    state.ensure_tree_rows();
    assert_eq!(state.tree.rows()[index].path, name);
    assert!(state.pending_jump.is_none(), "찾은 뒤에도 점프가 남았다");
}

#[test]
fn jumping_through_the_tree_tab_shows_the_target_row() {
    let (_fixture, path) = Fixture::wz();
    let mut state = open_state(&path);
    let mob = child_path(&state, &NodePath::root(), "Mob.img");
    state.toggle(&mob);
    let name = child_path(&state, &mob, "name");
    state.filter = "Mob".to_owned();
    state.jump_to(&name);

    let mut harness = tree_harness(state);
    harness.run();

    assert!(
        harness.state().filter.is_empty(),
        "점프가 트리 필터를 풀지 않았다"
    );
    assert!(
        harness.query_by_label("name").is_some(),
        "점프한 행이 화면에 없다"
    );
}

// ---------------------------------------------------------------------------
// F11 — 같은 초에 두 번 내보내면 앞 파일을 덮어쓴다
// ---------------------------------------------------------------------------

#[test]
fn two_exports_in_the_same_second_keep_both_files() {
    let (fixture, _path) = Fixture::wz();
    let mut panel = SearchPanel {
        source: testkit::WZ_FILE_NAME.to_owned(),
        results: vec![SearchHit {
            name_path: "Mob.img/name".to_owned(),
            indices: vec![0, 1],
            type_name: "string".to_owned(),
            value: "달팽이".to_owned(),
        }],
        ..SearchPanel::default()
    };

    let mut written = Vec::new();
    for _ in 0..3 {
        written.push(
            panel
                .export(&fixture.dir, ExportFormat::Txt)
                .expect("내보내기"),
        );
    }

    let unique: std::collections::HashSet<&PathBuf> = written.iter().collect();
    assert_eq!(unique.len(), 3, "같은 이름으로 덮어썼다: {written:?}");
    for path in &written {
        assert!(path.is_file(), "{}", path.display());
    }
    let files = std::fs::read_dir(&fixture.dir)
        .expect("폴더")
        .filter_map(Result::ok)
        .filter(|entry| entry.file_name().to_string_lossy().starts_with("search-"))
        .count();
    assert_eq!(files, 3, "내보낸 파일 수가 다르다");
}
