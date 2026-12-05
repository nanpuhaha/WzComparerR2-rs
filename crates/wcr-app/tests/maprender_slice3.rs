//! MapRender Slice 3 통합 테스트(로컬·합성).
//!
//! 합성 `Map.wz`(`wcr_wz::testkit::sample_maprender_slice3_bytes`)를 실제 파일로 써서 **앱의 열기
//! 경로**로 맵을 읽고, Slice 3가 더한 것 — 발판 위 몹 AI(결정적 스텝), 사다리 디버그, 스킬·아바타
//! 미리보기 배치·끌기, 현재 화면/전체 맵 PNG 캡처 — 을 확인한다. 게임 자산은 쓰지 않는다.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use egui_kittest::Harness;
use kittest::Queryable as _;
use wcr_app::tabs::maprender;
use wcr_app::{AppState, NodePath};
use wcr_wz::testkit;

struct Fixture {
    dir: PathBuf,
}

impl Fixture {
    fn map() -> (Self, PathBuf) {
        Self::with_bytes(testkit::sample_maprender_slice3_bytes())
    }

    fn with_bytes(bytes: Vec<u8>) -> (Self, PathBuf) {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let sequence = COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("wcr-map3-{}-{sequence}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("임시 폴더");
        let path = dir.join("Map.wz");
        std::fs::write(&path, bytes).expect("픽스처 쓰기");
        (Self { dir }, path)
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.dir).ok();
    }
}

fn expanded_state(path: &std::path::Path) -> AppState {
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
    for path in images {
        state.toggle(&path);
    }
    while state.ensure_expanded_images() {}
    state.expand_all();
    state.ensure_tree_rows();
    state
}

fn find_row(state: &AppState, name: &str) -> Option<NodePath> {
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
}

fn selected_state() -> (Fixture, AppState) {
    let (fixture, path) = Fixture::map();
    let mut state = expanded_state(&path);
    let row = find_row(&state, "100000002.img").expect("맵 이미지 행");
    state.select(&row);
    let mut export = std::env::temp_dir();
    export.push(format!("wcr-map3-export-{}", std::process::id()));
    state.export_dir = export;
    (fixture, state)
}

/// 다른 픽스처(맵 이미지 이름 다름)로 같은 준비를 한다.
fn selected_state_from(bytes: Vec<u8>, image_name: &str) -> (Fixture, AppState) {
    let (fixture, path) = Fixture::with_bytes(bytes);
    let mut state = expanded_state(&path);
    let row = find_row(&state, image_name).expect("맵 이미지 행");
    state.select(&row);
    let mut export = std::env::temp_dir();
    export.push(format!("wcr-map3-export-{}", std::process::id()));
    state.export_dir = export;
    (fixture, state)
}

/// 64비트 FNV-1a(골든 체크섬 — 암호학적 해시가 아니다).
fn fnv1a64(bytes: &[u8]) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

#[test]
fn ai_simulation_is_deterministic_and_stays_on_footholds() {
    let (_fixture, mut first) = selected_state();
    let (_fixture2, mut second) = selected_state();
    let context = egui::Context::default();
    first.refresh_maprender(&context, (200.0, 160.0));
    second.refresh_maprender(&context, (200.0, 160.0));

    // 처음에는 발판 위에 서 있다(몹 y=80).
    let initial = first.maprender.life_poses();
    let mob = *initial.get(&0).expect("몹 자세");
    assert!((mob.y - 80.0).abs() < 1.0, "{mob:?}");
    assert!(matches!(mob.animation, wcr_core::map::LifeAnimation::Stand));

    first.map_sim_reset();
    second.map_sim_reset();
    assert_eq!(first.maprender.sim_steps, 0);
    for _ in 0..180 {
        first.map_sim_step();
        second.map_sim_step();
    }
    assert_eq!(first.maprender.sim_steps, 180);
    assert_eq!(first.maprender.life_poses(), second.maprender.life_poses());

    first.refresh_maprender(&context, (200.0, 160.0));
    let pose = first
        .maprender
        .life_poses()
        .get(&0)
        .copied()
        .expect("몹 자세");
    // 6초 동안 rx0=10..rx1=170 안에서 발판 높이를 따라간다(경사 3번은 y=80→60).
    assert!(pose.x >= 9.0 && pose.x <= 171.0, "{pose:?}");
    assert!(pose.y >= 59.0 && pose.y <= 86.5, "{pose:?}");
    let stats = first.maprender.stats.clone();
    assert_eq!(stats.mobs, 1, "{stats:?}");
    assert_eq!(stats.npcs, 1, "{stats:?}");
    assert_eq!(stats.missing, 0, "{stats:?}");

    // AI를 끄면 맵 데이터의 `x`/`y`와 `stand`로 돌아간다.
    first.maprender.sim_enabled = false;
    first.maprender.mark_dirty();
    first.refresh_maprender(&context, (200.0, 160.0));
    assert!(first.maprender.life_poses().is_empty());
    let (total, _moving) = first.maprender.simulation_summary();
    assert_eq!(total, 2);
}

#[test]
fn simulation_play_and_ladder_debug_are_wired() {
    let (_fixture, mut state) = selected_state();
    let context = egui::Context::default();
    state.refresh_maprender(&context, (200.0, 160.0));

    state.map_sim_toggle();
    assert!(state.maprender.sim_playing);
    // 재생 중 실제 시간이 흐르면 고정 33ms 스텝으로 진행한다.
    state.advance_map_simulation(100.0);
    assert_eq!(state.maprender.sim_steps, 3);
    state.map_sim_toggle();
    assert!(!state.maprender.sim_playing);

    state.maprender.options.show_ladders = true;
    state.maprender.mark_dirty();
    state.refresh_maprender(&context, (200.0, 160.0));
    assert_eq!(state.maprender.stats.ladders, 1);
}

#[test]
fn full_map_capture_covers_the_whole_bounds() {
    let (_fixture, mut state) = selected_state();
    let context = egui::Context::default();
    state.refresh_maprender(&context, (200.0, 160.0));
    state.maprender.sim_enabled = false;
    state.maprender.mark_dirty();
    state.refresh_maprender(&context, (200.0, 160.0));

    let target = state.export_map_full_png().expect("전체 맵 PNG");
    let bytes = std::fs::read(&target).expect("PNG 읽기");
    // PNG 서명 + IHDR 폭/높이 = 맵 경계(200×120, 1:1).
    assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n");
    assert_eq!(&bytes[12..16], b"IHDR");
    let width = u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]);
    let height = u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]);
    assert_eq!((width, height), (200, 120));
    assert_eq!(
        state.maprender.last_full_png.as_deref(),
        Some(target.as_path())
    );
    assert!(
        state.status.contains("맵 전체를 저장했다"),
        "{}",
        state.status
    );
    std::fs::remove_file(&target).ok();
}

/// 전체 맵 캡처가 시차 배경을 블록마다 다시 놓지 않는지(원본 `FrmMapRender2.Capture`처럼
/// `Camera.Center` 하나를 기준으로 그린다) — 4200폭 맵을 2048 블록으로 나눈다.
#[test]
fn full_map_capture_draws_parallax_back_once() {
    let (_fixture, mut state) = selected_state_from(
        testkit::sample_maprender_wide_capture_bytes(),
        "100000004.img",
    );
    let context = egui::Context::default();
    state.refresh_maprender(&context, (400.0, 120.0));
    let (pixels, width, height) = state.render_map_full().expect("전체 맵 렌더");
    assert_eq!((width, height), (4200, 120));
    assert_eq!(pixels.len(), 4200 * 120 * 4);
    // 배경(8×8, `rx=0` 화면 고정)은 캡처 가운데에 **한 번**만 놓인다.
    let mut drawn = Vec::new();
    for y in 0..height {
        for x in 0..width {
            let index = ((y * width + x) * 4) as usize;
            if pixels[index..index + 4] == [50, 210, 80, 255] {
                drawn.push((x, y));
            }
        }
    }
    assert_eq!(drawn.len(), 64, "배경이 블록마다 다시 그려졌다: {drawn:?}");
    let (min_x, max_x) = drawn.iter().fold((u32::MAX, 0), |(min, max), (x, _)| {
        (min.min(*x), max.max(*x))
    });
    assert_eq!((min_x, max_x), (2100, 2107), "캡처 가운데가 아니다");
}

/// 16M 픽셀을 넘는 맵(8000×3000)은 `zoom < 1.0`으로 한 장에 줄여 그린다. 그때도 카메라 중심이
/// **월드** 중심이어야 왼쪽 위·오른쪽 아래 마커가 모두 찍힌다(예전에는 출력 픽셀 크기로 중심을
/// 계산해 오른쪽·아래가 잘리고 왼쪽 위에 검은 여백이 생겼다).
#[test]
fn downscaled_full_map_capture_keeps_the_world_center() {
    let (_fixture, mut state) = selected_state_from(
        testkit::sample_maprender_huge_capture_bytes(),
        "100000005.img",
    );
    let context = egui::Context::default();
    state.refresh_maprender(&context, (400.0, 120.0));
    let (pixels, width, height) = state.render_map_full().expect("전체 맵 렌더");

    // 24M 픽셀 → 캡처 상한(16M) 이하로 줄인 한 장이고, 비율은 맵 그대로다.
    assert!(
        u64::from(width) * u64::from(height) <= 16 * 1024 * 1024,
        "{width}×{height}"
    );
    assert!(width < 8000 && height < 3000, "{width}×{height}");
    let ratio = f64::from(width) / f64::from(height);
    assert!((ratio - 8000.0 / 3000.0).abs() < 0.01, "{ratio}");
    assert_eq!(pixels.len(), (width * height * 4) as usize);

    // 두 마커(자홍 = 왼쪽 위, Qing록 = 오른쪽 아래)의 위치를 모두 찾는다.
    const TL: [u8; 4] = [255, 0, 255, 255];
    const BR: [u8; 4] = [0, 255, 255, 255];
    let (mut tl_min, mut tl_max) = ((u32::MAX, u32::MAX), (0_u32, 0_u32));
    let (mut br_min, mut br_max) = ((u32::MAX, u32::MAX), (0_u32, 0_u32));
    for y in 0..height {
        for x in 0..width {
            let index = ((y * width + x) * 4) as usize;
            let pixel = &pixels[index..index + 4];
            if pixel == TL {
                tl_min = (tl_min.0.min(x), tl_min.1.min(y));
                tl_max = (tl_max.0.max(x), tl_max.1.max(y));
            } else if pixel == BR {
                br_min = (br_min.0.min(x), br_min.1.min(y));
                br_max = (br_max.0.max(x), br_max.1.max(y));
            }
        }
    }
    // 왼쪽 위 모서리: 마커가 (0,0)에서 시작해 10px×축소배율만큼 차지한다.
    assert!(
        tl_min.0 <= 2 && tl_min.1 <= 2 && tl_max.0 >= 5 && tl_max.1 >= 5,
        "왼쪽 위 마커가 모서리에 없다: {tl_min:?}..{tl_max:?}"
    );
    // 오른쪽 아래 모서리: 잘리지 않고 끝까지 찍혔다(마지막 몇 픽셀은 줄임 반올림으로 비어 있을 수
    // 있으므로 20px 안에서 본다). 수정 전에는 이 마커가 그림 밖으로 나가 아예 없었다.
    assert!(
        br_min.0 >= width - 20 && br_min.1 >= height - 20 && br_max.0 >= width - 20,
        "오른쪽 아래 마커가 잘렸다: {br_min:?}..{br_max:?} (캡처 {width}×{height})"
    );
}

/// 같은 문서 안에서 다른 맵을 고르면 이전 맵의 미리보기·끌기·시뮬레이션 시간이 남지 않는다.
#[test]
fn switching_maps_clears_preview_and_simulation_state() {
    let (_fixture, mut state) = selected_state_from(
        testkit::sample_maprender_huge_capture_bytes(),
        "100000005.img",
    );
    let context = egui::Context::default();
    state.refresh_maprender(&context, (200.0, 160.0));
    state.maprender.preview_key = "Skill/50000.img/summon/0".to_owned();
    assert!(state.map_place_preview_at_screen((100.0, 80.0)));
    state.maprender.sim_accumulator_ms = 21.0;
    state.maprender.preview_drag = Some(0);
    assert_eq!(state.maprender.placed_previews.len(), 1);

    let row = find_row(&state, "100000006.img").expect("둘째 맵 이미지 행");
    state.select(&row);
    state.refresh_maprender(&context, (200.0, 160.0));

    assert!(state.maprender.is_loaded());
    assert!(state.maprender.placed_previews.is_empty());
    assert_eq!(state.maprender.preview_drag, None);
    assert!(!state.maprender.preview_armed);
    assert!(state.maprender.stats.preview_rects.is_empty());
    assert_eq!(state.maprender.sim_accumulator_ms, 0.0);
    assert_eq!(state.maprender.sim_steps, 0);
}

/// 미리보기를 모두 지우면 끌고 있던 인덱스와 지난 합성의 화면 사각형도 함께 비운다.
#[test]
fn clearing_all_previews_resets_drag_and_rects() {
    let (_fixture, mut state) = selected_state();
    let context = egui::Context::default();
    state.refresh_maprender(&context, (200.0, 160.0));
    state.maprender.preview_key = "Skill/50000.img/summon/0".to_owned();
    assert!(state.map_place_preview_at_screen((100.0, 80.0)));
    assert!(state.map_place_preview_at_screen((120.0, 80.0)));
    state.refresh_maprender(&context, (200.0, 160.0));
    assert_eq!(state.maprender.stats.preview_rects.len(), 2);
    assert!(state.map_begin_preview_drag((100.0, 80.0)));
    assert!(state.maprender.preview_drag.is_some());

    state.maprender.preview_armed = true;
    state.maprender.clear_previews();
    assert!(state.maprender.placed_previews.is_empty());
    assert_eq!(state.maprender.preview_drag, None);
    assert!(state.maprender.stats.preview_rects.is_empty());
    // 놓을 그림을 잡는 모드(배치)는 그대로 둔다.
    assert!(state.maprender.preview_armed);
}

/// 합성 뒤에 미리보기를 지워 `stats.preview_rects`의 인덱스가 목록 밖이어도 집기 판정이
/// 범위 밖 인덱스를 돌려주지 않는다.
#[test]
fn preview_hit_test_ignores_stale_rect_indices() {
    let (_fixture, mut state) = selected_state();
    let context = egui::Context::default();
    state.refresh_maprender(&context, (200.0, 160.0));
    state.maprender.preview_key = "Skill/50000.img/summon/0".to_owned();
    assert!(state.map_place_preview_at_screen((100.0, 80.0)));
    assert!(state.map_place_preview_at_screen((120.0, 80.0)));
    state.refresh_maprender(&context, (200.0, 160.0));
    assert_eq!(state.maprender.stats.preview_rects.len(), 2);
    // 다시 합성하지 않고 목록만 줄인다(사각형 인덱스 1이 목록 밖이 되는 상태).
    state.maprender.placed_previews.truncate(1);
    // 지워진 미리보기의 화면 사각형 안을 찍어도 범위 밖 인덱스를 돌려주면 안 된다.
    let hit = state.maprender.preview_at_screen((130.0, 60.0), 14.0);
    assert!(
        hit.is_none_or(|index| index < state.maprender.placed_previews.len()),
        "목록 밖 인덱스: {hit:?}"
    );
}

#[test]
fn preview_placement_drag_and_render() {
    let (_fixture, mut state) = selected_state();
    let context = egui::Context::default();
    state.refresh_maprender(&context, (200.0, 160.0));
    state.maprender.preview_key = "Skill/50000.img/summon/0".to_owned();

    // 화면 (50,40) → 월드 (0,0)? 카메라 중심·배율에 따라 다르므로 계산한 값으로 확인한다.
    let screen = (100.0, 80.0);
    let world = state
        .maprender
        .camera
        .as_ref()
        .expect("카메라")
        .screen_to_world(screen.0, screen.1);
    assert!(state.map_place_preview_at_screen(screen));
    assert_eq!(state.maprender.placed_previews.len(), 1);
    let placed = state.maprender.placed_previews[0].clone();
    assert_eq!(
        (placed.x, placed.y),
        (world.0.round() as i32, world.1.round() as i32)
    );
    assert!(!state.maprender.preview_armed);

    state.refresh_maprender(&context, (200.0, 160.0));
    assert_eq!(state.maprender.stats.previews, 1);
    assert_eq!(state.maprender.stats.missing, 0);

    // 끌기: 놓은 그림 위에서 시작해 오른쪽으로 옮긴다.
    let anchor = state
        .maprender
        .camera
        .as_ref()
        .expect("카메라")
        .world_to_screen(placed.x as f32, placed.y as f32);
    // 그림은 기준점(아래 가운데) 위로 40px 퍼진다 — 기준점 반경 14px 밖(30px 위)을 눌러도
    // 보이는 그림을 집을 수 있어야 한다.
    assert!(state.map_begin_preview_drag((anchor.0, anchor.1 - 30.0)));
    state.map_end_preview_drag();
    // 그림 밖(오른쪽 60px)은 잡지 않는다(지도 끌기로 넘어간다).
    assert!(!state.map_begin_preview_drag((anchor.0 + 60.0, anchor.1 - 30.0)));
    assert!(state.map_begin_preview_drag(anchor));
    state.map_drag_preview_to((anchor.0 + 20.0, anchor.1));
    state.map_end_preview_drag();
    let moved = state.maprender.placed_previews[0].clone();
    assert!(moved.x > placed.x, "{placed:?} → {moved:?}");
    assert_eq!(moved.y, placed.y);

    // 빈 키는 놓지 않는다.
    state.maprender.preview_key = "   ".to_owned();
    assert!(!state.map_place_preview_at_screen(screen));

    state.maprender.remove_last_preview();
    state.refresh_maprender(&context, (200.0, 160.0));
    assert_eq!(state.maprender.stats.previews, 0);
}

#[test]
fn map_tab_ui_exposes_slice3_controls() {
    let (_fixture, mut state) = selected_state();
    state.refresh_maprender(&egui::Context::default(), (900.0, 600.0));
    let mut harness = Harness::builder()
        .with_size(egui::vec2(1000.0, 900.0))
        .allow_missing_glyphs()
        .build_ui_state(|ui, state: &mut AppState| maprender::show(ui, state), state);

    harness.run();
    assert!(harness.state().maprender.is_loaded());
    assert!(
        harness.unnamed_widgets().is_empty(),
        "초기: {:?}",
        harness.unnamed_widgets()
    );

    // AI 재생/한 스텝/초기화.
    harness.get_by_label("AI 재생").click();
    harness.run();
    assert!(harness.state().maprender.sim_playing);
    assert!(
        harness.unnamed_widgets().is_empty(),
        "재생 중: {:?}",
        harness.unnamed_widgets()
    );
    harness.get_by_label("AI 일시정지").click();
    harness.run();
    assert!(!harness.state().maprender.sim_playing);
    assert!(
        harness.unnamed_widgets().is_empty(),
        "일시정지: {:?}",
        harness.unnamed_widgets()
    );
    harness.get_by_label("AI 한 스텝").click();
    harness.run();
    assert!(harness.state().maprender.sim_steps > 0);
    harness.get_by_label("AI 초기화").click();
    harness.run();
    assert_eq!(harness.state().maprender.sim_steps, 0);
    harness.get_by_label("몹 AI 표시").click();
    harness.run();
    assert!(!harness.state().maprender.sim_enabled);

    // 사다리 디버그·미리보기 배치 모드.
    harness.get_by_label("사다리 표시").click();
    harness.run();
    assert!(harness.state().maprender.options.show_ladders);
    harness.get_by_label("배치").click();
    harness.run();
    assert!(harness.state().maprender.preview_armed);
    assert!(
        harness.unnamed_widgets().is_empty(),
        "배치 모드: {:?}",
        harness.unnamed_widgets()
    );
    harness.get_by_label("배치 취소").click();
    harness.run();
    assert!(!harness.state().maprender.preview_armed);

    // 캡처 버튼도 이름으로 찾힌다(누르면 파일이 생긴다).
    harness.get_by_label("전체 맵 PNG").click();
    harness.run();
    assert!(
        harness.state().maprender.last_full_png.is_some(),
        "{}",
        harness.state().status
    );

    // 접근성: 이름 없는 위젯이 없어야 한다(텍스트 입력 포함).
    assert!(
        harness.unnamed_widgets().is_empty(),
        "{:?}",
        harness.unnamed_widgets()
    );

    // 맵이 사라진 상태(빈 화면)도 이름 없는 위젯이 없어야 한다.
    harness.state_mut().maprender.data = None;
    harness.state_mut().maprender.mark_dirty();
    harness.run();
    assert!(
        harness.unnamed_widgets().is_empty(),
        "캡처 오류: {:?}",
        harness.unnamed_widgets()
    );
}

// ---------------------------------------------------------------------------
// 골든: Slice 3 맵의 요약 + AI 궤적 + 합성/전체 캡처 체크섬
// ---------------------------------------------------------------------------

fn golden_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../golden/map")
}

fn slice3_report(state: &mut AppState) -> String {
    let context = egui::Context::default();
    state.refresh_maprender(&context, (200.0, 160.0));
    state.map_sim_reset();
    for _ in 0..90 {
        state.map_sim_step();
    }
    state.refresh_maprender(&context, (200.0, 160.0));
    let data = state.maprender.data.as_ref().expect("맵 데이터");
    let mut lines = data.summary_lines();
    let stats = &state.maprender.stats;
    let poses = state.maprender.life_poses();
    lines.push(format!(
        "sim steps={} life={} mobs={} npcs={} ladders={} previews={} missing={}",
        state.maprender.sim_steps,
        poses.len(),
        stats.mobs,
        stats.npcs,
        stats.ladders,
        stats.previews,
        stats.missing
    ));
    let mut keys: Vec<u32> = poses.keys().copied().collect();
    keys.sort_unstable();
    for key in keys {
        if let Some(pose) = poses.get(&key) {
            lines.push(format!(
                "pose{key}=x={:.1} y={:.1} flip={} ani={}",
                pose.x,
                pose.y,
                pose.flip,
                pose.animation.label()
            ));
        }
    }
    if let Some(simulation) = state.maprender.simulation.as_ref() {
        for controller in simulation.controllers() {
            lines.push(format!(
                "ai{}:id={} kind={:?} fh={} moving={}",
                controller.index(),
                controller.id(),
                controller.kind(),
                controller.foothold(),
                controller.animation().label()
            ));
        }
    }
    let preview = state.maprender.preview.as_ref().expect("미리보기");
    lines.push(format!(
        "frame={}x{} fnv1a64={:016x}",
        preview.width,
        preview.height,
        fnv1a64(preview.image.pixels())
    ));
    let target = state.export_map_full_png().expect("전체 맵 캡처");
    let bytes = std::fs::read(&target).expect("캡처 읽기");
    lines.push(format!(
        "capture={}x{} png_fnv1a64={:016x}",
        if bytes.len() > 24 {
            u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]])
        } else {
            0
        },
        if bytes.len() > 24 {
            u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]])
        } else {
            0
        },
        fnv1a64(&bytes)
    ));
    std::fs::remove_file(&target).ok();
    lines.join("\n") + "\n"
}

#[test]
fn golden_slice3_map_report() {
    let (_fixture, mut state) = selected_state();
    state.maprender.options.show_footholds = true;
    state.maprender.options.show_ladders = true;
    let report = slice3_report(&mut state);
    let dir = golden_dir();
    if std::env::var("WCR_UPDATE_GOLDEN").ok().as_deref() == Some("1") {
        std::fs::create_dir_all(&dir).expect("골든 폴더");
        std::fs::write(dir.join("slice3_report.txt"), &report).expect("골든 쓰기");
        return;
    }
    let expected = std::fs::read_to_string(dir.join("slice3_report.txt"))
        .expect("골든 리포트가 없다 — WCR_UPDATE_GOLDEN=1로 만든다");
    assert_eq!(report, expected);
}
