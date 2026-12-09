//! ANI-01/02/04 통합 테스트 — 프레임 애니메이션·멀티프레임·오버레이·녹화.
//!
//! 합성 `ani.wz`(`wcr_wz::testkit::sample_animation_layers_wz_bytes`)를 **앱의 열기 경로**로
//! 열고, 뷰어 애니메이션 상태가 원본 `FrameAnimator`/`MultiFrameAnimator`와 같은 시간표로
//! 프레임을 고르는지, 녹화가 프레임 수·지연·크기를 지키는지 본다. 마지막에는 탭 위젯을
//! `egui_kittest`로 눌러 재생 정지·프레임 이동·녹화 저장을 확인한다.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use egui_kittest::Harness;
use kittest::Queryable as _;
use wcr_app::{AppState, CaptureFormat, NodePath};
use wcr_core::export::decode_apng;
use wcr_wz::testkit;

struct Fixture {
    dir: PathBuf,
}

impl Fixture {
    fn new() -> (Self, PathBuf) {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let sequence = COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("wcr-ani-{}-{sequence}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("임시 폴더");
        let path = dir.join("Ani.wz");
        std::fs::write(&path, testkit::sample_animation_layers_wz_bytes()).expect("픽스처 쓰기");
        (Self { dir }, path)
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
    for image in images {
        state.toggle(&image);
    }
    while state.ensure_expanded_images() {}
    state.expand_all();
    state.ensure_tree_rows();
    state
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

/// 선택 경로로 애니메이션 상태를 채운다(탭의 `sync_and_tick`과 같은 호출).
fn sync(state: &mut AppState, path: &NodePath) {
    let revision = state.document().expect("문서").revision();
    let document = state.document.as_ref().expect("문서");
    state.animation.sync(document, path, revision);
}

#[test]
fn frame_animation_uses_original_timeline() {
    let (fixture, path) = Fixture::new();
    let mut state = open_state(&path);
    let base = find_row(&state, "base");
    state.select(&base);
    sync(&mut state, &base);

    let animation = &state.animation;
    let frames = animation.frames.as_ref().expect("프레임 애니메이션");
    assert_eq!(frames.len(), 2);
    assert_eq!(frames.total_delay(), 300, "100 + 200");
    assert_eq!(frames.frames()[0].delay, 100);
    assert_eq!(frames.frames()[1].delay, 200);

    // 원본 FrameAnimator: 100ms 경계에서 다음 프레임.
    let mut state = state;
    state.animation.seek(99);
    assert_eq!(state.animation.current_index(), Some(0));
    state.animation.seek(100);
    assert_eq!(state.animation.current_index(), Some(1));
    state.animation.seek(299);
    assert_eq!(state.animation.current_index(), Some(1));
    state.animation.seek(300);
    assert_eq!(
        state.animation.current_index(),
        Some(0),
        "한 바퀴 돌면 처음"
    );

    // 재생: 0.2초면 200ms 지점 → 1번 프레임.
    state.animation.restart();
    state.animation.tick(0.2);
    assert_eq!(state.animation.current_index(), Some(1));

    // 프레임 이동은 일시정지시킨다.
    state.animation.playing = true;
    state.animation.step(1);
    assert!(!state.animation.playing);
    assert_eq!(state.animation.time(), 300 % 300);
    drop(fixture);
}

#[test]
fn preview_composes_frame_pixels() {
    let (fixture, path) = Fixture::new();
    let mut state = open_state(&path);
    let base = find_row(&state, "base");
    state.select(&base);
    sync(&mut state, &base);
    state.animation.seek(0);
    let document = state.document.as_ref().expect("문서");
    let image = state.animation.compose_preview(document).expect("미리보기");
    assert_eq!((image.width, image.height), (2, 2));
    // 첫 프레임의 왼쪽 위 픽셀은 빨강(origin (1,1)이라 합집합도 2×2·왼쪽 위가 0,0).
    assert_eq!(image.pixel(0, 0), Some([255, 0, 0, 255]));
    drop(fixture);
}

#[test]
fn multiframe_reads_named_layers_and_shares_row_delay() {
    let (fixture, path) = Fixture::new();
    let mut state = open_state(&path);
    let ring = find_row(&state, "ring");
    state.select(&ring);
    sync(&mut state, &ring);

    let animation = &state.animation;
    let multi = animation.multi.as_ref().expect("멀티프레임");
    assert!(
        animation.frames.is_none(),
        "멀티프레임을 프레임으로 오인했다"
    );
    assert_eq!(multi.animations().collect::<Vec<_>>(), vec!["nw", "c"]);
    assert_eq!(multi.len(), 2);
    let nw = multi.frames("nw").unwrap();
    assert_eq!((nw[0].delay, nw[1].delay), (80, 40));
    assert_eq!(animation.length(), 120);

    // 애니메이션 선택은 시간을 0으로 되돌린다.
    let mut state = state;
    state.animation.tick(0.09);
    assert_eq!(state.animation.current_index(), Some(1));
    state.animation.select_multi(1);
    assert_eq!(state.animation.multi_animator.selected(), Some(1));
    assert_eq!(state.animation.time(), 0);
    drop(fixture);
}

#[test]
fn overlay_merges_base_and_add_with_offset() {
    let (fixture, path) = Fixture::new();
    let mut state = open_state(&path);
    let base = find_row(&state, "base");
    let add = find_row(&state, "add");
    state.select(&base);
    sync(&mut state, &base);
    state.animation.overlay_options.delay_offset = 150;
    let document = state.document.as_ref().expect("문서");
    state
        .animation
        .attach_overlay(document, &add)
        .expect("오버레이");

    let overlay = state.animation.overlay.as_ref().expect("오버레이");
    assert_eq!(
        overlay.merged.len(),
        5,
        "경계 합집합: 0/100/150/200/250/350"
    );
    assert_eq!(overlay.merged.total_delay(), 350);
    // 옵션을 바꾸면 다시 계획한다.
    state.animation.overlay_options.delay_offset = 0;
    state.animation.rebuild_overlay();
    assert_eq!(
        state
            .animation
            .overlay
            .as_ref()
            .unwrap()
            .merged
            .total_delay(),
        300
    );
    drop(fixture);
}

#[test]
fn overlay_playback_reaches_the_tail_after_base_ends() {
    // 겹친 계획이 기준 애니메이션보다 길 때(기준이 끝난 뒤에는 겹친 쪽만 보인다) —
    // 시각을 기준 애니메이터에서 가져오면 그 구간을 재생하지 못하고 슬라이더도 되감겼다.
    let (fixture, path) = Fixture::new();
    let mut state = open_state(&path);
    let base = find_row(&state, "base"); // 100 + 200 = 300ms
    let add = find_row(&state, "add");
    state.select(&base);
    sync(&mut state, &base);
    state.animation.overlay_options.delay_offset = 200;
    let document = state.document.as_ref().expect("문서");
    state
        .animation
        .attach_overlay(document, &add)
        .expect("오버레이");
    assert_eq!(state.animation.length(), 400, "200 + 200(겹친 쪽)");
    state.animation.seek(350);
    assert_eq!(state.animation.time(), 350, "뒤쪽 구간으로 이동");
    state.animation.restart();
    state.animation.playing = true;
    state.animation.tick(0.35);
    assert_eq!(state.animation.time(), 350, "재생으로도 뒤쪽에 도달");
    drop(fixture);
}

/// GIF의 그래픽 제어 확장(0x21 0xF9) 수 = 프레임 수.
fn gif_frame_count(bytes: &[u8]) -> usize {
    bytes
        .windows(2)
        .filter(|window| window[0] == 0x21 && window[1] == 0xF9)
        .count()
}

#[test]
fn export_writes_gif_apng_and_png_sequence() {
    let (fixture, path) = Fixture::new();
    let mut state = open_state(&path);
    let base = find_row(&state, "base");
    state.select(&base);
    sync(&mut state, &base);
    let out = fixture.dir.join("out");
    let document = state.document.as_ref().expect("문서");

    state.animation.format = CaptureFormat::Apng;
    let apng = state
        .animation
        .export(document, &out, "base")
        .expect("APNG 저장");
    let bytes = std::fs::read(&apng).unwrap();
    let info = decode_apng(&bytes).expect("APNG 되읽기");
    let frames = info.frames;
    assert_eq!(frames.len(), 2, "프레임 2장");
    assert_eq!(
        frames.iter().map(|(_, delay)| *delay).collect::<Vec<_>>(),
        vec![100, 200],
        "지연은 원본 delay 그대로"
    );

    state.animation.format = CaptureFormat::Gif;
    let gif = state
        .animation
        .export(document, &out, "base")
        .expect("GIF 저장");
    let bytes = std::fs::read(&gif).unwrap();
    assert_eq!(&bytes[..6], b"GIF89a");
    assert_eq!(gif_frame_count(&bytes), 2);

    state.animation.format = CaptureFormat::PngSequence;
    let first = state
        .animation
        .export(document, &out, "base")
        .expect("PNG 시퀀스");
    assert_eq!(first.file_name().unwrap(), "base_000.png");
    let folder = first.parent().unwrap();
    let mut names: Vec<String> = std::fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    assert_eq!(names, vec!["base_000.png", "base_001.png"]);
    drop(fixture);
}

#[test]
fn clip_trims_time_and_crops_output() {
    let (fixture, path) = Fixture::new();
    let mut state = open_state(&path);
    let base = find_row(&state, "base");
    state.select(&base);
    sync(&mut state, &base);
    state.animation.clip.start_ms = Some(50);
    state.animation.clip.stop_ms = Some(250);
    state.animation.clip.left = Some(0);
    state.animation.clip.top = Some(0);
    state.animation.clip.right = Some(1);
    state.animation.clip.bottom = Some(1);
    state.animation.format = CaptureFormat::Apng;
    let document = state.document.as_ref().expect("문서");
    let apng = state
        .animation
        .export(document, &fixture.dir.join("clip"), "clip")
        .expect("클립 저장");
    let info = decode_apng(&std::fs::read(&apng).unwrap()).expect("되읽기");
    let frames = info.frames;
    assert_eq!(frames.len(), 2);
    assert_eq!(
        frames.iter().map(|(_, delay)| *delay).collect::<Vec<_>>(),
        vec![50, 150],
        "50ms에서 시작해 250ms에서 끊는다"
    );
    assert_eq!((info.width, info.height), (1, 1), "1×1로 자른다");
    drop(fixture);
}

#[test]
fn viewer_controls_play_pause_step_and_record() {
    let (fixture, path) = Fixture::new();
    let mut state = open_state(&path);
    let base = find_row(&state, "base");
    state.select(&base);
    sync(&mut state, &base);

    let mut harness = Harness::builder()
        .with_size(egui::vec2(900.0, 900.0))
        .allow_missing_glyphs()
        .build_ui_state(
            |ui, state: &mut AppState| wcr_app::tabs::viewer::show(ui, state),
            state,
        );
    harness.run();
    assert!(
        harness
            .query_all_by_label_contains("일시정지")
            .next()
            .is_some(),
        "재생 버튼이 없다: {:?}",
        harness.unnamed_widgets()
    );
    harness.get_by_label_contains("일시정지").click();
    harness.run();
    assert!(!harness.state().animation.playing, "일시정지가 안 먹었다");
    assert!(
        harness.query_all_by_label_contains("재생").next().is_some(),
        "재생 버튼으로 돌아오지 않았다"
    );

    harness.get_by_label_contains("다음 프레임").click();
    harness.run();
    assert_eq!(
        harness.state().animation.time(),
        100,
        "다음 프레임으로 이동"
    );

    // 녹화 접이식을 열고 형식을 APNG로 바꾼 뒤 저장한다.
    harness.get_by_label_contains("녹화").click();
    harness.run();
    assert!(
        harness
            .query_all_by_label_contains("녹화 저장")
            .next()
            .is_some(),
        "녹화 저장 버튼이 없다"
    );
    harness.state_mut().animation.format = CaptureFormat::Apng;
    harness.run();
    harness.get_by_label_contains("녹화 저장").click();
    harness.run();
    let exported = harness.state().last_export.clone().expect("녹화 저장 경로");
    assert_eq!(exported.extension().unwrap(), "png");
    let info = decode_apng(&std::fs::read(&exported).unwrap()).expect("PNG(APNG) 되읽기");
    assert_eq!(info.frames.len(), 2);
    drop(fixture);
}
