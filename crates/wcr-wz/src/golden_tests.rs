//! 골든 기준선: 합성 PKG1 픽스처와 기대 트리 덤프.
//!
//! `golden/wz/`에는 저작권 있는 게임 자산 대신 **합성 바이너리**만 둔다.
//! `WCR_UPDATE_GOLDEN=1 cargo test -p wcr-wz regenerate_golden`으로 다시 만든 뒤
//! `cargo xtask verify-golden --update`로 체크섬을 기록한다.

use std::path::{Path, PathBuf};

use crate::container::{LoadOptions, WzPackage};
use crate::crypto::KeyKind;
use crate::fixture::{Spec, build_pkg1, dump_package};

/// 골든 픽스처를 만드는 데 쓰는 저작권 문구(합성임을 명시한다).
const COPYRIGHT: &str = "WzComparerR2-rs synthetic PKG1 fixture (no game assets)";

fn golden_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../golden/wz")
}

/// 이름이 고정된 임시 작업 폴더를 만든다(루트 노드 이름이 파일명이므로 고정해야 한다).
fn temp_workdir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("wcr-wz-golden-{}-{tag}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("workdir");
    dir
}

fn sample_spec() -> Vec<Spec> {
    vec![
        Spec::Dir {
            name: "Map",
            children: vec![
                Spec::Image {
                    name: "Mob.img",
                    utf16_name: false,
                    name_by_offset: false,
                    payload: &[0xAB; 32],
                },
                Spec::Image {
                    name: "Npc.img",
                    utf16_name: true,
                    name_by_offset: false,
                    payload: &[0xCD; 17],
                },
                Spec::Dir {
                    name: "Obj",
                    children: vec![Spec::Image {
                        name: "Obj.img",
                        utf16_name: true,
                        name_by_offset: true,
                        payload: &[0xEF; 24],
                    }],
                },
            ],
        },
        Spec::Image {
            name: "Etc.img",
            utf16_name: false,
            name_by_offset: false,
            payload: &[0x11; 8],
        },
        Spec::Dir {
            name: "Empty",
            children: Vec::new(),
        },
    ]
}

fn base_spec() -> Vec<Spec> {
    vec![Spec::Dir {
        name: "Map",
        children: vec![Spec::Image {
            name: "Base.img",
            utf16_name: false,
            name_by_offset: false,
            payload: &[0x0A; 16],
        }],
    }]
}

fn ext_spec() -> Vec<Spec> {
    vec![
        Spec::Image {
            name: "MapHelper.img",
            utf16_name: true,
            name_by_offset: false,
            payload: &[0x0B; 20],
        },
        Spec::Dir {
            name: "Sub",
            children: vec![Spec::Image {
                name: "Sub.img",
                utf16_name: false,
                name_by_offset: true,
                payload: &[0x0C; 12],
            }],
        },
    ]
}

fn open_as(bytes: &[u8], file_name: &str, tag: &str, options: LoadOptions) -> (PathBuf, WzPackage) {
    let dir = temp_workdir(tag);
    let path = dir.join(file_name);
    std::fs::write(&path, bytes).expect("fixture write");
    let package = WzPackage::open_with(&path, options).expect("open fixture");
    (dir, package)
}

fn dump_pkg1() -> String {
    let bytes = build_pkg1(Some(95), KeyKind::Kms, &sample_spec(), COPYRIGHT);
    let (dir, package) = open_as(&bytes, "Map.wz", "pkg1", LoadOptions::default());
    let dump = dump_package(&package);
    std::fs::remove_dir_all(dir).ok();
    dump
}

fn dump_base_merged() -> String {
    let base = build_pkg1(Some(95), KeyKind::Kms, &base_spec(), COPYRIGHT);
    let ext = build_pkg1(Some(95), KeyKind::Kms, &ext_spec(), COPYRIGHT);
    let dir = temp_workdir("base");
    std::fs::write(dir.join("base.wz"), base).expect("base");
    std::fs::write(dir.join("Map2.wz"), ext).expect("map2");

    let package = WzPackage::open_with(
        &dir.join("base.wz"),
        LoadOptions {
            use_base_wz: true,
            auto_detect_ext_files: true,
        },
    )
    .expect("open base");
    let dump = dump_package(&package);
    std::fs::remove_dir_all(dir).ok();
    dump
}

/// 골든 파일을 다시 만든다(환경 변수가 없으면 아무 것도 하지 않는다).
#[test]
fn regenerate_golden() {
    if std::env::var("WCR_UPDATE_GOLDEN").ok().as_deref() != Some("1") {
        return;
    }

    let dir = golden_dir();
    std::fs::create_dir_all(&dir).expect("golden dir");

    let pkg1 = build_pkg1(Some(95), KeyKind::Kms, &sample_spec(), COPYRIGHT);
    std::fs::write(dir.join("pkg1_synthetic.bin"), &pkg1).expect("write pkg1");
    std::fs::write(dir.join("pkg1_synthetic.tree.txt"), dump_pkg1()).expect("write dump");

    let base = build_pkg1(Some(95), KeyKind::Kms, &base_spec(), COPYRIGHT);
    let ext = build_pkg1(Some(95), KeyKind::Kms, &ext_spec(), COPYRIGHT);
    std::fs::write(dir.join("base_synthetic.bin"), &base).expect("write base");
    std::fs::write(dir.join("map2_synthetic.bin"), &ext).expect("write map2");
    std::fs::write(dir.join("base_merged.tree.txt"), dump_base_merged()).expect("write merged");
}

#[test]
fn golden_pkg1_tree_matches() {
    let dir = golden_dir();
    let bytes = std::fs::read(dir.join("pkg1_synthetic.bin")).expect("골든 픽스처가 없다");
    let expected =
        std::fs::read_to_string(dir.join("pkg1_synthetic.tree.txt")).expect("골든 덤프가 없다");

    let (work, package) = open_as(&bytes, "Map.wz", "golden-pkg1", LoadOptions::default());
    assert_eq!(package.header.wz_version, Some(95));
    assert_eq!(package.key_kind, KeyKind::Kms);
    assert_eq!(package.image_count, 4);
    assert_eq!(dump_package(&package), expected);

    std::fs::remove_dir_all(work).ok();
}

#[test]
fn golden_base_merge_matches() {
    let dir = golden_dir();
    let base = std::fs::read(dir.join("base_synthetic.bin")).expect("골든 base");
    let ext = std::fs::read(dir.join("map2_synthetic.bin")).expect("골든 map2");
    let expected =
        std::fs::read_to_string(dir.join("base_merged.tree.txt")).expect("골든 병합 덤프");

    let work = temp_workdir("golden-base");
    std::fs::write(work.join("base.wz"), base).expect("base");
    std::fs::write(work.join("Map2.wz"), ext).expect("map2");
    let package = WzPackage::open_with(
        &work.join("base.wz"),
        LoadOptions {
            use_base_wz: true,
            auto_detect_ext_files: true,
        },
    )
    .expect("open base");

    assert_eq!(package.image_count, 3);
    assert_eq!(dump_package(&package), expected);

    std::fs::remove_dir_all(work).ok();
}

/// 골든 파일은 저장소 안에 있어야 한다(경로 회귀 방지).
#[test]
fn golden_files_live_in_repo() {
    assert!(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../golden/wz")
            .is_dir()
    );
}
