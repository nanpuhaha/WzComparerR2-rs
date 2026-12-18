//! 골든 기준선: 합성 PKG1 픽스처와 기대 트리 덤프.
//!
//! `golden/wz/`에는 저작권 있는 게임 자산 대신 **합성 바이너리**만 둔다.
//! `WCR_UPDATE_GOLDEN=1 cargo test -p wcr-wz regenerate_golden`으로 다시 만든 뒤
//! `cargo xtask verify-golden --update`로 체크섬을 기록한다.

use std::path::{Path, PathBuf};

use crate::container::{LoadOptions, WzPackage};
use crate::crypto::KeyKind;
use crate::fixture::{Spec, build_pkg1, build_pkg2_kmst1208, dump_package};
use crate::fixture_tex::{fnv1a64, sample_canvases};
use crate::node::{WzNode, WzValue};
use crate::texture::TextureFormat;
use crate::texture::decode::decode_canvas_page;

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

fn sample_spec() -> Vec<Spec<'static>> {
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

fn base_spec() -> Vec<Spec<'static>> {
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

fn ext_spec() -> Vec<Spec<'static>> {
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
            use_split_wz: true,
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

    // WZ-05: 합성 `.img`(태그·값 종류 전체)와 기대 덤프.
    let img_dir = golden_dir().join("..").join("img");
    std::fs::create_dir_all(&img_dir).expect("img golden dir");
    std::fs::write(img_dir.join("synthetic.bin"), build_img_fixture()).expect("write img");
    std::fs::write(img_dir.join("synthetic.tree.txt"), dump_img_fixture()).expect("write img dump");

    // WZ-07: 합성 캔버스(포맷 12종·scale·다중 페이지) 디코드 리포트.
    let texture_dir = golden_dir().join("..").join("texture");
    std::fs::create_dir_all(&texture_dir).expect("texture golden dir");
    std::fs::write(
        texture_dir.join("decoded_report.txt"),
        dump_texture_report(),
    )
    .expect("write texture report");

    // WZ-04: 합성 PKG2 KMST1208(단일 파일·분할 세트).
    let pkg2 = build_pkg2_kmst1208(PKG2_HASH1, &pkg2_spec());
    std::fs::write(dir.join("pkg2_kmst1208_synthetic.bin"), &pkg2).expect("write pkg2");
    std::fs::write(dir.join("pkg2_kmst1208_synthetic.tree.txt"), dump_pkg2())
        .expect("write pkg2 dump");

    let entry = build_pkg2_kmst1208(PKG2_HASH1, &[]);
    let part = build_pkg2_kmst1208(PKG2_PART_HASH1, &pkg2_part_spec());
    std::fs::write(dir.join("pkg2_split_entry.bin"), &entry).expect("write entry");
    std::fs::write(dir.join("pkg2_split_part.bin"), &part).expect("write part");
    std::fs::write(dir.join("pkg2_split_merged.tree.txt"), dump_pkg2_split())
        .expect("write split dump");

    // WZ-10: 합성 MS v1/v2 컨테이너와 덤프.
    let ms_dir = golden_dir().join("..").join("ms");
    std::fs::create_dir_all(&ms_dir).expect("ms golden dir");
    for (version, name) in [
        (crate::ms::MsVersion::V1, "v1_synthetic"),
        (crate::ms::MsVersion::V2, "v2_synthetic"),
    ] {
        let bytes = ms_fixture(version);
        std::fs::write(ms_dir.join(format!("{name}.bin")), &bytes).expect("write ms");
        let file = crate::ms::MsFile::from_bytes("Mob_00000.ms", bytes).expect("합성 MS 열기");
        std::fs::write(ms_dir.join(format!("{name}.tree.txt")), dump_ms(&file))
            .expect("write ms dump");
    }

    // WZ-06: 텍스트 V1/V2 덤프.
    std::fs::write(
        img_dir.join("text_v1.tree.txt"),
        dump_text_fixture("TextV1.img", TEXT_V1.as_bytes()),
    )
    .expect("write text v1");
    std::fs::write(
        img_dir.join("text_v2.tree.txt"),
        dump_text_fixture("TextV2.img", TEXT_V2.as_bytes()),
    )
    .expect("write text v2");

    // WZ-08: 사운드 추출 리포트.
    let sound_dir = golden_dir().join("..").join("sound");
    std::fs::create_dir_all(&sound_dir).expect("sound golden dir");
    std::fs::write(sound_dir.join("extracted_report.txt"), dump_sound_report())
        .expect("write sound report");

    // WZ-09: MCV 헤더·프레임 표 리포트.
    let video_dir = golden_dir().join("..").join("video");
    std::fs::create_dir_all(&video_dir).expect("video golden dir");
    std::fs::write(video_dir.join("mcv_header_report.txt"), dump_video_report())
        .expect("write video report");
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
            use_split_wz: true,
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

// ---------------------------------------------------------------------------
// WZ-04: 합성 PKG2 KMST1208 골든
// ---------------------------------------------------------------------------

/// 합성 헤더의 `hash1`(고정값이어야 바이트가 결정적이다).
const PKG2_HASH1: u64 = 0x0123_4567_89AB_CDEF;
/// 분할 세트 조각 파일의 `hash1`(파일마다 다를 수 있다).
const PKG2_PART_HASH1: u64 = 0x0FED_CBA9_8765_4321;

fn pkg2_spec() -> Vec<Spec<'static>> {
    vec![
        Spec::Dir {
            name: "Map",
            children: vec![
                Spec::Image {
                    name: "Mob.img",
                    utf16_name: true,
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
                        name_by_offset: false,
                        payload: &[0xEF; 24],
                    }],
                },
            ],
        },
        Spec::Image {
            name: "Etc.img",
            utf16_name: true,
            name_by_offset: false,
            payload: &[0x11; 8],
        },
        Spec::Dir {
            name: "Empty",
            children: Vec::new(),
        },
    ]
}

fn pkg2_part_spec() -> Vec<Spec<'static>> {
    vec![
        Spec::Image {
            name: "A.img",
            utf16_name: true,
            name_by_offset: false,
            payload: &[0x01; 12],
        },
        Spec::Image {
            name: "B.img",
            utf16_name: true,
            name_by_offset: false,
            payload: &[0x02; 20],
        },
    ]
}

fn dump_pkg2() -> String {
    let bytes = build_pkg2_kmst1208(PKG2_HASH1, &pkg2_spec());
    let (dir, package) = open_as(&bytes, "Map.wz", "pkg2", LoadOptions::default());
    let dump = dump_package(&package);
    std::fs::remove_dir_all(dir).ok();
    dump
}

fn dump_pkg2_split() -> String {
    let entry = build_pkg2_kmst1208(PKG2_HASH1, &[]);
    let part = build_pkg2_kmst1208(PKG2_PART_HASH1, &pkg2_part_spec());
    let dir = temp_workdir("pkg2-split");
    std::fs::write(dir.join("String.wz"), entry).expect("entry");
    std::fs::write(dir.join("String_000.wz"), part).expect("part");
    std::fs::write(dir.join("String.ini"), "LastWzIndex|0\r\n").expect("ini");

    let package = WzPackage::open_with(
        &dir.join("String.wz"),
        LoadOptions {
            use_base_wz: false,
            auto_detect_ext_files: true,
            use_split_wz: true,
        },
    )
    .expect("open split");
    let dump = dump_package(&package);
    std::fs::remove_dir_all(dir).ok();
    dump
}

#[test]
fn golden_pkg2_kmst1208_tree_matches() {
    let dir = golden_dir();
    let bytes =
        std::fs::read(dir.join("pkg2_kmst1208_synthetic.bin")).expect("골든 PKG2 픽스처가 없다");
    let expected = std::fs::read_to_string(dir.join("pkg2_kmst1208_synthetic.tree.txt"))
        .expect("골든 PKG2 덤프가 없다");

    let (work, package) = open_as(&bytes, "Map.wz", "golden-pkg2", LoadOptions::default());
    assert_eq!(package.header.wz_version, Some(1208));
    assert_eq!(package.image_count, 4);
    assert_eq!(dump_package(&package), expected);

    std::fs::remove_dir_all(work).ok();
}

#[test]
fn golden_pkg2_split_merge_matches() {
    let dir = golden_dir();
    let entry = std::fs::read(dir.join("pkg2_split_entry.bin")).expect("골든 엔트리");
    let part = std::fs::read(dir.join("pkg2_split_part.bin")).expect("골든 조각");
    let expected =
        std::fs::read_to_string(dir.join("pkg2_split_merged.tree.txt")).expect("골든 병합 덤프");

    let work = temp_workdir("golden-pkg2-split");
    std::fs::write(work.join("String.wz"), entry).expect("entry");
    std::fs::write(work.join("String_000.wz"), part).expect("part");
    std::fs::write(work.join("String.ini"), "LastWzIndex|0\r\n").expect("ini");
    let package = WzPackage::open_with(
        &work.join("String.wz"),
        LoadOptions {
            use_base_wz: false,
            auto_detect_ext_files: true,
            use_split_wz: true,
        },
    )
    .expect("open split");

    assert_eq!(package.image_count, 2);
    assert_eq!(package.files.len(), 2);
    assert_eq!(dump_package(&package), expected);

    std::fs::remove_dir_all(work).ok();
}

// ---------------------------------------------------------------------------
// WZ-05: 합성 `.img` 골든
// ---------------------------------------------------------------------------

/// WZ-05 골든 픽스처를 만든다(모든 태그·값 종류를 한 번씩 지나간다).
fn build_img_fixture() -> Vec<u8> {
    use crate::fixture_img::{ImgBuilder, ImgValue};

    let pixels: Vec<u8> = (0..4 * 4 * 4).map(|index| (index * 7) as u8).collect();
    let samples: Vec<u8> = (0..64).map(|index| (255 - index) as u8).collect();
    let raw = b"raw-bytes";

    let mut builder = ImgBuilder::new(KeyKind::Kms);
    builder.property(&[
        ("int", ImgValue::Int(-1234)),
        ("short", ImgValue::Short(-9)),
        ("bool", ImgValue::Bool(true)),
        ("float", ImgValue::Float(0.5)),
        ("double", ImgValue::Double(2.5)),
        ("string", ImgValue::String("테스트 문자열")),
        ("uint", ImgValue::UInt(3_000_000_000)),
        ("long", ImgValue::Long(9_000_000_000)),
        ("null", ImgValue::Null),
        ("origin", ImgValue::Vector(10, -20)),
        ("area", ImgValue::Convex(vec![(0, 0), (8, 0), (0, 8)])),
        (
            "icon",
            ImgValue::Canvas {
                width: 4,
                height: 4,
                format: 2,
                scale: 0,
                pages: 0,
                pixels: &pixels,
            },
        ),
        (
            "sfx",
            ImgValue::Sound {
                duration_ms: 500,
                samples: &samples,
            },
        ),
        ("blob", ImgValue::RawData(raw)),
        ("link", ImgValue::Uol("../origin")),
        (
            "info",
            ImgValue::Object(vec![
                ("z", ImgValue::Int(1)),
                ("name", ImgValue::String("info")),
            ]),
        ),
    ]);
    builder.finish()
}

fn dump_img_fixture() -> String {
    let bytes = build_img_fixture();
    let image = crate::image::WzImage::parse(
        "Synthetic.img",
        0,
        Some(crate::image::checksum_of(&bytes)),
        bytes,
        KeyKind::Kms,
    )
    .expect("합성 img 파싱");
    crate::fixture::dump_image(&image)
}

#[test]
fn golden_img_fixture_matches() {
    let dir = golden_dir().join("..").join("img");
    let bytes = std::fs::read(dir.join("synthetic.bin")).expect("골든 img 픽스처가 없다");
    let expected =
        std::fs::read_to_string(dir.join("synthetic.tree.txt")).expect("골든 img 덤프가 없다");

    let image = crate::image::WzImage::parse(
        "Synthetic.img",
        0,
        Some(crate::image::checksum_of(&bytes)),
        bytes,
        KeyKind::Kms,
    )
    .expect("골든 img 파싱");

    assert_eq!(crate::fixture::dump_image(&image), expected);
}

// ---------------------------------------------------------------------------
// WZ-07: 합성 캔버스 디코드 골든
// ---------------------------------------------------------------------------

/// 합성 캔버스들을 디코드한 결정적 리포트(치수·FNV-1a64·첫/끝 픽셀).
fn dump_texture_report() -> String {
    let mut out = String::new();
    for sample in sample_canvases() {
        let format = TextureFormat::from_code(sample.canvas.format)
            .map_or_else(|| "unknown".to_owned(), |format| format!("{format:?}"));
        out.push_str(&format!(
            "= {} format={}({}) canvas={}x{} scale={} pages={} raw={}B\n",
            sample.name,
            sample.canvas.format,
            format,
            sample.canvas.width,
            sample.canvas.height,
            sample.canvas.actual_scale(),
            sample.canvas.actual_pages(),
            sample.raw.len()
        ));
        let pages = usize::try_from(sample.canvas.actual_pages()).unwrap_or(1);
        for page in 0..pages {
            match decode_canvas_page(&sample.raw, &sample.canvas, page) {
                Ok(decoded) => {
                    let first = decoded.pixel(0, 0).unwrap_or([0; 4]);
                    let last = decoded
                        .pixel(
                            decoded.width.saturating_sub(1),
                            decoded.height.saturating_sub(1),
                        )
                        .unwrap_or([0; 4]);
                    out.push_str(&format!(
                        "  page {page}: {}x{} rgba8={}B fnv={:016x} first={first:?} last={last:?}\n",
                        decoded.width,
                        decoded.height,
                        decoded.rgba8.len(),
                        fnv1a64(&decoded.rgba8)
                    ));
                }
                Err(err) => out.push_str(&format!("  page {page}: ERROR {err}\n")),
            }
        }
    }
    out
}

#[test]
fn golden_texture_decode_report_matches() {
    let dir = golden_dir().join("..").join("texture");
    let expected =
        std::fs::read_to_string(dir.join("decoded_report.txt")).expect("골든 텍스처 리포트가 없다");
    let actual = dump_texture_report();
    assert!(!actual.contains("ERROR"), "디코드 오류:\n{actual}");
    assert_eq!(actual, expected);

    // 포맷 12종이 모두 리포트에 있어야 한다(픽스처 표류 방지).
    for name in [
        "argb4444",
        "argb8888",
        "argb1555",
        "rgb565",
        "rgb565_scale16",
        "dxt1",
        "dxt3",
        "dxt5",
        "bc7_modes",
        "rgba1010102",
        "r16",
        "a8",
        "rgba32float",
        "argb1555_pages2",
    ] {
        assert!(actual.contains(&format!("= {name} ")), "{name} 누락");
    }
}

// ---------------------------------------------------------------------------
// WZ-10: 합성 `.ms` 컨테이너(v1 Snow2 · v2 ChaCha20) 골든
// ---------------------------------------------------------------------------

/// MS 안에 넣을 이미지 두 개(속성·캔버스·UOL·소리를 한 번씩 지난다).
fn ms_entries() -> Vec<crate::fixture_ms::MsFixtureEntry> {
    use crate::fixture_img::{ImgBuilder, ImgValue};
    use crate::fixture_ms::MsFixtureEntry;

    let pixels: Vec<u8> = (0..4 * 4 * 4).map(|index| (index * 5) as u8).collect();
    let samples: Vec<u8> = (0..32).map(|index| (200 - index) as u8).collect();

    let mut first = ImgBuilder::new(KeyKind::Bms);
    first.property(&[
        ("id", ImgValue::Int(1_000_000)),
        ("name", ImgValue::String("합성 몹")),
        ("origin", ImgValue::Vector(3, -4)),
        (
            "icon",
            ImgValue::Canvas {
                width: 4,
                height: 4,
                format: 2,
                scale: 0,
                pages: 0,
                pixels: &pixels,
            },
        ),
        (
            "sfx",
            ImgValue::Sound {
                duration_ms: 250,
                samples: &samples,
            },
        ),
        ("link", ImgValue::Uol("../0000001.img/id")),
    ]);

    let mut second = ImgBuilder::new(KeyKind::Bms);
    second.property(&[
        ("id", ImgValue::Int(1_000_001)),
        ("level", ImgValue::Short(7)),
    ]);

    vec![
        MsFixtureEntry {
            name: "Mob/0000000.img",
            payload: first.finish(),
        },
        MsFixtureEntry {
            name: "Mob/0000001.img",
            payload: second.finish(),
        },
    ]
}

/// MS 컨테이너 하나를 결정적인 텍스트로 덤프한다(이미지 내부 노드·캔버스 수 포함).
fn dump_ms(file: &crate::ms::MsFile) -> String {
    let mut out = format!(
        "MS {} version={} file_version={} salt={:?} entries={} data_start={:#x}\n",
        file.file_name,
        file.header.version.label(),
        file.header.file_version,
        file.header.key_salt,
        file.entries.len(),
        file.header.data_start
    );
    for (index, entry) in file.entries.iter().enumerate() {
        let check = if entry.calculated_checksum == entry.checksum {
            "ok"
        } else {
            "mismatch"
        };
        out.push_str(&format!(
            "  {index}: {} size={} aligned={} checksum={check} start={:#x}\n",
            entry.name, entry.size, entry.size_aligned, entry.start_pos
        ));
        match file.open_image_entry(index) {
            Ok(image) => {
                let mut canvases = 0_usize;
                let mut sounds = 0_usize;
                let mut uols = 0_usize;
                let mut stack: Vec<&WzNode> = vec![&image.root];
                while let Some(node) = stack.pop() {
                    match &node.value {
                        WzValue::Canvas(_) => canvases += 1,
                        WzValue::Sound(_) => sounds += 1,
                        WzValue::Uol(_) => uols += 1,
                        _ => {}
                    }
                    stack.extend(node.children.iter());
                }
                out.push_str(&format!(
                    "    image={} nodes={} canvases={canvases} sounds={sounds} uols={uols}\n",
                    image.name,
                    image.node_count()
                ));
            }
            Err(err) => out.push_str(&format!("    image=ERROR {err}\n")),
        }
    }
    out
}

fn ms_fixture(version: crate::ms::MsVersion) -> Vec<u8> {
    crate::fixture_ms::build_ms("Mob_00000.ms", version, &ms_entries())
}

fn golden_ms_dir() -> PathBuf {
    golden_dir().join("..").join("ms")
}

#[test]
fn golden_ms_v1_container_matches() {
    let dir = golden_ms_dir();
    let bytes = std::fs::read(dir.join("v1_synthetic.bin")).expect("골든 MS v1 픽스처가 없다");
    let expected =
        std::fs::read_to_string(dir.join("v1_synthetic.tree.txt")).expect("골든 MS 덤프가 없다");
    let file = crate::ms::MsFile::from_bytes("Mob_00000.ms", bytes).expect("합성 MS v1 열기");
    assert_eq!(file.header.version, crate::ms::MsVersion::V1);
    assert_eq!(dump_ms(&file), expected);
}

#[test]
fn golden_ms_v2_container_matches() {
    let dir = golden_ms_dir();
    let bytes = std::fs::read(dir.join("v2_synthetic.bin")).expect("골든 MS v2 픽스처가 없다");
    let expected =
        std::fs::read_to_string(dir.join("v2_synthetic.tree.txt")).expect("골든 MS 덤프가 없다");
    let file = crate::ms::MsFile::from_bytes("Mob_00000.ms", bytes).expect("합성 MS v2 열기");
    assert_eq!(file.header.version, crate::ms::MsVersion::V2);
    assert_eq!(dump_ms(&file), expected);
}

// ---------------------------------------------------------------------------
// WZ-06: 텍스트 `.img`(V1 `#Property` / V2 `Root`) 골든
// ---------------------------------------------------------------------------

/// V1 텍스트 이미지 원본(주석·이스케이프·블록·UOL·`!l`/`!s` 표시).
const TEXT_V1: &str = concat!(
    "#Property\r\n",
    "# 합성 픽스처\r\n",
    "intVal = 1234\r\n",
    "longVal = !l9000000000\r\n",
    "stringVal = !s합성 문자열\r\n",
    "escaped = a\\=b\\{c\r\n",
    "floatVal = -2.5\r\n",
    "vectorLike = 3,4\r\n",
    "link = [UOL]../intVal\r\n",
    "block = {\r\n",
    "\tinner = -7\r\n",
    "\t// 주석은 건너뛴다\r\n",
    "}\r\n",
    "emptyNode =\r\n",
    "folder = {\r\n",
    "\tdeep = {\r\n",
    "\t\tflag = !l1\r\n",
    "\t}\r\n",
    "}\r\n",
);

/// V2 텍스트 이미지 원본(탭 들여쓰기·`<Multi-Line/>`·`[no_binary]`).
const TEXT_V2: &str = concat!(
    "Root <Property>\r\n",
    "\tintVal <I4>\t42\r\n",
    "\tshortVal <I2>\t-9\r\n",
    "\tlongVal <I8>\t9000000000\r\n",
    "\tuintVal <UI4>\t4000000000\r\n",
    "\tfloatVal <R4>\t1.5\r\n",
    "\tdoubleVal <R8>\t2.25\r\n",
    "\tflag <BOOL>\t0\r\n",
    "\tvector <Vector>\t10,-20\r\n",
    "\tname <String>\t합성\r\n",
    "\tmulti <String>\t<Multi-Line/>\r\n",
    "\t\t첫 줄\r\n",
    "\t\t둘째 줄</Multi-Line>\r\n",
    "\tempty <Empty>\t\r\n",
    "\tgroup <Property>\t[no_binary]\r\n",
    "\t\tinner <I4>\t7\r\n",
);

fn dump_text_fixture(name: &str, data: &[u8]) -> String {
    let image = crate::image::WzImage::parse(
        name,
        0,
        Some(crate::image::checksum_of(data)),
        data.to_vec(),
        KeyKind::Bms,
    )
    .expect("텍스트 img 파싱");
    crate::fixture::dump_image(&image)
}

#[test]
fn golden_text_v1_matches() {
    let dir = golden_dir().join("..").join("img");
    let expected =
        std::fs::read_to_string(dir.join("text_v1.tree.txt")).expect("골든 텍스트 V1 덤프가 없다");
    assert_eq!(
        dump_text_fixture("TextV1.img", TEXT_V1.as_bytes()),
        expected
    );
}

#[test]
fn golden_text_v2_matches() {
    let dir = golden_dir().join("..").join("img");
    let expected =
        std::fs::read_to_string(dir.join("text_v2.tree.txt")).expect("골든 텍스트 V2 덤프가 없다");
    assert_eq!(
        dump_text_fixture("TextV2.img", TEXT_V2.as_bytes()),
        expected
    );
}

// ---------------------------------------------------------------------------
// WZ-08: 사운드 추출(MP3/PCM/Binary) 골든
// ---------------------------------------------------------------------------

/// 사운드 세 종류를 담은 합성 `.img`와 그 추출 리포트.
fn dump_sound_report() -> String {
    use crate::fixture_img::{ImgBuilder, ImgValue};

    let pcm: Vec<u8> = (0..48).map(|index| (index * 3) as u8).collect();
    let mp3: Vec<u8> = (0..64).map(|index| (255 - index * 2) as u8).collect();
    let binary: Vec<u8> = (0..16).map(|index| index as u8).collect();

    let mut builder = ImgBuilder::new(KeyKind::Kms);
    builder.property(&[
        (
            "pcm",
            ImgValue::Sound {
                duration_ms: 100,
                samples: &pcm,
            },
        ),
        (
            "mp3",
            ImgValue::SoundMp3Stream {
                duration_ms: 100,
                data: &mp3,
            },
        ),
        ("binary", ImgValue::SoundBinary(&binary)),
    ]);
    let bytes = builder.finish();
    let image = crate::image::WzImage::parse(
        "Sound.img",
        0,
        Some(crate::image::checksum_of(&bytes)),
        bytes,
        KeyKind::Kms,
    )
    .expect("합성 사운드 img");

    let mut out = String::new();
    let mut stack: Vec<&WzNode> = vec![&image.root];
    let mut nodes = Vec::new();
    while let Some(node) = stack.pop() {
        if let WzValue::Sound(sound) = &node.value {
            nodes.push((node.name.clone(), sound.clone()));
        }
        stack.extend(node.children.iter());
    }
    nodes.sort_by(|a, b| a.0.cmp(&b.0));
    for (name, sound) in nodes {
        let extracted = image.extract_sound(&sound).expect("사운드 추출");
        out.push_str(&format!(
            "= {name} type={:?} ext={} len={} fnv={:016x}\n",
            extracted.kind,
            extracted.extension(),
            extracted.bytes.len(),
            fnv1a64(&extracted.bytes)
        ));
        if extracted.kind == crate::node::WzSoundType::Pcm {
            out.push_str(&format!(
                "  header={:02x?}\n",
                &extracted.bytes[..crate::sound::WAV_HEADER_LEN]
            ));
        }
    }
    out
}

#[test]
fn golden_sound_report_matches() {
    let dir = golden_dir().join("..").join("sound");
    let expected = std::fs::read_to_string(dir.join("extracted_report.txt"))
        .expect("골든 사운드 리포트가 없다");
    let actual = dump_sound_report();
    assert!(!actual.contains("ERROR"), "{actual}");
    assert_eq!(actual, expected);
    for kind in ["Mp3", "Pcm", "Binary"] {
        assert!(actual.contains(&format!("type={kind}")), "{kind} 누락");
    }
}

/// MCV 표본 네 벌(플래그 조합별)의 헤더·프레임 표를 결정적으로 적는다(WZ-09).
fn dump_video_report() -> String {
    use crate::fixture_video::{McvFrameSpec, McvSpec, build_mcv, sample_mcv_bytes};
    use crate::video::McvHeader;

    let frames = vec![
        McvFrameSpec::new(b"frame-0", Some(b"a0"), 40, 0),
        McvFrameSpec::new(b"frame-1!", None, 50, 100),
        McvFrameSpec::new(b"f2", Some(b"alpha-2"), 60, 250),
    ];
    let spec = |flags: u8, header_length: u16, four_cc: &'static [u8; 4]| McvSpec {
        header_length,
        four_cc,
        width: 320,
        height: 240,
        flags,
        delay_unit: 1_000_000,
        default_delay: 33,
        frames: frames.clone(),
        extra_table_8: vec![5, 6],
    };
    let samples = [
        ("default", build_mcv(&spec(0, 36, b"VP80"))),
        ("alpha", build_mcv(&spec(1, 36, b"VP80"))),
        (
            "alpha+delay+timeline",
            build_mcv(&spec(1 | 2 | 4, 48, b"VP90")),
        ),
        ("delay+flag8", build_mcv(&spec(2 | 8, 36, b"VP90"))),
        ("sample_mcv_bytes", sample_mcv_bytes()),
    ];

    let mut out = String::new();
    for (name, bytes) in &samples {
        out.push_str(&format!("[{name}] {} bytes\n", bytes.len()));
        match McvHeader::parse(bytes) {
            Err(error) => out.push_str(&format!("  ERROR {error}\n")),
            Ok(header) => {
                out.push_str(&format!(
                    "  fourcc={} size={}x{} frames={} flags={} header_len={} data_start={} unit={}ns default_delay={} duration={}ns\n",
                    header.four_cc_text(),
                    header.width,
                    header.height,
                    header.frame_count(),
                    header.data_flag.describe(),
                    header.header_length,
                    header.data_start,
                    header.frame_delay_unit,
                    header.default_delay,
                    header.duration_ns(),
                ));
                for (index, frame) in header.frames.iter().enumerate() {
                    let data = header
                        .frame_data(bytes, index)
                        .map(|data| String::from_utf8_lossy(data).into_owned())
                        .unwrap_or_else(|error| format!("ERROR {error}"));
                    let alpha = match header.alpha_data(bytes, index) {
                        Ok(Some(alpha)) => String::from_utf8_lossy(alpha).into_owned(),
                        Ok(None) => "-".to_owned(),
                        Err(error) => format!("ERROR {error}"),
                    };
                    out.push_str(&format!(
                        "  #{index} data={}+{} alpha={}+{} delay={}ns start={}ns data={data:?} alpha={alpha:?}\n",
                        frame.data_offset,
                        frame.data_count,
                        frame.alpha_data_offset,
                        frame.alpha_data_count,
                        frame.delay_ns,
                        frame.start_time_ns,
                    ));
                }
            }
        }
    }
    out
}

#[test]
fn golden_video_report_matches() {
    let dir = golden_dir().join("..").join("video");
    let expected =
        std::fs::read_to_string(dir.join("mcv_header_report.txt")).expect("골든 MCV 리포트가 없다");
    let actual = dump_video_report();
    assert!(!actual.contains("ERROR"), "{actual}");
    assert_eq!(actual, expected);
}
