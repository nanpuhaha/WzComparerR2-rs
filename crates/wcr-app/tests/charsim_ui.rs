//! CharaSim 탭의 `egui_kittest` 검증 — 실제 `tabs::charasim::show` 위젯과 접근성.
//!
//! Slice 2 교차 리뷰는 "테스트가 `egui_kittest`를 쓰지 않는다"고 지적했다. 여기서는 합성
//! 픽스처를 **실제 열기 경로**로 열고, 탭이 그리는 위젯(스킬 레벨 입력·미리보기 그림·저장 버튼)을
//! 이름으로 찾아 값이 상태에 반영되는지 본다. 접근성 검사는 켠 채로 둔다(우리 위젯만 띄운다).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use egui_kittest::Harness;
use kittest::Queryable as _;
use wcr_app::{AppState, CharaSimKind, NodePath};
use wcr_wz::testkit;

struct Fixture {
    dir: PathBuf,
}

impl Fixture {
    fn new(name: &str, bytes: &[u8]) -> (Self, PathBuf) {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let sequence = COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir =
            std::env::temp_dir().join(format!("wcr-charsim-ui-{}-{sequence}", std::process::id()));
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

/// 문자열 사전 워커가 끝날 때까지 기다린다(실제 탭은 프레임마다 폴링한다).
fn wait_for_linker(state: &mut AppState, path: &Path) {
    state.charsim.ensure_linker(path);
    let deadline = Instant::now() + Duration::from_secs(60);
    while state.charsim.linker_loading() && Instant::now() < deadline {
        state.charsim.poll_linker();
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn skill_harness() -> (Harness<'static, AppState>, Fixture) {
    let (fixture, path) = Fixture::new("Skill.wz", &testkit::sample_skill_wz_bytes());
    fixture.write("String/String.wz", &testkit::sample_string_chara_wz_bytes());
    let mut state = AppState::empty();
    state.open_path(&path).expect("픽스처 열기");
    expand_everything(&mut state);
    let skill = find_row(&state, "1001002");
    state.select(&skill);
    wait_for_linker(&mut state, &path);

    let mut harness = Harness::builder()
        .with_size(egui::vec2(900.0, 900.0))
        .allow_missing_glyphs()
        .build_ui_state(
            |ui, state: &mut AppState| wcr_app::tabs::charasim::show(ui, state),
            state,
        );
    harness.run();
    // 문서가 픽스처 파일을 쓰고 있는 동안 폴더가 남아 있어야 한다.
    (harness, fixture)
}

#[test]
fn skill_tab_shows_the_level_spin_button_with_its_role() {
    let (harness, _fixture) = skill_harness();
    assert!(
        harness.query_by_label("스킬 레벨 입력").is_some(),
        "스킬 레벨 입력의 접근성 이름이 없다"
    );
    assert!(
        harness.state().charsim.preview.is_some(),
        "카드가 그려지지 않았다: {:?}",
        harness.state().charsim.error
    );
    assert_eq!(
        harness.state().charsim.preview.as_ref().map(|p| p.kind),
        Some(CharaSimKind::Skill)
    );
    // 기본은 1레벨 카드다(레벨 0은 사용자가 고를 수 있다).
    assert_eq!(harness.state().charsim.skill_level, 1);
    assert!(
        harness.unnamed_widgets().is_empty(),
        "{:?}",
        harness.unnamed_widgets()
    );
}

#[test]
fn choosing_level_zero_is_kept_and_shows_the_next_level_card() {
    let (mut harness, _fixture) = skill_harness();
    // 상태를 직접 바꾸지 않고 **위젯으로** 0을 넣는다(입력→상태 경로까지 덮는다 — 교차 리뷰 지적).
    assert_eq!(harness.state().charsim.skill_level, 1, "기본은 1레벨");
    harness
        .get_by_label("스킬 레벨 입력")
        .set_value_accesskit(0.0);
    harness.run();

    assert_eq!(
        harness.state().charsim.skill_level,
        0,
        "레벨 0이 1로 되돌아갔다"
    );
    assert!(
        harness.state().charsim.skill_level_chosen,
        "사용자가 고른 레벨로 기록되지 않았다"
    );
    let preview = harness.state().charsim.preview.as_ref().expect("미리보기");
    assert!(
        preview.plain.contains("[다음레벨 1]"),
        "0레벨 카드에 다음레벨 문구가 없다: {}",
        preview.plain
    );
    assert!(!preview.plain.contains("[현재레벨"), "{}", preview.plain);
}

#[test]
fn level_range_uses_the_skill_level_cap() {
    let (harness, _fixture) = skill_harness();
    // 이 픽스처의 `maxLevel`은 2다 — 범위도 2여야 한다(예전 `max(1)`은 1레벨만 보였다).
    assert_eq!(harness.state().charsim.skill_max, 2);
}
