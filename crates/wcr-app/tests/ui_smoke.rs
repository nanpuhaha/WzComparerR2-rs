//! `egui_kittest` UI 스모크 테스트.
//!
//! 이 파일이 `cargo xtask verify-ui`의 본체다. 실제 위젯 트리를 만들고,
//! 접근성 이름으로 찾아 클릭한 뒤, 상태가 바뀌었는지 확인한다.
//!
//! `Harness`는 기본값이 "입력 위젯에 접근성 이름이 없으면 패닉"이다.
//! 즉 라벨 없는 버튼을 추가하면 이 테스트가 먼저 깨진다 — 그게 목적이다.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use egui_kittest::Harness;
use kittest::Queryable as _;
use wcr_app::{AppState, WcrApp};

/// 앱 전체(메뉴 + 도킹 + 상태 표시줄)를 띄우는 하네스.
fn app_harness() -> Harness<'static, WcrApp> {
    Harness::builder()
        .with_size(egui::vec2(1280.0, 800.0))
        // 테스트 환경에는 시스템 폰트가 없다(한글·이모지 글리프 없음). 실제 앱은 eframe의
        // `system_fonts` 기능으로 폴백 폰트를 얻는다. 폰트 번들 고정은 M3(P-06)에서 한다.
        .allow_missing_glyphs()
        // egui_dock의 내부 위젯(탭 드래그 핸들, 분할 바)은 우리 코드가 아니므로
        // 이 테스트에서는 접근성 검사를 끈다. 우리 위젯만 검사하는 테스트는 아래에 따로 있다.
        .with_accessibility_check(false)
        .build_ui_state(|ui, app: &mut WcrApp| app.ui_all(ui), WcrApp::demo())
}

#[test]
fn dock_layout_exposes_named_panels() {
    let mut harness = app_harness();
    harness.run();

    // 네 패널의 제목이 접근성 트리에 있다(탭 버튼과 패널 제목이 같은 문자열이라 중복을 허용한다).
    for title in ["WZ 트리", "뷰어", "프로퍼티", "비교"] {
        assert!(
            harness.query_all_by_label(title).next().is_some(),
            "{title} 라벨이 접근성 트리에 없다"
        );
    }
    assert!(harness.state().dock().main_surface().iter().count() >= 4);
}

#[test]
fn icon_only_buttons_are_reachable_by_korean_labels() {
    let mut harness = app_harness();
    harness.run();

    // 이모지가 아니라 라벨로 찾힌다.
    let folder = harness.get_by_label("폴더 열기");
    folder.click();
    harness.run();

    assert!(harness.state().status().contains("WZ 열기"));

    harness.get_by_label("비교 실행").click();
    harness.run();
    assert!(!harness.state().differences().is_empty());
}

#[test]
fn clicking_tree_leaf_selects_it() {
    let mut harness = app_harness();
    harness.run();

    harness.get_by_label("100100").click();
    harness.run();

    assert_eq!(
        harness.state().selected(),
        Some("KMS 1.2.403/String.wz/Mob.img/100100")
    );
}

#[test]
fn compare_button_fills_difference_list() {
    let mut harness = app_harness();
    harness.run();
    assert!(harness.state().differences().is_empty());

    harness.get_by_label("차이 계산").click();
    harness.run();

    assert!(!harness.state().differences().is_empty());
    assert!(harness.state().status().contains("비교 완료"));
}

/// 우리 위젯만(도킹 없이) 띄워 접근성 검사를 **켠 상태**로 돌린다.
/// 이름 없는 입력 위젯이 하나라도 있으면 이 테스트가 패닉한다.
#[test]
fn wz_tree_has_no_unnamed_inputs() {
    let mut harness = Harness::builder()
        .with_size(egui::vec2(900.0, 700.0))
        .allow_missing_glyphs()
        .build_ui_state(
            |ui, state: &mut AppState| wcr_app::tabs::wz_tree::show(ui, state),
            AppState::demo(),
        );

    harness.run();
    assert!(harness.unnamed_widgets().is_empty());
}

#[test]
fn compare_panel_has_no_unnamed_inputs() {
    let mut harness = Harness::builder()
        .with_size(egui::vec2(900.0, 700.0))
        .allow_missing_glyphs()
        .build_ui_state(
            |ui, state: &mut AppState| wcr_app::tabs::compare::show(ui, state),
            AppState::demo(),
        );

    harness.run();
    assert!(harness.unnamed_widgets().is_empty());

    harness.get_by_label("차이 계산").click();
    harness.run();
    assert!(!harness.state().differences.is_empty());
}
