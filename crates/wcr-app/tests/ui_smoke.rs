//! `egui_kittest` UI 테스트.
//!
//! 이 파일이 `cargo xtask verify-ui`의 본체다. 합성 WZ/MS(`wcr_wz::testkit`, feature `fixtures`)를
//! 임시 폴더에 쓰고, **실제 열기 경로**(`WzPackage::open`/`MsFile::open`)로 앱 상태를 채운 뒤
//! 사용자가 하는 그대로 — 트리를 펼치고, 노드를 클릭하고 — 검증한다.
//!
//! 게임 자산은 쓰지 않는다. 모든 픽스처는 `wcr-wz`의 합성 빌더가 만든 바이트다.
//!
//! `Harness`는 기본값이 "입력 위젯에 접근성 이름이 없으면 패닉"이다.
//! egui_dock 내부 위젯(탭 핸들·분할 바)은 우리 코드가 아니므로 앱 전체 테스트에서만 접근성 검사를
//! 끄고, 우리 패널만 띄우는 테스트에서는 켜 둔 채로 `unnamed_widgets()`가 비었는지 확인한다.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use egui_kittest::Harness;
use kittest::Queryable as _;
use wcr_app::{AppState, DocumentKind, NodePath, Settings, WcrApp};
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
        let dir = std::env::temp_dir().join(format!("wcr-ui-{}-{sequence}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("임시 폴더");
        let path = dir.join(name);
        std::fs::write(&path, bytes).expect("픽스처 쓰기");
        (Self { dir }, path)
    }

    fn wz() -> (Self, PathBuf) {
        Self::new(testkit::WZ_FILE_NAME, &testkit::sample_wz_bytes())
    }

    fn ms() -> (Self, PathBuf) {
        Self::new(testkit::MS_FILE_NAME, &testkit::sample_ms_bytes())
    }

    /// 같은 폴더에 파일을 하나 더 쓴다(`String.wz` 짝 등).
    fn write(&self, name: &str, bytes: &[u8]) -> PathBuf {
        let path = self.dir.join(name);
        std::fs::write(&path, bytes).expect("추가 픽스처 쓰기");
        path
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.dir).ok();
    }
}

// ---------------------------------------------------------------------------
// 하네스
// ---------------------------------------------------------------------------

/// 앱 전체(메뉴 + 도구 모음 + 도킹 + 상태 표시줄)를 띄우는 하네스.
fn app_harness(path: Option<&std::path::Path>) -> Harness<'static, WcrApp> {
    let mut app = WcrApp::demo();
    if let Some(path) = path {
        app.open_path(path).expect("픽스처 열기");
    }
    app_harness_with(app)
}

fn app_harness_with(app: WcrApp) -> Harness<'static, WcrApp> {
    Harness::builder()
        .with_size(egui::vec2(1400.0, 1200.0))
        // 테스트 환경에는 시스템 폰트가 없다(한글·이모지 글리프 없음).
        .allow_missing_glyphs()
        // egui_dock의 내부 위젯(탭 드래그 핸들, 분할 바)은 우리 코드가 아니다.
        .with_accessibility_check(false)
        .build_ui_state(|ui, app: &mut WcrApp| app.ui_all(ui), app)
}

/// 상태만 들고 앱 상태를 미리 채운다(클릭 전 준비).
fn state_with(path: Option<&std::path::Path>) -> AppState {
    let mut state = AppState::empty();
    if let Some(path) = path {
        state.open_path(path).expect("픽스처 열기");
    }
    state
}

/// 픽스처 트리를 **이미지 안쪽까지** 펼친다(잎 노드를 클릭하는 테스트의 준비).
///
/// 앱의 `모두 펼치기`는 거대한 파일에서 창이 멈추지 않도록 **이미지를 열지 않는다**(ADR 0012).
/// 합성 픽스처(이미지 몇 개)에서는 여기서 이미지를 하나씩 펼쳐 예전과 같은 화면을 만든다.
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
    // 한 프레임 상한(8개)에 걸린 나머지가 있으면 끝까지 연다.
    while state.ensure_expanded_images() {}
    state.ensure_tree_rows();
}

// ---------------------------------------------------------------------------
// 셸: 레이아웃·도구 모음
// ---------------------------------------------------------------------------

#[test]
fn dock_layout_exposes_named_panels() {
    let mut harness = app_harness(None);
    harness.run();

    // 네 패널의 제목이 접근성 트리에 있다(탭 버튼과 패널 제목이 같은 문자열이라 중복을 허용한다).
    for title in ["WZ 트리", "뷰어", "CharaSim", "프로퍼티", "비교"] {
        assert!(
            harness.query_all_by_label(title).next().is_some(),
            "{title} 라벨이 접근성 트리에 없다"
        );
    }
    assert!(harness.state().dock().main_surface().iter().count() >= 4);
}

#[test]
fn opening_document_from_path_field_replaces_start_screen() {
    let (_fixture, path) = Fixture::wz();
    let mut harness = app_harness(None);
    harness.run();

    assert!(harness.query_by_label("문서를 열지 않았습니다.").is_some());

    harness.state_mut().state_mut().open_path_input = path.display().to_string();
    harness.get_by_label("열기").click();
    harness.run();

    assert!(
        harness.state().status().contains("열림"),
        "{}",
        harness.state().status()
    );
    assert!(harness.state().state().document().is_some());
    // 루트가 선택되고 루트 이름이 트리/프로퍼티에 보인다.
    assert!(
        harness
            .query_all_by_label(testkit::WZ_FILE_NAME)
            .next()
            .is_some(),
        "루트 이름이 화면에 없다"
    );
}

#[test]
fn folder_open_shows_package_warnings() {
    let (_fixture, wz_path) = Fixture::wz();
    let folder = wz_path.parent().expect("픽스처 폴더").to_path_buf();
    // 엔트리 WZ의 빈 디렉터리(`Empty`)에 깨진 하위 세트를 두면 폴더 로더가 경고를 남긴다.
    let broken = folder.join("Empty");
    std::fs::create_dir_all(&broken).expect("하위 폴더");
    std::fs::write(broken.join("Empty.wz"), b"not a wz").expect("깨진 하위 세트");

    let mut app = WcrApp::demo();
    app.open_path(&folder).expect("폴더 열기");
    assert!(!app.state().warnings().is_empty(), "경고가 있어야 한다");

    let mut harness = app_harness_with(app);
    harness.run();

    assert!(
        harness
            .query_all_by_label_contains("패키지 경고")
            .next()
            .is_some(),
        "경고 접이식 항목이 트리에 없다"
    );
}

#[test]
fn compare_button_without_an_old_document_explains_what_is_missing() {
    let (_fixture, path) = Fixture::wz();
    let mut harness = app_harness(Some(&path));
    harness.run();
    assert!(harness.state().differences().is_empty());

    // 구버전 문서를 고르지 않으면 무엇을 해야 하는지 상태 줄에 남는다(더미 비교 없음).
    harness.get_by_label("비교 실행").click();
    harness.run();
    assert!(
        harness.state().status().contains("구버전"),
        "상태: {}",
        harness.state().status()
    );
    assert!(harness.state().differences().is_empty());
}

// ---------------------------------------------------------------------------
// 트리: 펼치기·선택·중복 이름·검색
// ---------------------------------------------------------------------------

#[test]
fn expanding_image_node_reveals_inner_nodes() {
    let (_fixture, path) = Fixture::wz();
    let mut harness = app_harness(Some(&path));
    harness.run();

    // 펼치기 전: 이미지 안쪽은 트리에 없다.
    assert!(harness.query_by_label("name").is_none());

    harness.get_by_label("Mob.img 펼치기").click();
    harness.run();

    assert!(harness.query_by_label("name").is_some());
    assert!(
        harness
            .state()
            .state()
            .expanded
            .iter()
            .any(|node| { node.display() == "Mob.img" })
    );
}

#[test]
fn clicking_leaf_selects_that_path_and_properties_show_it() {
    let (_fixture, path) = Fixture::wz();
    let mut harness = app_harness(Some(&path));
    expand_everything(harness.state_mut().state_mut());
    harness.run();

    harness.get_by_label("link").click();
    harness.run();

    let selected = harness.state().selected_path().expect("선택된 경로");
    assert!(selected.starts_with("Mob.img/"), "{selected}");
    assert!(selected.ends_with("/link"), "{selected}");
    assert!(harness.state().status().contains("선택:"));
}

#[test]
fn duplicate_names_are_selectable_separately() {
    let (_fixture, path) = Fixture::wz();
    let mut harness = app_harness(Some(&path));
    expand_everything(harness.state_mut().state_mut());
    harness.run();

    harness.get_by_label("dup [0]").click();
    harness.run();
    let first = harness
        .state_mut()
        .state_mut()
        .selection_info()
        .expect("첫 dup");
    let first_key = harness.state().selected().expect("선택").key();

    harness.get_by_label("dup [3]").click();
    harness.run();
    let second = harness
        .state_mut()
        .state_mut()
        .selection_info()
        .expect("둘째 dup");
    let second_key = harness.state().selected().expect("선택").key();

    assert_ne!(first_key, second_key);
    assert_ne!(first.summary, second.summary);
    assert!(second.rows.iter().any(|(key, _)| key == "중복 이름"));
}

#[test]
fn filter_hides_nodes_that_do_not_match() {
    let (_fixture, path) = Fixture::wz();
    let mut harness = app_harness(Some(&path));
    harness.run();
    assert!(harness.query_by_label("Broken.img").is_some());

    harness.state_mut().state_mut().filter = "mob".to_owned();
    harness.run();

    // 이름이 일치하는 Mob.img만 남고, 나머지 최상위 행은 사라진다.
    assert!(harness.query_by_label("Mob.img").is_some());
    assert!(harness.query_by_label("Broken.img").is_none());
    assert!(harness.query_by_label("Empty").is_none());

    // 검색어를 지우면 다시 보인다.
    harness.state_mut().state_mut().filter.clear();
    harness.run();
    assert!(harness.query_by_label("Broken.img").is_some());
}

// ---------------------------------------------------------------------------
// 미리보기: 캔버스·UOL·사운드·이미지 오류
// ---------------------------------------------------------------------------

#[test]
fn canvas_selection_builds_texture_and_shows_dimensions() {
    let (_fixture, path) = Fixture::wz();
    let mut harness = app_harness(Some(&path));
    expand_everything(harness.state_mut().state_mut());
    harness.run();

    harness.get_by_label("icon").click();
    harness.run();

    let preview = harness
        .state()
        .state()
        .preview
        .ready()
        .expect("미리보기 텍스처가 만들어져야 한다");
    assert_eq!((preview.width, preview.height), (8, 8));
    assert!(harness.state().state().preview.error().is_none());
    // 뷰어에 치수 메타데이터가 보인다.
    assert!(
        harness
            .query_all_by_label("캔버스 8 × 8 · 표시 ×8")
            .next()
            .is_some(),
        "뷰어에 캔버스 치수 라벨이 없다"
    );
}

#[test]
fn uol_node_shows_target_and_value_in_viewer() {
    let (_fixture, path) = Fixture::wz();
    let mut harness = app_harness(Some(&path));
    expand_everything(harness.state_mut().state_mut());
    harness.run();

    harness.get_by_label("toItem").click();
    harness.run();

    let info = harness
        .state_mut()
        .state_mut()
        .selection_info()
        .expect("UOL 정보");
    let uol = info.uol.clone().expect("UOL 해석");
    assert!(!uol.escaped);
    assert!(
        uol.target
            .as_deref()
            .is_some_and(|target| target.contains("Item.img/dup")),
        "{uol:?}"
    );
    assert!(
        harness.query_all_by_label("대상 값: 9").next().is_some(),
        "뷰어에 대상 값이 보이지 않는다"
    );
}

#[test]
fn escaped_uol_is_reported_as_outside_tree() {
    let (_fixture, path) = Fixture::wz();
    let mut harness = app_harness(Some(&path));
    expand_everything(harness.state_mut().state_mut());
    harness.run();

    harness.get_by_label("out").click();
    harness.run();

    let info = harness
        .state_mut()
        .state_mut()
        .selection_info()
        .expect("UOL 정보");
    assert!(info.uol.expect("UOL").escaped);
    assert!(
        harness
            .query_all_by_label(
                "트리 밖 참조 — 이미지·패키지 경계를 벗어나 이 문서에서는 더 따라가지 않는다"
            )
            .next()
            .is_some(),
        "트리 밖 참조 안내가 보이지 않는다"
    );
}

#[test]
fn sound_node_exports_file_from_viewer() {
    let (_fixture, path) = Fixture::wz();
    let mut harness = app_harness(Some(&path));
    {
        let state = harness.state_mut().state_mut();
        state.export_dir = path.parent().expect("parent").join("export");
        expand_everything(state);
    }
    harness.run();

    harness.get_by_label("sfx").click();
    harness.run();
    assert!(harness.query_by_label("사운드 내보내기").is_some());

    harness.get_by_label("사운드 내보내기").click();
    harness.run();

    let written = harness
        .state()
        .state()
        .last_export
        .clone()
        .expect("내보낸 파일");
    assert!(written.is_file(), "{}", written.display());
    assert!(written.extension().is_some_and(|ext| ext == "wav"));
}

#[test]
fn video_node_shows_mcv_header_in_properties() {
    let (_fixture, path) = Fixture::new("Video.wz", &testkit::sample_video_wz_bytes());
    let mut harness = app_harness(Some(&path));
    expand_everything(harness.state_mut().state_mut());
    harness.run();

    harness.get_by_label("clip").click();
    harness.run();

    let info = harness
        .state_mut()
        .state_mut()
        .selection_info()
        .expect("선택 정보");
    let row = |key: &str| {
        info.rows
            .iter()
            .find(|(name, _)| name == key)
            .map(|(_, value)| value.clone())
    };
    assert_eq!(row("코덱").as_deref(), Some("VP90"));
    assert_eq!(row("크기").as_deref(), Some("64 × 48"));
    assert_eq!(row("프레임").as_deref(), Some("3"));
    assert_eq!(
        row("MCV 플래그").as_deref(),
        Some("AlphaMap, PerFrameDelay")
    );
    assert_eq!(row("재생 시간").as_deref(), Some("300ms"));
    assert_eq!(row("첫 프레임 지연").as_deref(), Some("120ms"));
    // 프로퍼티 패널에 실제로 보인다.
    assert!(
        harness.query_by_label("VP90").is_some(),
        "코덱 줄이 보이지 않는다"
    );
    assert!(harness.query_by_label("AlphaMap, PerFrameDelay").is_some());

    // 서명이 틀린 블록은 그 노드에만 오류 줄이 붙고 앱은 멈추지 않는다.
    harness.get_by_label("broken").click();
    harness.run();
    let info = harness
        .state_mut()
        .state_mut()
        .selection_info()
        .expect("선택 정보");
    let mcv = info
        .rows
        .iter()
        .find(|(name, _)| name == "MCV")
        .map(|(_, value)| value.clone())
        .expect("MCV 오류 줄");
    assert!(
        mcv.starts_with("읽지 못함") && mcv.contains("서명"),
        "{mcv}"
    );
    assert!(!info.rows.iter().any(|(name, _)| name == "코덱"));
}

#[test]
fn broken_image_shows_error_only_for_that_node() {
    let (_fixture, path) = Fixture::wz();
    let mut harness = app_harness(Some(&path));
    harness.run();

    harness.get_by_label("Broken.img 펼치기").click();
    harness.run();

    let info = harness.state_mut().state_mut().selection_info();
    assert!(
        info.is_none_or(|info| info.image_error.is_none()),
        "클릭 전에는 선택 노드가 루트다"
    );
    assert!(
        harness
            .query_by_label_contains("이미지를 열지 못했다")
            .is_some(),
        "깨진 이미지 행에 오류 안내가 없다"
    );

    // 다른 이미지는 여전히 정상으로 열린다.
    harness.get_by_label("Mob.img 펼치기").click();
    harness.run();
    assert!(harness.query_by_label("name").is_some());
}

// ---------------------------------------------------------------------------
// MS 문서
// ---------------------------------------------------------------------------

#[test]
fn ms_document_expands_images_and_previews_canvas() {
    let (_fixture, path) = Fixture::ms();
    let mut harness = app_harness(Some(&path));
    harness.run();

    assert!(harness.state().status().contains("MS"));

    harness.get_by_label("Mob 펼치기").click();
    harness.run();
    harness.get_by_label("0100000.img 펼치기").click();
    harness.run();
    harness.get_by_label("icon").click();
    harness.run();

    let preview = harness
        .state()
        .state()
        .preview
        .ready()
        .expect("MS 캔버스 미리보기");
    assert_eq!((preview.width, preview.height), (4, 4));

    // MS 이미지 안 UOL도 풀린다.
    harness.get_by_label("link").click();
    harness.run();
    let info = harness
        .state_mut()
        .state_mut()
        .selection_info()
        .expect("MS UOL");
    let target = info
        .uol
        .as_ref()
        .and_then(|uol| uol.target.as_deref())
        .unwrap_or_default()
        .to_owned();
    assert!(target.contains("0100001.img/id"), "{info:?}");
}

// ---------------------------------------------------------------------------
// 우리 위젯만(도킹 없이) 접근성 검사를 켠 상태
// ---------------------------------------------------------------------------

#[test]
fn wz_tree_panel_has_no_unnamed_inputs() {
    let (_fixture, path) = Fixture::wz();
    let mut state = state_with(Some(&path));
    expand_everything(&mut state);

    let mut harness = Harness::builder()
        .with_size(egui::vec2(900.0, 900.0))
        .allow_missing_glyphs()
        .build_ui_state(
            |ui, state: &mut AppState| wcr_app::tabs::wz_tree::show(ui, state),
            state,
        );

    harness.run();
    assert!(
        harness.unnamed_widgets().is_empty(),
        "{:?}",
        harness.unnamed_widgets()
    );
}

#[test]
fn properties_and_viewer_panels_have_no_unnamed_inputs() {
    let (_fixture, path) = Fixture::wz();
    let state = state_with(Some(&path));

    let mut harness = Harness::builder()
        .with_size(egui::vec2(900.0, 900.0))
        .allow_missing_glyphs()
        .build_ui_state(
            |ui, state: &mut AppState| {
                wcr_app::tabs::wz_tree::show(ui, state);
                wcr_app::tabs::properties::show(ui, state);
                wcr_app::tabs::viewer::show(ui, state);
            },
            state,
        );
    harness.run();
    assert!(harness.unnamed_widgets().is_empty());

    // 캔버스를 선택한 상태에서도 이름 없는 입력이 없다.
    harness.get_by_label("Mob.img 펼치기").click();
    harness.run();
    harness.get_by_label("icon").click();
    harness.run();
    assert!(harness.unnamed_widgets().is_empty());
    assert!(harness.state().preview.is_ready());
}

#[test]
fn compare_panel_has_no_unnamed_inputs() {
    let (_fixture, path) = Fixture::wz();
    let mut harness = Harness::builder()
        .with_size(egui::vec2(900.0, 700.0))
        .allow_missing_glyphs()
        .build_ui_state(
            |ui, state: &mut AppState| wcr_app::tabs::compare::show(ui, state),
            state_with(Some(&path)),
        );

    harness.run();
    assert!(
        harness.unnamed_widgets().is_empty(),
        "접힌 상태: {:?}",
        harness.unnamed_widgets()
    );

    // `옵션`을 펼친 뒤에도 입력 위젯(PNG 비교 콤보·추가 CSS)에 이름이 있어야 한다.
    harness.get_by_label("옵션").click();
    harness.run();
    assert!(
        harness.unnamed_widgets().is_empty(),
        "옵션을 펼친 뒤: {:?}",
        harness.unnamed_widgets()
    );
    assert!(
        harness.query_by_label("PNG 비교 방식").is_some(),
        "PNG 비교 콤보에 접근성 이름이 없다"
    );

    // 구버전을 고르기 전에는 무엇이 빠졌는지 그대로 알려 준다.
    harness.get_by_label("차이 계산").click();
    harness.run();
    assert!(
        harness.state().status.contains("구버전"),
        "상태: {}",
        harness.state().status
    );
}

// ---------------------------------------------------------------------------
// APP-02: 파일/폴더 대화상자 · 최근 문서 · 설정 복원
// ---------------------------------------------------------------------------

#[test]
fn file_dialog_opens_a_wz_from_the_toolbar() {
    let (_fixture, path) = Fixture::wz();
    let mut harness = app_harness(None);
    // 대화상자는 "지금 문서 → 최근 문서 → 현재 폴더" 순으로 시작 위치를 고른다.
    harness.state_mut().state_mut().settings.recent = vec![path.clone()];
    harness.run();

    harness.get_by_label("파일 열기…").click();
    harness.run();
    assert!(
        harness.state().state().dialog.is_open(),
        "대화상자가 열려야 한다"
    );
    assert_eq!(
        harness.state().state().dialog.dir(),
        path.parent().expect("부모 폴더")
    );

    harness.get_by_label("String.wz").click();
    harness.run();
    harness.get_by_label("이 파일 열기").click();
    harness.run();

    assert!(!harness.state().state().dialog.is_open());
    assert!(harness.state().state().document().is_some());
    assert!(harness.state().status().contains("열림"));
}

#[test]
fn folder_dialog_opens_a_folder_layout_document() {
    let (_fixture, path) = Fixture::wz();
    let folder = path.parent().expect("부모 폴더").to_path_buf();
    let mut harness = app_harness(None);
    harness.state_mut().state_mut().settings.recent = vec![path.clone()];
    harness.run();

    harness.get_by_label("폴더 열기…").click();
    harness.run();
    harness.get_by_label("이 폴더 열기").click();
    harness.run();

    let kind = harness
        .state()
        .state()
        .document()
        .map(wcr_app::Document::kind);
    assert_eq!(kind, Some(DocumentKind::Folder));
    assert_eq!(
        harness
            .state()
            .state()
            .document()
            .map(wcr_app::Document::path),
        Some(folder.as_path())
    );
}

#[test]
fn opening_a_document_adds_it_to_recent_and_shows_it_on_the_start_screen() {
    let (_fixture, path) = Fixture::wz();
    let mut harness = app_harness(None);
    harness.run();

    harness.state_mut().state_mut().open_path_input = path.display().to_string();
    harness.get_by_label("열기").click();
    harness.run();

    assert_eq!(
        harness.state().state().recent(),
        std::slice::from_ref(&path)
    );

    // 문서를 닫고(새 상태) 최근 문서 버튼이 시작 화면에 보이는지 확인한다.
    let mut state = AppState::empty();
    state.settings.recent = vec![path.clone()];
    let mut harness = Harness::builder()
        .with_size(egui::vec2(900.0, 700.0))
        .allow_missing_glyphs()
        .build_ui_state(
            |ui, state: &mut AppState| wcr_app::tabs::wz_tree::show(ui, state),
            state,
        );
    harness.run();
    let label = format!("최근: {}", path.display());
    harness.get_by_label(&label).click();
    harness.run();
    assert!(harness.state().document().is_some());
}

#[test]
fn recent_documents_can_be_cleared() {
    let (_fixture, path) = Fixture::wz();
    let mut app = WcrApp::demo();
    app.open_path(&path).expect("열기");
    app.state_mut().clear_recent();
    assert!(app.state().recent().is_empty());
    assert!(app.status().contains("비웠다"));
}

#[test]
fn settings_are_saved_and_restored_across_restarts() {
    let (_fixture, path) = Fixture::wz();
    let settings_path = path.parent().expect("부모").join("settings.txt");

    let mut app = WcrApp::with_settings_path(&settings_path);
    app.open_path(&path).expect("열기");
    app.state_mut().set_volume(0.25);
    app.save_settings();
    assert!(settings_path.is_file(), "설정 파일이 쓰여야 한다");

    let restored = WcrApp::with_settings_path(&settings_path);
    assert_eq!(restored.state().recent(), std::slice::from_ref(&path));
    assert!((restored.state().audio.volume() - 0.25).abs() < 1e-3);

    // 패널 비율도 왕복한다.
    let mut fractions = restored.state().settings.layout;
    fractions.left = 0.6;
    let dock = wcr_app::app::default_layout_with(fractions);
    let captured = wcr_app::app::capture_layout(&dock);
    assert!((captured.left - 0.6).abs() < 1e-3);
}

// ---------------------------------------------------------------------------
// EXP-02: PNG 내보내기
// ---------------------------------------------------------------------------

#[test]
fn png_export_writes_a_valid_file_from_the_viewer() {
    let (_fixture, path) = Fixture::wz();
    let mut harness = app_harness(Some(&path));
    {
        let state = harness.state_mut().state_mut();
        state.export_dir = path.parent().expect("부모").join("export");
        expand_everything(state);
    }
    harness.run();

    harness.get_by_label("icon").click();
    harness.run();
    assert!(harness.query_by_label("PNG로 저장").is_some());

    harness.get_by_label("PNG로 저장").click();
    harness.run();

    let written = harness
        .state()
        .state()
        .last_export
        .clone()
        .expect("PNG 파일");
    assert_eq!(
        written.extension().and_then(|ext| ext.to_str()),
        Some("png")
    );
    let bytes = std::fs::read(&written).expect("파일 읽기");
    assert_eq!(
        &bytes[0..8],
        &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]
    );
    // IHDR: 폭·높이(빅엔디언)는 픽스처 아이콘의 8×8.
    assert_eq!(&bytes[12..16], b"IHDR");
    assert_eq!(u32::from_be_bytes(bytes[16..20].try_into().unwrap()), 8);
    assert_eq!(u32::from_be_bytes(bytes[20..24].try_into().unwrap()), 8);
}

// ---------------------------------------------------------------------------
// MAP-11: 사운드 재생 컨트롤
// ---------------------------------------------------------------------------

#[test]
fn sound_play_pause_stop_changes_engine_state() {
    let (_fixture, path) = Fixture::wz();
    let mut harness = app_harness(Some(&path));
    expand_everything(harness.state_mut().state_mut());
    harness.run();

    harness.get_by_label("sfx").click();
    harness.run();
    assert!(harness.query_by_label("재생").is_some());
    assert!(
        harness
            .query_by_label("오디오 출력 장치 없음 — 무음 모드(재생 상태만 진행합니다)")
            .is_some(),
        "장치가 없다는 안내가 보여야 한다"
    );

    harness.get_by_label("재생").click();
    harness.run();
    assert_eq!(
        harness.state().state().audio.state(),
        wcr_render::audio::PlaybackState::Playing
    );
    assert!(harness.state().state().audio.clip().is_some());

    harness.get_by_label("일시정지").click();
    harness.run();
    assert_eq!(
        harness.state().state().audio.state(),
        wcr_render::audio::PlaybackState::Paused
    );

    harness.get_by_label("정지").click();
    harness.run();
    assert_eq!(
        harness.state().state().audio.state(),
        wcr_render::audio::PlaybackState::Stopped
    );
    assert_eq!(harness.state().state().audio.position_ms(), 0);
}

#[test]
fn settings_default_volume_is_used_for_the_engine() {
    let settings = Settings {
        volume: 0.4,
        ..Settings::default()
    };
    let state = AppState::with_settings(settings, None);
    assert!((state.audio.volume() - 0.4).abs() < 1e-3);
}

// ---------------------------------------------------------------------------
// 새 위젯의 접근성(대화상자·뷰어 사운드 컨트롤)
// ---------------------------------------------------------------------------

#[test]
fn dialog_and_viewer_controls_have_no_unnamed_inputs() {
    let (_fixture, path) = Fixture::wz();
    let mut state = state_with(Some(&path));
    expand_everything(&mut state);
    state.open_dialog(wcr_app::DialogMode::OpenFile);
    state.export_dir = path.parent().expect("부모").join("export");

    let mut harness = Harness::builder()
        .with_size(egui::vec2(900.0, 900.0))
        .allow_missing_glyphs()
        .build_ui_state(
            |ui, state: &mut AppState| {
                wcr_app::tabs::wz_tree::show(ui, state);
                wcr_app::tabs::viewer::show(ui, state);
                let _ = wcr_app::dialog::show(ui, &mut state.dialog);
            },
            state,
        );
    harness.run();
    assert!(
        harness.unnamed_widgets().is_empty(),
        "{:?}",
        harness.unnamed_widgets()
    );

    harness.get_by_label("sfx").click();
    harness.run();
    assert!(harness.unnamed_widgets().is_empty());
}

// ---------------------------------------------------------------------------
// SRCH-02: 이미지 내부 검색 · 결과 점프 · 내보내기
// ---------------------------------------------------------------------------

/// 검색 탭만 띄우는 하네스(도킹 없이 접근성 검사를 켠다).
fn search_harness(state: AppState) -> Harness<'static, AppState> {
    Harness::builder()
        .with_size(egui::vec2(1000.0, 900.0))
        .allow_missing_glyphs()
        .build_ui_state(
            |ui, state: &mut AppState| wcr_app::tabs::search::show(ui, state),
            state,
        )
}

/// 백그라운드 검색이 끝날 때까지 프레임을 돌린다.
fn wait_for_search(harness: &mut Harness<'_, AppState>) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    while harness.state().search.is_running() {
        assert!(std::time::Instant::now() < deadline, "검색이 끝나지 않는다");
        std::thread::sleep(std::time::Duration::from_millis(10));
        harness.run();
    }
}

#[test]
fn search_tab_finds_nodes_inside_unopened_images() {
    let (_fixture, path) = Fixture::wz();
    let mut state = state_with(Some(&path));
    state.search.spec.name = Some(wcr_core::query::TextPattern::contains("name"));

    let mut harness = search_harness(state);
    harness.run();
    assert!(harness.query_by_label("검색 실행").is_some());

    harness.get_by_label("검색 실행").click();
    harness.run();
    wait_for_search(&mut harness);

    let panel = &harness.state().search;
    assert!(panel.error.is_none(), "{:?}", panel.error);
    assert!(
        panel
            .results
            .iter()
            .any(|hit| hit.name_path == "Mob.img/name"),
        "{:?}",
        panel.results
    );
    // 진행률이 전체 이미지 수를 알고 끝났다.
    assert!(panel.total_images >= 2, "{}", panel.total_images);
    assert!(harness.query_by_label_contains("검색 완료").is_some());
}

#[test]
fn clicking_a_search_result_jumps_and_expands_the_tree() {
    let (_fixture, path) = Fixture::wz();
    let mut state = state_with(Some(&path));
    state.search.spec.name = Some(wcr_core::query::TextPattern::contains("name"));

    let mut harness = search_harness(state);
    harness.run();
    harness.get_by_label("검색 실행").click();
    harness.run();
    wait_for_search(&mut harness);

    harness.get_by_label_contains("Mob.img/name").click();
    harness.run();

    let state = harness.state();
    let selected = state.selected.as_ref().expect("선택된 경로");
    assert_eq!(selected.display(), "Mob.img/name");
    assert!(
        state
            .expanded
            .iter()
            .any(|node| node.display() == "Mob.img"),
        "결과로 이동하면 조상 이미지가 펼쳐져야 한다"
    );
    assert!(
        state.document().is_some_and(|document| document
            .children(&wcr_app::NodePath::root().join(0, "Mob.img"))
            .is_some()),
        "이미지가 열려 있어야 한다"
    );
}

#[test]
fn search_tab_exports_results_and_saves_conditions() {
    let (_fixture, path) = Fixture::wz();
    let dir = path.parent().expect("부모").join("search-export");
    let mut state = state_with(Some(&path));
    state.export_dir = dir.clone();
    state.search.spec.name = Some(wcr_core::query::TextPattern::contains("name"));
    state.search.conditions_path = dir.join("query.wq").display().to_string();

    let mut harness = search_harness(state);
    harness.run();
    harness.get_by_label("검색 실행").click();
    harness.run();
    wait_for_search(&mut harness);

    harness.get_by_label("TXT 내보내기").click();
    harness.run();
    harness.get_by_label("JSON 내보내기").click();
    harness.run();

    let exported: Vec<String> = std::fs::read_dir(&dir)
        .expect("내보내기 폴더")
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    assert!(
        exported.iter().any(|name| name.ends_with(".txt")),
        "{exported:?}"
    );
    assert!(
        exported.iter().any(|name| name.ends_with(".json")),
        "{exported:?}"
    );

    harness.get_by_label("조건 저장").click();
    harness.run();
    assert!(
        dir.join("query.wq").is_file(),
        "조건 파일이 저장되어야 한다"
    );

    let stored = std::fs::read_to_string(dir.join("query.wq")).expect("조건 파일");
    assert!(stored.contains("name_text=name"), "{stored}");
}

#[test]
fn search_tab_has_no_unnamed_inputs() {
    let (_fixture, path) = Fixture::wz();
    let mut state = state_with(Some(&path));
    state.search.spec.name = Some(wcr_core::query::TextPattern {
        text: "name".to_owned(),
        mode: wcr_core::query::TextMatchMode::Wildcard,
        case_sensitive: false,
    });

    let mut harness = Harness::builder()
        .with_size(egui::vec2(1000.0, 900.0))
        .allow_missing_glyphs()
        .build_ui_state(
            |ui, state: &mut AppState| wcr_app::tabs::search::show(ui, state),
            state,
        );
    harness.run();
    assert!(
        harness.unnamed_widgets().is_empty(),
        "{:?}",
        harness.unnamed_widgets()
    );
}

#[test]
fn huge_synthetic_tree_renders_only_visible_rows() {
    // 1만 노드짜리 합성 트리를 "전부 펼침"으로 두고, 접근성 트리에 보이는 행만 있는지 본다.
    let mut root = wcr_wz::WzNode::directory("Root");
    for group in 0..100 {
        let mut directory = wcr_wz::WzNode::directory(format!("group{group:03}"));
        for index in 0..100 {
            directory.push(wcr_wz::WzNode::int(format!("node{index:03}"), index));
        }
        root.push(directory);
    }
    let source = wcr_app::NodeTree::new(&root);
    let mut visible = wcr_app::VisibleTree::default();
    visible.rebuild(&source, &true, "", 1, 1);
    assert_eq!(visible.len(), 10_101);

    let mut harness = Harness::builder()
        .with_size(egui::vec2(500.0, 300.0))
        .allow_missing_glyphs()
        .build_ui(|ui| {
            let _ = wcr_app::tree::show(ui, visible.rows(), None, None);
        });
    harness.run();
    let rendered = harness.query_all_by_label_contains("group").count();
    assert!(rendered < 60, "행이 가상화되지 않았다: {rendered}");
    assert!(harness.query_by_label("group099").is_none());
}

// ---------------------------------------------------------------------------
// CHR-10: CharaSim 툴팁 카드
// ---------------------------------------------------------------------------

/// 합성 장비 WZ + 옆의 `String.wz`를 만들고, 장비 노드 경로를 찾는다.
fn gear_fixture() -> (Fixture, PathBuf, NodePath) {
    let (fixture, path) = Fixture::new("Item.wz", &testkit::sample_gear_wz_bytes());
    fixture.write("String.wz", &testkit::sample_string_eqp_wz_bytes());
    let mut state = state_with(Some(&path));
    expand_everything(&mut state);
    let gear = state
        .tree
        .rows()
        .iter()
        .map(|row| row.path.clone())
        .find(|candidate| {
            state
                .document()
                .and_then(|document| document.node(candidate))
                .is_some_and(|node| node.name == "01002000.img")
        })
        .expect("장비 노드");
    (fixture, path, gear)
}

/// `String.wz` 사전은 워커 스레드가 읽으므로, 미리보기가 나올 때까지 프레임을 돌린다.
fn run_until_charsim_preview(harness: &mut Harness<'static, AppState>) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    while harness.state().charsim.preview.is_none() {
        assert!(
            std::time::Instant::now() < deadline,
            "CharaSim 미리보기가 나오지 않았다: {:?} / {:?}",
            harness.state().charsim.error,
            harness.state().charsim.linker_error
        );
        std::thread::sleep(std::time::Duration::from_millis(5));
        harness.run();
    }
}

#[test]
fn charsim_tab_renders_gear_tooltip_card() {
    let (_fixture, _path, gear) = gear_fixture();
    let path = _path.clone();
    let mut state = state_with(Some(&path));
    state.select(&gear);

    let mut harness = Harness::builder()
        .with_size(egui::vec2(900.0, 900.0))
        .allow_missing_glyphs()
        .build_ui_state(
            |ui, state: &mut AppState| wcr_app::tabs::charasim::show(ui, state),
            state,
        );
    harness.run();
    run_until_charsim_preview(&mut harness);

    let preview = harness
        .state()
        .charsim
        .preview
        .as_ref()
        .expect("장비 카드 미리보기");
    assert_eq!(preview.kind, wcr_app::CharaSimKind::Gear);
    assert_eq!(preview.title, "빨간 모자");
    assert!(preview.width > 200 && preview.height > 200);
    assert!(preview.plain.contains("장비분류 : 모자"));
    assert!(preview.plain.contains("STR : +3"));
    assert!(
        preview
            .plain
            .contains("업그레이드 가능 횟수 : 7 (복구 가능 횟수 : 0)")
    );
    assert!(preview.plain.contains("---"));
    assert!(harness.unnamed_widgets().is_empty());
}

#[test]
fn charsim_png_export_writes_file() {
    let (fixture, path, gear) = gear_fixture();
    let mut state = state_with(Some(&path));
    state.select(&gear);
    state.export_dir = fixture.dir.join("export");

    let mut harness = Harness::builder()
        .with_size(egui::vec2(900.0, 900.0))
        .allow_missing_glyphs()
        .build_ui_state(
            |ui, state: &mut AppState| wcr_app::tabs::charasim::show(ui, state),
            state,
        );
    harness.run();
    run_until_charsim_preview(&mut harness);
    harness.get_by_label("PNG로 저장").click();
    harness.run();

    let exported = harness
        .state()
        .last_export
        .clone()
        .expect("마지막 저장 경로");
    assert!(exported.exists(), "{}", exported.display());
    let bytes = std::fs::read(&exported).expect("PNG 읽기");
    assert_eq!(&bytes[..8], &wcr_core::export::PNG_SIGNATURE);
}

#[test]
fn charsim_tab_ignores_non_gear_nodes() {
    let (_fixture, path) = Fixture::wz();
    let state = state_with(Some(&path));

    let mut harness = Harness::builder()
        .with_size(egui::vec2(900.0, 900.0))
        .allow_missing_glyphs()
        .build_ui_state(
            |ui, state: &mut AppState| wcr_app::tabs::charasim::show(ui, state),
            state,
        );
    harness.run();
    assert!(harness.state().charsim.preview.is_none());
    assert!(harness.unnamed_widgets().is_empty());
}

// ---------------------------------------------------------------------------
// 메뉴 · 도구 모음 · 일괄 내보내기의 접근성(독립 하네스)
//
// 앱 전체 하네스는 egui_dock 내부 위젯 때문에 접근성 검사를 끈다. 그래서 우리 위젯이
// 이름을 잃어도 그 테스트로는 드러나지 않는다. 여기서는 각 영역만 띄워 검사를 켠 채로 본다.
// ---------------------------------------------------------------------------

#[test]
fn menu_bar_has_no_unnamed_inputs() {
    let app = WcrApp::demo();
    let mut harness = Harness::builder()
        .with_size(egui::vec2(900.0, 200.0))
        .allow_missing_glyphs()
        .build_ui_state(|ui, app: &mut WcrApp| app.menu_bar(ui), app);
    harness.run();
    assert!(
        harness.unnamed_widgets().is_empty(),
        "{:?}",
        harness.unnamed_widgets()
    );
}

#[test]
fn toolbar_has_no_unnamed_inputs() {
    let (_fixture, path) = Fixture::wz();
    let mut app = WcrApp::demo();
    app.open_path(&path).expect("픽스처 열기");
    let mut harness = Harness::builder()
        .with_size(egui::vec2(1200.0, 200.0))
        .allow_missing_glyphs()
        .build_ui_state(|ui, app: &mut WcrApp| app.toolbar(ui), app);
    harness.run();
    assert!(
        harness.unnamed_widgets().is_empty(),
        "{:?}",
        harness.unnamed_widgets()
    );
}

/// 실행이 끝난 뒤의 오류 상태(오류 목록·요약·상태 문구)도 이름 있는 위젯만 그린다.
#[test]
fn batch_tab_renders_error_state_without_unnamed_inputs() {
    let (_fixture, path) = Fixture::wz();
    let mut state = state_with(Some(&path));
    state.export_dir = std::env::temp_dir().join("wcr-batch-a11y");
    state.batch.progress = (7, 10, 5, 2);
    state.batch.error_count = 2;
    state.batch.errors = vec![
        "abc.img: 카드 데이터가 없다".to_owned(),
        "def.img: PNG 저장 실패".to_owned(),
    ];
    state.batch.last = Some("완료: 카드 5장 저장, 오류 2건".to_owned());
    state.batch.status = "일부 카드를 저장하지 못했다".to_owned();

    let mut harness = Harness::builder()
        .with_size(egui::vec2(900.0, 700.0))
        .allow_missing_glyphs()
        .build_ui_state(
            |ui, state: &mut AppState| wcr_app::tabs::batch::show(ui, state),
            state,
        );
    harness.run();

    assert!(
        harness.unnamed_widgets().is_empty(),
        "{:?}",
        harness.unnamed_widgets()
    );
    // 화면에 실제로 오류가 보이는지(상태만 바뀌고 렌더되지 않는 회귀를 막는다).
    for expected in [
        "오류 2건",
        "완료: 카드 5장 저장",
        "일부 카드를 저장하지 못했다",
        "abc.img: 카드 데이터가 없다",
    ] {
        assert!(
            harness.query_all_by_label_contains(expected).count() > 0,
            "화면에 `{expected}`가 없다"
        );
    }
}
