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
        "{label}: id={:?} bounds={:?} back={} front={} layers(tile)={} layers(obj)={} tiles={} objs={} footholds={} portals={} life={} ladders={} reactors={} particles={} lights={} → drawn backs={} fronts={} tiles={} objs={} mobs={} npcs={} reactors_drawn={} culled={} missing={}",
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
        data.reactors.len(),
        data.particles
            .iter()
            .map(|p| p.placements.len())
            .sum::<usize>(),
        data.light.as_ref().map_or(0, |light| light.lights.len()),
        stats.backs,
        stats.fronts,
        stats.tiles,
        stats.objects,
        stats.mobs,
        stats.npcs,
        stats.reactors,
        stats.culled,
        stats.missing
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

/// MapRender Slice 2 실데이터 검증 — 생명체·리액터·파티클/조명·미니맵·`screenMode`·애니메이션.
///
/// 헤네시스(`100000000.img`)에서 Slice 2가 더한 값을 실제 `Map` 폴더로 확인한다. 로컬 자산에는
/// `Mob`/`Npc`/`Reactor`/`Back/_Canvas` 세트가 없어 그림 자체는 `missing`으로 남을 수 있으므로,
/// 여기서는 **파싱·미니맵·해상도 판정·시간 진행**을 증거로 남긴다(그림 골든은 합성 픽스처가 맡는다).
#[test]
#[ignore = "실제 게임 자산이 필요하다(WCR_REAL_WZ_DIR)"]
fn real_map_slice2_life_reactor_minimap_and_screen_mode() {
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
    let Some(path) = path_for(&state, "Map/Map1/100000000.img") else {
        println!("헤네시스를 찾지 못했다 — 건너뛴다");
        return;
    };
    state.selected = Some(path);
    let context = egui::Context::default();
    state.maprender.options.show_particles = true;
    state.maprender.options.show_lights = true;
    state.maprender.options.show_portals = true;
    state.maprender.mark_dirty();
    state.refresh_maprender(&context, (960.0, 600.0));

    let Some(data) = state.maprender.data.as_ref() else {
        println!("헤네시스 데이터 없음 — 건너뛴다");
        return;
    };
    let mobs = data
        .life
        .iter()
        .filter(|life| life.kind == wcr_core::map::LifeKind::Mob)
        .count();
    let npcs = data.life.len() - mobs;
    println!(
        "Slice 2 실데이터: life={}(몹 {mobs}/NPC {npcs}) reactors={} particles={}(배치 {}) light={:?} portals={}",
        data.life.len(),
        data.reactors.len(),
        data.particles.len(),
        data.particles
            .iter()
            .map(|particle| particle.placements.len())
            .sum::<usize>(),
        data.light
            .as_ref()
            .map(|light| (light.mode, light.lights.len())),
        data.portals.len()
    );
    println!("stats: {:?}", state.maprender.stats);
    println!(
        "portal hints: {:?}",
        state
            .maprender
            .portal_hints
            .iter()
            .take(6)
            .collect::<Vec<_>>()
    );
    let Some(minimap) = state.maprender.minimap.as_ref() else {
        panic!("헤네시스 미니맵 오버레이가 없다");
    };
    println!(
        "minimap overlay: {}×{} (캔버스 해석 {})",
        minimap.width,
        minimap.height,
        state.maprender.minimap_canvas_loaded()
    );
    let out_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../.verify-evidence/map");
    std::fs::create_dir_all(&out_dir).ok();
    match wcr_core::encode_rgba8(minimap.width, minimap.height, minimap.image.pixels()) {
        Ok(bytes) => {
            let target = out_dir.join("henesys-minimap.png");
            let _ = std::fs::write(&target, &bytes);
            println!(
                "  minimap png: {} ({}바이트)",
                target.display(),
                bytes.len()
            );
        }
        Err(error) => println!("  minimap png 실패: {error}"),
    }

    // 해상도 프리셋(1024×768)에서 `screenMode` 비트 2 배경이 늘어나는지 본다.
    let before = state.maprender.stats.backs;
    state.maprender.options.screen = Some((1024, 768));
    state.maprender.mark_dirty();
    state.refresh_maprender(&context, (960.0, 600.0));
    println!(
        "screenMode 1024×768: backs {} → {}",
        before, state.maprender.stats.backs
    );

    // 애니메이션 시각을 옮겨도 결과가 만들어지고 캐시가 자라는지(그림 세트가 없으면 같을 수 있다).
    state.maprender.options.screen = None;
    state.maprender.options.time_ms = 0;
    state.maprender.mark_dirty();
    state.refresh_maprender(&context, (960.0, 600.0));
    let first = state
        .maprender
        .preview
        .as_ref()
        .map(|preview| preview.image.pixels().to_vec());
    state.maprender.options.time_ms = 500;
    state.maprender.mark_dirty();
    state.refresh_maprender(&context, (960.0, 600.0));
    let second = state
        .maprender
        .preview
        .as_ref()
        .map(|preview| preview.image.pixels().to_vec());
    println!(
        "animation t=0 vs t=500: {}",
        if first == second {
            "같다(로컬 자산에 애니메이션 배경 세트가 없다)"
        } else {
            "다르다(애니메이션 프레임이 진행됐다)"
        }
    );
    assert!(state.maprender.stats.tiles > 0, "타일이 그려져야 한다");
    assert!(
        !state.maprender.portal_hints.is_empty(),
        "포탈 안내가 있어야 한다"
    );
}

/// MapRender Slice 3 실데이터 검증 — 발판 그래프·몹 AI·사다리·전체 맵 캡처(MAP-07/13/14).
///
/// 헤네시스(`100000000.img`)의 실제 발판 사슬로 몹 AI를 결정적으로 돌리고, 발판·사다리·경계를
/// 집계한 뒤 전체 맵 PNG를 만든다. 로컬 자산에 `Mob` 세트가 없으면 그림은 `missing`이지만
/// AI·그래프·캡처는 데이터만으로 검증된다.
#[test]
#[ignore = "실제 게임 자산이 필요하다(WCR_REAL_WZ_DIR)"]
fn real_map_slice3_foothold_ai_and_full_capture() {
    let Some(root) = real_root() else {
        println!("WCR_REAL_WZ_DIR 없음 — 건너뛴다");
        return;
    };
    let map_dir = root.join("Map");
    let mut state = AppState::empty();
    state.open_path(&map_dir).expect("Map 폴더 열기");
    let Some(path) = path_for(&state, "Map/Map1/100000000.img") else {
        println!("헤네시스를 찾지 못했다 — 건너뛴다");
        return;
    };
    state.selected = Some(path);
    let context = egui::Context::default();
    state.maprender.options.show_footholds = true;
    state.maprender.options.show_ladders = true;
    state.refresh_maprender(&context, (960.0, 600.0));

    let Some(data) = state.maprender.data.as_ref() else {
        panic!("헤네시스 데이터 없음");
    };
    let graph = wcr_core::map::FootholdGraph::build(&data.footholds);
    let ropes = data.ladder_ropes.clone();
    let bounds = data.bounds();
    let walls = graph
        .group_indices()
        .flat_map(|group| graph.group_members(group).to_vec())
        .filter(|index| graph.get(*index).is_some_and(|fh| fh.is_wall()))
        .count();
    let linked = (0..graph.len())
        .filter(|index| graph.next_of(*index).is_some())
        .count();
    println!(
        "발판 그래프: 그룹 {} · 발판 {} · 벽 {} · next 연결 {} · 사다리 {} · 경계 {:?}",
        graph.group_count(),
        graph.len(),
        walls,
        linked,
        ropes.len(),
        graph.area()
    );
    assert!(graph.group_count() > 0, "발판 그룹이 없다");
    assert!(!graph.is_empty(), "발판이 없다");

    // 사다리 탑승/이동/하차(있을 때만).
    if let Some((index, rope)) = ropes
        .iter()
        .enumerate()
        .find(|(_, rope)| rope.length() > 20)
    {
        let ride = wcr_core::map::LadderRide::mount(
            &ropes,
            rope.x as f32 + 2.0,
            (rope.top() + 5) as f32,
            4.0,
        )
        .unwrap_or_else(|| panic!("사다리 {index}에 붙지 못했다"));
        let mut ride = ride;
        let exit = ride.climb(rope, 10_000.0);
        println!(
            "사다리: index={index} x={} y1={} y2={} → exit={exit:?} y={}",
            rope.x, rope.y1, rope.y2, ride.y
        );
        assert_eq!(exit, wcr_core::map::LadderExit::Bottom);
    } else {
        println!("사다리 없음 — 탑승 검사 건너뜀");
    }

    // AI: 3초(90스텝) 결정적으로 진행하고, 결과 자세가 맵 경계 안인지 본다.
    state.map_sim_reset();
    for _ in 0..90 {
        state.map_sim_step();
    }
    state.refresh_maprender(&context, (960.0, 600.0));
    let poses = state.maprender.life_poses();
    let mut outside = 0;
    for (index, pose) in &poses {
        let inside = pose.x >= bounds.left as f32 - 1.0
            && pose.x <= bounds.right as f32 + 1.0
            && pose.y >= bounds.top as f32 - 200.0
            && pose.y <= bounds.bottom as f32 + 200.0;
        if !inside {
            println!("경계 밖 자세: life{index} {pose:?}");
            outside += 1;
        }
    }
    println!(
        "AI: 스텝 {} · 몹/NPC {} · 걷는 중 {} · 경계 밖 {} · stats {:?}",
        state.maprender.sim_steps,
        poses.len(),
        state.maprender.simulation_summary().1,
        outside,
        state.maprender.stats
    );
    assert_eq!(outside, 0, "AI 자세가 맵 밖으로 나갔다");

    // 전체 맵 캡처 — 헤네시스 VR 5830×1764(1:1, 픽셀 상한 안).
    let out_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../.verify-evidence/map");
    std::fs::create_dir_all(&out_dir).ok();
    state.export_dir = out_dir.clone();
    match state.export_map_full_png() {
        Ok(target) => {
            let bytes = std::fs::read(&target).expect("캡처 읽기");
            let width = u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]);
            let height = u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]);
            let copy = out_dir.join("henesys-full.png");
            let _ = std::fs::copy(&target, &copy);
            println!(
                "전체 맵 캡처: {}×{} · {}바이트 → {}",
                width,
                height,
                bytes.len(),
                copy.display()
            );
            assert!(width > 0 && height > 0);
            assert_eq!(width as i32, bounds.width().max(1));
            assert_eq!(height as i32, bounds.height().max(1));
        }
        Err(error) => panic!("전체 맵 캡처 실패: {error}"),
    }
}
