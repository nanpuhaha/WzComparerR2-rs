//! MapRender Slice 2 통합 테스트(로컬·합성).
//!
//! 합성 `Map.wz`(`wcr_wz::testkit::sample_maprender_slice2_bytes`)를 실제 파일로 써서 **앱의 열기
//! 경로**로 맵을 읽고, Slice 2가 더한 것 — 애니메이션 프레임(알파 보간·가산 혼합), 몹/NPC·리액터,
//! 파티클/조명 표식, `screenMode` 해상도 프리셋, 미니맵 오버레이, 포탈 안내(Graph·AreaCode·맵
//! 이름) — 을 확인한다. 게임 자산은 쓰지 않는다.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use egui_kittest::Harness;
use kittest::Queryable as _;
use wcr_app::tabs::maprender;
use wcr_app::{AppState, NodePath};
use wcr_wz::testkit;

/// 임시 폴더 하나(테스트가 끝나면 지운다).
struct Fixture {
    dir: PathBuf,
}

impl Fixture {
    fn map() -> (Self, PathBuf) {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let sequence = COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("wcr-map2-{}-{sequence}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("임시 폴더");
        let path = dir.join("Map.wz");
        std::fs::write(&path, testkit::sample_maprender_slice2_bytes()).expect("픽스처 쓰기");
        (Self { dir }, path)
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.dir).ok();
    }
}

/// 픽스처를 열고 모든 이미지를 펼친 상태.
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
    let row = find_row(&state, "100000001.img").expect("맵 이미지 행");
    state.select(&row);
    (fixture, state)
}

/// 화면의 모든 픽셀에서 처음 만나는 그 색의 좌표.
fn find_color(image: &wcr_render::RasterImage, color: [u8; 4]) -> Option<(u32, u32)> {
    for y in 0..image.height() {
        for x in 0..image.width() {
            if image.pixel(x as i32, y as i32) == Some(color) {
                return Some((x, y));
            }
        }
    }
    None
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
fn parses_reactors_particles_light_and_portal_hints() {
    let (_fixture, mut state) = selected_state();
    state.refresh_maprender(&egui::Context::default(), (160.0, 120.0));

    let data = state.maprender.data.as_ref().expect("맵 데이터");
    assert_eq!(data.id, Some(100_000_001));
    assert_eq!(data.reactors.len(), 1);
    assert_eq!(data.reactors[0].id, 2_210_000);
    assert_eq!(data.particles.len(), 1);
    assert_eq!(data.particles[0].placements.len(), 2);
    let light = data.light.as_ref().expect("조명");
    assert_eq!(light.mode, 1);
    assert_eq!(light.lights.len(), 1);
    assert_eq!((light.lights[0].x, light.lights[0].y), (25, 25));
    assert!((light.luminance_limit - 0.75).abs() < 1e-6);

    // 미니맵 canvas는 `_outlink`로 다른 이미지(24×12)에서 읽는다.
    let note = state.maprender.note.clone().unwrap_or_default();
    assert!(note.contains("미니맵 60×40 (24×12 해석)"), "{note}");

    // 포탈 안내: `Graph.img`의 건너가는 맵과 문서 안 `String/Map.img`의 이름.
    let start = state
        .maprender
        .portal_hint(0)
        .expect("첫 포탈 안내")
        .to_owned();
    assert!(start.contains("#0 sp"), "{start}");
    assert!(start.contains("→ 100000000 (헤네시스)"), "{start}");
    let town = state
        .maprender
        .portal_hint(1)
        .expect("둘째 포탈 안내")
        .to_owned();
    assert!(town.contains("#1 pt0"), "{town}");
    assert!(town.contains("→ 100000001"), "{town}");
    // `Graph:` 대상에는 맵 이름(없으면 지역)이 붙는다.
    assert!(
        town.contains("Graph: 100000002 (헤네시스), 100000003 (헤네시스)"),
        "{town}"
    );

    // 커서가 포탈 핀 위에 있으면 그 포탈의 안내를 돌려준다(원본 Tooltip). 히트 테스트는 화면
    // 좌표다 — 포탈 (50,30)은 160×120 화면(fit_all 1배, 중심 30,20)에서 (100,70), 핀은 (100,54).
    let (index, hint) = state
        .maprender
        .portal_tooltip_at_screen((100.0, 54.0))
        .expect("포탈 위");
    assert_eq!(index, 1);
    assert!(hint.contains("Graph: 100000002"), "{hint}");
    // 핀에서 10px 넘게 떨어진 곳은 집지 않는다.
    assert!(
        state
            .maprender
            .portal_tooltip_at_screen((100.0, 20.0))
            .is_none()
    );
    assert!(
        state
            .maprender
            .portal_tooltip_at_screen((0.0, 0.0))
            .is_none()
    );
}

#[test]
fn renders_mobs_npcs_reactors_and_screen_mode_backs() {
    let (_fixture, mut state) = selected_state();
    let context = egui::Context::default();
    state.refresh_maprender(&context, (160.0, 120.0));

    let stats = state.maprender.stats.clone();
    assert_eq!(stats.mobs, 1, "{stats:?}");
    assert_eq!(stats.npcs, 1, "{stats:?}");
    assert_eq!(stats.reactors, 1, "{stats:?}");
    assert_eq!(stats.missing, 0, "{stats:?}");
    // `screenMode` 2 배경은 창 크기(160×120)에서 그리지 않는다.
    assert_eq!(stats.backs, 1, "{stats:?}");
    let image = state
        .maprender
        .preview
        .as_ref()
        .expect("미리보기")
        .image
        .clone();
    assert!(find_color(&image, [240, 140, 40, 255]).is_some(), "몹");
    assert!(find_color(&image, [40, 210, 210, 255]).is_some(), "NPC");
    assert!(find_color(&image, [60, 200, 90, 255]).is_some(), "리액터");
    assert!(
        find_color(&image, [90, 90, 96, 255]).is_none(),
        "화면 모드 배경"
    );

    // 해상도 프리셋을 1024×768로 두면 `screenMode` 2 배경이 나타난다(원본 `IsBackVisible`).
    state.maprender.options.screen = Some((1024, 768));
    state.maprender.mark_dirty();
    state.refresh_maprender(&context, (160.0, 120.0));
    assert_eq!(
        state.maprender.stats.backs, 2,
        "{:?}",
        state.maprender.stats
    );
    let image = state
        .maprender
        .preview
        .as_ref()
        .expect("미리보기")
        .image
        .clone();
    assert!(
        find_color(&image, [90, 90, 96, 255]).is_some(),
        "화면 모드 배경"
    );

    // 몹만 끄기 → NPC·리액터는 남는다.
    state.maprender.options.show_mobs = false;
    state.maprender.mark_dirty();
    state.refresh_maprender(&context, (160.0, 120.0));
    let stats = &state.maprender.stats;
    assert_eq!((stats.mobs, stats.npcs, stats.reactors), (0, 1, 1));

    // 파티클·조명 표식(기본은 꺼져 있다).
    assert_eq!(state.maprender.stats.particles, 0);
    state.maprender.options.show_particles = true;
    state.maprender.options.show_lights = true;
    state.maprender.mark_dirty();
    state.refresh_maprender(&context, (160.0, 120.0));
    assert_eq!(state.maprender.stats.particles, 1);
    assert_eq!(state.maprender.stats.lights, 1);
}

#[test]
fn animation_frames_advance_with_alpha_and_additive_blend() {
    let (_fixture, mut state) = selected_state();
    let context = egui::Context::default();
    // 배경만 남겨 픽셀을 읽기 쉽게 한다.
    state.maprender.options.show_tiles = false;
    state.maprender.options.show_objects = false;
    state.maprender.options.show_life = false;
    state.maprender.options.show_reactors = false;
    state.maprender.mark_dirty();

    // t=0: 첫 프레임(a0=0)은 보이지 않는다.
    state.maprender.options.time_ms = 0;
    state.maprender.mark_dirty();
    state.refresh_maprender(&context, (160.0, 120.0));
    let zero = state
        .maprender
        .preview
        .as_ref()
        .expect("미리보기")
        .image
        .clone();

    // t=50: 첫 프레임이 절반 알파(≈128)로 나타난다.
    state.maprender.options.time_ms = 50;
    state.maprender.mark_dirty();
    state.refresh_maprender(&context, (160.0, 120.0));
    let half = state
        .maprender
        .preview
        .as_ref()
        .expect("미리보기")
        .image
        .clone();
    let mut half_hit = false;
    for y in 0..half.height() {
        for x in 0..half.width() {
            if let Some([r, g, b, a]) = half.pixel(x as i32, y as i32)
                && (200..=240).contains(&r)
                && (30..=60).contains(&g)
                && (30..=60).contains(&b)
                && (120..=136).contains(&a)
            {
                half_hit = true;
            }
        }
    }
    assert!(half_hit, "절반 알파 프레임");
    assert_ne!(zero.pixels(), half.pixels());

    // t=100: 둘째 프레임(파랑, `blend`)은 가산 혼합으로 투명 바탕에 그대로 더해진다.
    state.maprender.options.time_ms = 100;
    state.maprender.mark_dirty();
    state.refresh_maprender(&context, (160.0, 120.0));
    let second = state
        .maprender
        .preview
        .as_ref()
        .expect("미리보기")
        .image
        .clone();
    assert!(
        find_color(&second, [40, 80, 220, 255]).is_some(),
        "둘째 프레임(가산)"
    );

    // 이동 오브젝트(`moveType 3`, 원)는 시각에 따라 자리가 바뀐다(원본 `GetMovingObjPos`).
    state.maprender.options.show_back = false;
    state.maprender.options.show_tiles = false;
    state.maprender.options.show_life = false;
    state.maprender.options.show_reactors = false;
    state.maprender.options.show_objects = true;
    state.maprender.options.time_ms = 0;
    state.maprender.mark_dirty();
    state.refresh_maprender(&context, (160.0, 120.0));
    let moved = state
        .maprender
        .preview
        .as_ref()
        .expect("미리보기")
        .image
        .clone();
    // 월드 (20,10) + 원 반지름 6 → 화면 (76,50), 기준점 (2,4) → 왼쪽 74, 위 46.
    assert!(
        find_color(&moved, [250, 210, 40, 255]).is_some(),
        "이동 오브젝트 첫 프레임"
    );
    state.maprender.options.time_ms = 500;
    state.maprender.mark_dirty();
    state.refresh_maprender(&context, (160.0, 120.0));
    let turned = state
        .maprender
        .preview
        .as_ref()
        .expect("미리보기")
        .image
        .clone();
    assert!(
        find_color(&turned, [250, 120, 40, 255]).is_some(),
        "둘째 프레임(이동 뒤)"
    );

    // 재생 중일 때만 시각이 나아간다.
    state.maprender.options.time_ms = 0;
    state.maprender.playing = false;
    state.maprender.advance_animation(50.0);
    assert_eq!(state.maprender.options.time_ms, 0);
    state.maprender.playing = true;
    state.maprender.advance_animation(50.0);
    assert_eq!(state.maprender.options.time_ms, 50);
    // 한 번에 너무 큰 간격은 100ms까지만 반영한다.
    state.maprender.advance_animation(5_000.0);
    assert_eq!(state.maprender.options.time_ms, 150);
    state.maprender.playing = false;
}

#[test]
fn animation_uol_frames_and_backslash_inlinks_resolve() {
    // 몹 그림의 둘째 프레임은 `Uol("../0")`, NPC 그림은 `_inlink`(`stand\real`)다. 둘 다 예전에는
    // `texture_node`가 실패해 그 스프라이트(몹·NPC)가 통째로 `missing`이 됐다.
    let (_fixture, mut state) = selected_state();
    let context = egui::Context::default();
    state.refresh_maprender(&context, (160.0, 120.0));
    let stats = state.maprender.stats.clone();
    assert_eq!((stats.mobs, stats.npcs), (1, 1), "{stats:?}");
    assert_eq!(stats.missing, 0, "{stats:?}");

    // 둘째 프레임 시점(첫 프레임 delay 180ms)에도 몹이 그려진다 — UOL 프레임이 풀렸다는 뜻이다.
    state.maprender.options.time_ms = 200;
    state.maprender.mark_dirty();
    state.refresh_maprender(&context, (160.0, 120.0));
    let image = state
        .maprender
        .preview
        .as_ref()
        .expect("미리보기")
        .image
        .clone();
    assert!(
        find_color(&image, [240, 140, 40, 255]).is_some(),
        "몹(UOL 프레임)"
    );
    assert!(
        find_color(&image, [40, 210, 210, 255]).is_some(),
        "NPC(_inlink)"
    );
}

#[test]
fn minimap_overlay_has_camera_rect_and_follows_camera() {
    let (_fixture, mut state) = selected_state();
    let context = egui::Context::default();
    state.refresh_maprender(&context, (160.0, 120.0));

    let minimap = state.maprender.minimap.as_ref().expect("미니맵 오버레이");
    assert!(minimap.width <= 320 && minimap.height <= 200);
    // 카메라 사각형은 노란 테두리로 그려진다(원본 `UIMiniMap`).
    assert!(
        find_color(&minimap.image, [255, 220, 40, 255]).is_some(),
        "카메라 사각형"
    );
    let first = minimap.image.pixels().to_vec();

    // 뷰포트가 좁아지면 보이는 월드가 달라져 카메라 사각형도 달라진다.
    state.refresh_maprender(&context, (20.0, 15.0));
    let moved = state
        .maprender
        .minimap
        .as_ref()
        .expect("미니맵 오버레이")
        .image
        .pixels()
        .to_vec();
    assert_ne!(first, moved);
}

#[test]
fn map_tab_ui_exposes_slice2_controls() {
    let (_fixture, mut state) = selected_state();
    // 첫 렌더는 상태를 만들어 두고(캐시) UI 하네스가 그리게 한다.
    state.refresh_maprender(&egui::Context::default(), (600.0, 400.0));

    let mut harness = Harness::builder()
        .with_size(egui::vec2(900.0, 700.0))
        .allow_missing_glyphs()
        .build_ui_state(|ui, state: &mut AppState| maprender::show(ui, state), state);

    harness.run();
    assert!(harness.state().maprender.is_loaded());
    assert!(harness.state().maprender.preview.is_some());

    // 재생 → 시각 진행 → 일시정지. (재생 중에는 계속 다시 그리라고 요청하므로 `step`으로 돈다.)
    harness.get_by_label("재생").click();
    harness.step();
    assert!(harness.state().maprender.playing);
    harness.state_mut().maprender.advance_animation(16.0);
    harness.step();
    assert!(harness.state().maprender.options.time_ms > 0);
    harness.get_by_label("일시정지").click();
    harness.step();
    assert!(!harness.state().maprender.playing);
    harness.run();

    // Layer toggles.
    harness.get_by_label("몹").click();
    harness.run();
    assert!(!harness.state().maprender.options.show_mobs);
    harness.get_by_label("리액터").click();
    harness.run();
    assert!(!harness.state().maprender.options.show_reactors);
    harness.get_by_label("미니맵").click();
    harness.run();
    assert!(!harness.state().maprender.options.show_minimap);
    harness.get_by_label("파티클 표시").click();
    harness.run();
    assert!(harness.state().maprender.options.show_particles);

    // 접근성: 이름 없는 입력이 없어야 한다.
    assert!(
        harness.unnamed_widgets().is_empty(),
        "{:?}",
        harness.unnamed_widgets()
    );
}

// ---------------------------------------------------------------------------
// 골든: Slice 2 맵의 파싱 요약 + 합성 결과 체크섬 + 미니맵·포탈 안내
// ---------------------------------------------------------------------------

fn golden_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../golden/map")
}

fn golden_report(state: &AppState) -> String {
    let data = state.maprender.data.as_ref().expect("맵 데이터");
    let preview = state.maprender.preview.as_ref().expect("미리보기");
    let stats = &state.maprender.stats;
    let mut lines = data.summary_lines();
    lines.push(format!(
        "render={}x{} backs={} objects={} tiles={} mobs={} npcs={} reactors={} particles={} lights={} culled={} missing={}",
        preview.width,
        preview.height,
        stats.backs,
        stats.objects,
        stats.tiles,
        stats.mobs,
        stats.npcs,
        stats.reactors,
        stats.particles,
        stats.lights,
        stats.culled,
        stats.missing
    ));
    for (index, hint) in state.maprender.portal_hints.iter().enumerate() {
        lines.push(format!("portal{index}={hint}"));
    }
    if let Some(minimap) = state.maprender.minimap.as_ref() {
        lines.push(format!(
            "minimap={}x{} fnv1a64={:016x}",
            minimap.width,
            minimap.height,
            fnv1a64(minimap.image.pixels())
        ));
    }
    lines.push(format!(
        "frame_fnv1a64={:016x}",
        fnv1a64(preview.image.pixels())
    ));
    lines.join("\n") + "\n"
}

#[test]
fn golden_slice2_map_report() {
    let (_fixture, mut state) = selected_state();
    let context = egui::Context::default();
    state.refresh_maprender(&context, (160.0, 120.0));
    // 모든 표식까지 켠 화면을 골든으로 둔다(그리기 경로가 바뀌면 체크섬이 달라진다).
    state.maprender.options.show_footholds = true;
    state.maprender.options.show_portals = true;
    state.maprender.options.show_particles = true;
    state.maprender.options.show_lights = true;
    state.maprender.options.time_ms = 250;
    state.maprender.mark_dirty();
    state.refresh_maprender(&context, (160.0, 120.0));

    let report = golden_report(&state);
    let dir = golden_dir();
    if std::env::var("WCR_UPDATE_GOLDEN").ok().as_deref() == Some("1") {
        std::fs::create_dir_all(&dir).expect("골든 폴더");
        std::fs::write(dir.join("slice2_report.txt"), &report).expect("골든 쓰기");
        return;
    }
    let expected = std::fs::read_to_string(dir.join("slice2_report.txt"))
        .expect("골든 리포트가 없다 — WCR_UPDATE_GOLDEN=1로 만든다");
    assert_eq!(report, expected);
}
