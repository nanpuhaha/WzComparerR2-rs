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
use crate::pkg2::Kmst1208Keys;

/// 픽스처 엔트리.
pub(crate) enum Spec<'a> {
    /// 디렉터리(자식 엔트리).
    Dir {
        /// 노드 이름.
        name: &'a str,
        /// 자식.
        children: Vec<Spec<'a>>,
    },
    /// 이미지(더미 페이로드).
    Image {
        /// 노드 이름.
        name: &'a str,
        /// 이름을 UTF-16으로 저장할지(아니면 ASCII).
        utf16_name: bool,
        /// 이름을 문자열 풀 오프셋(0x02 노드)으로 저장할지.
        name_by_offset: bool,
        /// 페이로드 바이트.
        payload: &'a [u8],
    },
}

/// 픽스처 파일을 만든다.
///
/// `version = None`이면 encver 2바이트가 없는 파일(EncverMissing, wz 777)을 만든다.
pub(crate) fn build_pkg1(
    version: Option<i32>,
    key: KeyKind,
    entries: &[Spec<'_>],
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

fn write_entries<'a>(
    out: &mut Vec<u8>,
    entries: &[Spec<'a>],
    cipher: &mut DirCipher,
    name_patches: &mut Vec<(usize, String, bool)>,
    image_hash_patches: &mut Vec<(usize, usize)>,
    dir_hash_patches: &mut Vec<(usize, usize)>,
    payloads: &mut Vec<&'a [u8]>,
) {
    write_compressed_i32(out, entries.len() as i32);

    let mut pending_dirs: Vec<(usize, &Vec<Spec<'a>>)> = Vec::new();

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
                // 실제 WZ처럼 바이트 합 체크섬을 쓴다(0으로 두면 이미지를 열 수 없다).
                let checksum = payload
                    .iter()
                    .fold(0_i32, |sum, byte| sum.wrapping_add(i32::from(*byte)));
                write_compressed_i32(out, checksum);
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

// ---------------------------------------------------------------------------
// PKG2 KMST1208 합성 픽스처
// ---------------------------------------------------------------------------

/// 합성 PKG2 KMST1208 파일을 만든다(디렉터리 암호화·오프셋 짝맞추기까지 원본의 역순으로).
///
/// `hash1`은 호출자가 정한다(헤더 `hash2`는 여기서 계산해 심는다). 이미지 페이로드는 더미다.
pub(crate) fn build_pkg2_kmst1208(hash1: u64, entries: &[Spec<'_>]) -> Vec<u8> {
    let keys = Kmst1208Keys::new(
        hash1,
        crate::pkg2::hash_version_1208(),
        crate::pkg2::HEADER_LEN as u32,
    );
    let mut dir = Vec::new();
    let mut payloads: Vec<&[u8]> = Vec::new();
    let mut image_slots: Vec<(usize, usize)> = Vec::new();
    write_pkg2_dir(&mut dir, entries, &keys, &mut payloads, &mut image_slots);

    let header_len = crate::pkg2::HEADER_LEN;
    let mut file = vec![0_u8; header_len];
    file.extend_from_slice(&dir);
    while !file.len().is_multiple_of(16) {
        file.push(0);
    }

    let mut targets = Vec::with_capacity(payloads.len());
    for payload in &payloads {
        targets.push(file.len() as u32);
        file.extend_from_slice(payload);
    }

    for (slot, payload_index) in image_slots {
        let hashed = keys.encode_image_offset(slot as u32, targets[payload_index]);
        file[header_len + slot..header_len + slot + 4].copy_from_slice(&hashed.to_le_bytes());
    }

    let data_size = (file.len() - header_len) as u32;
    let header = crate::pkg2::build_header(hash1, data_size);
    file[..header_len].copy_from_slice(&header);
    file
}

fn write_pkg2_dir<'a>(
    dir: &mut Vec<u8>,
    entries: &[Spec<'a>],
    keys: &Kmst1208Keys,
    payloads: &mut Vec<&'a [u8]>,
    image_slots: &mut Vec<(usize, usize)>,
) {
    write_compressed_i64(dir, keys.encode_entry_count(entries.len() as u64));

    let mut directories: Vec<(usize, &Vec<Spec<'a>>)> = Vec::new();
    let mut images: Vec<(usize, usize)> = Vec::new();
    for (index, entry) in entries.iter().enumerate() {
        match entry {
            Spec::Dir { name, children } => {
                let type_position = dir.len() as u32;
                dir.push(keys.decrypt_node_type(type_position, 0x03));
                let checksum_position = dir.len() as u32;
                write_compressed_i32(dir, keys.decrypt_field(checksum_position, 0));
                write_pkg2_name(dir, name, keys);
                let size_position = dir.len() as u32;
                write_compressed_i32(dir, keys.decrypt_field(size_position, 0));
                directories.push((index, children));
            }
            Spec::Image { name, payload, .. } => {
                let type_position = dir.len() as u32;
                dir.push(keys.decrypt_node_type(type_position, 0x04));
                let checksum = payload
                    .iter()
                    .fold(0_i32, |sum, byte| sum.wrapping_add(i32::from(*byte)));
                let checksum_position = dir.len() as u32;
                write_compressed_i32(dir, keys.decrypt_field(checksum_position, checksum));
                write_pkg2_name(dir, name, keys);
                let size_position = dir.len() as u32;
                write_compressed_i32(dir, keys.decrypt_field(size_position, payload.len() as i32));
                images.push((index, payloads.len()));
                payloads.push(payload);
            }
        }
    }

    // 오프셋 필드는 엔트리 뒤에 몰려 있고 엔트리와 거꾸로 짝지어진다.
    let count = entries.len();
    let mut slots = Vec::with_capacity(count);
    for _ in 0..count {
        slots.push(dir.len());
        dir.extend_from_slice(&0_u32.to_le_bytes());
    }

    for (index, children) in directories {
        let start = dir.len() as u32;
        write_pkg2_dir(dir, children, keys, payloads, image_slots);
        let slot = slots[count - 1 - index];
        let hashed = keys.encode_image_offset(slot as u32, start);
        dir[slot..slot + 4].copy_from_slice(&hashed.to_le_bytes());
    }

    // 이미지 오프셋 필드의 위치를 (슬롯, 페이로드)로 남긴다(페이로드는 파일 끝에 붙으므로 나중에 패치).
    for (index, payload_index) in images {
        image_slots.push((slots[count - 1 - index], payload_index));
    }
}

fn write_pkg2_name(dir: &mut Vec<u8>, name: &str, keys: &Kmst1208Keys) {
    let position = dir.len() as u32;
    let units: Vec<u16> = name.encode_utf16().collect();
    let raw = -i16::try_from(units.len()).expect("합성 이름이 너무 길다");
    dir.extend_from_slice(&raw.to_le_bytes());
    let mut bytes: Vec<u8> = units.iter().flat_map(|unit| unit.to_le_bytes()).collect();
    keys.decrypt_name(position, &mut bytes);
    dir.extend_from_slice(&bytes);
}

fn write_compressed_i64(out: &mut Vec<u8>, value: i64) {
    if (-127..=127).contains(&value) {
        out.push(value as i8 as u8);
    } else {
        out.push(0x80);
        out.extend_from_slice(&value.to_le_bytes());
    }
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
            WzValue::MsImage(image) => {
                format!(" ms_image entry={} size={}", image.entry, image.size)
            }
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

    use super::{Spec, build_pkg1, build_pkg2_kmst1208, dump_package, write_temp};
    use crate::crypto::KeyKind;
    use crate::error::WzError;
    use crate::{LoadOptions, WzPackage};

    fn sample() -> Vec<Spec<'static>> {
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

    // -----------------------------------------------------------------------
    // PKG2 KMST1208
    // -----------------------------------------------------------------------

    const PKG2_HASH1: u64 = 0x0123_4567_89AB_CDEF;

    fn pkg2_sample() -> Vec<Spec<'static>> {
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

    #[test]
    fn parses_synthetic_pkg2_kmst1208_tree() {
        let bytes = build_pkg2_kmst1208(PKG2_HASH1, &pkg2_sample());
        let path = write_temp("pkg2", &bytes);
        let package = WzPackage::open(&path).expect("open pkg2");

        assert_eq!(package.header.wz_version, Some(1208));
        assert_eq!(
            package.header.pkg2_kmst1208.expect("profile").hash1,
            PKG2_HASH1
        );
        assert_eq!(package.image_count, 4);
        assert_eq!(package.root.children.len(), 3);
        // 이미지가 먼저, 디렉터리가 그 뒤에 붙는다(원본 ReadDirTreePkg2 + GetDirTree 순서).
        assert_eq!(package.root.children[0].name, "Etc.img");
        assert_eq!(package.root.children[1].name, "Map");
        assert_eq!(package.root.children[2].name, "Empty");

        let mob = package.root.find_path("Map/Mob.img").expect("Mob.img");
        let crate::WzValue::Image(reference) = &mob.value else {
            panic!("이미지 노드가 아니다");
        };
        assert_eq!(reference.size, 32);
        assert_eq!(reference.checksum, 32 * 0xAB);
        assert_eq!(reference.file_index, 0);
        // 오프셋이 실제 페이로드를 가리킨다.
        let start = reference.offset as usize;
        assert_eq!(&bytes[start..start + 32], &[0xAB; 32]);

        let obj = package.root.find_path("Map/Obj/Obj.img").expect("Obj.img");
        let crate::WzValue::Image(reference) = &obj.value else {
            panic!("이미지 노드가 아니다");
        };
        let start = reference.offset as usize;
        assert_eq!(&bytes[start..start + 24], &[0xEF; 24]);

        std::fs::remove_file(path).ok();
    }

    #[test]
    fn pkg2_empty_directory_and_root_only_file() {
        let bytes = build_pkg2_kmst1208(PKG2_HASH1, &[]);
        let path = write_temp("pkg2-empty", &bytes);
        let package = WzPackage::open(&path).expect("open");
        assert_eq!(package.image_count, 0);
        assert!(package.root.children.is_empty());
        std::fs::remove_file(path).ok();
    }

    #[test]
    fn pkg2_split_set_merges_parts() {
        // 엔트리 파일(이미지 0) + `_000` 조각(이미지 2)을 병합한다.
        let entry = build_pkg2_kmst1208(PKG2_HASH1, &[]);
        let part = build_pkg2_kmst1208(
            0x0FED_CBA9_8765_4321,
            &[
                Spec::Image {
                    name: "A.img",
                    utf16_name: true,
                    name_by_offset: false,
                    payload: &[1; 12],
                },
                Spec::Image {
                    name: "B.img",
                    utf16_name: true,
                    name_by_offset: false,
                    payload: &[2; 20],
                },
            ],
        );
        let dir = std::env::temp_dir().join(format!("wcr-wz-pkg2-split-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("mkdir");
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

        assert_eq!(package.image_count, 2);
        assert_eq!(package.files.len(), 2);
        assert!(package.root.find("A.img").is_some());
        let b = package.root.find("B.img").expect("B.img");
        let crate::WzValue::Image(reference) = &b.value else {
            panic!("이미지 노드가 아니다");
        };
        // 두 번째 파일(조각)의 이미지로 색인된다.
        assert_eq!(reference.file_index, 1);
        assert_eq!(reference.size, 20);

        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn pkg2_corrupt_type_and_name_length_are_errors() {
        let bytes = build_pkg2_kmst1208(PKG2_HASH1, &pkg2_sample());
        let path = write_temp("pkg2-corrupt", &bytes);
        let header = crate::WzHeader::read_from_path(&path).expect("header");
        let data_start = header.data_start as usize;

        // 엔트리 수는 `0x80 + int64`(9바이트)로 쓰이고, 그 뒤가 첫 엔트리의 타입 바이트다.
        let type_offset = data_start + 9;
        let mut broken = bytes.clone();
        broken[type_offset] ^= 0x7F;
        std::fs::write(&path, &broken).expect("write");
        let err = WzPackage::open(&path).unwrap_err();
        assert!(matches!(err, WzError::Format(_)), "{err}");

        // 이름 길이를 양수로 바꾸면 오류다(원본 `Unexpected positive name length`).
        let mut broken = bytes.clone();
        broken[type_offset + 1] = 0x01;
        std::fs::write(&path, &broken).expect("write");
        let err = WzPackage::open(&path).unwrap_err();
        assert!(matches!(err, WzError::Format(_)), "{err}");

        // 잘린 파일은 패닉 없이 오류다.
        std::fs::write(&path, &bytes[..bytes.len() - 8]).expect("write");
        assert!(WzPackage::open(&path).is_err());

        std::fs::remove_file(path).ok();
    }
}
