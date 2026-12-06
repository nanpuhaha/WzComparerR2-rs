//! MapRender Slice 4 실데이터 검증(로컬 전용).
//!
//! ```text
//! WCR_REAL_WZ_DIR=/workspace/wz-real cargo test -p wcr-app --test real_wz_slice4 -- --ignored --nocapture
//! ```
//!
//! 확인하는 것:
//! * `Map9/993267100.img` — `2024Winter` 스파인 배경 7개(실제 `.skel` 4.1 이진 + 애틀러스)를
//!   읽고 포즈 사각형을 그린다.
//! * `Map9/993301050.img` — `Map/Particle/MapParticle.img`의 파티클(고전·모듈 묶음)을 실제
//!   텍스처로 시뮬레이션해 그린다.
//! * `Map/WorldMap` — 실제 월드맵 이미지·스팟·본체 그림을 읽고, 스팟 목적지가 있는 맵 이미지를
//!   찾아 텔레포트한다.
//!
//! 게임 자산은 저장소에 없다. `WCR_REAL_WZ_DIR`가 있을 때만 돈다.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::print_stdout
)]

use std::path::PathBuf;

use wcr_app::{AppState, NodePath};

fn real_root() -> Option<PathBuf> {
    let dir = std::env::var("WCR_REAL_WZ_DIR").ok()?;
    let path = PathBuf::from(dir);
    path.is_dir().then_some(path)
}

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

fn open_map(state: &mut AppState, names: &str) {
    let path = path_for(state, names).unwrap_or_else(|| panic!("{names} 없음"));
    state.selected = Some(path);
}

#[test]
#[ignore = "실데이터 필요(WCR_REAL_WZ_DIR)"]
fn real_spine_particles_and_worldmap() {
    let Some(root) = real_root() else {
        return;
    };
    let map_dir = root.join("Map");
    if !map_dir.is_dir() {
        return;
    }
    let mut state = AppState::empty();
    state.open_path(&map_dir).expect("Map 폴더 열기");
    let context = egui::Context::default();

    // 1) 스파인 배경(2024Winter .skel 4.1).
    open_map(&mut state, "Map/Map9/993267100.img");
    state.refresh_maprender(&context, (960.0, 600.0));
    let spines = state.maprender.spine_items.len();
    assert!(spines > 0, "스파인 배경을 읽지 못했다");
    let mut animations = 0;
    for item in &state.maprender.spine_items {
        animations += item.asset.animation_names().len();
        println!(
            "spine {} {} version={} animations={} selected={}",
            item.label,
            item.key,
            item.asset.data.version,
            item.asset.animation_names().len(),
            item.animation.as_deref().unwrap_or("-")
        );
    }
    assert!(animations > 0, "스파인 애니메이션이 없다");
    // 4.1 바이너리 스트림이 끝까지 맞게 읽혔는가 — 남은 바이트·경고가 있으면 어긋난 것이다.
    for item in &state.maprender.spine_items {
        println!(
            "spine {} warnings={:?}",
            item.label, item.asset.data.warnings
        );
        assert!(
            item.asset.data.warnings.is_empty(),
            "{} 스파인 경고: {:?}",
            item.label,
            item.asset.data.warnings
        );
    }
    state.maprender.playing = true;
    for _ in 0..10 {
        state.maprender.advance_animation(33.0);
    }
    state.refresh_maprender(&context, (960.0, 600.0));
    let quads = state.maprender.spine_draws().len();
    println!(
        "spine quads={quads} stats.spine={} missing={}",
        state.maprender.stats.spine, state.maprender.stats.missing
    );
    assert!(quads > 0, "스파인 포즈 사각형이 없다");
    // 로컬 자산에는 `Back/_Canvas`(스파인 페이지 그림)가 없어 텍스처는 `missing`으로 남는다.
    // 실사용자는 전체 DATA를 열므로 그때는 그려진다. 여기서는 스켈레톤·애틀러스·포즈까지 확인한다.
    if quads > 0 && state.maprender.stats.spine == 0 {
        println!("참고: Back/_Canvas 부재로 스파인 페이지 텍스처는 missing(자산 한계)");
    }

    // 2) 파티클(고전 data_type 0 + 모듈 data_type 3).
    open_map(&mut state, "Map/Map9/993301050.img");
    state.refresh_maprender(&context, (960.0, 600.0));
    let systems = state.maprender.particle_systems.len();
    println!("particle systems={systems}");
    assert!(systems > 0, "파티클 시스템을 읽지 못했다");
    state.maprender.playing = true;
    for _ in 0..60 {
        state.maprender.advance_animation(33.0);
    }
    state.refresh_maprender(&context, (960.0, 600.0));
    println!(
        "particles drawn={} alive={} missing={}",
        state.maprender.stats.particle_sprites,
        state
            .maprender
            .particle_systems
            .iter()
            .map(|system| system.system.particle_count())
            .sum::<usize>(),
        state.maprender.stats.missing
    );
    assert!(
        state.maprender.stats.particle_sprites > 0,
        "파티클을 그리지 못했다"
    );

    // 3) 월드맵 + 텔레포트.
    state.refresh_worldmap(&context, (640.0, 480.0));
    println!(
        "worldmaps={} note={:?} error={:?}",
        state.worldmap.entries.len(),
        state.worldmap.note,
        state.worldmap.error
    );
    assert!(!state.worldmap.entries.is_empty(), "월드맵을 읽지 못했다");
    let mut moved = false;
    let candidates: Vec<(String, u32, i32)> = state
        .worldmap
        .entries
        .iter()
        .flat_map(|entry| {
            entry
                .map
                .spots
                .iter()
                .filter_map(|spot| {
                    spot.destination()
                        .map(|destination| (entry.map.name.clone(), spot.index, destination))
                })
                .collect::<Vec<_>>()
        })
        .collect();
    for (name, index, destination) in candidates {
        if state.teleport_to_map(destination).is_ok() {
            println!("worldmap {name} spot {index} → {destination}");
            moved = true;
            break;
        }
    }
    assert!(moved, "월드맵 스팟으로 이동하지 못했다");
    // 4) 이동한 맵을 실제로 그린다.
    state.refresh_maprender(&context, (960.0, 600.0));
    assert!(
        state.maprender.is_loaded(),
        "이동한 맵을 그리지 못했다: {:?}",
        state.maprender.error
    );
    println!(
        "teleported map id={:?}",
        state.maprender.data.as_ref().and_then(|data| data.id)
    );
}
