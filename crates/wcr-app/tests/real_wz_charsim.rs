//! Slice 2 실데이터 스모크(로컬 전용) — 실제 배포 세트에서 몹/장비/아이템 카드가 나오는지.
//!
//! 게임 자산은 저장소에 없다. `WCR_REAL_WZ_DIR`가 있을 때만 돈다.
//!
//! ```text
//! WCR_REAL_WZ_DIR=/workspace/wz-real cargo test -p wcr-app --test real_wz_charsim -- --ignored --nocapture
//! ```

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::print_stdout
)]

use std::path::PathBuf;
use std::time::{Duration, Instant};

use wcr_app::{AppState, CharaSimKind, NodePath};

fn real_root() -> Option<PathBuf> {
    let dir = std::env::var("WCR_REAL_WZ_DIR").ok()?;
    let path = PathBuf::from(dir);
    path.is_dir().then_some(path)
}

fn expand_everything(state: &mut AppState) {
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

fn preview(state: &mut AppState) -> (CharaSimKind, String, String, u32, u32) {
    let context = egui::Context::default();
    let deadline = Instant::now() + Duration::from_secs(120);
    loop {
        state.refresh_charsim(&context);
        if let Some(preview) = state.charsim.preview.as_ref() {
            return (
                preview.kind,
                preview.title.clone(),
                preview.plain.clone(),
                preview.width,
                preview.height,
            );
        }
        assert!(
            Instant::now() < deadline,
            "미리보기가 나오지 않았다: {:?} / {:?}",
            state.charsim.error,
            state.charsim.linker_error
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
#[ignore = "실제 게임 자산이 필요하다(WCR_REAL_WZ_DIR)"]
fn real_mob_ms_renders_mob_cards() {
    let Some(root) = real_root() else {
        println!("WCR_REAL_WZ_DIR 없음 — 건너뛴다");
        return;
    };
    let path = root.join("MobMs").join("Mob_00000.ms");
    if !path.is_file() {
        println!("{} 없음 — 건너뛴다", path.display());
        return;
    }
    let mut state = AppState::empty();
    state.open_path(&path).expect("몹 MS 열기");
    expand_everything(&mut state);
    let mut checked = 0;
    let mut errors = 0;
    let names: Vec<String> = ["0100000.img", "0100100.img", "0100200.img"]
        .iter()
        .map(|name| (*name).to_owned())
        .collect();
    for name in names {
        let Some(row) = find_row(&state, &name) else {
            continue;
        };
        state.select(&row);
        let context = egui::Context::default();
        state.refresh_charsim(&context);
        // 사전은 한 번만 읽으므로 두 번째부터는 바로 나온다.
        let (kind, title, plain, width, height) = preview(&mut state);
        if kind != CharaSimKind::Mob {
            errors += 1;
            println!(
                "{name}: 종류가 몹이 아니다: {kind:?} ({:?})",
                state.charsim.error
            );
            continue;
        }
        checked += 1;
        println!(
            "{name}: {title} {width}x{height} · {}",
            plain.lines().take(4).collect::<Vec<_>>().join(" | ")
        );
    }
    println!("몹 카드 {checked}건, 오류 {errors}건");
    assert!(checked > 0, "몹 카드가 하나도 나오지 않았다");
    assert_eq!(errors, 0);
}

#[test]
#[ignore = "실제 게임 자산이 필요하다(WCR_REAL_WZ_DIR)"]
fn real_character_set_renders_gear_cards_with_canvas_icons() {
    let Some(root) = real_root() else {
        println!("WCR_REAL_WZ_DIR 없음 — 건너뛴다");
        return;
    };
    let path = root.join("Character").join("Cap").join("Cap.wz");
    if !path.is_file() {
        println!("{} 없음 — 건너뛴다", path.display());
        return;
    }
    let mut state = AppState::empty();
    state.open_path(&path).expect("Cap.wz 열기");
    expand_everything(&mut state);
    let rows: Vec<NodePath> = state
        .tree
        .rows()
        .iter()
        .filter(|row| row.label.ends_with(".img"))
        .map(|row| row.path.clone())
        .take(3)
        .collect();
    let mut checked = 0;
    for row in rows {
        state.select(&row);
        let (kind, title, plain, width, height) = preview(&mut state);
        if kind != CharaSimKind::Gear {
            println!("{}: 종류 {kind:?} ({:?})", row.key(), state.charsim.error);
            continue;
        }
        checked += 1;
        println!(
            "{title}: {width}x{height} · 아이콘 {}",
            plain.contains("[아이콘:")
        );
        assert!(
            plain.contains("장비분류") || plain.contains("무기분류"),
            "{plain}"
        );
    }
    println!("장비 카드 {checked}건");
    assert!(checked > 0, "장비 카드가 하나도 나오지 않았다");
}

#[test]
#[ignore = "실제 게임 자산이 필요하다(WCR_REAL_WZ_DIR)"]
fn real_item_set_renders_item_cards() {
    let Some(root) = real_root() else {
        println!("WCR_REAL_WZ_DIR 없음 — 건너뛴다");
        return;
    };
    let path = root.join("Item").join("Etc").join("Etc.wz");
    if !path.is_file() {
        println!("{} 없음 — 건너뛴다", path.display());
        return;
    }
    let mut state = AppState::empty();
    state.open_path(&path).expect("Etc.wz 열기");
    expand_everything(&mut state);
    let row = state
        .tree
        .rows()
        .iter()
        .map(|row| row.path.clone())
        .find(|candidate| {
            state
                .document()
                .and_then(|document| document.node(candidate))
                .is_some_and(|node| node.name == "04000000")
        })
        .expect("04000000 행");
    state.select(&row);
    let (kind, title, plain, width, height) = preview(&mut state);
    println!(
        "{title}: {width}x{height} · {}",
        plain.lines().take(3).collect::<Vec<_>>().join(" | ")
    );
    assert_eq!(kind, CharaSimKind::Item);
    assert!(plain.contains("분류 : 기타"), "{plain}");
}

#[test]
#[ignore = "실제 게임 자산이 필요하다(WCR_REAL_WZ_DIR)"]
fn real_character_and_item_categories_all_build_cards() {
    let Some(root) = real_root() else {
        println!("WCR_REAL_WZ_DIR 없음 — 건너뛴다");
        return;
    };
    let limit: usize = std::env::var("WCR_REAL_WZ_CHARSIM_LIMIT")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(1);
    let mut checked = 0;
    let mut failures = Vec::new();
    // 대표 분류만 본다(전 세트는 수 분 걸린다). `WCR_REAL_WZ_CHARSIM_LIMIT`은 세트당 이미지 수.
    for (group, category) in [
        ("Character", "Cap"),
        ("Character", "Coat"),
        ("Character", "Weapon"),
        ("Character", "Shield"),
        ("Item", "Etc"),
        ("Item", "Pet"),
        ("Item", "Special"),
        ("Item", "Install"),
    ] {
        let wz = root
            .join(group)
            .join(category)
            .join(format!("{category}.wz"));
        if !wz.is_file() {
            continue;
        }
        let mut state = AppState::empty();
        if state.open_path(&wz).is_err() {
            failures.push(format!("{}: 열기 실패", wz.display()));
            continue;
        }
        expand_everything(&mut state);
        // 문자열 사전은 워커가 읽는다 — 이 세트에서 한 번 기다린 뒤 카드를 만든다.
        state.charsim.ensure_linker(&wz);
        let deadline = Instant::now() + Duration::from_secs(60);
        while state.charsim.linker_loading() && Instant::now() < deadline {
            state.charsim.poll_linker();
            std::thread::sleep(Duration::from_millis(5));
        }
        let rows: Vec<NodePath> = state
            .tree
            .rows()
            .iter()
            .filter(|row| {
                if group == "Character" {
                    row.label.ends_with(".img")
                } else {
                    // 아이템은 분류 이미지(`0400.img`) **안쪽** 노드가 아이템이다.
                    // 프레임 자식(`0`, `1`, …)과 세트 부위 번호는 아이템 ID가 아니다(7~8자리).
                    let stem = row.label.strip_suffix(".img").unwrap_or(&row.label);
                    (7..=8).contains(&stem.len())
                        && stem.bytes().all(|byte| byte.is_ascii_digit())
                }
            })
            .map(|row| row.path.clone())
            .take(limit)
            .collect();
        for row in rows {
            state.select(&row);
            let context = egui::Context::default();
            state.refresh_charsim(&context);
            if let Some(error) = state.charsim.error.clone() {
                failures.push(format!("{}: {error}", row.key()));
                continue;
            }
            if state.charsim.preview.is_some() {
                checked += 1;
            }
        }
    }
    println!("카드 {checked}건, 실패 {}건", failures.len());
    for failure in failures.iter().take(10) {
        println!("  - {failure}");
    }
    assert!(checked > 0, "카드가 하나도 나오지 않았다");
    assert!(failures.is_empty(), "실패 {}건", failures.len());
}
