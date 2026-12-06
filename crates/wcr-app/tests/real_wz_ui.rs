//! 실제 WZ/MS 세트로 도는 앱 계층 검증(로컬 전용).
//!
//! 게임 자산은 저장소에 커밋하지 않는다(`AGENTS.md` §2.5). 그래서 이 테스트는
//! `WCR_REAL_WZ_DIR`가 가리키는 **저장소 밖 폴더**에 실제 세트가 있을 때만 돈다(없으면 즉시 반환).
//!
//! ```text
//! WCR_REAL_WZ_DIR=/workspace/wz-real cargo test -p wcr-app --test real_wz_ui -- --nocapture
//! ```
//!
//! `WCR_REAL_WZ_IMAGE_LIMIT`으로 세트당 열어 볼 이미지 수를 제한한다(기본 3).
//!
//! 확인하는 것: [`Document`](wcr_app::Document)가 폴더 레이아웃·단일 `.wz`·`.ms`를 같은 방식으로
//! 열고, 이미지를 지연해서 열며, 첫 캔버스를 RGBA8로 디코드하고 첫 사운드를 추출한다.

// 테스트 코드다: 실패는 panic으로 알리고, 진행 상황은 표준출력으로 남긴다.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::print_stdout
)]

use std::path::{Path, PathBuf};

use wcr_app::{AppState, Document, NodePath, SearchPanel};
use wcr_core::query::TextPattern;
use wcr_wz::WzValue;

// UI 하네스에서 라벨로 위젯을 찾는다.
use kittest::Queryable as _;
fn real_root() -> Option<PathBuf> {
    let dir = std::env::var("WCR_REAL_WZ_DIR").ok()?;
    let path = PathBuf::from(dir);
    path.is_dir().then_some(path)
}

fn image_limit() -> usize {
    std::env::var("WCR_REAL_WZ_IMAGE_LIMIT")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(3)
}

fn subdirectories(root: &Path) -> Vec<PathBuf> {
    let mut folders: Vec<PathBuf> = std::fs::read_dir(root)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_dir())
        .collect();
    folders.sort();
    folders
}

/// 루트와 바로 아래 폴더에서 `.ms` 파일을 찾는다(`MobMs/Mob_00000.ms`처럼 폴더에 담긴 배포본).
fn ms_files(root: &Path) -> Vec<PathBuf> {
    let mut folders = vec![root.to_path_buf()];
    folders.extend(subdirectories(root));
    let mut files: Vec<PathBuf> = Vec::new();
    for folder in folders {
        let Ok(entries) = std::fs::read_dir(&folder) else {
            continue;
        };
        files.extend(entries.flatten().map(|entry| entry.path()).filter(|path| {
            path.extension()
                .and_then(|extension| extension.to_str())
                .is_some_and(|extension| extension.eq_ignore_ascii_case("ms"))
        }));
    }
    files.sort();
    files
}

/// 루트의 자식 중 이미지 노드들의 경로.
fn image_paths(document: &Document, limit: usize) -> Vec<NodePath> {
    document
        .root()
        .children
        .iter()
        .enumerate()
        .filter(|(_, child)| matches!(child.value, WzValue::Image(_) | WzValue::MsImage(_)))
        .take(limit)
        .map(|(index, child)| NodePath::root().join(index, child.name.clone()))
        .collect()
}

#[test]
#[ignore = "실제 게임 자산이 필요하다(WCR_REAL_WZ_DIR)"]
fn document_opens_real_sets_and_decodes_first_canvas_and_sound() {
    let Some(root) = real_root() else {
        println!("WCR_REAL_WZ_DIR가 없어 건너뛴다");
        return;
    };

    let limit = image_limit();
    let mut sets = 0;
    let mut images = 0;
    let mut canvases = 0;
    let mut sounds = 0;
    let mut uols = 0;

    for folder in subdirectories(&root) {
        let Ok(mut document) = Document::open(&folder) else {
            continue;
        };
        sets += 1;
        println!(
            "세트: {} ({}, 경고 {})",
            document.title(),
            document.kind().label(),
            document.warnings().len()
        );

        for image_path in image_paths(&document, limit) {
            if document.ensure_open(&image_path).is_err() {
                continue;
            }
            images += 1;
            let image_name = image_path.display();
            let Ok(image) = document.open_image_for(&image_path) else {
                continue;
            };
            let mut first_canvas = None;
            let mut first_sound = None;
            image.root.walk(&mut |node, _| match &node.value {
                WzValue::Canvas(canvas) => {
                    canvases += 1;
                    if first_canvas.is_none() {
                        first_canvas = Some(canvas.clone());
                    }
                }
                WzValue::Sound(sound) => {
                    sounds += 1;
                    if first_sound.is_none() {
                        first_sound = Some(sound.clone());
                    }
                }
                WzValue::Uol(_) => uols += 1,
                _ => {}
            });

            if let Some(canvas) = first_canvas {
                let pixels = image
                    .decode_canvas(&canvas)
                    .unwrap_or_else(|err| panic!("{image_name}: 캔버스 디코드 실패 {err}"));
                assert!(!pixels.rgba8.is_empty());
            }
            if let Some(sound) = first_sound {
                let extracted = image
                    .extract_sound(&sound)
                    .unwrap_or_else(|err| panic!("{image_name}: 사운드 추출 실패 {err}"));
                assert!(!extracted.bytes.is_empty());
            }
        }
    }

    // 루트나 바로 아래 폴더에 .ms 파일이 있으면 첫 파일만 열어 본다(100MB급이 흔하다).
    let mut ms_opened = 0;
    for file in ms_files(&root).iter().take(1) {
        let Ok(mut document) = Document::open(file) else {
            continue;
        };
        ms_opened += 1;
        for image_path in image_paths(&document, limit) {
            if document.ensure_open(&image_path).is_ok() {
                images += 1;
            }
        }
    }

    println!(
        "세트 {sets} · MS 파일 {ms_opened} · 이미지 {images} · 캔버스 {canvases} · 사운드 {sounds} · UOL {uols}"
    );
    assert!(sets > 0, "열린 세트가 없다");
}

// ---------------------------------------------------------------------------
// SRCH-02 / APP-01: 실데이터에서 이미지 내부 검색과 거대 트리 가상화
// ---------------------------------------------------------------------------

/// 루트 바로 아래 폴더에서 이름이 맞는 `.wz`를 찾는다.
fn find_wz(root: &Path, name: &str) -> Option<PathBuf> {
    let mut candidates = vec![root.to_path_buf()];
    candidates.extend(subdirectories(root));
    for folder in candidates {
        let path = folder.join(name);
        if path.is_file() {
            return Some(path);
        }
    }
    None
}

/// 검색이 끝날 때까지 폴링한다(최대 `budget`).
fn run_search(panel: &mut SearchPanel, budget: std::time::Duration) -> bool {
    let deadline = std::time::Instant::now() + budget;
    while panel.is_running() {
        panel.poll();
        if std::time::Instant::now() >= deadline {
            panel.cancel();
            return false;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    true
}

#[test]
#[ignore = "실제 게임 자산이 필요하다(WCR_REAL_WZ_DIR)"]
fn real_search_finds_nodes_inside_images_of_string_wz() {
    let Some(root) = real_root() else {
        println!("WCR_REAL_WZ_DIR가 없어 건너뛴다");
        return;
    };
    let Some(path) = find_wz(&root, "String.wz") else {
        println!("String.wz가 없어 건너뛴다");
        return;
    };

    // 1) 이름 검색: 숫자 ID 노드(이미지 안쪽)까지 훑는다.
    let mut panel = SearchPanel::default();
    panel.spec.name = Some(TextPattern::contains("0"));
    panel.spec.result_limit = 20_000;
    panel.start(&path, "String.wz").expect("검색 시작");
    let finished = run_search(&mut panel, std::time::Duration::from_secs(120));
    println!(
        "이름 '0' 검색: {}건 · 이미지 {}/{} · 노드 {} · {}ms · 완료 {finished} · 잘림 {}",
        panel.results.len(),
        panel.scanned_images,
        panel.total_images,
        panel.scanned_nodes,
        panel.elapsed_ms,
        panel.truncated
    );
    assert!(finished, "String.wz 검색이 2분을 넘겼다");
    assert!(panel.results.len() > 100, "결과가 너무 적다");
    assert!(panel.total_images > 10, "이미지가 너무 적다");
    assert!(
        panel.results.iter().any(|hit| hit.name_path.contains('/')),
        "이미지 안쪽 경로가 없다"
    );

    // 2) 값 검색: 한글 문자열(이미지 안쪽 값)도 찾는다.
    let mut panel = SearchPanel::default();
    panel.spec.value = Some(TextPattern::contains("달팽"));
    panel.spec.result_limit = 5_000;
    panel.start(&path, "String.wz").expect("검색 시작");
    let finished = run_search(&mut panel, std::time::Duration::from_secs(120));
    println!(
        "값 '달팽' 검색: {}건 · 이미지 {}/{} · {}ms · 완료 {finished}",
        panel.results.len(),
        panel.scanned_images,
        panel.total_images,
        panel.elapsed_ms
    );
    assert!(finished);
    assert!(!panel.results.is_empty(), "한글 값 검색 결과가 없다");
}

#[test]
#[ignore = "실제 게임 자산이 필요하다(WCR_REAL_WZ_DIR)"]
fn real_search_throughput_on_quest_data() {
    let Some(root) = real_root() else {
        println!("WCR_REAL_WZ_DIR가 없어 건너뛴다");
        return;
    };
    let Some(path) = find_wz(&root, "QuestData.wz") else {
        println!("QuestData.wz가 없어 건너뛴다");
        return;
    };

    let mut panel = SearchPanel::default();
    panel.spec.name = Some(TextPattern::contains("info"));
    panel.spec.result_limit = 50_000;
    panel.start(&path, "QuestData.wz").expect("검색 시작");

    // 5초 예산으로 처리량을 잰다(1.9만 이미지 전체는 수 분이 걸릴 수 있다).
    let started = std::time::Instant::now();
    let finished = run_search(&mut panel, std::time::Duration::from_secs(5));
    let elapsed = started.elapsed();
    let rate = if elapsed.as_secs_f64() > 0.0 {
        panel.scanned_images as f64 / elapsed.as_secs_f64()
    } else {
        0.0
    };
    println!(
        "QuestData 'info' 5초: 이미지 {}/{} ({rate:.0}개/s) · 노드 {} · 결과 {}건 · 완료 {finished}",
        panel.scanned_images,
        panel.total_images,
        panel.scanned_nodes,
        panel.results.len()
    );
    assert!(panel.total_images > 1_000, "이미지 수가 예상보다 적다");
    assert!(panel.scanned_images > 100, "처리량이 너무 낮다");
}

#[test]
#[ignore = "실제 게임 자산이 필요하다(WCR_REAL_WZ_DIR)"]
fn real_quest_data_expand_all_keeps_frames_short() {
    let Some(root) = real_root() else {
        println!("WCR_REAL_WZ_DIR가 없어 건너뛴다");
        return;
    };
    let Some(path) = find_wz(&root, "QuestData.wz") else {
        println!("QuestData.wz가 없어 건너뛴다");
        return;
    };

    let mut state = AppState::empty();
    let opened = std::time::Instant::now();
    state.open_path(&path).expect("QuestData.wz 열기");
    let open_time = opened.elapsed();

    let expand_started = std::time::Instant::now();
    state.expand_all();
    let expand_time = expand_started.elapsed();

    let sync_started = std::time::Instant::now();
    let mut sync_frames = 0usize;
    while state.ensure_expanded_images() {
        sync_frames += 1;
    }
    let sync_time = sync_started.elapsed();

    let flatten_started = std::time::Instant::now();
    state.ensure_tree_rows();
    let flatten_time = flatten_started.elapsed();
    let cached = std::time::Instant::now();
    state.ensure_tree_rows();
    let cached_time = cached.elapsed();

    let rows = state.tree.len();
    let images = state.image_cache_stats();
    println!(
        "QuestData 모두 펼치기: 열기 {open_time:?} · expand_all {expand_time:?} · ensure_expanded_images {sync_time:?}(프레임 {sync_frames}) · 평탄화 {flatten_time:?} · 캐시 재사용 {cached_time:?} · 행 {rows} · 이미지 캐시 {images:?}"
    );
    assert_eq!(
        images,
        Some((0, 0)),
        "모두 펼치기가 이미지를 열었다(거대 파일 프리즈의 원인)"
    );
    assert!(rows > 1_000, "행이 너무 적다: {rows}");
    assert!(
        expand_time + sync_time + flatten_time < std::time::Duration::from_millis(500),
        "모두 펼치기 한 프레임이 너무 길다: expand {expand_time:?} + sync {sync_time:?} + flatten {flatten_time:?}"
    );
    assert!(
        cached_time < std::time::Duration::from_millis(20),
        "캐시가 맞는데 다시 평탄화했다: {cached_time:?}"
    );

    // 실제 UI(트리 탭)에서 '모두 펼치기'를 누른 뒤 프레임 시간.
    // (2단계 리뷰에서 같은 경로가 **84.3초** 걸렸다 — ADR 0012.)
    let mut state = AppState::empty();
    state.open_path(&path).expect("QuestData.wz 열기");
    let mut harness = egui_kittest::Harness::builder()
        .with_size(egui::vec2(1200.0, 900.0))
        .allow_missing_glyphs()
        .build_ui_state(
            |ui, state: &mut AppState| wcr_app::tabs::wz_tree::show(ui, state),
            state,
        );
    harness.run();
    let frame_started = std::time::Instant::now();
    harness.get_by_label("모두 펼치기").click();
    harness.run();
    let frame_time = frame_started.elapsed();
    println!(
        "QuestData '모두 펼치기' 클릭 뒤 프레임 {frame_time:?} · 행 {} · 이미지 캐시 {:?}",
        harness.state().tree.len(),
        harness.state().image_cache_stats()
    );
    assert!(
        frame_time < std::time::Duration::from_secs(1),
        "클릭 뒤 프레임이 너무 길다: {frame_time:?}"
    );
}

#[test]
#[ignore = "실제 게임 자산이 필요하다(WCR_REAL_WZ_DIR)"]
fn real_ms_tree_stays_responsive_with_expand_all() {
    let Some(root) = real_root() else {
        println!("WCR_REAL_WZ_DIR가 없어 건너뛴다");
        return;
    };
    let Some(path) = ms_files(&root).into_iter().next() else {
        println!(".ms 파일이 없어 건너뛴다");
        return;
    };

    let mut state = AppState::empty();
    state.open_path(&path).expect("MS 열기");
    let container_nodes = state.document().expect("문서").root().node_count();

    state.expand_all();
    state.ensure_tree_rows();
    let first = state.tree.last_build();
    let rows = state.tree.len();
    // 캐시가 맞으면 두 번째 프레임은 평탄화하지 않는다.
    state.ensure_tree_rows();
    let second = state.tree.last_build();
    let builds = state.tree.builds();

    // 첫 이미지 하나를 열고 다시 펼쳐 본다.
    let image = first_image_path(state.document().expect("문서"));
    let mut deep_rows = 0;
    let mut deep_build = std::time::Duration::ZERO;
    if let Some(path) = image.as_ref() {
        state.select(path);
        state.expand_all();
        state.ensure_tree_rows();
        deep_rows = state.tree.len();
        deep_build = state.tree.last_build();
    }

    println!(
        "MS 트리: 컨테이너 노드 {container_nodes} · 행 {rows} · 평탄화 {first:?} · 캐시 재사용 {second:?} (평탄화 {builds}회) · 이미지 펼친 뒤 행 {deep_rows} · {deep_build:?}"
    );
    assert!(rows > 1_000, "행이 너무 적다");
    assert!(
        first < std::time::Duration::from_secs(2),
        "평탄화가 너무 느리다: {first:?}"
    );
    assert_eq!(builds, 1, "캐시가 맞으면 다시 평탄화하지 않는다");
}

/// 컨테이너 트리 전체에서 첫 이미지 노드의 경로(MS는 이미지가 하위 디렉터리에 있다).
fn first_image_path(document: &Document) -> Option<NodePath> {
    fn visit(node: &wcr_wz::WzNode, path: &NodePath) -> Option<NodePath> {
        for (index, child) in node.children.iter().enumerate() {
            let child_path = path.join(index, child.name.clone());
            if matches!(child.value, WzValue::Image(_) | WzValue::MsImage(_)) {
                return Some(child_path);
            }
            if let Some(found) = visit(child, &child_path) {
                return Some(found);
            }
        }
        None
    }
    visit(document.root(), &NodePath::root())
}

/// CharaSim 탭: **실제 `String.wz`**(KMST1208)의 이름으로 합성 장비 카드를 만든다.
///
/// 문자 사전은 워커 스레드가 읽으므로 첫 프레임은 즉시 돌아오고, 카드는 다음 프레임들에 나온다.
/// 실제 세트가 없으면 즉시 반환한다(`WCR_REAL_WZ_DIR`). 게임 자산은 복사하지 않고 **심볼릭 링크**로
/// 임시 폴더에 붙인다(unix만 — Windows에서는 건너뛴다).
#[cfg(unix)]
#[test]
#[ignore = "실제 게임 자산이 필요하다(WCR_REAL_WZ_DIR)"]
fn charsim_names_come_from_the_real_string_wz() {
    let Some(root) = real_root() else {
        return;
    };
    let string_folder = root.join("String");
    if !string_folder.join("String.wz").exists() {
        println!("String/String.wz가 없어 건너뛴다");
        return;
    }

    // 합성 장비 + 실제 String.wz(분할 조각 포함)를 같은 폴더에 링크한다.
    let dir = std::env::temp_dir().join(format!("wcr-real-charsim-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("임시 폴더");
    let item = dir.join("Item.wz");
    std::fs::write(&item, wcr_wz::testkit::sample_gear_wz_bytes()).expect("합성 장비");
    for name in ["String.wz", "String_000.wz", "String.ini"] {
        let source = string_folder.join(name);
        if source.exists() {
            std::os::unix::fs::symlink(&source, dir.join(name)).expect("String.wz 링크");
        }
    }

    let mut state = AppState::empty();
    state.open_path(&item).expect("합성 장비 열기");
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
    state.ensure_tree_rows();
    let gear = state
        .tree
        .rows()
        .iter()
        .map(|row| row.path.clone())
        .find(|candidate| {
            state
                .document()
                .and_then(|document| document.node(candidate))
                .is_some_and(|node| node.name == "01002000.img")
        })
        .expect("장비 노드");
    state.select(&gear);

    let context = egui::Context::default();
    let started = std::time::Instant::now();
    state.refresh_charsim(&context);
    let first_frame = started.elapsed();

    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(120);
    while state.charsim.preview.is_none() {
        assert!(
            std::time::Instant::now() < deadline,
            "문자열 사전이 준비되지 않았다: {:?}",
            state.charsim.linker_error
        );
        std::thread::sleep(std::time::Duration::from_millis(10));
        state.refresh_charsim(&context);
    }
    let elapsed = started.elapsed();
    {
        let preview = state.charsim.preview.as_ref().expect("미리보기");
        println!(
            "실제 String.wz 카드: {:?} · {}x{} · 첫 프레임 {first_frame:?} · 사전까지 {elapsed:?}",
            preview.title, preview.width, preview.height
        );
        assert_eq!(preview.title, "갈색 항공 모자");
    }
    assert!(
        first_frame < std::time::Duration::from_millis(500),
        "첫 프레임이 {first_frame:?} 멈췄다"
    );
    std::fs::remove_dir_all(&dir).ok();
}

/// CharaSim 탭: **실제 `Character/Cap`**의 장비 하나(갈색 항공 모자)를 카드로 그린다.
///
/// 이름은 루트의 `String/String.wz`(상위 폴더 탐색), 아이콘은 옆 `_Canvas` 세트의 `_outlink`에서
/// 온다. 실제 세트가 없으면 즉시 반환한다.
#[test]
#[ignore = "실제 게임 자산이 필요하다(WCR_REAL_WZ_DIR)"]
fn charsim_renders_a_real_cap_card_with_name_and_icon() {
    let Some(root) = real_root() else {
        return;
    };
    let path = root.join("Character").join("Cap").join("Cap.wz");
    if !path.exists() || !root.join("String").join("String.wz").exists() {
        println!("Character/Cap 세트가 없어 건너뛴다");
        return;
    }

    let mut state = AppState::empty();
    state.open_path(&path).expect("Cap.wz 열기");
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
    state.ensure_tree_rows();
    let gear = state
        .tree
        .rows()
        .iter()
        .map(|row| row.path.clone())
        .find(|candidate| {
            state
                .document()
                .and_then(|document| document.node(candidate))
                .is_some_and(|node| node.name == "01002000.img")
        })
        .expect("01002000.img 노드");
    state.select(&gear);

    let context = egui::Context::default();
    let started = std::time::Instant::now();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(180);
    while state.charsim.preview.is_none() {
        assert!(
            std::time::Instant::now() < deadline,
            "카드가 나오지 않았다: {:?} / {:?}",
            state.charsim.error,
            state.charsim.linker_error
        );
        std::thread::sleep(std::time::Duration::from_millis(10));
        state.refresh_charsim(&context);
    }
    let elapsed = started.elapsed();
    let preview = state.charsim.preview.as_ref().expect("미리보기");
    println!(
        "실제 Cap 카드: {:?} · {}x{} · {elapsed:?} · 사전 {:?}",
        preview.title, preview.width, preview.height, state.charsim.linker_source
    );
    println!("{}", preview.plain);
    assert_eq!(preview.title, "갈색 항공 모자");
    assert!(
        preview.plain.contains("장비분류 : 모자"),
        "{}",
        preview.plain
    );
    assert!(
        preview.plain.contains("[아이콘: iconRaw]"),
        "아이콘이 없다: {}",
        preview.plain
    );
    assert!(
        state.charsim.icon_error().is_none(),
        "_outlink 아이콘 해석 실패: {:?}",
        state.charsim.icon_error()
    );
}
