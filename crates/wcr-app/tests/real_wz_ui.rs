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

use wcr_app::{Document, NodePath};
use wcr_wz::WzValue;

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
