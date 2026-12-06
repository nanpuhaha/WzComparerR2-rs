//! 실제 `Map/Back` 스파인 전체 판독 검증(로컬 전용).
//!
//! ```text
//! WCR_REAL_WZ_DIR=/workspace/wz-real cargo test -p wcr-app --test real_wz_spines -- --ignored --nocapture
//! ```
//!
//! `.skel`(4.1 바이너리)을 가진 노드를 모두 찾아 [`wcr_core::anim::spine::binary::read`]로 읽고,
//! 실패·남은 바이트(경고)가 하나라도 있으면 실패한다. 리뷰 수정 전에는 4.1 스트림이 어긋나
//! 일부 배경이 조용히 사라졌다 — 전체 자산에서 이 검사가 그 회귀를 잡는다.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::print_stdout
)]

use std::path::PathBuf;

use wcr_core::anim::spine::binary;
use wcr_wz::{FolderOptions, LoadOptions, WzImageRef, WzNode, WzPackage, WzValue};

fn real_root() -> Option<PathBuf> {
    let dir = std::env::var("WCR_REAL_WZ_DIR").ok()?;
    let path = PathBuf::from(dir);
    path.is_dir().then_some(path)
}

fn collect_images<'a>(node: &'a WzNode, out: &mut Vec<(String, &'a WzImageRef)>) {
    if let WzValue::Image(image) = &node.value {
        out.push((node.name.clone(), image));
    }
    for child in &node.children {
        collect_images(child, out);
    }
}

fn spine_nodes<'a>(node: &'a WzNode, out: &mut Vec<&'a WzNode>) {
    let has_spine = matches!(
        node.find("spine").map(|spine| &spine.value),
        Some(WzValue::String(_))
    );
    if has_spine {
        out.push(node);
    }
    for child in &node.children {
        spine_nodes(child, out);
    }
}

#[test]
#[ignore = "실데이터 필요(WCR_REAL_WZ_DIR)"]
fn every_real_spine_binary_reads_cleanly() {
    let Some(root) = real_root() else {
        return;
    };
    let dir = root.join("Map/Back");
    if !dir.is_dir() {
        return;
    }
    let package = WzPackage::open_folder(
        &dir,
        FolderOptions {
            base_siblings: false,
            load: LoadOptions {
                use_base_wz: true,
                auto_detect_ext_files: true,
                use_split_wz: true,
            },
        },
    )
    .expect("Map/Back 열기");
    let mut images = Vec::new();
    collect_images(&package.root, &mut images);
    let mut read = 0usize;
    let mut failed = Vec::new();
    let mut warned = Vec::new();
    let mut versions = std::collections::BTreeMap::new();
    for (image_name, image_ref) in &images {
        let image = package
            .open_image_ref(image_name, image_ref)
            .expect("이미지 열기");
        let mut nodes = Vec::new();
        spine_nodes(&image.root, &mut nodes);
        for node in nodes {
            let Some(WzValue::String(name)) = node.find("spine").map(|spine| &spine.value) else {
                continue;
            };
            let name = name.clone();
            let Some(WzValue::RawData(raw)) = node.find(&format!("{name}.skel")).map(|n| &n.value)
            else {
                continue;
            };
            let raw = *raw;
            let Ok(bytes) = image.raw_data_bytes(&raw) else {
                continue;
            };
            read += 1;
            match binary::read(&bytes) {
                Ok(data) => {
                    *versions.entry(data.version.clone()).or_insert(0) += 1;
                    if !data.warnings.is_empty() {
                        warned.push(format!("{image_name}/{name}: {:?}", data.warnings));
                    }
                }
                Err(error) => failed.push(format!("{image_name}/{name}: {error}")),
            }
        }
    }
    println!("spines read={read} versions={versions:?}");
    println!("warned={warned:?}");
    println!("failed={failed:?}");
    assert!(read > 0, "스파인을 하나도 읽지 못했다");
    assert!(failed.is_empty(), "판독 실패: {failed:?}");
    assert!(warned.is_empty(), "스트림 경고: {warned:?}");
}
