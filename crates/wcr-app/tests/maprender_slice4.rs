//! MapRender Slice 4 통합 테스트(합성 픽스처).
//!
//! `wcr_wz::testkit::sample_maprender_slice4_bytes`를 실제 파일로 써서 앱의 열기 경로로
//! **물·빛 셰이더 모델(MAP-05)·파티클(MAP-06)·스파인 JSON(MAP-12)·월드맵/텔레포트(MAP-08)·
//! 인게임 UI(MAP-10)**를 확인한다. 게임 자산은 쓰지 않는다.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use egui_kittest::Harness;
use kittest::Queryable as _;
use wcr_app::tabs::{maprender, worldmap};
use wcr_app::{AppState, NodePath};
use wcr_wz::testkit;

struct Fixture {
    dir: PathBuf,
}

impl Fixture {
    fn map() -> (Self, PathBuf) {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let sequence = COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("wcr-map4-{}-{sequence}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("임시 폴더");
        let path = dir.join("Map.wz");
        std::fs::write(&path, testkit::sample_maprender_slice4_bytes()).expect("픽스처 쓰기");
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
    let row = find_row(&state, "100000000.img").expect("맵 이미지 행");
    state.select(&row);
    (fixture, state)
}

fn fnv1a64(bytes: &[u8]) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

#[test]
fn particles_and_spine_are_loaded_and_drawn() {
    let (_fixture, mut state) = selected_state();
    let context = egui::Context::default();
    state.refresh_maprender(&context, (200.0, 160.0));
    assert!(state.maprender.is_loaded());
    assert_eq!(
        state.maprender.particle_systems.len(),
        1,
        "파티클 배치 하나"
    );
    assert_eq!(state.maprender.spine_items.len(), 2, "배경·오브젝트 스파인");
    assert!(
        state
            .maprender
            .spine_items
            .iter()
            .all(|item| item.animation.as_deref() == Some("idle"))
    );
    assert!(!state.maprender.spine_draws().is_empty());

    state.maprender.playing = true;
    for _ in 0..20 {
        state.maprender.advance_animation(33.0);
    }
    state.refresh_maprender(&context, (200.0, 160.0));
    assert!(
        state.maprender.stats.particle_sprites > 0,
        "파티클이 그려져야 한다: {:?}",
        state.maprender.stats
    );
    assert!(state.maprender.stats.spine > 0);
}

#[test]
fn lightmap_and_water_change_the_frame_deterministically() {
    let (_fixture, mut state) = selected_state();
    let context = egui::Context::default();
    state.refresh_maprender(&context, (200.0, 160.0));
    let plain = state
        .maprender
        .preview
        .as_ref()
        .expect("preview")
        .image
        .pixels()
        .to_vec();
    state.maprender.lightmap_enabled = true;
    state.maprender.mark_dirty();
    state.refresh_maprender(&context, (200.0, 160.0));
    assert!(state.maprender.stats.lightmap);
    let lit = state
        .maprender
        .preview
        .as_ref()
        .expect("preview")
        .image
        .pixels()
        .to_vec();
    assert_ne!(fnv1a64(&plain), fnv1a64(&lit), "라이트맵이 화면을 바꾼다");

    state.maprender.water_enabled = true;
    state.maprender.mark_dirty();
    state.refresh_maprender(&context, (200.0, 160.0));
    assert!(state.maprender.stats.water);
    // 같은 입력을 다시 그리면 같은 픽셀(결정적).
    let first = state
        .maprender
        .preview
        .as_ref()
        .expect("preview")
        .image
        .pixels()
        .to_vec();
    state.maprender.mark_dirty();
    state.refresh_maprender(&context, (200.0, 160.0));
    let second = state
        .maprender
        .preview
        .as_ref()
        .expect("preview")
        .image
        .pixels()
        .to_vec();
    assert_eq!(first, second);
}

#[test]
fn worldmap_loads_spots_and_teleports() {
    let (_fixture, mut state) = selected_state();
    let context = egui::Context::default();
    state.refresh_worldmap(&context, (320.0, 240.0));
    assert_eq!(
        state.worldmap.entries.len(),
        1,
        "{:?}",
        state.worldmap.error
    );
    let entry = state.worldmap.current().expect("월드맵");
    assert_eq!(entry.map.spots.len(), 1);
    assert_eq!(entry.map.spots[0].title.as_deref(), Some("테스트 마을"));
    // 본체 64×48을 320×240에 맞추면 가운데 스팟이 화면 중앙에 온다.
    let hit = state.worldmap_spot_at((160.0, 120.0), (320.0, 240.0));
    assert_eq!(
        hit,
        Some((0, 100000001)),
        "error={:?} image={:?} origin={:?} rect={:?}",
        state.worldmap.error,
        state
            .worldmap
            .image
            .as_ref()
            .map(|image| (image.width(), image.height())),
        state.worldmap.current().map(|entry| entry.map.base_origin),
        state.worldmap_rect((320.0, 240.0))
    );
    state.teleport_to_map(100000001).expect("텔레포트");
    let selected = state.selected.clone().expect("선택");
    let name = state
        .document()
        .and_then(|document| document.node(&selected))
        .map(|node| node.name.clone());
    assert_eq!(name.as_deref(), Some("100000001.img"));
    assert_eq!(state.pending_tab, Some(wcr_app::tabs::Tab::MapRender));
}

#[test]
fn chat_commands_control_the_view() {
    let (_fixture, mut state) = selected_state();
    state.maprender.chat_input = "/map 100000001".to_owned();
    state.run_map_chat_command();
    let selected = state.selected.clone().expect("선택");
    let name = state
        .document()
        .and_then(|document| document.node(&selected))
        .map(|node| node.name.clone());
    assert_eq!(name.as_deref(), Some("100000001.img"));
    state.maprender.chat_input = "/light".to_owned();
    state.run_map_chat_command();
    assert!(state.maprender.lightmap_enabled);
    state.maprender.chat_input = "/water".to_owned();
    state.run_map_chat_command();
    assert!(state.maprender.water_enabled);
    state.maprender.chat_input = "/help".to_owned();
    state.run_map_chat_command();
    assert!(
        state
            .maprender
            .chat
            .iter()
            .any(|line| line.contains("/map <ID>"))
    );
}

#[test]
fn ui_overlays_are_accessible() {
    let (_fixture, state) = selected_state();
    let mut harness = Harness::builder()
        .with_size(egui::vec2(1000.0, 900.0))
        .allow_missing_glyphs()
        .build_ui_state(|ui, state: &mut AppState| maprender::show(ui, state), state);
    harness.run();
    harness.get_by_label("옵션").click();
    harness.run();
    assert!(harness.state().maprender.show_options);
    assert!(
        harness.unnamed_widgets().is_empty(),
        "{:?}",
        harness.unnamed_widgets()
    );
}

#[test]
fn hotkeys_overlay_opens() {
    let (_fixture, state) = selected_state();
    let mut harness = Harness::builder()
        .with_size(egui::vec2(1000.0, 900.0))
        .allow_missing_glyphs()
        .build_ui_state(|ui, state: &mut AppState| maprender::show(ui, state), state);
    harness.run();
    harness.get_by_label("단축키").click();
    harness.run();
    assert!(harness.state().maprender.show_hotkeys);
}

#[test]
fn worldmap_tab_renders_with_accessible_controls() {
    let (_fixture, mut state) = selected_state();
    state.refresh_worldmap(&egui::Context::default(), (320.0, 240.0));
    let mut harness = Harness::builder()
        .with_size(egui::vec2(700.0, 600.0))
        .allow_missing_glyphs()
        .build_ui_state(|ui, state: &mut AppState| worldmap::show(ui, state), state);
    harness.run();
    assert!(
        harness.unnamed_widgets().is_empty(),
        "{:?}",
        harness.unnamed_widgets()
    );
    assert!(harness.state().worldmap.current().is_some());
}

fn golden_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../golden/map")
}

fn slice4_report(state: &mut AppState) -> String {
    let context = egui::Context::default();
    state.refresh_maprender(&context, (200.0, 160.0));
    state.maprender.playing = true;
    for _ in 0..30 {
        state.maprender.advance_animation(33.0);
    }
    state.maprender.lightmap_enabled = true;
    state.maprender.water_enabled = true;
    state.maprender.mark_dirty();
    state.refresh_maprender(&context, (200.0, 160.0));
    let data = state.maprender.data.as_ref().expect("맵 데이터");
    let mut lines = data.summary_lines();
    let stats = &state.maprender.stats;
    lines.push(format!(
        "slice4 particles={} particle_sprites={} spine={} lightmap={} water={} culled={} missing={}",
        state.maprender.particle_systems.len(),
        stats.particle_sprites,
        stats.spine,
        stats.lightmap,
        stats.water,
        stats.culled,
        stats.missing
    ));
    for system in &state.maprender.particle_systems {
        lines.push(format!(
            "particle {} @{} alive={}",
            system.name,
            system.base,
            system.system.particle_count()
        ));
    }
    for item in &state.maprender.spine_items {
        lines.push(format!(
            "spine {} {} animations={} selected={}",
            item.label,
            item.key,
            item.asset.animation_names().len(),
            item.animation.as_deref().unwrap_or("-")
        ));
    }
    state.refresh_worldmap(&context, (320.0, 240.0));
    for entry in &state.worldmap.entries {
        lines.push(format!("worldmap {}", entry.map.summary_line()));
    }
    if let Some(preview) = state.maprender.preview.as_ref() {
        lines.push(format!(
            "frame {}x{} fnv1a={:016x}",
            preview.width,
            preview.height,
            fnv1a64(preview.image.pixels())
        ));
    }
    lines.join("\n")
}

#[test]
fn golden_slice4_map_report() {
    let (_fixture, mut state) = selected_state();
    let report = slice4_report(&mut state);
    let dir = golden_dir();
    if std::env::var("WCR_UPDATE_GOLDEN").ok().as_deref() == Some("1") {
        std::fs::create_dir_all(&dir).expect("골든 폴더");
        std::fs::write(dir.join("slice4_report.txt"), &report).expect("골든 쓰기");
        return;
    }
    let expected = std::fs::read_to_string(dir.join("slice4_report.txt"))
        .expect("골든 리포트가 없다 — WCR_UPDATE_GOLDEN=1로 만든다");
    assert_eq!(report, expected);
}

// ── 리뷰 회귀 테스트(PR #12) ─────────────────────────────────────────────────

#[test]
fn spine_flip_mirrors_corners_about_placement_x() {
    let (_fixture, mut state) = selected_state();
    let context = egui::Context::default();
    state.refresh_maprender(&context, (200.0, 160.0));
    let count = state.maprender.spine_items.len();
    assert!(count > 0);
    for index in 0..count {
        for item in &mut state.maprender.spine_items {
            item.flip = false;
        }
        let normal = state.maprender.spine_draws();
        let item_x = state.maprender.spine_items[index].x as f32;
        state.maprender.spine_items[index].flip = true;
        let flipped = state.maprender.spine_draws();
        assert_eq!(normal.len(), flipped.len());
        if normal == flipped {
            // 이 스파인은 그릴 사각형이 없다(다음 항목으로).
            continue;
        }
        let mut changed = 0;
        for (left, right) in normal.iter().zip(&flipped) {
            if left.corners == right.corners {
                continue;
            }
            changed += 1;
            for (corner, mirrored) in left.corners.iter().zip(&right.corners) {
                let expected = 2.0 * item_x - corner[0];
                assert!(
                    (mirrored[0] - expected).abs() < 0.01,
                    "뒤집힌 x={} 기대={expected}",
                    mirrored[0]
                );
                assert!((mirrored[1] - corner[1]).abs() < 0.01);
            }
            assert_eq!(left.uvs, right.uvs, "뒤집기는 기하만 바꾼다");
        }
        assert!(changed > 0);
        return;
    }
    panic!("어떤 스파인에도 flip이 반영되지 않았다");
}

#[test]
fn portal_without_destination_falls_back_to_graph() {
    use wcr_core::map::{MapData, Portal, PortalGraph};

    let mut portal = wcr_wz::WzNode::directory("0");
    portal.push(wcr_wz::WzNode::int("tm", 999_999_999));
    let leafless = Portal::from_node(&portal, 0);
    let mut zero = wcr_wz::WzNode::directory("1");
    zero.push(wcr_wz::WzNode::int("tm", 0));
    let zero_portal = Portal::from_node(&zero, 1);

    let mut state = AppState::empty();
    let mut data = MapData::default();
    data.portals.push(leafless);
    data.portals.push(zero_portal);
    state.maprender.data = Some(data);
    state.maprender.graph = vec![PortalGraph {
        portal_num: 0,
        target_map: 100_000_001,
    }];
    // tm=999999999는 목적지가 아니다 — Graph.img 폴백이 쓰인다.
    assert_eq!(state.maprender.portal_destination(0), Some(100_000_001));
    // tm=0도 목적지가 아니다.
    assert_eq!(state.maprender.portal_destination(1), None);
}

#[test]
fn worldmap_without_loadable_base_terminates() {
    use wcr_app::worldmap::WorldMapEntry;
    use wcr_core::map::WorldMapImage;

    let (_fixture, mut state) = selected_state();
    let context = egui::Context::default();
    let entries: Vec<WorldMapEntry> = ["MissingA", "MissingB", "MissingC"]
        .into_iter()
        .map(|name| WorldMapEntry {
            path: format!("Map/WorldMap/{name}.img"),
            map: WorldMapImage::from_name(name),
            display: name.to_owned(),
        })
        .collect();
    state.worldmap.entries = entries;
    state.worldmap.loaded = true;
    state.worldmap.selected = 0;
    // 본체를 하나도 못 읽어도 재귀하지 않고 돌아와야 한다.
    state.refresh_worldmap(&context, (200.0, 160.0));
    assert!(state.worldmap.error.is_some());
    // 같은 시도를 매 프레임 반복하지 않게 실패도 캐시된다(텍스처 없는 상태).
    assert!(state.worldmap.image.is_none());
}

#[test]
fn opening_another_document_clears_worldmap_and_maprender() {
    let (fixture, mut state) = selected_state();
    let context = egui::Context::default();
    state.refresh_maprender(&context, (200.0, 160.0));
    state.refresh_worldmap(&context, (320.0, 240.0));
    assert!(state.worldmap.loaded);
    assert!(state.maprender.data.is_some());
    // 같은 픽스처를 다시 열어도 문서 전환이므로 이전 상태가 남으면 안 된다.
    state
        .open_path(&fixture.dir.join("Map.wz"))
        .expect("재열기");
    assert!(!state.worldmap.loaded, "월드맵을 초기화해야 한다");
    assert!(state.maprender.data.is_none(), "맵 렌더를 비워야 한다");
    assert!(state.pending_tab.is_none());
}

#[test]
fn chat_commands_set_tag_and_quest_visibility() {
    let (_fixture, mut state) = selected_state();
    let run = |state: &mut AppState, text: &str| {
        state.maprender.chat_input = text.to_owned();
        state.run_map_chat_command();
    };
    run(&mut state, "/tag night off");
    assert!(!state.maprender.options.visibility.is_tag_visible("night"));
    run(&mut state, "/tag night reset");
    assert!(state.maprender.options.visibility.is_tag_visible("night"));
    run(&mut state, "/quest 100 2");
    assert!(state.maprender.options.visibility.is_quest_visible(100, 2));
    assert!(!state.maprender.options.visibility.is_quest_visible(100, 1));
    run(&mut state, "/quest 100 -1");
    assert!(state.maprender.options.visibility.is_quest_visible(100, 1));
    run(&mut state, "/questex 7 key 1");
    assert!(
        state
            .maprender
            .options
            .visibility
            .is_quest_ex_visible(7, Some("key"), 1)
    );
    run(&mut state, "/quest abc");
    assert!(
        state
            .maprender
            .chat
            .last()
            .is_some_and(|line| line.contains("사용법"))
    );
}

#[test]
fn start_hidden_particle_is_drawn_once_its_tag_is_shown() {
    // 원본 `GetMeshParticle`: `startHidden` 배치도 시뮬레이션은 돌고, 배치 태그가 표에서
    // 켜지면(`/tag <이름> on`) 그린다(이슈 #38 S2a 리뷰).
    let (_fixture, mut state) = selected_state();
    let context = egui::Context::default();
    state.refresh_maprender(&context, (200.0, 160.0));
    let runtime = state
        .maprender
        .particle_systems
        .first_mut()
        .expect("파티클 배치 하나");
    for placement in &mut runtime.placements {
        placement.2 = true;
    }
    runtime.placement_condition.tags = vec!["evt".to_owned()];
    state.maprender.reset_animation();
    state.maprender.playing = true;
    for _ in 0..20 {
        state.maprender.advance_animation(33.0);
    }
    assert!(
        state.maprender.particle_draws().is_empty(),
        "숨김 배치는 태그를 켜기 전에는 그리지 않는다"
    );
    state.maprender.chat_input = "/tag evt on".to_owned();
    state.run_map_chat_command();
    assert!(
        !state.maprender.particle_draws().is_empty(),
        "태그를 켜면 이미 돌던 파티클이 바로 보인다"
    );
}
