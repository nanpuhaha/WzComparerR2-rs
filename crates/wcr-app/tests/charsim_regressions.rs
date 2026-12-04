//! CharaSim Slice 1 적대적 리뷰(`/interrogate`)에서 **실행으로 재현된** 결함의 회귀 테스트.
//!
//! 각 테스트는 결함 하나의 옳은 동작을 잠근다(고치기 전 구현에서는 실패한다).
//!
//! | 테스트 | 결함 |
//! |---|---|
//! | `charsim_item_node_inside_a_category_image_renders_card` | 아이템은 `.img` **안쪽 노드**인데 탭이 이미지 노드만 받아 실제 `Item.wz`에서 아이템 카드가 절대 나오지 않았다 |
//! | `charsim_icon_falls_back_to_info_icon` | `iconRaw`가 없으면 `icon`을 쓰지 않아 아이콘 없는 카드가 나왔다 |
//! | `charsim_export_keeps_both_cards_with_the_same_name` | 이름이 같은 두 아이템의 PNG가 같은 파일을 덮어썼다 |
//! | `charsim_string_wz_is_not_loaded_on_the_ui_thread` | 첫 장비 선택 프레임에서 `String.wz` 전체를 UI 스레드로 읽어 창이 멈췄다 |

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::print_stdout
)]

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use egui_kittest::Harness;
use wcr_app::{AppState, CharaSimKind, NodePath};
use wcr_wz::testkit;

// ---------------------------------------------------------------------------
// 합성 픽스처(임시 폴더)
// ---------------------------------------------------------------------------

struct Fixture {
    dir: PathBuf,
}

impl Fixture {
    fn new(name: &str, bytes: &[u8]) -> (Self, PathBuf) {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let sequence = COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir =
            std::env::temp_dir().join(format!("wcr-charsim-{}-{sequence}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("임시 폴더");
        let path = dir.join(name);
        std::fs::write(&path, bytes).expect("픽스처 쓰기");
        (Self { dir }, path)
    }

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

fn open_state(path: &Path) -> AppState {
    let mut state = AppState::empty();
    state.open_path(path).expect("픽스처 열기");
    state
}

/// 픽스처 트리를 **이미지 안쪽까지** 펼친다(`ui_smoke::expand_everything`과 같은 준비).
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
    state.ensure_tree_rows();
}

/// 이름으로 행 경로를 찾는다.
fn find_row(state: &AppState, name: &str) -> NodePath {
    state
        .tree
        .rows()
        .iter()
        .map(|row| row.path.clone())
        .find(|candidate| {
            state
                .document()
                .and_then(|document| document.node(candidate))
                .is_some_and(|node| node.name == name)
        })
        .unwrap_or_else(|| panic!("{name} 행이 없다"))
}

fn charsim_harness(state: AppState) -> Harness<'static, AppState> {
    Harness::builder()
        .with_size(egui::vec2(900.0, 900.0))
        .allow_missing_glyphs()
        .build_ui_state(
            |ui, state: &mut AppState| wcr_app::tabs::charasim::show(ui, state),
            state,
        )
}

/// 아이템 픽스처 + `String.wz`를 열고 선택할 준비를 마친 상태.
fn item_state() -> (Fixture, AppState) {
    let (fixture, path) = Fixture::new("Item.wz", &testkit::sample_item_wz_bytes());
    fixture.write("String.wz", &testkit::sample_string_item_wz_bytes());
    let mut state = open_state(&path);
    expand_everything(&mut state);
    (fixture, state)
}

// ---------------------------------------------------------------------------
// F1 — 실제 `Item.wz` 모양(분류 이미지 안의 아이템 노드)에서 카드가 나온다
// ---------------------------------------------------------------------------

#[test]
fn charsim_item_node_inside_a_category_image_renders_card() {
    let (_fixture, mut state) = item_state();
    let item = find_row(&state, "02000000");
    state.select(&item);

    let mut harness = charsim_harness(state);
    harness.run();
    // `String.wz` 사전은 워커 스레드가 읽는다 — 카드가 나올 때까지 프레임을 돌린다.
    let deadline = Instant::now() + Duration::from_secs(60);
    while harness.state().charsim.preview.is_none() {
        assert!(
            Instant::now() < deadline,
            "아이템 카드 미리보기가 없다 (0200.img/02000000): {:?} / {:?}",
            harness.state().charsim.error,
            harness.state().charsim.linker_error
        );
        std::thread::sleep(Duration::from_millis(5));
        harness.run();
    }

    assert!(
        harness.state().charsim.error.is_none(),
        "오류: {:?}",
        harness.state().charsim.error
    );
    let preview = harness
        .state()
        .charsim
        .preview
        .as_ref()
        .unwrap_or_else(|| panic!("아이템 카드 미리보기가 없다 (0200.img/02000000)"));
    assert_eq!(preview.kind, CharaSimKind::Item);
    assert_eq!(preview.title, "빨간 포션");
    assert!(
        preview.plain.contains("분류 : 소비"),
        "카드 평문: {}",
        preview.plain
    );
    assert!(preview.plain.contains("가격 : 100 메소"));
}

#[test]
fn charsim_icon_falls_back_to_info_icon() {
    let (fixture, path) = Fixture::new("Item.wz", &testkit::sample_gear_wz_bytes());
    fixture.write("String.wz", &testkit::sample_string_eqp_wz_bytes());
    let mut state = open_state(&path);
    expand_everything(&mut state);
    let gear = find_row(&state, "01002001.img");
    state.select(&gear);
    let (_title, plain) = refresh_until_preview(&mut state);
    assert!(
        plain.contains("[아이콘: icon]"),
        "iconRaw가 없을 때 icon을 쓰지 않았다: {plain}"
    );
}

/// 미리보기가 나올 때까지 프레임을 돌린다(사전 로드가 백그라운드라서).
fn refresh_until_preview(state: &mut AppState) -> (String, String) {
    let context = egui::Context::default();
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        state.refresh_charsim(&context);
        if state.charsim.preview.is_none() {
            assert!(
                Instant::now() < deadline,
                "미리보기가 나오지 않았다: {:?} / {:?}",
                state.charsim.error,
                state.charsim.linker_error
            );
            std::thread::sleep(Duration::from_millis(5));
            continue;
        }
        let preview = state.charsim.preview.as_ref().expect("미리보기");
        return (preview.title.clone(), preview.plain.clone());
    }
}

// ---------------------------------------------------------------------------
// F3 — 이름이 같은 두 아이템의 PNG가 서로를 덮어쓰지 않는다
// ---------------------------------------------------------------------------

#[test]
fn charsim_export_keeps_both_cards_with_the_same_name() {
    let (_fixture, mut state) = item_state();
    state.export_dir = std::env::temp_dir().join(format!(
        "wcr-charsim-export-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|value| value.as_nanos())
            .unwrap_or(0)
    ));
    let first = find_row(&state, "02000000");
    let second = find_row(&state, "02000002");

    state.select(&first);
    let _ = refresh_until_preview(&mut state);
    let first_path = state.export_charsim_png().expect("첫 저장");
    let first_bytes = std::fs::read(&first_path).expect("첫 PNG");

    state.select(&second);
    let _ = refresh_until_preview(&mut state);
    let second_path = state.export_charsim_png().expect("둘째 저장");

    assert_ne!(
        first_path,
        second_path,
        "이름이 같다고 같은 파일에 덮어썼다: {}",
        first_path.display()
    );
    assert_eq!(
        std::fs::read(&first_path).expect("첫 PNG 재읽기"),
        first_bytes,
        "둘째 저장이 첫 파일을 덮어썼다"
    );
    std::fs::remove_dir_all(&state.export_dir).ok();
}

// ---------------------------------------------------------------------------
// F7 — 실제 `Character.wz`의 아이콘은 `_outlink`다(제자리는 1×1 자리표시자)
// ---------------------------------------------------------------------------

#[test]
fn charsim_resolves_outlink_icons_from_the_canvas_set() {
    let (fixture, path) = Fixture::new("Item.wz", &testkit::sample_gear_wz_bytes());
    fixture.write("String.wz", &testkit::sample_string_eqp_wz_bytes());
    std::fs::create_dir_all(fixture.dir.join("_Canvas")).expect("_Canvas 폴더");
    std::fs::write(
        fixture.dir.join("_Canvas").join("_Canvas.wz"),
        testkit::sample_canvas_wz_bytes(),
    )
    .expect("_Canvas 픽스처");
    let mut state = open_state(&path);
    expand_everything(&mut state);
    let gear = find_row(&state, "01002002.img");
    state.select(&gear);
    let (_title, plain) = refresh_until_preview(&mut state);
    assert!(
        plain.contains("[아이콘: iconRaw]"),
        "아이콘 자리가 없다: {plain}"
    );

    // 자리표시자(보라 255,0,255)가 아니라 `_Canvas`의 실제 픽셀이 그려져야 한다.
    // 픽스처의 캔버스 바이트는 BGRA 순서라 `(10,20,30)`이 디코드 뒤 `(30,20,10)`이 된다.
    let preview = state.charsim.preview.as_ref().expect("미리보기");
    let mut found = false;
    let mut placeholder = false;
    for y in 0..preview.height {
        for x in 0..preview.width {
            if let Some([r, g, b, _]) = preview.image.pixel(x, y) {
                if (r, g, b) == (30, 20, 10) || (r, g, b) == (10, 20, 30) {
                    found = true;
                }
                if (r, g, b) == (255, 0, 255) {
                    placeholder = true;
                }
            }
        }
    }
    assert!(
        found,
        "_Canvas 아이콘 픽셀이 카드에 없다(1×1 자리표시자를 그렸다): {:?}",
        state.charsim.icon_error()
    );
    assert!(!placeholder, "자리표시자 1×1을 그렸다");
}

// ---------------------------------------------------------------------------
// F2 — `String.wz`는 UI 스레드가 아니라 워커가 읽는다
// ---------------------------------------------------------------------------

#[test]
fn charsim_string_wz_is_not_loaded_on_the_ui_thread() {
    let (fixture, path) = Fixture::new("Item.wz", &testkit::sample_gear_wz_bytes());
    fixture.write("String.wz", &testkit::sample_large_string_wz_bytes(30_000));
    let mut state = open_state(&path);
    expand_everything(&mut state);
    let gear = find_row(&state, "01002000.img");
    state.select(&gear);

    let context = egui::Context::default();
    let started = Instant::now();
    state.refresh_charsim(&context);
    let first_frame = started.elapsed();
    assert!(
        first_frame < Duration::from_millis(500),
        "첫 선택 프레임이 {first_frame:?} 멈췄다(String.wz를 UI 스레드에서 읽었다)"
    );

    // 사전이 준비되면 다음 프레임들에서 카드가 나온다.
    let deadline = Instant::now() + Duration::from_secs(60);
    while state.charsim.preview.is_none() {
        assert!(
            Instant::now() < deadline,
            "백그라운드 로드가 끝나지 않았다: {:?}",
            state.charsim.linker_error
        );
        std::thread::sleep(Duration::from_millis(10));
        state.refresh_charsim(&context);
    }
    let preview = state.charsim.preview.as_ref().expect("미리보기");
    assert_eq!(preview.kind, CharaSimKind::Gear);
    assert_eq!(preview.title, "빨간 모자");
    assert!(
        state.charsim.linker_error.is_none(),
        "사전 오류: {:?}",
        state.charsim.linker_error
    );
}
