//! PKG1 컨테이너: 머리말 → 디렉터리 트리 → 이미지 참조.
//!
//! # 이식 범위 (WZ-01)
//!
//! * [`WzHeader`] — `Wz_File.GetHeader`와 같은 레이아웃(PKG1/PKG2).
//!   PKG1의 `encver` 2바이트 추정과 `EncverMissing` 분기까지 포함한다.
//! * [`WzPackage::open_with`] — PKG1 디렉터리 트리 읽기:
//!   키 종류 자동 판별(BMS/KMS/GMS) → wz 버전/해시 버전 탐색 → 오프셋 검증 →
//!   노드 이름 복호 → 이미지 참조(`WzValue::Image`) 트리 구성.
//! * **base.wz 병합·확장 WZ 자동탐지** — `base.wz`의 `Map` 디렉터리에 대해
//!   `Map2.wz`, `Map3.wz`… 와 `Map001.wz`… 를 찾아 하위 트리로 붙인다.
//!
//! # PKG2 KMST1208 (WZ-04)
//!
//! 식별자가 없는 383바이트 난수 헤더를 [`crate::pkg2`]로 판정하고, 같은 모듈의 위치 의존 키로
//! 디렉터리 트리를 읽는다(엔트리 수·노드 타입·이름·길이/체크섬·이미지 오프셋이 모두 암호화).
//! 분할 세트(`X.ini` + `X_000.wz`…)는 조각 파일이 PKG1이든 PKG2이든 같은 방식으로 병합한다.
//!
//! # 아직 아닌 것
//!
//! * KMST1201~1206의 다른 PKG2 랜덤 헤더 — [`WzError::Unsupported`]로 정확히 설명만 한다.
//! * `.img` 내용 해제(zlib·체크섬·hashed offset) — WZ-05.
//! * `List.wz` — WZ-02.
//!
//! # 원본 대조
//!
//! `Wz_File.cs`(`GetHeader`/`GetDirTree`/`ReadDirTree`/`ReadDirTreePkg2`), `Wz_Directory.cs`,
//! `Wz_Crypto.cs`(`Wz_CryptoKey`), `Utilities/WzBinaryReader.cs`,
//! `Compatibility/WzOffsetCalc.cs`(`Pkg1OffsetCalc`, `Pkg2OffsetCalc64V3`),
//! `Compatibility/WzVersionVerifier.cs`(`Pkg1VersionIterator`, `ValidateOffsets`)를 기준으로 옮겼다.
//!
//! # 모듈 배치
//!
//! 원본의 책임 단위로 나눈다. `mod.rs`는 문(`open`·`open_with`)과 파일 하나 열기,
//! `header`는 머리말·형식 판정, `pkg1_dir`은 PKG1 디렉터리 트리(버전/해시 탐색·오프셋 검증),
//! `pkg2_dir`은 PKG2 KMST1208 트리, `merge`는 분할·확장 WZ 병합이다.

mod header;
mod merge;
mod pkg1_dir;
mod pkg2_dir;

pub use header::{PackageKind, WzHeader};

// 합성 픽스처(`fixture.rs`)만 쓴다 — 배포 빌드에서 미사용 경고가 나지 않게 기능으로 묶는다.
use pkg1_dir::open_pkg1_file;
#[cfg(any(test, feature = "fixtures"))]
pub(crate) use pkg1_dir::{compute_pkg1_hash_version, encrypted_version_byte};
use pkg2_dir::open_pkg2_file;

// 테스트가 내부 계산기(`Pkg1OffsetCalc`·`PreNode`·버전 후보)를 직접 확인한다.
#[cfg(test)]
use pkg1_dir::{Pkg1OffsetCalc, PreNode, validate_offsets, version_candidates};

use std::collections::HashMap;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use crate::crypto::{DirCipher, KeyKind, StringEncoding, detect_key_kind};
use crate::error::{Result, WzError};
use crate::node::{WzImageRef, WzNode, WzValue};
use crate::pkg2::{self, Kmst1208, Kmst1208Keys};
use crate::reader::DirCursor;

/// `PKG1` 식별자.
pub const IDENT_PKG1: [u8; 4] = *b"PKG1";
/// `PKG2` 식별자.
pub const IDENT_PKG2: [u8; 4] = *b"PKG2";

/// 머리말 고정부 크기(식별자 4 + dataSize 8 + headerSize 4).
const HEADER_FIXED_SIZE: usize = 16;
/// 머리말 전체(저작권 문자열 포함) 크기 상한(희소 파일 OOM 방어).
const MAX_HEADER_SIZE: i32 = 64 * 1024;
/// 분할 WZ `.ini` `LastWzIndex` 상한(21억 회 `stat`/경고 폭주 방어).
const MAX_SPLIT_LAST_INDEX: i32 = 9999;
/// 한 패키지에 남길 경고 메시지 상한.
const MAX_WARNINGS: usize = 256;
/// PKG2 엔트리 하나의 최소 바이트(타입 1 + 이름 길이 2 + 길이 1 + 오프셋 4).
const MIN_ENTRY_BYTES_PKG2: u64 = 8;
/// 디렉터리 중첩 상한(손상 파일의 재귀 폭주 방어).
const MAX_DEPTH: usize = 64;
/// 한 파일에서 읽을 노드 수 상한(손상 파일 방어).
const MAX_NODES: usize = 4_000_000;
/// 디렉터리 하나의 엔트리 수 상한(각 엔트리는 최소 7바이트).
const MIN_ENTRY_BYTES: u64 = 7;

/// WZ 열기 옵션.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LoadOptions {
    /// `base.wz`일 때 하위 확장 WZ를 찾아 병합할지.
    pub use_base_wz: bool,
    /// 이름이 영문자인 디렉터리의 `Name2.wz`/`Name001.wz`를 자동 탐지할지.
    pub auto_detect_ext_files: bool,
    /// `<이름>.ini` + `<이름>_000.wz`… 분할 WZ 세트를 병합할지(KMST1125+).
    pub use_split_wz: bool,
}

impl Default for LoadOptions {
    fn default() -> Self {
        Self {
            use_base_wz: false,
            auto_detect_ext_files: true,
            use_split_wz: true,
        }
    }
}

/// 열린 WZ 패키지.
#[derive(Debug, Clone)]
pub struct WzPackage {
    /// 엔트리 파일의 머리말.
    pub header: WzHeader,
    /// 루트 트리. 이미지 노드의 값은 [`WzValue::Image`]다.
    pub root: WzNode,
    /// 엔트리 파일의 디렉터리 문자열 키 종류.
    pub key_kind: KeyKind,
    /// 이 패키지(와 병합한 확장·분할 WZ)에서 읽은 이미지 수.
    pub image_count: usize,
    /// 실제 이미지 바이트를 가진 파일들. 이미지 노드의 [`WzImageRef::file_index`]가 여기를 가리킨다.
    ///
    /// `[0]`은 항상 엔트리 파일이다. 분할 WZ와 `base.wz` 확장 병합은 이 목록에 파일을 더한다.
    pub files: Vec<WzSourceFile>,
    /// 병합 과정에서 무시한 파일 등 진단 메시지.
    pub warnings: Vec<String>,
}

/// 패키지에 속한 WZ 파일 하나(분할·확장 병합 포함).
#[derive(Debug, Clone)]
pub struct WzSourceFile {
    /// 파일 경로.
    pub path: PathBuf,
    /// 그 파일의 머리말.
    pub header: WzHeader,
    /// 그 파일의 디렉터리 문자열 키 종류(이미지 복호에도 같은 키를 쓴다).
    pub key_kind: KeyKind,
    /// 그 파일에서 읽은 이미지 수.
    pub image_count: usize,
}

/// WZ 파일 하나를 읽은 결과(PKG1·PKG2 공통).
#[derive(Debug)]
struct OpenedTree {
    header: WzHeader,
    root: WzNode,
    key_kind: KeyKind,
    image_count: usize,
}

impl WzPackage {
    /// 기본 옵션으로 연다(`base.wz` 병합은 하지 않는다).
    ///
    /// # Errors
    ///
    /// 파일을 열 수 없거나, 지원하지 않는 PKG2 프로파일이거나, 트리가 손상됐으면 실패한다.
    pub fn open(path: &Path) -> Result<Self> {
        Self::open_with(path, LoadOptions::default())
    }

    /// 옵션을 주고 트리를 연다.
    ///
    /// # Errors
    ///
    /// 식별자가 다른 PKG2 랜덤 헤더(KMST1201~1206)는 [`WzError::Unsupported`]다.
    pub fn open_with(path: &Path, options: LoadOptions) -> Result<Self> {
        let header = WzHeader::read_from_path(path)?;
        match header.kind() {
            Some(PackageKind::Pkg1) => Self::open_tree(path, header, options),
            Some(PackageKind::Pkg2) if header.pkg2_kmst1208.is_some() => {
                Self::open_tree(path, header, options)
            }
            Some(PackageKind::Pkg2) => Err(WzError::Unsupported(format!(
                "PKG2 디렉터리 트리는 KMST1208만 구현했다 (hash1={:?}, hash2={:?})",
                header.hash1, header.hash2
            ))),
            None => Err(WzError::Format("패키지 형식을 알 수 없다".to_owned())),
        }
    }

    /// 머리말을 읽은 파일 하나를 연다(PKG1 또는 PKG2 KMST1208).
    fn open_tree(path: &Path, header: WzHeader, options: LoadOptions) -> Result<Self> {
        let opened = open_file(path, header, 0)?;
        let name = path.file_name().map_or_else(
            || "WZ".to_owned(),
            |name| name.to_string_lossy().into_owned(),
        );

        let mut package = Self {
            header: opened.header.clone(),
            root: opened.root,
            key_kind: opened.key_kind,
            image_count: opened.image_count,
            files: vec![WzSourceFile {
                path: path.to_path_buf(),
                header: opened.header,
                key_kind: opened.key_kind,
                image_count: opened.image_count,
            }],
            warnings: Vec::new(),
        };

        // KMST1125+ 분할 WZ: 엔트리 파일의 트리에 이미지가 없고 `<이름>.ini`가 있으면
        // `<이름>_000.wz`부터 `LastWzIndex`까지를 이어 붙인다(`Wz_Structure.LoadWzFolder`).
        // `auto_detect_ext_files`는 `base.wz`의 확장 WZ(`Map2.wz` 등)용이므로 여기서는 보지 않는다.
        if options.use_split_wz {
            package.merge_split_wz(path, &name)?;
        }

        if options.use_base_wz && options.auto_detect_ext_files {
            package.merge_base_wz(path)?;
        }

        Ok(package)
    }
}

/// 이 프로파일이 지원하는 형식인가(PKG1, 또는 PKG2 KMST1208).
fn is_supported_kind(header: &WzHeader) -> bool {
    match header.kind() {
        Some(PackageKind::Pkg1) => true,
        Some(PackageKind::Pkg2) => header.pkg2_kmst1208.is_some(),
        None => false,
    }
}

/// 형식에 따라 파일 하나를 열어 트리를 만든다.
fn open_file(path: &Path, header: WzHeader, file_index: u16) -> Result<OpenedTree> {
    match header.kind() {
        Some(PackageKind::Pkg1) => open_pkg1_file(path, header, file_index),
        Some(PackageKind::Pkg2) if header.pkg2_kmst1208.is_some() => {
            open_pkg2_file(path, header, file_index)
        }
        _ => Err(WzError::Unsupported(format!(
            "{}: 지원하지 않는 WZ 형식이다",
            path.display()
        ))),
    }
}

fn read_array<const N: usize>(reader: &mut impl Read) -> Result<[u8; N]> {
    let mut buffer = [0_u8; N];
    reader.read_exact(&mut buffer)?;
    Ok(buffer)
}

fn read_u32(reader: &mut impl Read) -> Result<u32> {
    Ok(u32::from_le_bytes(read_array::<4>(reader)?))
}

fn read_i32(reader: &mut impl Read) -> Result<i32> {
    Ok(i32::from_le_bytes(read_array::<4>(reader)?))
}

fn read_i64(reader: &mut impl Read) -> Result<i64> {
    Ok(i64::from_le_bytes(read_array::<8>(reader)?))
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use super::{
        IDENT_PKG1, IDENT_PKG2, LoadOptions, PackageKind, Pkg1OffsetCalc, PreNode, WzHeader,
        WzPackage, compute_pkg1_hash_version, encrypted_version_byte, validate_offsets,
    };
    use crate::crypto::KeyKind;
    use crate::error::WzError;
    use crate::fixture::{Spec, build_pkg1};

    fn header_bytes(
        ident: &[u8; 4],
        copyright: &str,
        data_size: i64,
        encver: Option<u16>,
    ) -> Vec<u8> {
        let header_size = 16 + copyright.len();
        let mut bytes = Vec::new();
        bytes.extend_from_slice(ident);
        bytes.extend_from_slice(&data_size.to_le_bytes());
        bytes.extend_from_slice(&(header_size as i32).to_le_bytes());
        bytes.extend_from_slice(copyright.as_bytes());
        if let Some(value) = encver {
            bytes.extend_from_slice(&value.to_le_bytes());
        }
        bytes
    }

    #[test]
    fn parses_pkg1_header_like_upstream() {
        let bytes = header_bytes(&IDENT_PKG1, "Package file v1.0", 0x40, Some(0x8e));
        let header = WzHeader::parse(&mut Cursor::new(bytes)).expect("header");

        assert_eq!(header.kind(), Some(PackageKind::Pkg1));
        assert_eq!(header.data_size, 0x40);
        assert_eq!(header.header_size, 16 + "Package file v1.0".len() as i32);
        assert_eq!(header.encver, Some(0x8e));
        assert!(!header.encver_missing);
        assert_eq!(header.data_start, header.header_size as u64 + 2);
        assert!(header.copyright.contains("Package file"));
    }

    #[test]
    fn parses_pkg2_header_hashes() {
        let mut bytes = header_bytes(&IDENT_PKG2, "x", 0x40, None);
        bytes.extend_from_slice(&0x1234_u32.to_le_bytes());
        bytes.extend_from_slice(&0x5678_u32.to_le_bytes());
        let header = WzHeader::parse(&mut Cursor::new(bytes)).expect("header");

        assert_eq!(header.kind(), Some(PackageKind::Pkg2));
        assert_eq!(header.hash1, Some(0x1234));
        assert_eq!(header.hash2, Some(0x5678));
        assert_eq!(header.data_start, header.header_size as u64 + 8);
    }

    #[test]
    fn rejects_unknown_ident() {
        let bytes = header_bytes(b"NOPE", "x", 0, None);
        let err = WzHeader::parse(&mut Cursor::new(bytes)).unwrap_err();
        assert!(matches!(err, WzError::Format(_)));
    }

    #[test]
    fn rejects_absurd_header_size() {
        let mut bytes = header_bytes(&IDENT_PKG1, "", 0, None);
        bytes[12..16].copy_from_slice(&(-4_i32).to_le_bytes());
        let err = WzHeader::parse(&mut Cursor::new(bytes)).unwrap_err();
        assert!(matches!(err, WzError::Format(_)));

        let mut bytes = header_bytes(&IDENT_PKG1, "", 0, None);
        bytes[12..16].copy_from_slice(&0x7fff_ffff_i32.to_le_bytes());
        let err = WzHeader::parse(&mut Cursor::new(bytes)).unwrap_err();
        assert!(matches!(err, WzError::Format(_)));
    }

    #[test]
    fn rejects_negative_data_size() {
        let bytes = header_bytes(&IDENT_PKG1, "x", -1, None);
        let err = WzHeader::parse(&mut Cursor::new(bytes)).unwrap_err();
        assert!(matches!(err, WzError::Format(_)));
    }

    #[test]
    fn detects_encver_missing_when_first_word_is_large() {
        // 데이터 첫 2바이트가 0x0100(=256) → encver > 0xff → encver 없음.
        let mut bytes = header_bytes(&IDENT_PKG1, "x", 2, None);
        bytes.extend_from_slice(&0x0100_u16.to_le_bytes());
        let header = WzHeader::parse(&mut Cursor::new(bytes)).expect("header");
        assert!(header.encver_missing);
        assert_eq!(header.encver, Some(0x0100));
        assert_eq!(header.data_start, header.header_size as u64);
    }

    #[test]
    fn detects_encver_missing_for_compressed_property_count() {
        // 첫 바이트 0x80 + int32 256 → 압축 정수 256(256의 배수)로 보고 encver 없음.
        let mut bytes = header_bytes(&IDENT_PKG1, "x", 5, None);
        bytes.push(0x80);
        bytes.extend_from_slice(&256_i32.to_le_bytes());
        let header = WzHeader::parse(&mut Cursor::new(bytes)).expect("header");
        assert!(header.encver_missing);
        assert_eq!(header.data_start, header.header_size as u64);
    }

    #[test]
    fn version_hash_matches_encver_byte() {
        let hash = compute_pkg1_hash_version(95);
        let version_byte = encrypted_version_byte(hash);
        assert!(super::version_candidates(version_byte).contains(&95));
    }

    #[test]
    fn pkg2_open_is_explicitly_unsupported() {
        let dir = std::env::temp_dir();
        let path = dir.join(format!("wcr-wz-pkg2-{}.wz", std::process::id()));
        let mut bytes = header_bytes(&IDENT_PKG2, "x", 8, None);
        bytes.extend_from_slice(&1_u32.to_le_bytes());
        bytes.extend_from_slice(&2_u32.to_le_bytes());
        std::fs::write(&path, bytes).expect("write");

        let err = WzPackage::open(&path).unwrap_err();
        assert!(matches!(err, WzError::Unsupported(_)));
        std::fs::remove_file(path).ok();
    }

    fn open_fixture(tag: &str, bytes: &[u8]) -> crate::Result<WzPackage> {
        let path =
            std::env::temp_dir().join(format!("wcr-wz-corrupt-{}-{tag}.wz", std::process::id()));
        std::fs::write(&path, bytes).expect("write");
        let result = WzPackage::open(&path);
        std::fs::remove_file(path).ok();
        result
    }

    fn one_image() -> Vec<Spec<'static>> {
        vec![Spec::Image {
            name: "Mob.img",
            utf16_name: false,
            name_by_offset: false,
            payload: &[0xAB; 16],
        }]
    }

    #[test]
    fn truncated_tree_is_rejected_without_panic() {
        let bytes = build_pkg1(Some(95), KeyKind::Kms, &one_image(), "truncate");
        let header = WzHeader::parse(&mut Cursor::new(bytes.clone())).expect("header");
        let cut = (header.data_start as usize) + 3;
        let err = open_fixture("truncate", &bytes[..cut]).unwrap_err();
        assert!(matches!(err, WzError::Format(_) | WzError::Io(_)));
    }

    #[test]
    fn unknown_node_type_is_rejected() {
        let mut bytes = build_pkg1(Some(95), KeyKind::Kms, &one_image(), "type");
        let header = WzHeader::parse(&mut Cursor::new(bytes.clone())).expect("header");
        // count 1바이트 다음이 첫 엔트리의 타입이다.
        bytes[header.data_start as usize + 1] = 0x7f;
        let err = open_fixture("type", &bytes).unwrap_err();
        assert!(matches!(err, WzError::Format(_)));
    }

    #[test]
    fn absurd_entry_count_is_rejected() {
        let mut bytes = build_pkg1(Some(95), KeyKind::Kms, &one_image(), "count");
        let header = WzHeader::parse(&mut Cursor::new(bytes.clone())).expect("header");
        bytes[header.data_start as usize] = 0x7f; // 127개로 위장
        let err = open_fixture("count", &bytes).unwrap_err();
        assert!(matches!(err, WzError::Format(_)));
    }

    #[test]
    fn unknown_encver_fails_detection() {
        let mut bytes = build_pkg1(Some(95), KeyKind::Kms, &one_image(), "encver");
        let header = WzHeader::parse(&mut Cursor::new(bytes.clone())).expect("header");
        // encver의 하위 바이트를 임의값으로 바꾼다.
        bytes[header.header_size as usize] = 0x5a;
        let err = open_fixture("encver", &bytes).unwrap_err();
        assert!(matches!(err, WzError::Format(_)));
    }

    fn inverse_offset(target: u32, position: u32, header_len: u32, hash_version: u32) -> u32 {
        let mut offset = position.wrapping_sub(header_len);
        offset = !offset;
        offset = offset.wrapping_mul(hash_version);
        offset = offset.wrapping_sub(0x581C_3F6D);
        let distance = offset & 0x1F;
        (target.wrapping_sub(header_len.wrapping_mul(2))) ^ offset.rotate_left(distance)
    }

    fn header_with(data_size: i64) -> WzHeader {
        WzHeader {
            ident: IDENT_PKG1,
            file_size: 0x1000,
            data_size,
            header_size: 0x20,
            copyright: String::new(),
            data_start: 0x22,
            encver: Some(0x8e),
            encver_missing: false,
            hash1: None,
            hash2: None,
            pkg2_kmst1208: None,
            wz_version: None,
        }
    }

    #[test]
    fn offset_validation_rejects_overlap_and_out_of_range() {
        let header = header_with(0x1000);
        let calc = Pkg1OffsetCalc {
            header_len: 0x20,
            hash_version: 1,
        };
        let node = |offset: u32, size: i32, kind: u8| PreNode {
            node_type: kind,
            data_length: size,
            position: 0x40,
            hashed: inverse_offset(offset, 0x40, 0x20, 1),
        };

        // 겹치는 이미지 두 개.
        let overlapping = vec![node(0x200, 0x20, 0x04), node(0x210, 0x08, 0x04)];
        assert!(!validate_offsets(&overlapping, &header, 0x100, calc));

        // 디렉터리 영역을 벗어난 디렉터리.
        let dir_outside = vec![node(0x2000, 0, 0x03)];
        assert!(!validate_offsets(&dir_outside, &header, 0x100, calc));

        // 파일 끝을 넘는 이미지.
        let past_end = vec![node(0x0FF0, 0x20, 0x04)];
        assert!(!validate_offsets(&past_end, &header, 0x100, calc));

        // 정상: 이미지 두 개가 떨어져 있다.
        let valid = vec![node(0x200, 0x20, 0x04), node(0x220, 0x08, 0x04)];
        assert!(validate_offsets(&valid, &header, 0x100, calc));
    }

    #[test]
    fn split_merge_respects_use_split_wz() {
        let dir = std::env::temp_dir().join(format!("wcr-wz-split-opt-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("mkdir");
        let entry = build_pkg1(
            Some(95),
            KeyKind::Kms,
            &[Spec::Dir {
                name: "Entry",
                children: Vec::new(),
            }],
            "split-entry",
        );
        let part = build_pkg1(Some(95), KeyKind::Kms, &one_image(), "split-part");
        std::fs::write(dir.join("String.wz"), entry).expect("entry");
        std::fs::write(dir.join("String_000.wz"), part).expect("part");
        std::fs::write(dir.join("String.ini"), "LastWzIndex|0\r\n").expect("ini");

        // `auto_detect_ext_files`는 `base.wz` 확장용이다. 분할 병합을 끄면 조각을 읽지 않는다.
        let package = WzPackage::open_with(
            &dir.join("String.wz"),
            LoadOptions {
                use_split_wz: false,
                auto_detect_ext_files: true,
                ..LoadOptions::default()
            },
        )
        .expect("open");
        assert_eq!(package.files.len(), 1);
        assert_eq!(package.image_count, 0);

        let package = WzPackage::open(&dir.join("String.wz")).expect("open default");
        assert_eq!(package.files.len(), 2);
        assert_eq!(package.image_count, 1);

        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn base_ext_merge_skips_duplicate_names() {
        // base.wz에 이미 Map2가 있으면 같은 이름의 확장 파일을 또 붙이지 않는다.
        let base = build_pkg1(
            Some(95),
            KeyKind::Kms,
            &[
                Spec::Dir {
                    name: "Map2",
                    children: Vec::new(),
                },
                Spec::Dir {
                    name: "Map",
                    children: Vec::new(),
                },
            ],
            "dup",
        );
        let ext = build_pkg1(Some(95), KeyKind::Kms, &one_image(), "ext");
        let dir = std::env::temp_dir().join(format!("wcr-wz-dup-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("mkdir");
        std::fs::write(dir.join("base.wz"), base).expect("base");
        std::fs::write(dir.join("Map2.wz"), ext).expect("ext");

        let package = WzPackage::open_with(
            &dir.join("base.wz"),
            crate::LoadOptions {
                use_base_wz: true,
                auto_detect_ext_files: true,
                use_split_wz: true,
            },
        )
        .expect("open");
        let map2 = package
            .root
            .children
            .iter()
            .filter(|n| n.name == "Map2")
            .count();
        assert_eq!(map2, 1);

        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn split_last_index_rejects_huge_value_and_caps_warnings() {
        let dir = std::env::temp_dir().join(format!("wcr-wz-split-cap-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        std::fs::create_dir_all(&dir).expect("mkdir");
        let entry = build_pkg1(
            Some(95),
            KeyKind::Kms,
            &[Spec::Dir {
                name: "Entry",
                children: Vec::new(),
            }],
            "split-entry",
        );
        std::fs::write(dir.join("Map.wz"), &entry).expect("entry");
        std::fs::write(dir.join("Map.ini"), "LastWzIndex|2147483647\r\n").expect("ini");

        let err = WzPackage::open(&dir.join("Map.wz")).unwrap_err();
        assert!(matches!(err, WzError::Format(_)), "{err}");

        // 허용 상한(9999) 안에서 파일이 모두 없어도 경고가 상한 내로 묶여야 한다.
        std::fs::write(dir.join("Map.ini"), "LastWzIndex|9999\r\n").expect("ini");
        let pkg = WzPackage::open(&dir.join("Map.wz")).expect("capped warnings");
        assert_eq!(pkg.warnings.len(), super::MAX_WARNINGS + 1);
        assert!(pkg.warnings.last().is_some_and(|w| w.contains("생략")));

        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn split_wz_merges_matching_directories_case_insensitive_and_four_digits() {
        let dir = std::env::temp_dir().join(format!("wcr-wz-split-merge-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        std::fs::create_dir_all(&dir).expect("mkdir");

        let entry = build_pkg1(Some(95), KeyKind::Kms, &[], "entry");
        let part0 = build_pkg1(
            Some(95),
            KeyKind::Kms,
            &[Spec::Dir {
                name: "Map0",
                children: vec![Spec::Dir {
                    name: "Sub",
                    children: vec![Spec::Image {
                        name: "100.img",
                        utf16_name: false,
                        name_by_offset: false,
                        payload: &[1; 8],
                    }],
                }],
            }],
            "part0",
        );
        let part1 = build_pkg1(
            Some(95),
            KeyKind::Kms,
            &[Spec::Dir {
                name: "Map0",
                children: vec![Spec::Dir {
                    name: "Sub",
                    children: vec![Spec::Image {
                        name: "200.img",
                        utf16_name: false,
                        name_by_offset: false,
                        payload: &[2; 8],
                    }],
                }],
            }],
            "part1",
        );
        let part1000 = build_pkg1(
            Some(95),
            KeyKind::Kms,
            &[Spec::Dir {
                name: "Map0",
                children: vec![Spec::Image {
                    name: "1000.img",
                    utf16_name: false,
                    name_by_offset: false,
                    payload: &[3; 8],
                }],
            }],
            "part1000",
        );

        std::fs::write(dir.join("Map.wz"), entry).expect("entry");
        std::fs::write(dir.join("Map.INI"), "LastWzIndex|1\r\n").expect("ini");
        std::fs::write(dir.join("Map_000.wz"), part0).expect("part0");
        std::fs::write(dir.join("Map_001.WZ"), part1).expect("part1");
        std::fs::write(dir.join("Map_1000.wz"), part1000).expect("part1000");

        let pkg = WzPackage::open(&dir.join("Map.wz")).expect("open merged split");
        assert_eq!(pkg.image_count, 2);
        assert_eq!(
            pkg.root
                .children
                .iter()
                .filter(|c| c.name == "Map0")
                .count(),
            1
        );
        assert!(pkg.root.find_path("Map0/Sub/100.img").is_some());
        assert!(pkg.root.find_path("Map0/Sub/200.img").is_some());
        // 4자리 `_1000.wz`도 highest_part_index에서 인식해 경고를 남겨야 한다.
        assert!(
            pkg.warnings.iter().any(|w| w.contains("Map_1000.wz")),
            "{:?}",
            pkg.warnings
        );

        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn header_size_over_cap_is_rejected_without_allocating() {
        let mut bytes = header_bytes(&IDENT_PKG1, "", 0, None);
        let huge = super::MAX_HEADER_SIZE + 1;
        bytes[12..16].copy_from_slice(&huge.to_le_bytes());
        // 파일 길이가 충분해 보이도록 커서를 넉넉히 늘려도 header_size 상한에서 걸려야 한다.
        bytes.resize(usize::try_from(huge).expect("usize") + 16, 0);
        let err = WzHeader::parse(&mut Cursor::new(bytes)).unwrap_err();
        assert!(matches!(err, WzError::Format(_)), "{err}");
    }

    #[test]
    fn pkg2_read_dir_tree_checks_budget_before_allocating() {
        use super::MAX_NODES;
        use crate::pkg2::{HEADER_LEN, Kmst1208Keys, build_header};

        let hash1 = 0x0123_4567_89AB_CDEF_u64;
        let keys = Kmst1208Keys::new(hash1, crate::pkg2::hash_version_1208(), HEADER_LEN as u32);
        // `budget`보다 큰 count(= MAX_NODES + 1)를 넣고 파일 크기를 충분히 크게 가장한다.
        let count = (MAX_NODES + 1) as u64;
        let mut encoded = Vec::new();
        let enc_count = keys.encode_entry_count(count);
        encoded.push(0x80);
        encoded.extend_from_slice(&enc_count.to_le_bytes());

        // Sparse-like file: count * 8 + HEADER_LEN 바이트 크기만 맞춰도 `budget` 검사에서 즉시 거부되어야 한다.
        let dir = std::env::temp_dir().join(format!("wcr-wz-pkg2-budget-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("mkdir");
        let path = dir.join("Budget.wz");
        let total_size = HEADER_LEN as u64 + count * 8 + 64;
        let header = build_header(
            hash1,
            u32::try_from(total_size - HEADER_LEN as u64).expect("u32"),
        );
        {
            use std::io::{Seek, SeekFrom, Write};
            let mut file = std::fs::File::create(&path).expect("create");
            file.write_all(&header).expect("hdr");
            file.write_all(&encoded).expect("cnt");
            file.seek(SeekFrom::Start(total_size - 1)).expect("seek");
            file.write_all(&[0]).expect("end");
        }

        let err = WzPackage::open(&path).unwrap_err();
        assert!(matches!(err, WzError::Format(_)), "{err}");
        assert!(err.to_string().contains("노드 상한"), "{err}");

        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn pkg1_0x02_only_tree_detects_kms_and_gms_keys() {
        for key in [KeyKind::Kms, KeyKind::Gms] {
            let bytes = build_pkg1(
                Some(95),
                key,
                &[Spec::Image {
                    name: "OnlyOffset.img",
                    utf16_name: false,
                    name_by_offset: true,
                    payload: &[0x42; 8],
                }],
                "only-0x02",
            );
            let pkg = open_fixture(&format!("only02-{key:?}"), &bytes).expect("open 0x02 only");
            assert_eq!(pkg.key_kind, key);
            assert!(pkg.root.find("OnlyOffset.img").is_some());
        }
    }

    #[test]
    fn compute_pkg1_hash_version_matches_decimal_string_formula() {
        for v in [0, 1, 95, 777, 1208, 32767, -1, i32::MAX, i32::MIN] {
            let mut expected = 0_u32;
            for ch in v.to_string().chars() {
                expected = expected.wrapping_shl(5);
                expected = expected.wrapping_add((ch as u32).wrapping_add(1));
            }
            assert_eq!(compute_pkg1_hash_version(v), expected, "v={v}");
        }
    }
}
