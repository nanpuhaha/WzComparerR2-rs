//! MapRender Slice 1 실데이터 검증(로컬 전용) — 실제 배포 `Map` 폴더에서 맵을 그린다.
//!
//! 게임 자산은 저장소에 없다. `WCR_REAL_WZ_DIR`가 있을 때만 돈다.
//!
//! ```text
//! WCR_REAL_WZ_DIR=/workspace/wz-real cargo test -p wcr-app --test real_wz_map -- --ignored --nocapture
//! ```
//!
//! `WCR_REAL_WZ_DIR/Map`은 클라이언트의 `DATA/Map` 폴더와 같은 배치다
//! (`Map.wz` · `Back/` · `Tile/` · `Map/Map0..Map9/` …). 못 그린 그림(배경·오브젝트 세트가
//! 없는 경우)은 통계로 남기고, 그린 PNG는 `.verify-evidence/map/`에 둔다(커밋 금지).
//!
//! # 이 데이터에서 실제로 되는 것
//!
//! * 맵 이미지 파싱(정보·배경·8개 층·발판·포탈·사다리·생명체·미니맵) 전 항목.
//! * 타일: `Map/Tile/_Canvas`의 실제 캔버스로 그린다(1×1 자리표식 + `_outlink` 해석).
//! * 미니맵 canvas: `Map/Map/MapN/_Canvas/<맵ID>.img/miniMap/canvas`로 해석된다.
//! * 배경: `Back/_Canvas` 세트가 로컬에 없으면 그림을 찾지 못한다(통계 `missing`).
//! * 오브젝트: `Map/Obj` 세트가 없으면 같은 이유로 못 그린다.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::print_stdout
)]

use std::path::{Path, PathBuf};

use wcr_app::{AppState, NodePath};

fn real_root() -> Option<PathBuf> {
    let dir = std::env::var("WCR_REAL_WZ_DIR").ok()?;
    let path = PathBuf::from(dir);
    path.is_dir().then_some(path)
}

/// 문서 트리에서 이름 경로(`Map/Map1/100000000.img`)의 [`NodePath`]를 만든다.
fn path_for(state: &AppState, names: &str) -> Option<NodePath> {
    let document = state.document()?;
    let mut path = NodePath::root();
    for name in names.split('/').filter(|part| !part.is_empty()) {
        let children = document.children(&path)?;
        let index = children.iter().position(|child| child.name == name)?;
        path = path.join(index, name.to_owned());
    }
    Some(path)
}

/// 폴더(`Map0`~`Map9`)의 첫 맵 이미지 이름.
fn first_map_in(state: &AppState, folder: &str) -> Option<String> {
    let document = state.document()?;
    let node = document.node_by_path(folder)?;
    node.children
        .iter()
        .map(|child| child.name.clone())
        .find(|name| wcr_core::map::parse_map_id(name).is_some())
}

fn render_one(state: &mut AppState, image_path: &str, label: &str, out_dir: &Path) {
    let Some(path) = path_for(state, image_path) else {
        println!("{label}: 트리에서 찾지 못했다({image_path})");
        return;
    };
    state.selected = Some(path);
    let context = egui::Context::default();
    state.refresh_maprender(&context, (960.0, 600.0));
    if let Some(error) = state.maprender.error.clone() {
        println!("{label}: 오류 {error}");
        return;
    }
    let Some(data) = state.maprender.data.as_ref() else {
        println!("{label}: 데이터 없음");
        return;
    };
    let stats = &state.maprender.stats;
    let layers_with_tiles = data.layers.iter().filter(|l| !l.tiles.is_empty()).count();
    let layers_with_objs = data.layers.iter().filter(|l| !l.objects.is_empty()).count();
    println!(
        "{label}: id={:?} bounds={:?} back={} front={} layers(tile)={} layers(obj)={} tiles={} objs={} footholds={} portals={} life={} ladders={} → drawn backs={} fronts={} tiles={} objs={} culled={} missing={} life_skip={}",
        data.id,
        data.bounds(),
        data.backs.len(),
        data.front_backs().count(),
        layers_with_tiles,
        layers_with_objs,
        data.layers.iter().map(|l| l.tiles.len()).sum::<usize>(),
        data.layers.iter().map(|l| l.objects.len()).sum::<usize>(),
        data.footholds.len(),
        data.portals.len(),
        data.life.len(),
        data.ladder_ropes.len(),
        stats.backs,
        stats.fronts,
        stats.tiles,
        stats.objects,
        stats.culled,
        stats.missing,
        stats.life
    );
    if let Some(note) = state.maprender.note.clone() {
        println!("  note: {note}");
    }
    if !stats.missing_keys.is_empty() {
        println!("  missing keys: {:?}", stats.missing_keys);
    }
    // 증거 PNG(커밋 금지 — `.verify-evidence/`는 .gitignore에 있다).
    std::fs::create_dir_all(out_dir).ok();
    let target = out_dir.join(format!("{label}.png"));
    state.export_dir = out_dir.to_path_buf();
    match state.export_map_png() {
        Ok(path) => {
            let copied = std::fs::copy(&path, &target);
            println!(
                "  png: {} ({}바이트)",
                target.display(),
                std::fs::metadata(&target).map(|m| m.len()).unwrap_or(0)
            );
            let _ = copied;
        }
        Err(error) => println!("  png 실패: {error}"),
    }
}

#[test]
#[ignore = "실제 게임 자산이 필요하다(WCR_REAL_WZ_DIR)"]
fn real_map_folder_renders_across_ten_map_groups() {
    let Some(root) = real_root() else {
        println!("WCR_REAL_WZ_DIR 없음 — 건너뛴다");
        return;
    };
    let map_dir = root.join("Map");
    if !map_dir.is_dir() {
        println!("{} 없음 — 건너뛴다", map_dir.display());
        return;
    }
    let mut state = AppState::empty();
    state.open_path(&map_dir).expect("Map 폴더 열기");
    println!(
        "문서: {} · 이미지 {} · 파일 {}",
        map_dir.display(),
        state
            .document()
            .map(|document| document.root().node_count())
            .unwrap_or(0),
        state
            .document()
            .map(|document| document.opened_image_count())
            .unwrap_or(0)
    );

    let out_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../.verify-evidence/map");
    // 헤네시스(Map1)를 먼저 — 계획서에 적힌 기준 맵이다.
    render_one(
        &mut state,
        "Map/Map1/100000000.img",
        "henesys-100000000",
        &out_dir,
    );

    let mut missing_images = Vec::new();
    for group in 0..10 {
        let folder = format!("Map/Map{group}");
        match first_map_in(&state, &folder) {
            Some(name) => {
                let image_path = format!("{folder}/{name}");
                let label = format!("map{group}-{}", name.trim_end_matches(".img"));
                render_one(&mut state, &image_path, &label, &out_dir);
            }
            None => missing_images.push(folder),
        }
    }
    println!("첫 맵이 없는 폴더: {missing_images:?}");

    // 헤네시스 1:1 화면 — 게임 화면과 같은 배율의 증거 PNG.
    if let Some(path) = path_for(&state, "Map/Map1/100000000.img") {
        state.selected = Some(path);
        let context = egui::Context::default();
        state.refresh_maprender(&context, (960.0, 600.0));
        if let Some(camera) = state.maprender.camera.as_mut() {
            camera.set_zoom(1.0);
            camera.set_center(698.0, 297.0);
        }
        state.maprender.mark_dirty();
        state.refresh_maprender(&context, (960.0, 600.0));
        state.export_dir = out_dir.clone();
        if let Ok(png) = state.export_map_png() {
            let target = out_dir.join("henesys-1x.png");
            let _ = std::fs::copy(&png, &target);
            println!(
                "1:1 증거: {} · {:?}",
                target.display(),
                state.maprender.stats
            );
        }
    }

    // 헤네시스는 타일이 실제로 그려졌어야 한다(그림 해석 실패 0이면 더 좋다).
    let Some(path) = path_for(&state, "Map/Map1/100000000.img") else {
        panic!("헤네시스를 다시 찾지 못했다");
    };
    state.selected = Some(path);
    let context = egui::Context::default();
    state.refresh_maprender(&context, (960.0, 600.0));
    let stats = state.maprender.stats.clone();
    println!("헤네시스 재확인: {stats:?}");
    assert!(stats.tiles > 0, "타일이 하나도 그려지지 않았다: {stats:?}");
    assert!(state.maprender.preview.is_some());
}
