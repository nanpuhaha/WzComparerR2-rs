//! 이슈 #38 S1 실데이터 검증(로컬 전용) — 조건부 표시·특수 데이터 판독.
//!
//! 게임 자산은 저장소에 없다. `WCR_REAL_WZ_DIR`가 있을 때만 돈다.
//!
//! ```text
//! WCR_REAL_WZ_DIR=/path/to/Data cargo test -p wcr-app --test real_wz_map_conditions -- --ignored --nocapture
//! ```
//!
//! `Map/Map/Map0..9`의 모든 맵 이미지를 [`MapData::from_image`]로 읽어 태그·퀘스트 조건·오브젝트
//! 이벤트·하늘 고래·조명 군집·툴팁·맵 이벤트 수를 세고, 맵 이미지 밖 데이터(`String/ToolTipHelp.img`
//! 툴팁 설명, `Etc/MinigameClient.img` 지역 BGM, `Npc/*.img` 조건)를 붙여 본다. 열지 못한 이미지는
//! 실패로 센다.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::print_stdout
)]

use std::path::PathBuf;

use wcr_app::AppState;
use wcr_core::map::{MapData, MapEventKind, NpcDisplayInfo, parse_map_id};

fn real_root() -> Option<PathBuf> {
    let dir = std::env::var("WCR_REAL_WZ_DIR").ok()?;
    let path = PathBuf::from(dir);
    path.is_dir().then_some(path)
}

fn open_folder(root: &std::path::Path, name: &str) -> Option<AppState> {
    let dir = root.join(name);
    if !dir.is_dir() {
        println!("{} 없음 — 건너뛴다", dir.display());
        return None;
    }
    let mut state = AppState::empty();
    state.open_path(&dir).expect("폴더 열기");
    Some(state)
}

/// `String/ToolTipHelp.img/Mapobject/1` 같은 WZ 경로를 폴더 문서 안에서 푼다 — 첫 조각(폴더
/// 이름)을 떼고, `.img`를 열어 그 안쪽 경로를 찾는다.
fn resolve_inside(state: &AppState, wz_path: &str) -> Option<wcr_wz::WzNode> {
    let document = state.document()?;
    let (_, rest) = wz_path.split_once('/')?;
    let split = rest.find(".img")? + ".img".len();
    let (image_path, inner) = rest.split_at(split);
    let image = document.open_image_by_path(image_path).ok()?;
    let inner = inner.trim_start_matches('/');
    if inner.is_empty() {
        return Some(image.root);
    }
    image.root.find_path(inner).cloned()
}

#[derive(Default, Debug)]
struct Totals {
    maps: usize,
    failed: usize,
    conditioned_backs: usize,
    conditioned_objs: usize,
    conditioned_particles: usize,
    quest_conditions: usize,
    quest_ex_conditions: usize,
    obj_events: usize,
    sky_whales: usize,
    clusters: usize,
    tooltips: usize,
    tooltip_maps: Vec<i32>,
    map_events: usize,
    unknown_map_events: usize,
}

#[test]
#[ignore = "실제 게임 자산이 필요하다(WCR_REAL_WZ_DIR)"]
fn real_maps_read_conditions_and_specials() {
    let Some(root) = real_root() else {
        println!("WCR_REAL_WZ_DIR 없음 — 건너뛴다");
        return;
    };
    let Some(map_state) = open_folder(&root, "Map") else {
        return;
    };
    let document = map_state.document().expect("Map 문서");
    let mut totals = Totals::default();
    let mut failures = Vec::new();
    for group in 0..10 {
        let folder = format!("Map/Map{group}");
        let Some(node) = document.node_by_path(&folder) else {
            continue;
        };
        let names: Vec<String> = node
            .children
            .iter()
            .map(|child| child.name.clone())
            .filter(|name| parse_map_id(name).is_some())
            .collect();
        for name in names {
            let path = format!("{folder}/{name}");
            let image = match document.open_image_by_path(&path) {
                Ok(image) => image,
                Err(error) => {
                    totals.failed += 1;
                    failures.push(format!("{path}: {error}"));
                    continue;
                }
            };
            let map = MapData::from_image(&image);
            totals.maps += 1;
            for back in &map.backs {
                if !back.condition.is_empty() {
                    totals.conditioned_backs += 1;
                }
                totals.quest_conditions += back.condition.quests.len();
            }
            for obj in map.layers.iter().flat_map(|layer| layer.objects.iter()) {
                if !obj.condition.is_empty() {
                    totals.conditioned_objs += 1;
                }
                totals.quest_conditions += obj.condition.quests.len();
                totals.quest_ex_conditions += obj.condition.quest_exs.len();
                totals.obj_events += obj.events.len();
            }
            for particle in &map.particles {
                if !particle.condition.is_empty()
                    || particle
                        .placements
                        .iter()
                        .any(|placement| !placement.condition.is_empty())
                {
                    totals.conditioned_particles += 1;
                }
            }
            totals.sky_whales += map.sky_whales.len();
            totals.clusters += map.illuminant_clusters.len();
            totals.tooltips += map.tooltips.len();
            if !map.tooltips.is_empty()
                && let Some(id) = map.id
            {
                totals.tooltip_maps.push(id);
            }
            totals.map_events += map.map_events.len();
            totals.unknown_map_events += map
                .map_events
                .iter()
                .filter(|event| event.kind == MapEventKind::Unknown)
                .count();
        }
    }
    let tooltip_maps = std::mem::take(&mut totals.tooltip_maps);
    println!("맵 조건·특수 데이터: {totals:?}");
    for failure in failures.iter().take(10) {
        println!("  실패: {failure}");
    }
    assert!(totals.maps > 0, "맵을 하나도 읽지 못했다");
    assert_eq!(totals.failed, 0, "열지 못한 맵 이미지가 있다");
    // 판독이 실제로 값을 채웠는가(파서가 조용히 빈 목록을 돌려주는 회귀를 막는다).
    assert!(totals.conditioned_objs > 0, "조건 있는 오브젝트가 0이다");
    assert!(totals.conditioned_backs > 0, "조건 있는 배경이 0이다");
    assert!(totals.quest_conditions > 0, "퀘스트 조건이 0이다");
    assert!(totals.obj_events > 0, "오브젝트 이벤트가 0이다");
    assert!(totals.tooltips > 0, "툴팁이 0이다");
    assert!(totals.map_events > 0, "맵 이벤트가 0이다");

    // 툴팁 설명(String/ToolTipHelp.img) — 툴팁이 있는 맵마다 붙여 본다.
    if let Some(string_state) = open_folder(&root, "String") {
        let mut attached = 0_usize;
        let mut with_text = 0_usize;
        for id in &tooltip_maps {
            let Some(desc) = resolve_inside(&string_state, &MapData::tooltip_text_path(*id)) else {
                continue;
            };
            let group = id / 100_000_000;
            let image = document
                .open_image_by_path(&format!("Map/Map{group}/{id:09}.img"))
                .expect("툴팁 맵 다시 열기");
            let mut map = MapData::from_image(&image);
            map.attach_tooltip_texts(&desc);
            attached += 1;
            with_text += map.tooltips.iter().filter(|t| t.text.is_some()).count();
        }
        println!(
            "툴팁 설명: 툴팁 맵 {} 중 설명 노드 {attached} · 설명 붙은 툴팁 {with_text}",
            tooltip_maps.len()
        );
        assert!(with_text > 0, "설명이 붙은 툴팁이 0이다");
    }

    // 지역 BGM(Etc/MinigameClient.img) — 차원의 탑 맵.
    if let Some(etc_state) = open_folder(&root, "Etc") {
        let mut regions = 0_usize;
        let mut region_maps = 0_usize;
        for id in 993_267_000..993_267_100 {
            for path in MapData::bgm_region_paths(id) {
                if let Some(node) = resolve_inside(&etc_state, &path) {
                    let mut map = MapData::default();
                    map.attach_bgm_regions(&node);
                    regions += map.bgm_regions.len();
                    region_maps += 1;
                    break;
                }
            }
        }
        println!("지역 BGM: 맵 {region_maps} · 영역 {regions}");
    }

    // NPC 조건(Npc/*.img).
    if let Some(npc_state) = open_folder(&root, "Npc") {
        let npcs = npc_state.document().expect("Npc 문서");
        let names: Vec<String> = npcs
            .root()
            .children
            .iter()
            .map(|child| child.name.clone())
            .filter(|name| name.ends_with(".img"))
            .collect();
        let (mut read, mut failed, mut hidden, mut with_conditions, mut dated) =
            (0_usize, 0_usize, 0_usize, 0_usize, 0_usize);
        for name in &names {
            match npcs.open_image_by_path(name) {
                Ok(image) => {
                    let info = NpcDisplayInfo::from_npc_image(&image.root);
                    read += 1;
                    hidden += usize::from(info.hide);
                    with_conditions += usize::from(!info.conditions.is_empty());
                    dated += info
                        .conditions
                        .iter()
                        .filter(|condition| condition.date.is_some())
                        .count();
                }
                Err(_) => failed += 1,
            }
        }
        println!(
            "NPC: 이미지 {} · 읽음 {read} · 실패 {failed} · hide {hidden} · 조건 있음 {with_conditions} · 기간 조건 {dated}",
            names.len()
        );
        assert_eq!(failed, 0, "열지 못한 NPC 이미지가 있다");
    }
}
