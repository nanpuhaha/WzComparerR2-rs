//! 툴팁 렌더러 11종 실데이터 검증(로컬 전용) — 실제 배포 세트에서 카드를 만든다.
//!
//! 게임 자산은 저장소에 없다. `WCR_REAL_WZ_DIR`가 있을 때만 돈다.
//!
//! ```text
//! WCR_REAL_WZ_DIR=/workspace/wz-real cargo test -p wcr-core --test real_tooltip_renderers -- --ignored --nocapture
//! ```
//!
//! # 이 데이터에 있는 세트
//!
//! * `QuestData/` — 퀘스트 이미지(퀘스트 카드 3상태).
//! * `Map/Map.wz` — 맵 카드.
//! * `Morph/` — 모프 카드.
//! * `Reactor/` — 있으면 리액터 카드.
//! * `String/` — 이름·설명(퀘스트 태그 `#p`·`#o`·`#t` 해석).
//!
//! 업적·패밀리어·캐시 패키지·데미지 스킨·레시피·월드 아카이브는 이 데이터에 세트가 없어
//! 합성 픽스처(`golden_tooltip_renderers.rs`)로만 검증했다.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::print_stdout
)]

use std::path::{Path, PathBuf};

use wcr_core::chara::tooltip::{
    MapSources, QuestSources, QuestState, map_card_with, morph_card_with, quest_card_with,
    reactor_card_with,
};
use wcr_core::chara::{Map, Morph, Quest, Reactor};
use wcr_core::string_linker::{SourceArea, StringLinker};
use wcr_wz::{FolderOptions, WzImage, WzPackage, WzValue};

fn real_root() -> Option<PathBuf> {
    let dir = std::env::var("WCR_REAL_WZ_DIR").ok()?;
    let path = PathBuf::from(dir);
    path.is_dir().then_some(path)
}

/// 세트를 연다. `Map`처럼 폴더 안에 분할 `.wz`가 있으면 `.wz`를, 이미지 폴더 레이아웃이면
/// 폴더를 연다(`loadWzAsFolder`).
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

fn image_names(node: &wcr_wz::WzNode) -> Vec<String> {
    node.children
        .iter()
        .filter(|child| matches!(child.value, WzValue::Image(_) | WzValue::MsImage(_)))
        .map(|child| child.name.clone())
        .collect()
}

/// `String/`의 이미지를 사전에 넣는다(있으면).
fn load_strings(root: &Path) -> StringLinker {
    let mut linker = StringLinker::new();
    let Some(package) = open_set(root, "String") else {
        println!("String 세트 없음 — 이름 없이 만든다");
        return linker;
    };
    for node in &package.root.children {
        let Ok(image) = package.open_image(node) else {
            continue;
        };
        linker.load_image(SourceArea::String, &node.name, &image.root, false);
    }
    linker
}

fn image_of(package: &WzPackage, name: &str) -> Option<WzImage> {
    let mut node = &package.root;
    for part in name.split('/').filter(|part| !part.is_empty()) {
        node = node.find(part)?;
    }
    package.open_image(node).ok()
}

#[test]
#[ignore = "실데이터 필요: WCR_REAL_WZ_DIR"]
fn quest_cards_from_real_data() {
    let Some(root) = real_root() else {
        return;
    };
    let Some(package) = open_set(&root, "QuestData") else {
        println!("QuestData 세트 없음 — 건너뛴다");
        return;
    };
    let linker = load_strings(&root);
    let names = image_names(&package.root);
    assert!(
        names.len() > 100,
        "퀘스트 이미지가 너무 적다: {}",
        names.len()
    );

    let mut created = 0;
    let mut errors = 0;
    let mut tag_left = 0;
    let mut with_reward = 0;
    for name in names.iter().take(300) {
        let Some(image) = image_of(&package, name) else {
            errors += 1;
            continue;
        };
        // 배포본은 이미지 루트에 `QuestInfo`·`Check`·`Act`가 있고, `QuestInfo.img` 안쪽이면
        // 루트 항목이 정보 노드다.
        let quest = if image.root.find("QuestInfo").is_some() {
            Quest::from_node(&image.root)
        } else {
            Quest::id_from_name(name)
                .map(|id| Quest::from_info_node(id, &image.root, &wcr_core::chara::NoLookup))
        };
        let Some(quest) = quest else {
            errors += 1;
            continue;
        };
        for state in [
            QuestState::Available,
            QuestState::InProgress,
            QuestState::Completed,
        ] {
            let card = quest_card_with(
                &quest,
                &linker,
                &QuestSources {
                    state,
                    ..QuestSources::default()
                },
            );
            let plain = card.plain_text();
            if plain.contains("#p") || plain.contains("#o") || plain.contains("#t") {
                tag_left += 1;
            }
            if plain.contains("[보상]") || plain.contains("[완료 보상]") {
                with_reward += 1;
            }
            assert!(!plain.is_empty(), "{name}: 빈 카드");
            created += 1;
        }
    }
    println!(
        "퀘스트 카드 {created}장(오류 {errors}, 태그 잔존 {tag_left}, 보상 카드 {with_reward})"
    );
    assert!(created > 100, "카드가 너무 적다: {created}");
    assert_eq!(errors, 0, "읽지 못한 퀘스트 이미지가 있다");
    // 태그가 남으면 이름 해석이 빠진 것이다(`#p`·`#o`·`#t`).
    assert_eq!(tag_left, 0, "태그가 남은 카드가 있다");
    assert!(with_reward > 0, "보상 카드가 하나도 없다");
}

#[test]
#[ignore = "실데이터 필요: WCR_REAL_WZ_DIR"]
fn map_cards_from_real_data() {
    let Some(root) = real_root() else {
        return;
    };
    let Some(package) = open_set(&root, "Map") else {
        println!("Map 세트 없음 — 건너뛴다");
        return;
    };
    let linker = load_strings(&root);
    // 배포본은 `Map/Map/Map<구역>` 폴더마다 `Map<구역>.wz` 세트가 있고, 폴더 로더가 그 트리를
    // `Map/Map0` 노드에 채운다. 구역마다 이미지 이름을 모아 카드를 만든다.
    let mut created = 0;
    let mut errors = 0;
    let mut with_bgm = 0;
    for group in 0..10 {
        let Some(node) = package
            .root
            .find("Map")
            .and_then(|map| map.find(&format!("Map{group}")))
        else {
            continue;
        };
        let names = image_names(node);
        for name in names.iter().take(40) {
            let Some(image) = image_of(&package, &format!("Map/Map{group}/{name}")) else {
                errors += 1;
                continue;
            };
            let Some(map) = Map::from_node(&image.root) else {
                errors += 1;
                continue;
            };
            let plain = map_card_with(&map, &linker, &MapSources::default()).plain_text();
            if plain.contains("Bgm") {
                with_bgm += 1;
            }
            assert!(!plain.is_empty(), "{name}: 빈 카드");
            created += 1;
        }
    }
    println!("맵 카드 {created}장(오류 {errors}, BGM 있는 카드 {with_bgm})");
    assert!(created >= 30, "카드가 너무 적다: {created}");
    assert_eq!(errors, 0, "읽지 못한 맵 이미지가 있다");
}

#[test]
#[ignore = "실데이터 필요: WCR_REAL_WZ_DIR"]
fn morph_and_reactor_cards_from_real_data() {
    let Some(root) = real_root() else {
        return;
    };
    if let Some(package) = open_set(&root, "Morph") {
        let names = image_names(&package.root);
        let mut created = 0;
        let mut errors = 0;
        for name in names.iter().take(100) {
            let Some(image) = image_of(&package, name) else {
                errors += 1;
                continue;
            };
            let Some(morph) = Morph::from_node(&image.root) else {
                errors += 1;
                continue;
            };
            let plain = morph_card_with(&morph, None).plain_text();
            assert!(!plain.is_empty(), "{name}: 빈 카드");
            created += 1;
        }
        println!("모프 카드 {created}장(오류 {errors})");
        assert!(created > 0, "모프 카드를 하나도 만들지 못했다");
        assert_eq!(errors, 0, "읽지 못한 모프 이미지가 있다");
    }
    if let Some(package) = open_set(&root, "Reactor") {
        let names = image_names(&package.root);
        let mut created = 0;
        let mut errors = 0;
        for name in names.iter().take(100) {
            let Some(image) = image_of(&package, name) else {
                errors += 1;
                continue;
            };
            let Some(reactor) = Reactor::from_node(&image.root) else {
                errors += 1;
                continue;
            };
            let plain = reactor_card_with(&reactor, None).plain_text();
            assert!(!plain.is_empty(), "{name}: 빈 카드");
            created += 1;
        }
        println!("리액터 카드 {created}장(오류 {errors})");
        assert_eq!(errors, 0, "읽지 못한 리액터 이미지가 있다");
    } else {
        println!("Reactor 세트 없음 — 건너뛴다");
    }
}
