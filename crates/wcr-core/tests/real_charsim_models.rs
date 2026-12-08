//! CHR-06 실데이터 검증(로컬 전용) — 실제 배포 세트에서 퀘스트·모프·맵·장비 확장을 읽는다.
//!
//! 게임 자산은 저장소에 없다. `WCR_REAL_WZ_DIR`가 있을 때만 돈다.
//!
//! ```text
//! WCR_REAL_WZ_DIR=/workspace/wz-real cargo test -p wcr-core --test real_charsim_models -- --ignored --nocapture
//! ```
//!
//! # 이 데이터에 있는 세트
//!
//! * `QuestData/` — 퀘스트 이미지 19,076장(`<ID>.img`, 안에 `QuestInfo`·`Check`·`Act`·`Say`).
//! * `Morph/` — 모프 이미지.
//! * `Map/Map.wz` — `Map/Map0..Map9/<9자리>.img`.
//! * `Character/<분류>/` — 장비(성장·봉인·한시 속성·최대 별).
//!
//! 나머지 모델(업적·리액터·패밀리어·캐시 패키지·데미지 스킨·전용 장비·상품·NPC 대사)의 세트
//! (`Etc`, `Reactor`, `Npc`, `Character/Familiar`, `Effect`)는 이 데이터에 없어 합성 픽스처로만
//! 검증했다(PR 본문의 "실데이터 유무").

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::print_stdout
)]

use std::path::{Path, PathBuf};

use wcr_core::chara::{Gear, Map, Morph, NodeBag, Quest};
use wcr_wz::{FolderOptions, WzImage, WzPackage, WzValue};

fn real_root() -> Option<PathBuf> {
    let dir = std::env::var("WCR_REAL_WZ_DIR").ok()?;
    let path = PathBuf::from(dir);
    path.is_dir().then_some(path)
}

/// 폴더 세트를 연다(없으면 `None`).
///
/// 폴더는 있는데 열지 못하면 **테스트를 실패**시킨다 — 예전에는 `.ok()`로 삼커서
/// 깨진 데이터를 건너뛰고 통과했다(교차 리뷰 Minor).
fn open_set(root: &Path, name: &str) -> Option<WzPackage> {
    let folder = root.join(name);
    if !folder.is_dir() {
        return None;
    }
    Some(
        WzPackage::open_folder(&folder, FolderOptions::default())
            .unwrap_or_else(|error| panic!("{name} 세트를 열지 못했다: {error}")),
    )
}

/// 컨테이너 트리에서 이름 경로의 노드.
fn node_by_path<'a>(root: &'a wcr_wz::WzNode, path: &str) -> Option<&'a wcr_wz::WzNode> {
    let mut node = root;
    for part in path.split('/').filter(|part| !part.is_empty()) {
        node = node.find(part)?;
    }
    Some(node)
}

/// 이름 경로의 이미지를 연다.
fn image_of(package: &WzPackage, path: &str) -> Option<WzImage> {
    let node = node_by_path(&package.root, path)?;
    package.open_image(node).ok()
}

fn image_names(node: &wcr_wz::WzNode) -> Vec<String> {
    node.children
        .iter()
        .filter(|child| matches!(child.value, WzValue::Image(_) | WzValue::MsImage(_)))
        .map(|child| child.name.clone())
        .collect()
}

#[test]
#[ignore = "실데이터 필요: WCR_REAL_WZ_DIR"]
fn quest_models_parse_samples_without_errors() {
    let Some(root) = real_root() else {
        return;
    };
    let Some(package) = open_set(&root, "QuestData") else {
        println!("QuestData 세트 없음 — 건너뛴다");
        return;
    };
    let names = image_names(&package.root);
    assert!(
        names.len() > 100,
        "퀘스트 이미지가 너무 적다: {}",
        names.len()
    );

    for sample in ["1000.img", "10000.img", "100000.img"] {
        let image = image_of(&package, sample).unwrap_or_else(|| panic!("{sample} 없음"));
        let quest = Quest::from_node(&image.root)
            .unwrap_or_else(|| panic!("{sample}를 퀘스트로 읽지 못했다"));
        println!(
            "{sample}: id={} name={:?} lv={}..{} blocked={} desc0={} reward(exp={} meso={} items={}) act1(exp={} items={}) check0_npc={:?} check1_items={}",
            quest.id,
            quest.name,
            quest.lv_min,
            quest.lv_max,
            quest.blocked,
            quest.desc.iter().flatten().count(),
            quest.reward.exp,
            quest.reward.meso,
            quest.reward.items.len(),
            quest.act1_reward.exp,
            quest.act1_reward.items.len(),
            quest.check0_npc.as_ref().map(|npc| npc.id),
            quest.check1_items.len(),
        );
        assert_eq!(format!("{}.img", quest.id), sample);
    }

    // 표본 200장 전수(파싱 오류 0).
    let mut parsed = 0_usize;
    let mut failed = Vec::new();
    for name in names.iter().take(200) {
        let Some(image) = image_of(&package, name) else {
            failed.push(name.clone());
            continue;
        };
        match Quest::from_node(&image.root) {
            Some(_) => parsed += 1,
            None => failed.push(name.clone()),
        }
    }
    println!("퀘스트 표본 {parsed}/200 파싱, 실패 {failed:?}");
    assert_eq!(failed.len(), 0, "파싱 실패: {failed:?}");
    assert!(parsed >= 3);
}

#[test]
#[ignore = "실데이터 필요: WCR_REAL_WZ_DIR"]
fn morph_models_parse_samples() {
    let Some(root) = real_root() else {
        return;
    };
    let Some(package) = open_set(&root, "Morph") else {
        println!("Morph 세트 없음 — 건너뛴다");
        return;
    };
    let names = image_names(&package.root);
    assert!(names.len() >= 3, "모프가 3개 미만이다");
    let mut parsed = 0;
    for name in names.iter().take(10) {
        let image =
            image_of(&package, name).unwrap_or_else(|| panic!("{name} 이미지를 열지 못했다"));
        let morph =
            Morph::from_node(&image.root).unwrap_or_else(|| panic!("{name}를 모프로 읽지 못했다"));
        println!(
            "{name}: id={} speed={} jump={} swim={} fs={} default={:?} size={:?}",
            morph.id,
            morph.speed,
            morph.jump,
            morph.swim,
            morph.fs,
            morph.default_action,
            morph.default_size
        );
        assert!(morph.default_action.is_some(), "{name}: 기본 그림이 없다");
        parsed += 1;
    }
    assert!(parsed >= 3, "표본이 3건 미만이다: {parsed}");
}

#[test]
#[ignore = "실데이터 필요: WCR_REAL_WZ_DIR"]
fn map_models_parse_samples() {
    let Some(root) = real_root() else {
        return;
    };
    let Some(package) = open_set(&root, "Map") else {
        println!("Map 세트 없음 — 건너뛴다");
        return;
    };
    let Some(folder) = node_by_path(&package.root, "Map/Map0") else {
        println!("Map/Map0 없음 — 건너뛴다");
        return;
    };
    let names = image_names(folder);
    assert!(names.len() >= 3, "맵이 3개 미만이다");
    let mut bag = NodeBag::new();
    for name in &names {
        if let Some(image) = image_of(&package, &format!("Map/Map0/{name}")) {
            // 모델은 `Map.CreateFromNode`의 `findNode`처럼 `Map/Map/Map<구역>/<ID>.img`로 묻는다
            // (첫 조각은 `Map.wz` 파일 이름). 예전 키(`Map/Map0/…`)로는 링크가 하나도 풀리지 않아
            // 통과해도 링크 처리를 증명하지 못했다.
            bag.insert_image(format!("Map/Map/Map0/{name}"), image);
        }
    }
    let mut parsed = 0;
    let mut link_checked = 0_usize;
    let mut link_resolved = 0_usize;
    for name in names.iter().take(200) {
        let image = image_of(&package, &format!("Map/Map0/{name}"))
            .unwrap_or_else(|| panic!("Map/Map0/{name} 이미지를 열지 못했다"));
        let map = Map::from_node_with(&image.root, &bag)
            .unwrap_or_else(|| panic!("{name}를 맵으로 읽지 못했다"));
        let plain = Map::from_node(&image.root).expect("맵");
        if plain.link.is_some() {
            link_checked += 1;
            if !plain.has_minimap && map.has_minimap {
                link_resolved += 1;
            }
        }
        if parsed < 10 {
            println!(
                "{name}: id={} bgm={:?} mark={:?} minimap={}x{} mobs={} npcs={} icons={} portals={}",
                map.map_id,
                map.bgm,
                map.map_mark,
                map.minimap_width,
                map.minimap_height,
                map.mobs.len(),
                map.npcs.len(),
                map.minimap_icon_count(),
                map.minimap_portals.len()
            );
        }
        assert_eq!(format!("{:09}.img", map.map_id), *name);
        parsed += 1;
    }
    assert!(parsed >= 3, "표본이 3건 미만이다: {parsed}");
    // 링크 맵이 이 표본에 있으면 연결 이미지로 내용이 채워져야 한다(링크 처리가 실제로 도는지).
    if link_checked > 0 {
        assert!(
            link_resolved > 0,
            "링크 맵 {link_checked}건 중 내용이 채워진 맵이 없다 — NodeBag 키가 모델 경로와 다르다"
        );
    }
    println!("링크 맵 {link_checked}건 중 연결 맵에서 미니맵을 채운 {link_resolved}건");
}

#[test]
#[ignore = "실데이터 필요: WCR_REAL_WZ_DIR"]
fn gear_growth_and_max_star_on_real_gear() {
    let Some(root) = real_root() else {
        return;
    };
    let Some(package) = open_set(&root, "Character/Cap") else {
        println!("Character/Cap 세트 없음 — 건너뛴다");
        return;
    };
    let names = image_names(&package.root);
    let mut checked = 0;
    let mut with_tuc = 0;
    for name in names.iter().take(60) {
        let image =
            image_of(&package, name).unwrap_or_else(|| panic!("{name} 이미지를 열지 못했다"));
        let Some(id) = Gear::id_from_name(name) else {
            continue;
        };
        let gear =
            Gear::from_node(id, &image.root).unwrap_or_else(|error| panic!("{name}: {error}"));
        let req = gear.value(wcr_core::chara::GearPropType::ReqLevel);
        let star = gear.max_star();
        // 원본 표: 138 이상은 30(슈페리어 15), 그 아래는 표의 값.
        if gear.has_tuc {
            with_tuc += 1;
            assert!(
                matches!(star, 0 | 5 | 8 | 10 | 15 | 20 | 30),
                "{name}: 예상 밖 최대 별 {star} (req {req})"
            );
        }
        if req >= 138 && gear.has_tuc && !gear.is_cash() {
            assert_eq!(
                star,
                if gear.flag(wcr_core::chara::GearPropType::SuperiorEqp) {
                    15
                } else {
                    30
                },
                "{name}"
            );
        }
        // 주문서 적용: 실제 장비에 합성 스크롤 1장(공격력 +2)을 적용해 속성이 늘고 tuc가 줄어드는지.
        if gear.has_tuc {
            let mut upgraded = gear.clone();
            let mut scroll = wcr_wz::WzNode::directory("info");
            scroll.push(wcr_wz::WzNode::int("incPAD", 2));
            upgraded.upgrade(&scroll, 1);
            assert_eq!(
                upgraded.value(wcr_core::chara::GearPropType::IncPad),
                gear.value(wcr_core::chara::GearPropType::IncPad) + 2,
                "{name}: 주문서 적용"
            );
            assert_eq!(
                upgraded.value(wcr_core::chara::GearPropType::Tuc),
                gear.value(wcr_core::chara::GearPropType::Tuc) - 1,
                "{name}: tuc 감소"
            );
        }
        checked += 1;
    }
    println!("장비 표본 {checked}건(그중 tuc {with_tuc}건) 확인");
    assert!(checked >= 3, "장비 표본이 3건 미만이다: {checked}");
    assert!(
        with_tuc > 0,
        "tuc 있는 장비가 하나도 없다 — 표본이 큰 장비를 못 만졌다"
    );
}
