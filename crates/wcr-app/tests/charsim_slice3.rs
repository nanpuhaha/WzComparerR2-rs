//! CharaSim Slice 3 통합 테스트 — EasyComparer(CHR-11)·일괄 내보내기(EXP-04/05)·카탈로그.
//!
//! * EasyComparer 탭은 실제 `egui_kittest`로 버튼을 눌러 A/B를 고정하고, 차이 목록이 화면에
//!   나오며 PNG 저장이 파일을 만드는지 본다.
//! * 일괄 내보내기는 진짜 워커 스레드를 돌려 파일이 만들어지는지 본다(UI 없이 진행률·오류).
//! * 카탈로그는 문자열 사전에서 이름을 찾아 트리로 점프하는지 본다.
//! * 교차 스킬 참조(`#[스킬ID]속성`)는 실제 문서 경로(`Skill/100.img/skill/...`)로 푼다.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use egui_kittest::Harness;
use kittest::Queryable as _;
use wcr_app::batch::BatchRequest;
use wcr_app::{
    AppState, BatchFilter, BatchSession, CatalogKind, CharaSimKind, CompareSide, NodePath,
};
use wcr_wz::testkit;

struct Fixture {
    dir: PathBuf,
}

impl Fixture {
    fn new(name: &str, bytes: &[u8]) -> (Self, PathBuf) {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let sequence = COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir =
            std::env::temp_dir().join(format!("wcr-slice3-{}-{sequence}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("임시 폴더");
        let path = dir.join(name);
        std::fs::write(&path, bytes).expect("픽스처 쓰기");
        (Self { dir }, path)
    }

    fn write(&self, relative: &str, bytes: &[u8]) -> PathBuf {
        let path = self.dir.join(relative);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).expect("상위 폴더");
        }
        std::fs::write(&path, bytes).expect("추가 픽스처 쓰기");
        path
    }

    fn join(&self, relative: &str) -> PathBuf {
        self.dir.join(relative)
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.dir).ok();
    }
}

fn expand_everything(state: &mut AppState) {
    state.expand_all();
    state.ensure_tree_rows();
    let images: Vec<NodePath> = state
        .tree
        .rows()
        .iter()
        .filter(|row| {
            state
                .document()
                .is_some_and(|document| document.is_image_node(&row.path))
        })
        .map(|row| row.path.clone())
        .collect();
    for path in images {
        state.toggle(&path);
    }
    while state.ensure_expanded_images() {}
    state.expand_all();
    state.ensure_tree_rows();
}

fn find_row(state: &AppState, name: &str) -> NodePath {
    state
        .tree
        .rows()
        .iter()
        .find(|row| row.label == name)
        .unwrap_or_else(|| panic!("{name} 행이 없다"))
        .path
        .clone()
}

fn wait_for_linker(state: &mut AppState, path: &std::path::Path) {
    state.charsim.ensure_linker(path);
    let deadline = Instant::now() + Duration::from_secs(60);
    while state.charsim.linker_loading() && Instant::now() < deadline {
        state.charsim.poll_linker();
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// 두 버전 장비 픽스처(`Cap.wz` + `String/String.wz`)를 연 상태.
fn gear_pair_state() -> (AppState, Fixture) {
    let (fixture, path) = Fixture::new("Cap.wz", &testkit::sample_gear_pair_wz_bytes());
    fixture.write("String/String.wz", &testkit::sample_string_eqp_wz_bytes());
    let mut state = AppState::empty();
    state.open_path(&path).expect("픽스처 열기");
    expand_everything(&mut state);
    wait_for_linker(&mut state, &path);
    (state, fixture)
}

fn easycompare_harness(state: AppState) -> Harness<'static, AppState> {
    let mut harness = Harness::builder()
        .with_size(egui::vec2(900.0, 900.0))
        .allow_missing_glyphs()
        .build_ui_state(
            |ui, state: &mut AppState| wcr_app::tabs::easycompare::show(ui, state),
            state,
        );
    harness.run();
    harness
}

#[test]
fn easycompare_captures_two_versions_and_shows_the_diff() {
    let (mut state, _fixture) = gear_pair_state();
    let old = find_row(&state, "01002000.img");
    state.select(&old);
    state.compare_capture(CompareSide::Left).expect("A 고정");
    let new = find_row(&state, "01002010.img");
    state.select(&new);
    state.compare_capture(CompareSide::Right).expect("B 고정");

    let mut harness = easycompare_harness(state);
    harness.run();

    // 화면: 차이 목록과 패널이 있다.
    assert!(
        harness.query_by_label("~ 공격력: 7 → 9 (+2)").is_some(),
        "증가 줄이 화면에 없다"
    );
    assert!(
        harness.query_by_label("~ STR: 3 → 5 (+2)").is_some(),
        "STR 증가 줄이 화면에 없다"
    );
    assert!(
        harness.query_by_label("~ tuc: 7 → 6 (-1)").is_some(),
        "감소 줄이 화면에 없다"
    );

    let state = harness.state();
    let diff = state.easycompare.diff.as_ref().expect("차이");
    assert_eq!(diff.kind, wcr_core::compare::CharaKind::Gear);
    assert_eq!(
        diff.find("incPAD").map(|field| field.kind),
        Some(wcr_core::compare::ChangeKind::Increased)
    );
    let preview = state.easycompare.preview.as_ref().expect("패널");
    assert!(preview.width > 0 && preview.height > 0);

    // PNG 저장은 파일을 만든다.
    let mut state = harness.into_state();
    let target = state.export_compare_png().expect("비교 PNG 저장");
    assert!(target.is_file(), "{}가 없다", target.display());
}

#[test]
fn easycompare_buttons_are_labelled_and_clear_works() {
    let (mut state, _fixture) = gear_pair_state();
    let old = find_row(&state, "01002000.img");
    state.select(&old);
    let mut harness = easycompare_harness(state);
    harness.run();

    harness.get_by_label("A(구버전)로 고정").click();
    harness.run();
    assert!(
        harness.state().easycompare.left.is_some(),
        "A 버튼이 스냅샷을 만들지 않았다"
    );
    harness.get_by_label("A ↔ B").click();
    harness.run();
    assert!(
        harness.state().easycompare.right.is_some(),
        "A↔B가 오른쪽으로 옮기지 않았다"
    );
    harness.get_by_label("비교 비우기").click();
    harness.run();
    let state = harness.state();
    assert!(state.easycompare.left.is_none() && state.easycompare.right.is_none());
}

#[test]
fn catalog_lists_names_and_jumps_to_the_model_node() {
    let (mut state, _fixture) = gear_pair_state();
    state.set_catalog_kind(CatalogKind::Gear);
    state.refresh_catalog();
    assert!(
        !state.catalog.entries.is_empty(),
        "카탈로그가 비었다: {}",
        state.catalog.status
    );
    assert!(
        state
            .catalog
            .entries
            .iter()
            .any(|entry| entry.name == "빨간 모자" && entry.id == 1_002_000),
        "빨간 모자가 없다: {:?}",
        state.catalog.entries
    );

    state
        .catalog_jump(CharaSimKind::Gear, 1_002_000)
        .expect("트리 이동");
    let selected = state.selected.clone().expect("선택");
    assert!(
        selected.key().contains("01002000.img"),
        "01002000.img로 가지 않았다: {}",
        selected.display()
    );

    let mut harness = Harness::builder()
        .with_size(egui::vec2(900.0, 700.0))
        .allow_missing_glyphs()
        .build_ui_state(
            |ui, state: &mut AppState| wcr_app::tabs::catalog::show(ui, state),
            state,
        );
    harness.run();
    assert!(
        harness.query_by_label("카탈로그 이름 필터").is_some(),
        "이름 필터의 접근성 이름이 없다"
    );
    assert!(
        harness.query_by_label("1002000 미리보기").is_some(),
        "항목 미리보기 버튼이 없다"
    );
}

#[test]
fn batch_tab_widgets_are_labelled() {
    let (state, _fixture) = gear_pair_state();
    let mut harness = Harness::builder()
        .with_size(egui::vec2(900.0, 700.0))
        .allow_missing_glyphs()
        .build_ui_state(
            |ui, state: &mut AppState| wcr_app::tabs::batch::show(ui, state),
            state,
        );
    harness.run();
    for label in [
        "내보낼 종류",
        "내보낼 폴더 접두",
        "최대 카드 수 입력",
        "내보내기 시작",
    ] {
        assert!(
            harness.query_by_label(label).is_some(),
            "'{label}' 위젯의 접근성 이름이 없다"
        );
    }
}

/// 취소·`max_items` 상한으로 멈춘 작업은 전량 처리한 것처럼 보이면 안 된다(Minor 2).
#[test]
fn batch_tab_reports_processed_not_total_when_the_run_stopped_early() {
    let (mut state, _fixture) = gear_pair_state();
    state.batch.progress = (1, 3, 1, 0);
    let mut harness = Harness::builder()
        .with_size(egui::vec2(900.0, 700.0))
        .allow_missing_glyphs()
        .build_ui_state(
            |ui, state: &mut AppState| wcr_app::tabs::batch::show(ui, state),
            state,
        );
    harness.run();
    assert!(
        harness
            .query_by_label("마지막 작업: 처리 1/3 · 저장 1 · 오류 0")
            .is_some(),
        "완료 문구가 실제 처리 수를 쓰지 않는다"
    );
    assert!(
        harness
            .query_by_label("마지막 작업: 처리 3/3 · 저장 1 · 오류 0")
            .is_none(),
        "남은 이미지를 처리한 것처럼 보인다"
    );
}

#[test]
fn catalog_locates_items_inside_category_images_and_skills_inside_skill_images() {
    // 아이템 배포 구조: `0200.img/02000000`(분류 이미지 안쪽 노드).
    let (fixture, path) = Fixture::new("Etc.wz", &testkit::sample_item_wz_bytes());
    let document = wcr_app::Document::open(&path).expect("아이템 픽스처");
    let located = wcr_app::catalog::locate(&document, CharaSimKind::Item, 2_000_000)
        .expect("0200.img/02000000");
    assert_eq!(located.name_path(), "0200.img/02000000");
    let _ = fixture;

    // 스킬 배포 구조: `100.img/skill/1001002`.
    let (fixture, path) = Fixture::new("Skill.wz", &testkit::sample_skill_cross_wz_bytes());
    let document = wcr_app::Document::open(&path).expect("스킬 픽스처");
    let located = wcr_app::catalog::locate(&document, CharaSimKind::Skill, 1_001_002)
        .expect("100.img/skill/1001002");
    assert_eq!(located.name_path(), "100.img/skill/1001002");
    // 없는 ID는 넘겨짚지 않는다.
    assert!(wcr_app::catalog::locate(&document, CharaSimKind::Skill, 9_999_999).is_none());
    let _ = fixture;
}

#[test]
fn batch_export_writes_pngs_for_every_gear_and_reports_progress() {
    let (fixture, path) = Fixture::new("Cap.wz", &testkit::sample_gear_pair_wz_bytes());
    fixture.write("String/String.wz", &testkit::sample_string_eqp_wz_bytes());
    let output = fixture.join("out");
    let session = BatchSession::spawn(BatchRequest {
        document: path,
        folder: String::new(),
        filter: BatchFilter::Gear,
        output: output.clone(),
        max_items: 10,
    })
    .expect("배치 시작");

    let deadline = Instant::now() + Duration::from_secs(120);
    let mut done = None;
    while Instant::now() < deadline {
        if let Some(result) = session.poll() {
            done = Some(result);
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    let done = done.expect("배치가 끝나지 않았다").expect("배치 실패");
    assert!(done.written >= 2, "저장 {}건", done.written);
    assert_eq!(done.error_count, 0, "오류: {:?}", done.errors);
    let (processed, total, written, _) = session.progress().snapshot();
    assert_eq!(processed, total);
    assert_eq!(written, done.written);

    let mut pngs = 0;
    for folder in [
        output.join("gear").join("gear"),
        output.join("gear"),
        output.clone(),
    ] {
        if let Ok(entries) = std::fs::read_dir(&folder) {
            pngs += entries
                .filter_map(Result::ok)
                .filter(|entry| entry.path().extension().is_some_and(|ext| ext == "png"))
                .count();
        }
    }
    assert!(
        pngs >= 2,
        "PNG가 없다 (찾은 수: {pngs}, 폴더: {})",
        output.display()
    );
}

#[test]
fn batch_export_cancels_without_losing_written_files() {
    let (fixture, path) = Fixture::new("Cap.wz", &testkit::sample_gear_pair_wz_bytes());
    fixture.write("String/String.wz", &testkit::sample_string_eqp_wz_bytes());
    let session = BatchSession::spawn(BatchRequest {
        document: path,
        folder: String::new(),
        filter: BatchFilter::All,
        output: fixture.join("cancel-out"),
        max_items: 10,
    })
    .expect("배치 시작");
    session.cancel();
    let deadline = Instant::now() + Duration::from_secs(60);
    let mut done = None;
    while Instant::now() < deadline {
        if let Some(result) = session.poll() {
            done = Some(result);
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    let done = done.expect("취소가 끝나지 않았다").expect("배치 실패");
    assert!(
        done.cancelled || done.written >= 1,
        "취소 결과가 이상하다: {done:?}"
    );
}

#[test]
fn cross_skill_reference_is_resolved_from_the_document() {
    let (fixture, path) = Fixture::new("Skill.wz", &testkit::sample_skill_cross_wz_bytes());
    fixture.write(
        "String/String.wz",
        &testkit::sample_string_skill_cross_wz_bytes(),
    );
    let mut state = AppState::empty();
    state.open_path(&path).expect("스킬 픽스처 열기");
    expand_everything(&mut state);
    wait_for_linker(&mut state, &path);
    let skill = find_row(&state, "1001003");
    state.select(&skill);
    let context = egui::Context::default();
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        state.refresh_charsim(&context);
        if let Some(preview) = state.charsim.preview.as_ref() {
            assert!(
                preview.plain.contains("공격력 5 증가"),
                "참조가 풀리지 않았다:\n{}",
                preview.plain
            );
            assert!(
                !preview.plain.contains("[1001002]"),
                "원문 참조가 남았다:\n{}",
                preview.plain
            );
            break;
        }
        assert!(
            Instant::now() < deadline,
            "카드가 나오지 않았다: {:?} / {:?}",
            state.charsim.error,
            state.charsim.linker_error
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(state.charsim.cross_refs, 1, "참조를 하나 풀어야 한다");
}

#[test]
fn linked_mob_portrait_uses_the_linked_image() {
    // `info/link`만 있는 몹은 연결된 몹의 그림을 써야 한다(원본 `Mob.CreateFromNode`).
    let (fixture, path) = Fixture::new("Mob.wz", &testkit::sample_mob_link_wz_bytes());
    let mut state = AppState::empty();
    state.open_path(&path).expect("몹 픽스처 열기");
    expand_everything(&mut state);
    let mob = find_row(&state, "0100100.img");
    state.select(&mob);
    let context = egui::Context::default();
    let deadline = Instant::now() + Duration::from_secs(30);
    while state.charsim.preview.is_none() {
        state.refresh_charsim(&context);
        assert!(
            Instant::now() < deadline,
            "카드가 나오지 않았다: {:?}",
            state.charsim.error
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    let plain = state.charsim.preview.as_ref().expect("카드").plain.clone();
    assert!(
        plain.contains("[그림:"),
        "연결된 몹의 그림이 카드에 없다:\n{plain}"
    );
    let _ = fixture;
}

/// 교차 참조(`#[스킬ID]속성`)는 원본 `SkillPropertyResolver.TryResolve`처럼
/// **참조 스킬의 마스터 레벨**로 계산하고, 자기 참조만 지금 레벨을 쓴다.
#[test]
fn cross_skill_reference_uses_the_referenced_master_level() {
    let (fixture, path) = Fixture::new("Skill.wz", &testkit::sample_skill_cross_levels_wz_bytes());
    fixture.write(
        "String/String.wz",
        &testkit::sample_string_skill_cross_levels_wz_bytes(),
    );
    let mut state = AppState::empty();
    state.open_path(&path).expect("스킬 픽스처 열기");
    expand_everything(&mut state);
    wait_for_linker(&mut state, &path);
    let skill = find_row(&state, "1001003");
    state.select(&skill);
    state.charsim.skill_level_chosen = true;
    state.charsim.skill_level = 10;
    let context = egui::Context::default();
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        state.refresh_charsim(&context);
        if let Some(preview) = state.charsim.preview.as_ref() {
            // 참조 대상(1001002)의 마스터 레벨 값 = 32, 자기 참조(1001003)의 10레벨 값 = 7.
            assert!(
                preview.plain.contains("남 32 / 자기 7 증가"),
                "교차 참조가 원본과 다른 레벨로 계산됐다:\n{}",
                preview.plain
            );
            break;
        }
        assert!(
            Instant::now() < deadline,
            "카드가 나오지 않았다: {:?} / {:?}",
            state.charsim.error,
            state.charsim.linker_error
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// 한글 폰트가 없으면 카드·비교 PNG의 글자가 네모가 된다 — 비교·배치 탭이 그 사실을 알려야 한다.
#[test]
fn compare_and_batch_tabs_warn_when_the_korean_font_is_missing() {
    let missing = "시스템에 한글 폰트가 없다";

    let (mut easy_state, _fixture) = gear_pair_state();
    // 탭이 `ensure_font`를 부른다(Minor 4) — 먼저 한 번 돌려 두고 오류를 넣는다
    // (환경 폰트 유무와 무관하게, 그리고 탭이 다시 읽어 덮어쓰지 않게).
    easy_state.charsim.ensure_font();
    easy_state.charsim.font_error = Some(missing.to_owned());
    let mut easy = Harness::builder()
        .with_size(egui::vec2(900.0, 700.0))
        .allow_missing_glyphs()
        .build_ui_state(
            |ui, state: &mut AppState| wcr_app::tabs::easycompare::show(ui, state),
            easy_state,
        );
    easy.run();
    assert!(
        easy.query_by_label(&format!(
            "한글 폰트를 읽지 못했다 — 글자가 네모로 보인다: {missing}"
        ))
        .is_some(),
        "비교 탭에 폰트 경고가 없다"
    );
    assert!(
        easy.state().charsim.font_checked(),
        "비교 탭이 A/B를 고정하기 전에 폰트를 먼저 확인해야 한다"
    );

    // 아무 것도 넣지 않은 새 상태로도 탭이 폰트를 먼저 확인한다(Minor 4 — `tabs/batch.rs`와 같게).
    let (fresh, _fixture) = gear_pair_state();
    assert!(!fresh.charsim.font_checked());
    let mut fresh = Harness::builder()
        .with_size(egui::vec2(900.0, 700.0))
        .allow_missing_glyphs()
        .build_ui_state(
            |ui, state: &mut AppState| wcr_app::tabs::easycompare::show(ui, state),
            fresh,
        );
    fresh.run();
    assert!(
        fresh.state().charsim.font_checked(),
        "비교 탭이 폰트를 확인하지 않았다"
    );

    let (mut batch_state, _fixture) = gear_pair_state();
    // 탭이 `ensure_font`를 부르므로 먼저 한 번 돌려 두고 오류를 넣는다(환경 폰트 유무와 무관하게 검사).
    batch_state.charsim.ensure_font();
    batch_state.charsim.font_error = Some(missing.to_owned());
    let mut batch = Harness::builder()
        .with_size(egui::vec2(900.0, 700.0))
        .allow_missing_glyphs()
        .build_ui_state(
            |ui, state: &mut AppState| wcr_app::tabs::batch::show(ui, state),
            batch_state,
        );
    batch.run();
    assert!(
        batch
            .query_by_label(&format!(
                "한글 폰트를 읽지 못했다 — PNG 글자가 네모가 된다: {missing}"
            ))
            .is_some(),
        "배치 탭에 폰트 경고가 없다"
    );
}

/// EXP-05 회귀: 스킬은 카테고리 이미지 안 `skill/<ID>`(2단계)에 있으므로 일괄 내보내기가 그
/// 경로를 따라가야 한다. 예전에는 1단계 숫자 자식만 봐서 카드를 0장 저장했다(리뷰 Major 1).
#[test]
fn batch_export_writes_pngs_for_every_skill() {
    let (fixture, path) = Fixture::new("Skill.wz", &testkit::sample_skill_cross_wz_bytes());
    fixture.write(
        "String/String.wz",
        &testkit::sample_string_skill_cross_wz_bytes(),
    );
    let output = fixture.join("skill-out");
    let session = BatchSession::spawn(BatchRequest {
        document: path,
        folder: String::new(),
        filter: BatchFilter::Skill,
        output: output.clone(),
        max_items: 10,
    })
    .expect("배치 시작");

    let deadline = Instant::now() + Duration::from_secs(120);
    let mut done = None;
    while Instant::now() < deadline {
        if let Some(result) = session.poll() {
            done = Some(result);
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    let done = done.expect("배치가 끝나지 않았다").expect("배치 실패");
    assert!(done.written >= 2, "저장 {}건 ({done:?})", done.written);
    assert_eq!(done.error_count, 0, "오류: {:?}", done.errors);
    assert!(done.skipped <= 1, "건너뜀: {}", done.skipped);

    let mut pngs = 0;
    for folder in [output.join("skill"), output.clone()] {
        if let Ok(entries) = std::fs::read_dir(&folder) {
            pngs += entries
                .filter_map(Result::ok)
                .filter(|entry| entry.path().extension().is_some_and(|ext| ext == "png"))
                .count();
        }
    }
    assert!(
        pngs >= 2,
        "PNG가 없다 (찾은 수: {pngs}, 폴더: {})",
        output.display()
    );
}
