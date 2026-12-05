//! MapRender Slice 1 통합 테스트(로컬·합성).
//!
//! 합성 `Map.wz`(`wcr_wz::testkit::sample_map_wz_bytes`)를 실제 파일로 써서 **앱의 열기 경로**로
//! 맵을 읽고, 배경(`_outlink` 따라가기)·타일·오브젝트가 실제 색으로 그려지는지 본다.
//! 게임 자산은 쓰지 않는다.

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
        let dir = std::env::temp_dir().join(format!("wcr-map-{}-{sequence}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("임시 폴더");
        let path = dir.join("Map.wz");
        std::fs::write(&path, testkit::sample_map_wz_bytes()).expect("픽스처 쓰기");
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

#[test]
fn synthetic_map_parses_all_sections() {
    let (_fixture, path) = Fixture::map();
    let mut state = expanded_state(&path);
    let row = find_row(&state, "100000000.img").expect("맵 이미지 행");
    state.select(&row);
    state.refresh_maprender(&egui::Context::default(), (120.0, 80.0));

    let data = state.maprender.data.as_ref().expect("맵 데이터");
    assert_eq!(data.id, Some(100_000_000));
    assert_eq!(data.vrect, wcr_core::map::MapRect::new(0, 0, 80, 60));
    assert!(data.town);
    assert_eq!(data.bgm.as_deref(), Some("Bgm00/GoPicnic"));
    assert_eq!(data.map_mark.as_deref(), Some("henesys"));
    assert_eq!(data.backs.len(), 1);
    assert_eq!(data.layers[0].tile_set.as_deref(), Some("tsA"));
    assert_eq!(data.layers[0].tiles.len(), 2);
    assert_eq!(data.layers[0].objects.len(), 1);
    assert_eq!(data.footholds.len(), 1);
    assert_eq!(data.footholds[0].footholds[0].id, 1);
    assert_eq!(data.life.len(), 1);
    assert_eq!(data.life[0].kind, wcr_core::map::LifeKind::Npc);
    assert_eq!(data.portals.len(), 1);
    assert_eq!(data.portals[0].to_map, Some(100_000_000));
    assert_eq!(data.ladder_ropes.len(), 1);

    let mini = data.mini_map.as_ref().expect("미니맵");
    assert_eq!((mini.width, mini.height), (24, 12));
    assert_eq!(mini.mag, 2);
    assert_eq!(
        mini.canvas,
        Some(wcr_core::map::SpriteRef::Outlink(
            "Map/Map/Map1/_Canvas/100000000.img/miniMap/canvas".to_owned()
        ))
    );
    // 미니맵 canvas는 `_outlink`로 다른 이미지에서 읽는다 — 참고 문구에 크기가 남는다.
    let note = state.maprender.note.clone().unwrap_or_default();
    assert!(note.contains("24×12"), "{note}");
}

#[test]
fn synthetic_map_renders_back_tiles_and_object() {
    let (_fixture, path) = Fixture::map();
    let mut state = expanded_state(&path);
    let row = find_row(&state, "100000000.img").expect("맵 이미지 행");
    state.select(&row);
    let context = egui::Context::default();
    state.refresh_maprender(&context, (120.0, 80.0));

    let preview = state.maprender.preview.as_ref().expect("미리보기");
    assert_eq!((preview.width, preview.height), (120, 80));
    let stats = &state.maprender.stats;
    assert_eq!(stats.backs, 1, "{stats:?}");
    assert_eq!(stats.tiles, 2, "{stats:?}");
    assert_eq!(stats.objects, 1, "{stats:?}");
    // Slice 2부터 생명체도 그린다. 이 픽스처에는 NPC 그림(`Npc/9010000.img`)이 없어 하나가
    // `missing`으로 남는다(합성 픽스처의 한계 — 실제 데이터는 NPC 세트가 있다).
    assert_eq!(stats.missing, 1, "{stats:?}");
    assert_eq!(stats.mobs, 0, "{stats:?}");
    assert_eq!(stats.npcs, 0, "{stats:?}");

    // 배경은 `_outlink`(다른 이미지)에서 온 16×12 파랑, 타일은 초록 2종, 오브젝트는 노랑.
    let image = preview.image.clone();
    assert!(
        find_color(&image, [0, 0, 0, 0]).is_some(),
        "빈 곳이 있어야 한다"
    );
    assert!(
        find_color(&image, [32, 64, 200, 255]).is_some(),
        "배경(파랑)"
    );
    assert!(
        find_color(&image, [40, 200, 60, 255]).is_some(),
        "타일 0(초록)"
    );
    assert!(
        find_color(&image, [140, 240, 90, 255]).is_some(),
        "타일 1(밝은 초록)"
    );
    assert!(
        find_color(&image, [250, 210, 40, 255]).is_some(),
        "오브젝트(노랑)"
    );
}

#[test]
fn toggles_camera_and_png_export() {
    let (_fixture, path) = Fixture::map();
    let mut state = expanded_state(&path);
    let row = find_row(&state, "100000000.img").expect("맵 이미지 행");
    state.select(&row);
    let context = egui::Context::default();
    state.refresh_maprender(&context, (120.0, 80.0));
    assert_eq!(state.maprender.stats.footholds, 0);

    // 디버그 표식 토글 → 다시 그린다.
    state.maprender.options.show_footholds = true;
    state.maprender.options.show_portals = true;
    state.maprender.mark_dirty();
    state.refresh_maprender(&context, (120.0, 80.0));
    assert_eq!(state.maprender.stats.footholds, 1);
    assert_eq!(state.maprender.stats.portals, 1);

    // 타일 끄기.
    state.maprender.options.show_tiles = false;
    state.maprender.mark_dirty();
    state.refresh_maprender(&context, (120.0, 80.0));
    assert_eq!(state.maprender.stats.tiles, 0);

    // 카메라: 확대/축소/맞춤.
    let before = state.maprender.camera.as_ref().unwrap().zoom();
    state.map_zoom(1.25);
    let zoomed = state.maprender.camera.as_ref().unwrap().zoom();
    assert!(zoomed > before, "{before} → {zoomed}");
    state.map_fit_camera();
    assert_eq!(state.maprender.camera.as_ref().unwrap().zoom(), 1.0);

    // PNG 저장.
    let temp = std::env::temp_dir().join(format!("wcr-map-png-{}", std::process::id()));
    state.export_dir = temp.clone();
    let target = state.export_map_png().expect("PNG 저장");
    let bytes = std::fs::read(&target).expect("PNG 읽기");
    assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n");
    assert!(
        target.ends_with("map-100000000.png"),
        "{}",
        target.display()
    );
    std::fs::remove_dir_all(&temp).ok();
}

#[test]
fn link_map_is_followed_when_document_root_is_a_map_group() {
    // 맵 그룹 폴더(`DATA/Map/Map/Map1`)를 문서 루트로 열면 맵 이미지가 루트에 바로 있다.
    // 이때 `info/link` 대상은 `100020500.img`처럼 이름만으로 찾아야 한다 — 예전에는
    // `Map/Map1/...` 경로만 찾아 링크를 못 따라가고 빈 껍데기 맵을 그렸다.
    let dir = std::env::temp_dir().join(format!("wcr-link-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("임시 폴더");
    let path = dir.join("Map1.wz");
    std::fs::write(&path, testkit::sample_link_map_group_bytes()).expect("픽스처 쓰기");

    let mut state = AppState::empty();
    state.open_path(&path).expect("픽스처 열기");
    state.expand_all();
    state.ensure_tree_rows();
    let row = find_row(&state, "100020501.img").expect("링크 껍데기 맵");
    state.select(&row);
    state.refresh_maprender(&egui::Context::default(), (80.0, 60.0));

    let data = state.maprender.data.as_ref().expect("맵 데이터");
    assert_eq!(data.id, Some(100_020_500), "링크 대상을 읽어야 한다");
    assert_eq!(data.footholds.len(), 1);
    assert_eq!(data.portals.len(), 1);
    let note = state.maprender.note.clone().unwrap_or_default();
    assert!(note.contains("링크 100020500 (100020500.img)"), "{note}");
    // 기준 이미지(`SpriteRef::Inlink의 해석 기준)도 링크 맵으로 바뀐다.
    assert_eq!(state.maprender.base_image, "100020500.img");
    // 링크 맵의 미니맵 canvas는 `_inlink`라 그 이미지 안에서 풀려야 한다.
    assert!(
        state.maprender.minimap_canvas_loaded(),
        "링크 맵 미니맵 캔버스 해석 실패: {note}"
    );
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn non_map_selection_clears_preview() {
    let (_fixture, path) = Fixture::map();
    let mut state = expanded_state(&path);
    let row = find_row(&state, "bgA.img").expect("배경 이미지 행");
    state.select(&row);
    state.refresh_maprender(&egui::Context::default(), (120.0, 80.0));
    assert!(state.maprender.data.is_none());
    assert!(state.maprender.preview.is_none());
}

#[test]
fn map_tab_ui_renders_and_layers_are_clickable() {
    let (_fixture, path) = Fixture::map();
    let mut state = expanded_state(&path);
    let row = find_row(&state, "100000000.img").expect("맵 이미지 행");
    state.select(&row);

    let mut harness = Harness::builder()
        .with_size(egui::vec2(900.0, 700.0))
        .allow_missing_glyphs()
        .build_ui_state(|ui, state: &mut AppState| maprender::show(ui, state), state);

    harness.run();
    assert!(
        harness.state().maprender.is_loaded(),
        "{:?}",
        harness.state().maprender.error
    );
    assert!(harness.state().maprender.preview.is_some());

    // 레이어 토글(체크박스) 클릭 → 상태가 바뀌고 다시 그린다.
    harness.get_by_label("발판 표시").click();
    harness.run();
    assert!(harness.state().maprender.options.show_footholds);
    assert_eq!(harness.state().maprender.stats.footholds, 1);

    // 접근성: 우리 위젯에 이름 없는 입력이 없어야 한다.
    assert!(
        harness.unnamed_widgets().is_empty(),
        "{:?}",
        harness.unnamed_widgets()
    );
}

// ---------------------------------------------------------------------------
// 골든: 합성 맵의 파싱 요약 + 합성 결과 체크섬
// ---------------------------------------------------------------------------

/// 골든 파일 폴더(`golden/map`).
fn golden_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../golden/map")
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

/// 골든 리포트 본문.
fn golden_report(state: &AppState) -> String {
    let data = state.maprender.data.as_ref().expect("맵 데이터");
    let preview = state.maprender.preview.as_ref().expect("미리보기");
    let stats = &state.maprender.stats;
    let mut lines = data.summary_lines();
    lines.push(format!(
        "render={}x{} backs={} fronts={} objects={} tiles={} culled={} missing={} life={} portals={} footholds={}",
        preview.width,
        preview.height,
        stats.backs,
        stats.fronts,
        stats.objects,
        stats.tiles,
        stats.culled,
        stats.missing,
        stats.life,
        stats.portals,
        stats.footholds
    ));
    lines.push(format!(
        "frame_fnv1a64={:016x}",
        fnv1a64(preview.image.pixels())
    ));
    lines.join("\n") + "\n"
}

#[test]
fn golden_synthetic_map_report() {
    let (_fixture, path) = Fixture::map();
    let mut state = expanded_state(&path);
    let row = find_row(&state, "100000000.img").expect("맵 이미지 행");
    state.select(&row);
    let context = egui::Context::default();
    state.refresh_maprender(&context, (160.0, 120.0));
    // 디버그 표식까지 켠 화면을 골든으로 둔다(그리기 경로 전체가 바뀌면 체크섬이 달라진다).
    state.maprender.options.show_footholds = true;
    state.maprender.options.show_portals = true;
    state.maprender.options.show_bounds = true;
    state.maprender.mark_dirty();
    state.refresh_maprender(&context, (160.0, 120.0));

    let report = golden_report(&state);
    let dir = golden_dir();
    if std::env::var("WCR_UPDATE_GOLDEN").ok().as_deref() == Some("1") {
        std::fs::create_dir_all(&dir).expect("골든 폴더");
        std::fs::write(dir.join("synthetic_report.txt"), &report).expect("골든 쓰기");
        return;
    }
    let expected = std::fs::read_to_string(dir.join("synthetic_report.txt"))
        .expect("골든 리포트가 없다 — WCR_UPDATE_GOLDEN=1로 만든다");
    assert_eq!(report, expected);
}
