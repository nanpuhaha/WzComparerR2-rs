//! 퀘스트 상태 선택 UI(이슈 #32).
//!
//! 실제 `QuestData.wz` 픽스처를 열어 "진행 중"을 누르면 카드가 그 상태로 다시 그려지는지
//! `egui_kittest`로 본다. 렌더러 11종의 **픽셀 골든**은 `wcr-render/tests/tooltip_renderers.rs`가
//! 맡는다(그 크레이트가 페인터를 소유한다).
//!
//! ```text
//! cargo test -p wcr-app --test charsim_slice5
//! ```

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use egui_kittest::Harness;
use kittest::Queryable as _;
use wcr_app::{AppState, NodePath};
use wcr_wz::testkit;

struct Fixture {
    dir: PathBuf,
}

impl Fixture {
    fn new(name: &str, bytes: &[u8]) -> (Self, PathBuf) {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let sequence = COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir =
            std::env::temp_dir().join(format!("wcr-slice5-{}-{sequence}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("임시 폴더");
        let path = dir.join(name);
        std::fs::write(&path, bytes).expect("픽스처 쓰기");
        (Self { dir }, path)
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.dir).ok();
    }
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

/// 퀘스트 카드는 상태를 골라 다시 그린다(원본 `QuestTooltipRenderer.DefaultState`).
#[test]
fn quest_tab_switches_state() {
    let (fixture, path) = Fixture::new("QuestData.wz", &testkit::sample_quest_data_wz_bytes());
    let mut state = AppState::empty();
    state.open_path(&path).expect("픽스처 열기");
    state.expand_all();
    state.ensure_tree_rows();
    let image_path = find_row(&state, "1000.img");
    state.toggle(&image_path);
    state.expand_all();
    state.ensure_tree_rows();
    let quest_info = find_row(&state, "QuestInfo");
    state.select(&quest_info);
    wait_for_linker(&mut state, &path);

    let mut harness = Harness::builder()
        .with_size(egui::vec2(900.0, 900.0))
        .allow_missing_glyphs()
        .build_ui_state(
            |ui, state: &mut AppState| wcr_app::tabs::charasim::show(ui, state),
            state,
        );
    for _ in 0..40 {
        harness.run();
        if harness.state().charsim.preview.is_some() {
            break;
        }
        harness.run_steps(1);
        std::thread::sleep(Duration::from_millis(10));
    }
    let plain = harness
        .state()
        .charsim
        .preview
        .as_ref()
        .map(|preview| preview.plain.clone())
        .expect("퀘스트 카드");
    assert!(plain.contains("첫 퀘스트"), "{plain}");
    assert!(plain.contains("상태: 시작 가능"), "{plain}");

    harness.get_by_label("진행 중").click();
    harness.run();
    harness.run();
    let plain = harness
        .state()
        .charsim
        .preview
        .as_ref()
        .map(|preview| preview.plain.clone())
        .expect("퀘스트 카드");
    assert!(
        plain.contains("상태: 진행 중"),
        "상태가 바뀌지 않았다: {plain}"
    );
    let _ = fixture;
}
