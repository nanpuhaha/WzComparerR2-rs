//! 합성 PKG1 픽스처 생성기(테스트 전용).
//!
//! 저작권이 있는 실제 게임 `.wz` 대신, **테스트용 합성 바이너리**로 골든 기준선을 만든다.
//! 구조는 원본과 같다: 머리말(PKG1/encver) → 디렉터리 트리(암호화된 이름) → 문자열 풀
//! → 이미지 페이로드. 이미지 페이로드는 해시 오프셋 계산을 검증하기 위한 더미 바이트다.
//!
//! 이 모듈은 `cfg(test)`에서만 컴파일된다(공개 API가 아니다).

use std::fs::File;
use std::io::Write;

use crate::container::{WzPackage, compute_pkg1_hash_version, encrypted_version_byte};
use crate::crypto::{DirCipher, KeyKind};
use crate::node::{WzNode, WzValue};

/// 픽스처 엔트리.
pub(crate) enum Spec {
    /// 디렉터리(자식 엔트리).
    Dir {
        /// 노드 이름.
        name: &'static str,
        /// 자식.
        children: Vec<Spec>,
    },
    /// 이미지(더미 페이로드).
    Image {
        /// 노드 이름.
        name: &'static str,
        /// 이름을 UTF-16으로 저장할지(아니면 ASCII).
        utf16_name: bool,
        /// 이름을 문자열 풀 오프셋(0x02 노드)으로 저장할지.
        name_by_offset: bool,
        /// 페이로드 바이트.
        payload: &'static [u8],
    },
}

/// 픽스처 파일을 만든다.
///
/// `version = None`이면 encver 2바이트가 없는 파일(EncverMissing, wz 777)을 만든다.
pub(crate) fn build_pkg1(
    version: Option<i32>,
    key: KeyKind,
    entries: &[Spec],
    copyright: &str,
) -> Vec<u8> {
    let mut cipher = DirCipher::for_kind(key).expect("cipher");
    let mut dir = Vec::new();
    let mut name_patches: Vec<(usize, String, bool)> = Vec::new();
    let mut image_hash_patches: Vec<(usize, usize)> = Vec::new();
    let mut dir_hash_patches: Vec<(usize, usize)> = Vec::new();
    let mut payloads: Vec<&[u8]> = Vec::new();

    write_entries(
        &mut dir,
        entries,
        &mut cipher,
        &mut name_patches,
        &mut image_hash_patches,
        &mut dir_hash_patches,
        &mut payloads,
    );

    let dir_len = dir.len();
    let mut pool = Vec::new();
    for (patch_pos, name, utf16) in name_patches {
        let relative = dir_len + pool.len();
        let adjust = if version.is_some() { -1_i64 } else { 2_i64 };
        // 읽기는 `저장값 + adjust`를 목표 오프셋으로 쓴다(원본의 -1/+2 보정).
        let stored = (relative as i64 - adjust) as i32;
        dir[patch_pos..patch_pos + 4].copy_from_slice(&stored.to_le_bytes());
        write_string(&mut pool, &name, utf16, &mut cipher);
    }

    let header_size = 16 + copyright.len();
    let dir_start = header_size + if version.is_some() { 2 } else { 0 };
    let mut file = Vec::new();
    file.extend_from_slice(b"PKG1");
    file.extend_from_slice(&0_i64.to_le_bytes()); // dataSize 자리
    file.extend_from_slice(&(header_size as i32).to_le_bytes());
    file.extend_from_slice(copyright.as_bytes());
    if let Some(version) = version {
        let byte = encrypted_version_byte(compute_pkg1_hash_version(version));
        file.extend_from_slice(&u16::from(byte).to_le_bytes());
    }
    file.extend_from_slice(&dir);
    file.extend_from_slice(&pool);

    // 이미지 페이로드를 16바이트 경계에 맞춰 붙인다(실제 WZ처럼 정렬).
    if !file.is_empty() && file.len() % 16 != 0 {
        let padding = 16 - (file.len() % 16);
        file.extend(std::iter::repeat_n(0_u8, padding));
    }

    let mut targets = Vec::new();
    for payload in payloads {
        targets.push(file.len() as u32);
        file.extend_from_slice(payload);
    }

    // 해시 오프셋 패치(이미지 → 페이로드, 디렉터리 → 하위 트리 시작).
    let hash_version = compute_pkg1_hash_version(version.unwrap_or(777));
    for (dir_pos, index) in image_hash_patches {
        let field_abs = (dir_start + dir_pos) as u32;
        let hashed = hashed_offset_for(targets[index], field_abs, header_size as u32, hash_version);
        file[dir_start + dir_pos..dir_start + dir_pos + 4].copy_from_slice(&hashed.to_le_bytes());
    }
    for (dir_pos, target_rel) in dir_hash_patches {
        let field_abs = (dir_start + dir_pos) as u32;
        let target = (dir_start + target_rel) as u32;
        let hashed = hashed_offset_for(target, field_abs, header_size as u32, hash_version);
        file[dir_start + dir_pos..dir_start + dir_pos + 4].copy_from_slice(&hashed.to_le_bytes());
    }

    // dataSize(머리말 기준 데이터 크기) 채우기.
    let data_size = (file.len() - header_size) as i64;
    file[4..12].copy_from_slice(&data_size.to_le_bytes());
    file
}

fn write_entries(
    out: &mut Vec<u8>,
    entries: &[Spec],
    cipher: &mut DirCipher,
    name_patches: &mut Vec<(usize, String, bool)>,
    image_hash_patches: &mut Vec<(usize, usize)>,
    dir_hash_patches: &mut Vec<(usize, usize)>,
    payloads: &mut Vec<&'static [u8]>,
) {
    write_compressed_i32(out, entries.len() as i32);

    let mut pending_dirs: Vec<(usize, &Vec<Spec>)> = Vec::new();

    for entry in entries {
        match entry {
            Spec::Dir { name, children } => {
                out.push(0x03);
                write_string(out, name, false, cipher);
                write_compressed_i32(out, 0);
                write_compressed_i32(out, 0);
                let patch = out.len();
                out.extend_from_slice(&0_u32.to_le_bytes());
                pending_dirs.push((patch, children));
            }
            Spec::Image {
                name,
                utf16_name,
                name_by_offset,
                payload,
            } => {
                out.push(if *name_by_offset { 0x02 } else { 0x04 });
                if *name_by_offset {
                    let patch = out.len();
                    out.extend_from_slice(&0_i32.to_le_bytes());
                    name_patches.push((patch, (*name).to_owned(), *utf16_name));
                } else {
                    write_string(out, name, *utf16_name, cipher);
                }
                write_compressed_i32(out, payload.len() as i32);
                write_compressed_i32(out, 0);
                let index = payloads.len();
                payloads.push(payload);
                let patch = out.len();
                out.extend_from_slice(&0_u32.to_le_bytes());
                image_hash_patches.push((patch, index));
            }
        }
    }

    for (patch, children) in pending_dirs {
        let target_rel = out.len();
        dir_hash_patches.push((patch, target_rel));
        write_entries(
            out,
            children,
            cipher,
            name_patches,
            image_hash_patches,
            dir_hash_patches,
            payloads,
        );
    }
}

/// 원본 `WzBinaryReader.ReadCompressedInt32`의 역.
fn write_compressed_i32(out: &mut Vec<u8>, value: i32) {
    if (-127..=127).contains(&value) {
        out.push(value as i8 as u8);
    } else {
        out.push(0x80);
        out.extend_from_slice(&value.to_le_bytes());
    }
}

/// 문자열을 wire mask + 키 스트림 순서로 감싸 쓴다(읽기의 역순).
fn write_string(out: &mut Vec<u8>, name: &str, utf16: bool, cipher: &mut DirCipher) {
    if utf16 {
        let units: Vec<u16> = name.encode_utf16().collect();
        if units.len() <= 127 {
            out.push(units.len() as u8);
        } else {
            out.push(127);
            out.extend_from_slice(&(units.len() as i32).to_le_bytes());
        }
        let mut bytes: Vec<u8> = units
            .iter()
            .enumerate()
            .flat_map(|(index, unit)| (unit ^ 0xAAAA_u16.wrapping_add(index as u16)).to_le_bytes())
            .collect();
        cipher.decrypt(&mut bytes).expect("cipher");
        // decrypt는 XOR이므로 암호화에도 같은 연산을 쓴다.
        out.extend_from_slice(&bytes);
    } else {
        let bytes = name.as_bytes();
        if bytes.len() <= 127 {
            out.push((-(bytes.len() as i16)) as i8 as u8);
        } else {
            out.push(0x80);
            out.extend_from_slice(&(bytes.len() as i32).to_le_bytes());
        }
        let mut masked: Vec<u8> = bytes
            .iter()
            .enumerate()
            .map(|(index, byte)| byte ^ (0xAA_u8.wrapping_add(index as u8)))
            .collect();
        cipher.decrypt(&mut masked).expect("cipher");
        out.extend_from_slice(&masked);
    }
}

/// 원본 `Pkg1OffsetCalc.CalcOffset`의 역: 해시 오프셋 → 목표 오프셋이 되게 만든다.
fn hashed_offset_for(target: u32, field_position: u32, header_len: u32, hash_version: u32) -> u32 {
    let mut offset = field_position.wrapping_sub(header_len);
    offset = !offset;
    offset = offset.wrapping_mul(hash_version);
    offset = offset.wrapping_sub(0x581C_3F6D);
    let distance = offset & 0x1F;
    let rotated = offset.rotate_left(distance);
    target.wrapping_sub(header_len.wrapping_mul(2)) ^ rotated
}

/// 패키지를 결정적인 텍스트로 덤프한다(골든 비교용).
pub(crate) fn dump_package(package: &WzPackage) -> String {
    let mut out = String::new();
    out.push_str(&format!(
        "WZ v{} key={} encver_missing={} images={}\n",
        package
            .header
            .wz_version
            .map_or_else(|| "?".to_owned(), |v| v.to_string()),
        package.key_kind.label(),
        package.header.encver_missing,
        package.image_count
    ));
    dump_node(&package.root, 0, &mut out);
    out
}

fn dump_node(node: &WzNode, depth: usize, out: &mut String) {
    let indent = "  ".repeat(depth);
    match &node.value {
        WzValue::Image(image) => out.push_str(&format!(
            "{indent}{} image offset={} size={} checksum={}\n",
            node.name, image.offset, image.size, image.checksum
        )),
        WzValue::None => out.push_str(&format!("{indent}{}\n", node.name)),
        other => out.push_str(&format!("{indent}{} {}\n", node.name, other.type_name())),
    }
    for child in &node.children {
        dump_node(child, depth + 1, out);
    }
}

/// 픽스처 파일을 임시 경로에 쓴다.
pub(crate) fn write_temp(name: &str, bytes: &[u8]) -> std::path::PathBuf {
    let path =
        std::env::temp_dir().join(format!("wcr-wz-fixture-{}-{name}.wz", std::process::id()));
    let mut file = File::create(&path).expect("create fixture");
    file.write_all(bytes).expect("write fixture");
    path
}

/// 이미지 트리를 결정적인 텍스트로 덤프한다(골든 비교용).
pub(crate) fn dump_image(image: &crate::image::WzImage) -> String {
    use crate::node::WzValue;

    let mut out = format!(
        "IMG {} checksum={} key={} nodes={}\n",
        image.name,
        image.checksum,
        image.key_kind.label(),
        image.node_count()
    );
    fn walk(image: &crate::image::WzImage, node: &WzNode, depth: usize, out: &mut String) {
        let indent = "  ".repeat(depth);
        let text = match &node.value {
            WzValue::None => String::new(),
            WzValue::Null => " null".to_owned(),
            WzValue::Short(v) => format!(" short={v}"),
            WzValue::Int(v) => format!(" int={v}"),
            WzValue::UInt(v) => format!(" uint={v}"),
            WzValue::Long(v) => format!(" long={v}"),
            WzValue::Bool(v) => format!(" bool={v}"),
            WzValue::Float(v) => format!(" float={v}"),
            WzValue::Double(v) => format!(" double={v}"),
            WzValue::String(v) => format!(" string={}", short_text(v)),
            WzValue::Vector { x, y } => format!(" vector=({x},{y})"),
            WzValue::Convex { points } => {
                let joined: Vec<String> =
                    points.iter().map(|(x, y)| format!("({x},{y})")).collect();
                format!(" convex={}", joined.join(" "))
            }
            WzValue::Uol(v) => format!(" uol={}", short_text(v)),
            WzValue::Canvas(canvas) => {
                let bytes = image
                    .canvas_pixels(canvas)
                    .map_or_else(|err| format!("ERR({err})"), |raw| raw.len().to_string());
                format!(
                    " canvas={}x{} format={} scale={} pages={} stored={} bytes={bytes}",
                    canvas.width,
                    canvas.height,
                    canvas.format,
                    canvas.scale,
                    canvas.pages,
                    canvas.data_length
                )
            }
            WzValue::Sound(sound) => format!(
                " sound len={} duration={} type={:?} channels={} rate={}",
                sound.data_length,
                sound.duration_ms,
                sound.sound_type(),
                sound.channels(),
                sound.frequency()
            ),
            WzValue::RawData(data) => format!(" rawdata len={}", data.data_length),
            WzValue::Video(video) => format!(" video len={}", video.data_length),
            WzValue::Lua(code) => format!(" lua={}", short_text(code)),
            WzValue::Raw(bytes) => format!(" raw={}bytes", bytes.len()),
            WzValue::Image(image) => format!(" image size={}", image.size),
            WzValue::Pixels { width, height, .. } => format!(" pixels={width}x{height}"),
        };
        out.push_str(&format!("{indent}{}{text}\n", node.name));
        for child in &node.children {
            walk(image, child, depth + 1, out);
        }
    }
    walk(image, &image.root, 0, &mut out);
    out
}

fn short_text(text: &str) -> String {
    if text.chars().count() > 40 {
        let head: String = text.chars().take(40).collect();
        format!("\"{head}…\"")
    } else {
        format!("\"{text}\"")
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::{Spec, build_pkg1, dump_package, write_temp};
    use crate::crypto::KeyKind;
    use crate::error::WzError;
    use crate::{LoadOptions, WzPackage};

    fn sample() -> Vec<Spec> {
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

    #[test]
    fn parses_synthetic_pkg1_tree() {
        let bytes = build_pkg1(Some(95), KeyKind::Kms, &sample(), "synthetic fixture");
        let path = write_temp("parse", &bytes);
        let package = WzPackage::open(&path).expect("open");

        assert_eq!(package.header.wz_version, Some(95));
        assert_eq!(package.key_kind, KeyKind::Kms);
        assert_eq!(package.image_count, 4);
        assert_eq!(package.root.children.len(), 3);
        // 이미지가 먼저, 디렉터리가 그 뒤에 붙는다(원본 ReadDirTree 순서).
        assert_eq!(package.root.children[0].name, "Etc.img");
        assert_eq!(package.root.children[1].name, "Map");
        assert_eq!(package.root.children[2].name, "Empty");

        let mob = package.root.find_path("Map/Mob.img").expect("Mob.img");
        assert!(matches!(mob.value, crate::WzValue::Image(_)));
        let obj = package.root.find_path("Map/Obj/Obj.img").expect("Obj.img");
        assert!(matches!(obj.value, crate::WzValue::Image(_)));

        std::fs::remove_file(path).ok();
    }

    #[test]
    fn detects_gms_and_bms_ciphers() {
        for key in [KeyKind::Gms, KeyKind::Bms] {
            let bytes = build_pkg1(Some(95), key, &sample(), "cipher");
            let path = write_temp(&format!("{key:?}"), &bytes);
            let package = WzPackage::open(&path).expect("open");
            assert_eq!(package.key_kind, key);
            std::fs::remove_file(path).ok();
        }
    }

    #[test]
    fn handles_encver_missing_and_777() {
        let mut entries = Vec::new();
        for index in 0..256 {
            entries.push(Spec::Image {
                name: "Mob.img",
                utf16_name: index == 0,
                name_by_offset: index == 0,
                payload: &[0x5A; 4],
            });
        }
        let bytes = build_pkg1(None, KeyKind::Kms, &entries, "missing encver");
        let path = write_temp("encver-missing", &bytes);
        let package = WzPackage::open(&path).expect("open");
        assert!(package.header.encver_missing);
        assert_eq!(package.header.wz_version, Some(777));
        assert_eq!(package.image_count, 256);
        std::fs::remove_file(path).ok();
    }

    #[test]
    fn merges_base_and_ext_wz() {
        let base = build_pkg1(
            Some(95),
            KeyKind::Kms,
            &[Spec::Dir {
                name: "Map",
                children: vec![Spec::Image {
                    name: "Base.img",
                    utf16_name: false,
                    name_by_offset: false,
                    payload: &[1; 4],
                }],
            }],
            "base",
        );
        let ext = build_pkg1(
            Some(95),
            KeyKind::Kms,
            &[
                Spec::Image {
                    name: "MapHelper.img",
                    utf16_name: false,
                    name_by_offset: false,
                    payload: &[2; 4],
                },
                Spec::Dir {
                    name: "Sub",
                    children: Vec::new(),
                },
            ],
            "map2",
        );

        let dir = std::env::temp_dir().join(format!("wcr-wz-base-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("mkdir");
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

        let map = package.root.find("Map").expect("Map");
        assert!(map.find("Base.img").is_some());
        let map2 = package.root.find("Map2").expect("Map2 병합");
        assert!(map2.find("MapHelper.img").is_some());
        assert!(map2.find("Sub").is_some());
        assert_eq!(package.image_count, 2);

        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn dump_is_deterministic() {
        let bytes = build_pkg1(Some(95), KeyKind::Kms, &sample(), "dump");
        let path = write_temp("dump", &bytes);
        let package = WzPackage::open(&path).expect("open");
        let first = dump_package(&package);
        let second = dump_package(&package);
        assert_eq!(first, second);
        assert!(first.contains("Map"));
        assert!(first.contains("Mob.img"));
        assert!(first.contains("key=KMS"));
        std::fs::remove_file(path).ok();
    }

    #[test]
    fn corrupt_header_is_rejected() {
        let bytes = build_pkg1(Some(95), KeyKind::Kms, &sample(), "bad");
        let path = write_temp("bad", &bytes);
        let mut broken = bytes.clone();
        broken[0] = b'X';
        std::fs::write(&path, broken).expect("write");
        let err = WzPackage::open(&path).unwrap_err();
        assert!(matches!(err, WzError::Format(_)));
        std::fs::remove_file(path).ok();
    }

    #[test]
    fn golden_paths_are_inside_repo() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
        assert!(root.join("golden").is_dir());
    }
}
