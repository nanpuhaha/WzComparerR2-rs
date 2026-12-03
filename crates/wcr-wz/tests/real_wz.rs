//! 실제 WZ 세트로 도는 검증(로컬 전용).
//!
//! 게임 자산은 저장소에 커밋하지 않는다(`AGENTS.md` §2-5). 그래서 이 테스트는
//! `WCR_REAL_WZ_DIR` 환경 변수가 가리키는 **저장소 밖 폴더**에 실제 세트가 있을 때만 돈다.
//!
//! ```text
//! WCR_REAL_WZ_DIR=/workspace/wz-real cargo test -p wcr-wz --test real_wz -- --nocapture
//! ```
//!
//! 폴더 구조는 원본 클라이언트와 같다(세트마다 하위 폴더, 분할 WZ는 `<이름>.ini` + `<이름>_000.wz`).
//!
//! ```text
//! wz-real/Base/Base.wz · Base_000.wz · Base.ini
//! wz-real/QuestData/QuestData.wz · QuestData_000.wz · QuestData.ini
//! ```
//!
//! `WCR_REAL_WZ_IMAGE_LIMIT`로 세트당 검사할 이미지 수를 제한할 수 있다(기본: 전부).

// 테스트 코드다: 실패는 panic으로 알리고, 진행 상황은 표준출력으로 남긴다.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::print_stdout
)]

use std::path::{Path, PathBuf};

use wcr_wz::{LoadOptions, WzImageRef, WzNode, WzPackage, WzValue};

fn real_root() -> Option<PathBuf> {
    let dir = std::env::var("WCR_REAL_WZ_DIR").ok()?;
    let path = PathBuf::from(dir);
    if path.is_dir() { Some(path) } else { None }
}

fn image_limit() -> Option<usize> {
    std::env::var("WCR_REAL_WZ_IMAGE_LIMIT")
        .ok()
        .and_then(|value| value.parse().ok())
}

/// 세트 폴더의 엔트리 `.wz`를 찾는다.
///
/// 1) `<폴더이름>.wz` — 보통은 폴더 이름과 같다.
/// 2) `<이름>.ini`가 짝을 이루는 `*.wz` — `_Canvas`처럼 폴더를 구분용으로만 나눈 경우.
fn entry_wz(folder: &Path) -> Result<PathBuf, wcr_wz::WzError> {
    let name = folder
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let direct = folder.join(format!("{name}.wz"));
    if direct.is_file() {
        return Ok(direct);
    }
    let mut candidates: Vec<PathBuf> = std::fs::read_dir(folder)
        .map_err(wcr_wz::WzError::Io)?
        .filter_map(|entry| {
            let entry = entry.ok()?;
            let path = entry.path();
            if path.extension()? != "wz" {
                return None;
            }
            let ini = path.with_extension("ini");
            ini.is_file().then_some(path)
        })
        .collect();
    candidates.sort();
    candidates.into_iter().next().ok_or_else(|| {
        wcr_wz::WzError::Format(format!("{}: 엔트리 .wz를 찾지 못했다", folder.display()))
    })
}

/// 세트 폴더 하나를 연다.
fn open_set(root: &Path, name: &str) -> Result<WzPackage, wcr_wz::WzError> {
    let path = entry_wz(&root.join(name))?;
    WzPackage::open_with(
        &path,
        LoadOptions {
            use_base_wz: true,
            auto_detect_ext_files: true,
            use_split_wz: true,
        },
    )
}

fn collect_images<'a>(node: &'a WzNode, out: &mut Vec<(String, &'a WzImageRef)>) {
    if let WzValue::Image(image) = &node.value {
        out.push((node.name.clone(), image));
    }
    for child in &node.children {
        collect_images(child, out);
    }
}

fn set_names(root: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(root)
        .expect("read real wz dir")
        .filter_map(|entry| {
            let entry = entry.ok()?;
            if entry.file_type().ok()?.is_dir() {
                Some(entry.file_name().to_string_lossy().into_owned())
            } else {
                None
            }
        })
        .collect();
    names.sort();
    names
}

#[test]
fn real_sets_open_parse_and_inflate() {
    let Some(root) = real_root() else {
        println!("WCR_REAL_WZ_DIR 없음 — 실제 WZ 검증을 건너뛴다");
        return;
    };
    let limit = image_limit();
    let names = set_names(&root);
    assert!(!names.is_empty(), "세트 폴더가 없다");

    let mut checked_sets = 0;
    let mut total_images = 0_usize;
    let mut total_nodes = 0_usize;
    let mut total_canvases = 0_usize;
    let mut total_pixels = 0_usize;
    let mut unsupported_sets = Vec::new();

    for name in names {
        let package = match open_set(&root, &name) {
            Ok(package) => package,
            Err(wcr_wz::WzError::Unsupported(message)) => {
                println!("{name}: 지원 범위 밖 — {message}");
                unsupported_sets.push((name, message));
                continue;
            }
            Err(err) => panic!("{name}: 열기 실패 — {err}"),
        };

        let mut images = Vec::new();
        collect_images(&package.root, &mut images);
        println!(
            "{name}: v={:?} key={} encver_missing={} images={} files={} warnings={:?}",
            package.header.wz_version,
            package.key_kind.label(),
            package.header.encver_missing,
            package.image_count,
            package.files.len(),
            package.warnings
        );
        let top: Vec<&str> = package
            .root
            .children
            .iter()
            .take(10)
            .map(|child| child.name.as_str())
            .collect();
        println!("  top: {top:?}");

        let count = limit.map_or(images.len(), |limit| limit.min(images.len()));
        let mut canvases = 0_usize;
        let mut pixels = 0_usize;
        let mut nodes = 0_usize;
        for (image_name, image_ref) in images.iter().take(count) {
            let image = package
                .open_image_ref(image_name, image_ref)
                .unwrap_or_else(|err| panic!("{name}/{image_name}: {err}"));
            nodes += image.node_count();

            let mut stack: Vec<&WzNode> = vec![&image.root];
            while let Some(node) = stack.pop() {
                if let WzValue::Canvas(canvas) = &node.value {
                    let raw = image
                        .canvas_pixels(canvas)
                        .unwrap_or_else(|err| panic!("{name}/{image_name}/{}: {err}", node.name));
                    canvases += 1;
                    pixels += raw.len();
                }
                stack.extend(node.children.iter());
            }
        }
        println!(
            "  parsed {count}/{} images, nodes={nodes}, canvases={canvases}, pixels={pixels}B",
            images.len()
        );

        checked_sets += 1;
        total_images += count;
        total_nodes += nodes;
        total_canvases += canvases;
        total_pixels += pixels;
    }

    println!(
        "합계: sets={checked_sets} images={total_images} nodes={total_nodes} canvases={total_canvases} pixels={total_pixels}B, 미지원={}",
        unsupported_sets.len()
    );
    assert!(checked_sets > 0, "검증한 세트가 없다");
    assert!(total_images > 0, "이미지를 하나도 파싱하지 못했다");
    assert!(
        unsupported_sets.is_empty(),
        "지원 범위를 벗어난 세트가 있다: {unsupported_sets:?}"
    );
}

/// 세트 폴더의 `.wz` 파일을 **각각 따로** 열어 디렉터리 트리만 확인한다.
///
/// 분할 세트의 엔트리 파일은 `LastWzIndex`까지만 병합한다(원본 `LoadWzFolder`와 같다).
/// 그 뒤 번호의 조각까지 모두 이 프로파일로 읽히는지 보려면 조각을 직접 열어야 한다.
#[test]
fn real_split_parts_decode_directories() {
    let Some(root) = real_root() else {
        println!("WCR_REAL_WZ_DIR 없음 — 실제 WZ 검증을 건너뛴다");
        return;
    };

    let mut files = 0_usize;
    let mut images = 0_usize;
    let mut nodes = 0_usize;
    for name in set_names(&root) {
        let folder = root.join(&name);
        let mut paths: Vec<PathBuf> = std::fs::read_dir(&folder)
            .expect("read set folder")
            .filter_map(|entry| {
                let path = entry.ok()?.path();
                (path.extension()? == "wz").then_some(path)
            })
            .collect();
        paths.sort();

        for path in paths {
            let package = WzPackage::open_with(
                &path,
                LoadOptions {
                    use_base_wz: false,
                    auto_detect_ext_files: false,
                    use_split_wz: false,
                },
            )
            .unwrap_or_else(|err| panic!("{}: {err}", path.display()));
            let mut stack: Vec<&WzNode> = vec![&package.root];
            let mut node_count = 0_usize;
            while let Some(node) = stack.pop() {
                node_count += 1;
                stack.extend(node.children.iter());
            }
            println!(
                "{}/{}: v={:?} images={} nodes={}",
                name,
                path.file_name().unwrap_or_default().to_string_lossy(),
                package.header.wz_version,
                package.image_count,
                node_count
            );
            files += 1;
            images += package.image_count;
            nodes += node_count;
        }
    }

    println!("합계: files={files} images={images} nodes={nodes}");
    assert!(files > 0, "연 파일이 없다");
}
