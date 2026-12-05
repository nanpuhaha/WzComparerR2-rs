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

/// PKG2 랜덤 헤더 프로파일(KMST1201~1206).
///
/// 이 형식은 `PKG1`/`PKG2` 식별자 대신 **난수 헤더**를 쓰고, 파일 크기에서 헤더 크기를 뺀 값이
/// 헤더 안의 여러 위치에 흩어진 4바이트(마스킹될 수 있다)와 같아야 한다. 원본
/// `Wz_File.TryReadPkg2*Header`가 같은 방식으로 후보를 좁힌다.
///
/// 구현된 KMST1208은 [`crate::pkg2`]가 판정하므로 여기서는 **나머지 형식의 진단용 식별**만 한다
/// (읽을 수 없는 형식을 "알 수 없는 식별자"보다 정확히 설명하기 위해서다).
struct Pkg2RandomProfile {
    name: &'static str,
    header_len: u64,
    data_size_offsets: [usize; 4],
    mask: Pkg2Mask,
}

/// dataSize 필드 마스크 종류.
#[derive(Clone, Copy)]
enum Pkg2Mask {
    /// 마스크 없음.
    None,
    /// `0x5A - 0x65 * offset`(KMST1206).
    Plain,
}

const PKG2_RANDOM_PROFILES: &[Pkg2RandomProfile] = &[
    Pkg2RandomProfile {
        name: "KMST1206",
        header_len: 353,
        data_size_offsets: [0x27, 0x32, 0x1E, 0x12F],
        mask: Pkg2Mask::Plain,
    },
    Pkg2RandomProfile {
        name: "KMST1205",
        header_len: 163,
        data_size_offsets: [0x08, 0x8F, 0x3F, 0x63],
        mask: Pkg2Mask::None,
    },
    Pkg2RandomProfile {
        name: "KMST1204",
        header_len: 200,
        data_size_offsets: [0x14, 0xB0, 0xB6, 0xB7],
        mask: Pkg2Mask::None,
    },
    Pkg2RandomProfile {
        name: "KMST1202",
        header_len: 150,
        data_size_offsets: [0x12, 0x09, 0x02, 0x95],
        mask: Pkg2Mask::None,
    },
    Pkg2RandomProfile {
        name: "KMST1201",
        header_len: 68,
        data_size_offsets: [0x15, 0x19, 0x39, 0x41],
        mask: Pkg2Mask::None,
    },
];

/// 머리말 고정부 크기(식별자 4 + dataSize 8 + headerSize 4).
const HEADER_FIXED_SIZE: usize = 16;
/// PKG2 엔트리 하나의 최소 바이트(타입 1 + 이름 길이 2 + 길이 1 + 오프셋 4).
const MIN_ENTRY_BYTES_PKG2: u64 = 8;
/// 디렉터리 중첩 상한(손상 파일의 재귀 폭주 방어).
const MAX_DEPTH: usize = 64;
/// 한 파일에서 읽을 노드 수 상한(손상 파일 방어).
const MAX_NODES: usize = 4_000_000;
/// 디렉터리 하나의 엔트리 수 상한(각 엔트리는 최소 7바이트).
const MIN_ENTRY_BYTES: u64 = 7;

/// WZ 패키지 형식.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PackageKind {
    /// 구형 PKG1(AES 키 스트림 + IV).
    Pkg1,
    /// 신형 PKG2(해시 기반 키, 프로파일 필요).
    Pkg2,
}

/// WZ 파일 머리말.
///
/// 레이아웃(PKG1): `ident[4] | dataSize i64 | headerSize i32 | copyright[headerSize-16]`
/// 뒤에 `encver u16`(없을 수 있음). PKG2는 저작권 뒤에 `hash1 u32 | hash2 u32`가 붙는다.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WzHeader {
    /// 4바이트 식별자(`PKG1`/`PKG2`).
    pub ident: [u8; 4],
    /// 실제 파일 크기(바이트).
    pub file_size: u64,
    /// 머리말에 기록된 데이터 크기.
    pub data_size: i64,
    /// 머리말 크기(저작권 문자열 끝의 절대 오프셋).
    pub header_size: i32,
    /// 저작권 문자열.
    pub copyright: String,
    /// 노드 데이터가 시작하는 절대 오프셋.
    pub data_start: u64,
    /// PKG1의 암호화 버전 원값(2바이트 중 하위 바이트만 의미가 있다).
    pub encver: Option<u16>,
    /// `encver` 2바이트가 제거된 파일인가(`Wz_Capabilities.EncverMissing`).
    pub encver_missing: bool,
    /// PKG2 해시 1.
    pub hash1: Option<u32>,
    /// PKG2 해시 2.
    pub hash2: Option<u32>,
    /// PKG2 KMST1208로 판정됐으면 그 프로파일 정보(식별자 없는 383바이트 난수 헤더).
    pub pkg2_kmst1208: Option<Kmst1208>,
    /// 판별된 wz 버전([`WzPackage::open_with`]가 채운다).
    pub wz_version: Option<i32>,
}

impl WzHeader {
    /// 식별자로 패키지 형식을 판별한다. 알 수 없으면 `None`.
    #[must_use]
    pub fn kind(&self) -> Option<PackageKind> {
        if self.ident == IDENT_PKG1 {
            Some(PackageKind::Pkg1)
        } else if self.ident == IDENT_PKG2 {
            Some(PackageKind::Pkg2)
        } else {
            None
        }
    }

    /// 파일을 열어 머리말만 읽는다(디렉터리는 읽지 않는다).
    ///
    /// # Errors
    ///
    /// 파일을 열 수 없거나 머리말이 규격과 다르면 실패한다.
    pub fn read_from_path(path: &Path) -> Result<Self> {
        let mut file = File::open(path)?;
        Self::parse(&mut file)
    }

    /// 스트림에서 머리말을 읽는다. 스트림 길이는 직접 구한다.
    ///
    /// # Errors
    ///
    /// 길이가 짧거나, 식별자가 다르거나, 크기 필드가 비정상이면 실패한다.
    pub fn parse(reader: &mut (impl Read + Seek)) -> Result<Self> {
        let file_size = reader.seek(SeekFrom::End(0))?;
        reader.seek(SeekFrom::Start(0))?;

        if file_size < HEADER_FIXED_SIZE as u64 {
            return Err(WzError::Format(format!(
                "파일이 너무 짧다: {file_size}바이트"
            )));
        }

        let mut ident = [0_u8; 4];
        reader.read_exact(&mut ident)?;

        if ident != IDENT_PKG1 && ident != IDENT_PKG2 {
            // 식별자가 없는 PKG2 KMST1208(383바이트 난수 헤더)인지 먼저 본다.
            if file_size >= pkg2::HEADER_LEN as u64 {
                let mut buffer = [0_u8; pkg2::HEADER_LEN];
                reader.seek(SeekFrom::Start(0))?;
                reader.read_exact(&mut buffer)?;
                if let Some(info) = pkg2::parse_header(&buffer, file_size) {
                    return Ok(Self {
                        ident: IDENT_PKG2,
                        file_size,
                        data_size: i64::from(info.data_size),
                        header_size: pkg2::HEADER_LEN as i32,
                        copyright: String::new(),
                        data_start: pkg2::HEADER_LEN as u64,
                        encver: None,
                        encver_missing: false,
                        hash1: Some(info.hash1 as u32),
                        hash2: Some(info.hash2 as u32),
                        pkg2_kmst1208: Some(info),
                        wz_version: Some(pkg2::WZ_VERSION),
                    });
                }
            }
            if let Some(profile) = detect_pkg2_random_header(reader, file_size)? {
                return Err(WzError::Unsupported(format!(
                    "PKG2 랜덤 헤더({} 프로파일, {}바이트)로 보인다 — 이 프로파일은 아직 구현하지 않았다(KMST1208만 지원)",
                    profile.name, profile.header_len
                )));
            }
            return Err(WzError::Format(format!(
                "알 수 없는 식별자: {:?} (PKG1/PKG2/KMST1208만 지원)",
                String::from_utf8_lossy(&ident)
            )));
        }

        let data_size = read_i64(reader)?;
        if data_size < 0 {
            return Err(WzError::Format(format!("dataSize가 음수다: {data_size}")));
        }

        let header_size = read_i32(reader)?;
        if header_size < HEADER_FIXED_SIZE as i32 || header_size as u64 > file_size {
            return Err(WzError::Format(format!(
                "headerSize가 비정상이다: {header_size}"
            )));
        }

        let copyright_len = (header_size as usize) - HEADER_FIXED_SIZE;
        let mut copyright = vec![0_u8; copyright_len];
        reader.read_exact(&mut copyright)?;
        let copyright = String::from_utf8_lossy(&copyright).into_owned();

        let mut header = Self {
            ident,
            file_size,
            data_size,
            header_size,
            copyright,
            data_start: 0,
            encver: None,
            encver_missing: false,
            hash1: None,
            hash2: None,
            pkg2_kmst1208: None,
            wz_version: None,
        };

        if ident == IDENT_PKG1 {
            header.read_pkg1_tail(reader)?;
        } else {
            header.read_pkg2_tail(reader)?;
        }

        Ok(header)
    }

    /// PKG1: `encver` 2바이트 추정과 데이터 시작 오프셋.
    fn read_pkg1_tail(&mut self, reader: &mut (impl Read + Seek)) -> Result<()> {
        let header_start = self.header_size as u64;
        let mut encver = None;
        let mut missing = false;

        if self.data_size >= 2 {
            reader.seek(SeekFrom::Start(header_start))?;
            let raw = u16::from_le_bytes(read_array::<2>(reader)?);
            encver = Some(raw);
            if raw > 0xff {
                // 암호화 버전은 1바이트여야 한다. 첫 2바이트가 더 크면 encver가 없다.
                missing = true;
            } else if raw == 0x80 {
                // 데이터 첫 필드가 압축 정수(속성 수)일 수 있다. 그 값이 256의 배수면
                // `80 00 xx xx xx`로 시작해 우연히 encver처럼 보인다(KMST1132 이후).
                if self.data_size >= 5 {
                    reader.seek(SeekFrom::Start(header_start))?;
                    let mut first = [0_u8; 1];
                    reader.read_exact(&mut first)?;
                    let count = if first[0] as i8 == -128 {
                        read_i32(reader)?
                    } else {
                        i32::from(first[0] as i8)
                    };
                    if count > 0 && (count & 0xff) == 0 && count <= 0xffff {
                        missing = true;
                    }
                }
            }
        } else {
            missing = true;
        }

        self.encver = encver;
        self.encver_missing = missing;
        self.data_start = header_start + if missing { 0 } else { 2 };
        if self.data_start > self.file_size {
            return Err(WzError::Format(
                "PKG1 데이터 시작이 파일 끝을 넘는다".to_owned(),
            ));
        }
        Ok(())
    }

    /// PKG2: 해시 2개와 데이터 시작 오프셋.
    fn read_pkg2_tail(&mut self, reader: &mut (impl Read + Seek)) -> Result<()> {
        reader.seek(SeekFrom::Start(self.header_size as u64))?;
        let hash1 = read_u32(reader)?;
        let hash2 = read_u32(reader)?;
        self.hash1 = Some(hash1);
        self.hash2 = Some(hash2);
        self.data_start = self.header_size as u64 + 8;
        if self.data_start > self.file_size {
            return Err(WzError::Format(
                "PKG2 데이터 시작이 파일 끝을 넘는다".to_owned(),
            ));
        }
        Ok(())
    }
}

/// PKG2 랜덤 헤더(KMST1201~1208)를 식별한다.
///
/// `dataSize == fileSize - headerLen` 조건을 만족하는 첫 프로파일을 돌려준다. 원본도 이 조건으로
/// 후보를 좁히고(추가로 hash2 검증), 실패하면 다음 후보로 넘어간다. 여기서는 **읽을 수 없는 형식을
/// 정확히 설명하기 위해서만** 쓰고, 트리 파싱에는 쓰지 않는다.
fn detect_pkg2_random_header(
    reader: &mut (impl Read + Seek),
    file_size: u64,
) -> Result<Option<&'static Pkg2RandomProfile>> {
    let mut buffer = Vec::new();
    for profile in PKG2_RANDOM_PROFILES {
        if file_size <= profile.header_len {
            continue;
        }
        let expected = file_size - profile.header_len;
        if expected > u64::from(u32::MAX) {
            continue;
        }
        let max_offset = profile.data_size_offsets.iter().copied().max().unwrap_or(0);
        let need = max_offset + 1;
        if buffer.len() < need {
            buffer = vec![0_u8; need];
            reader.seek(SeekFrom::Start(0))?;
            if reader.read_exact(&mut buffer).is_err() {
                continue;
            }
        }
        let mut gathered = [0_u8; 4];
        for (index, offset) in profile.data_size_offsets.iter().enumerate() {
            let Some(byte) = buffer.get(*offset) else {
                return Ok(None);
            };
            gathered[index] = *byte;
        }
        let mut value = u32::from_le_bytes(gathered);
        if let Some(mask) = mask_bytes(profile.mask, profile.data_size_offsets) {
            value ^= u32::from_le_bytes(mask);
        }
        if u64::from(value) == expected {
            return Ok(Some(profile));
        }
    }
    Ok(None)
}

fn mask_bytes(kind: Pkg2Mask, offsets: [usize; 4]) -> Option<[u8; 4]> {
    let mut mask = [0_u8; 4];
    for (index, offset) in offsets.iter().enumerate() {
        let offset = *offset as u32;
        mask[index] = match kind {
            Pkg2Mask::None => return None,
            Pkg2Mask::Plain => 0x5A_u8.wrapping_sub(0x65_u8.wrapping_mul(offset as u8)),
        };
    }
    Some(mask)
}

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

    /// `<이름>.ini` + `<이름>_000.wz`… 분할 세트를 병합한다.
    ///
    /// 엔트리 파일에 이미지가 있으면 분할 세트가 아니므로 아무 것도 하지 않는다
    /// (원본 `IsKMST1125WzFormat`과 같은 판단).
    fn merge_split_wz(&mut self, path: &Path, file_name: &str) -> Result<()> {
        if self.image_count > 0 {
            // 이미지가 있으면 분할 세트가 아니다(원본 `IsKMST1125WzFormat`과 같은 판단).
            return Ok(());
        }

        let Some(folder) = path.parent() else {
            return Ok(());
        };
        let stem = path
            .file_stem()
            .map(|stem| stem.to_string_lossy().into_owned())
            .unwrap_or_else(|| file_name.to_owned());
        let ini_path = folder.join(format!("{stem}.ini"));
        if !ini_path.is_file() {
            return Ok(());
        }

        let Some(last_index) = split_last_index(&ini_path, folder, &stem) else {
            return Ok(());
        };

        // ini가 실제 조각보다 작으면(추출본을 일부만 옮긴 경우) 그대로 병합하되 알린다.
        // 원본 `LoadWzFolder`는 ini를 그대로 믿으므로 동작을 바꾸지 않고 진단만 남긴다.
        if let Some(highest) = highest_part_index(folder, &stem)
            && highest > last_index
        {
            self.warnings.push(format!(
                "{stem}.ini의 LastWzIndex({last_index})보다 뒤 번호의 조각이 있다({stem}_{highest:03}.wz) — 병합하지 않았다"
            ));
        }

        for index in 0..=last_index {
            let part_path = folder.join(format!("{stem}_{index:03}.wz"));
            if !part_path.is_file() {
                self.warnings.push(format!(
                    "분할 WZ {}를 건너뛰었다: 파일이 없다",
                    part_path.display()
                ));
                continue;
            }
            self.merge_companion_file(&part_path)?;
        }
        Ok(())
    }

    /// 분할 세트의 조각 파일 하나를 합병한다(루트 자식을 이어 붙이고 파일 색인을 다시 매긴다).
    fn merge_companion_file(&mut self, path: &Path) -> Result<()> {
        let index = u16::try_from(self.files.len())
            .map_err(|_| WzError::Format("병합한 파일이 65535개를 넘는다".to_owned()))?;
        let header = WzHeader::read_from_path(path)?;
        if !is_supported_kind(&header) {
            self.warnings.push(format!(
                "{}를 건너뛰었다: 지원하지 않는 형식이다",
                path.display()
            ));
            return Ok(());
        }
        let opened = open_file(path, header, index)?;
        for child in opened.root.children {
            self.root.push(child);
        }
        self.image_count += opened.image_count;
        self.files.push(WzSourceFile {
            path: path.to_path_buf(),
            header: opened.header,
            key_kind: opened.key_kind,
            image_count: opened.image_count,
        });
        Ok(())
    }

    /// `base.wz`의 최상위 영문 디렉터리에 확장 WZ(`Map2.wz`, `Map001.wz`…)를 병합한다.
    fn merge_base_wz(&mut self, path: &Path) -> Result<()> {
        let is_base = path
            .file_name()
            .is_some_and(|name| name.to_string_lossy().eq_ignore_ascii_case("base.wz"));
        if !is_base {
            return Ok(());
        }

        let folder = path
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .to_path_buf();
        let dir_names: Vec<String> = self
            .root
            .children
            .iter()
            .filter(|node| node.value.is_directory())
            .filter(|node| {
                !node.name.is_empty() && node.name.chars().all(|ch| ch.is_ascii_alphabetic())
            })
            .map(|node| node.name.clone())
            .collect();

        for dir_name in dir_names {
            let mut ext_names = Vec::new();
            // Map2.wz, Map3.wz, … (원본 1차 규칙)
            for index in 2..=1000 {
                let candidate = folder.join(format!("{dir_name}{index}.wz"));
                if !candidate.is_file() {
                    break;
                }
                ext_names.push(format!("{dir_name}{index}"));
            }
            // Map001.wz, Map002.wz, … (KMST1058 규칙)
            for index in 1..=1000 {
                let candidate = folder.join(format!("{dir_name}{index:03}.wz"));
                if !candidate.is_file() {
                    break;
                }
                ext_names.push(format!("{dir_name}{index:03}"));
            }

            for ext_name in ext_names {
                if self
                    .root
                    .children
                    .iter()
                    .any(|child| child.name.eq_ignore_ascii_case(&ext_name))
                {
                    continue;
                }
                let ext_path = folder.join(format!("{ext_name}.wz"));
                let index = match u16::try_from(self.files.len()) {
                    Ok(index) => index,
                    Err(_) => {
                        self.warnings
                            .push("병합한 파일이 65535개를 넘어 확장 WZ를 건너뛰었다".to_owned());
                        continue;
                    }
                };
                let header = match WzHeader::read_from_path(&ext_path) {
                    Ok(header) => header,
                    Err(err) => {
                        self.warnings.push(format!(
                            "확장 WZ {}를 건너뛰었다: {err}",
                            ext_path.display()
                        ));
                        continue;
                    }
                };
                if !is_supported_kind(&header) {
                    self.warnings.push(format!(
                        "확장 WZ {}를 건너뛰었다: 지원하지 않는 형식이다",
                        ext_path.display()
                    ));
                    continue;
                }
                match open_file(&ext_path, header, index) {
                    Ok(ext) => {
                        let mut node = WzNode::directory(ext_name);
                        for child in ext.root.children {
                            node.push(child);
                        }
                        self.image_count += ext.image_count;
                        self.files.push(WzSourceFile {
                            path: ext_path,
                            header: ext.header,
                            key_kind: ext.key_kind,
                            image_count: ext.image_count,
                        });
                        self.root.push(node);
                    }
                    Err(err) => self.warnings.push(format!(
                        "확장 WZ {}를 건너뛰었다: {err}",
                        ext_path.display()
                    )),
                }
            }
        }

        Ok(())
    }
}

/// 폴더에 있는 `<이름>_NNN.wz` 조각 중 가장 큰 번호.
fn highest_part_index(folder: &Path, stem: &str) -> Option<i32> {
    let mut highest = None;
    let entries = std::fs::read_dir(folder).ok()?;
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let Some(rest) = name.strip_prefix(stem) else {
            continue;
        };
        let Some(number) = rest.strip_suffix(".wz") else {
            continue;
        };
        let Some(digits) = number.strip_prefix('_') else {
            continue;
        };
        if digits.len() != 3 || !digits.chars().all(|ch| ch.is_ascii_digit()) {
            continue;
        }
        if let Ok(index) = digits.parse::<i32>() {
            highest = Some(highest.map_or(index, |current: i32| current.max(index)));
        }
    }
    highest
}

/// `<이름>.ini`의 `LastWzIndex`를 읽는다. 없으면 파일 존재로 추정한다(원본 폴백).
fn split_last_index(ini_path: &Path, folder: &Path, stem: &str) -> Option<i32> {
    if let Ok(text) = std::fs::read_to_string(ini_path) {
        for line in text.lines() {
            let mut columns = line.split('|');
            let key = columns.next().unwrap_or_default().trim();
            let value = columns.next().unwrap_or_default().trim();
            if key.eq_ignore_ascii_case("LastWzIndex")
                && let Ok(index) = value.parse::<i32>()
                && index >= 0
            {
                return Some(index);
            }
        }
    }
    let mut last = None;
    for index in 0..1000_i32 {
        if !folder.join(format!("{stem}_{index:03}.wz")).is_file() {
            break;
        }
        last = Some(index);
    }
    last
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

/// PKG2 KMST1208 파일 하나를 열어 트리를 만든다.
///
/// 디렉터리의 모든 필드가 위치 의존 키로 암호화되어 있다([`crate::pkg2`]). 이미지 본문의 키는
/// 파일마다 다를 수 있어 여기서는 [`KeyKind::Unknown`]으로 두고, 이미지를 열 때 판별한다
/// (원본 `Wz_Image.TryDetectEnc`와 같은 BMS→KMS→GMS 순서).
fn open_pkg2_file(path: &Path, header: WzHeader, file_index: u16) -> Result<OpenedTree> {
    let profile = header.pkg2_kmst1208.ok_or_else(|| {
        WzError::Unsupported(format!("{}: PKG2 KMST1208 헤더가 없다", path.display()))
    })?;
    let keys = Kmst1208Keys::from_header(&profile);

    let mut file = File::open(path)?;
    let mut cursor = DirCursor::new(&mut file, header.data_start, header.file_size);
    let name = path.file_name().map_or_else(
        || "WZ".to_owned(),
        |name| name.to_string_lossy().into_owned(),
    );
    let mut root = WzNode::directory(name);
    let mut image_count = 0;
    let mut budget = MAX_NODES;
    read_dir_tree_pkg2(
        &mut cursor,
        &mut root,
        &keys,
        file_index,
        0,
        &mut budget,
        &mut image_count,
    )?;

    Ok(OpenedTree {
        header,
        root,
        key_kind: KeyKind::Unknown,
        image_count,
    })
}

/// PKG2 KMST1208 디렉터리 블록 하나를 읽는다.
///
/// 원본 `Wz_File.ReadDirTreePkg2` + `Pkg2DirTreeReadRule1208`:
///
/// * 엔트리 수: 64비트 암축 정수 → 키로 복호(엔트리 순서는 필드 순서 `타입→체크섬→이름→길이`).
/// * 모든 오프셋 필드를 다 읽은 **뒤에** 엔트리와 짝을 맺는다(짝은 **거꾸로** — `ReverseOffsetOrder`).
/// * 이미지 노드는 먼저 붙이고, 디렉터리는 그 뒤에 재귀한다(원본 `GetDirTree`와 같은 순서).
fn read_dir_tree_pkg2(
    cursor: &mut DirCursor<'_>,
    parent: &mut WzNode,
    keys: &Kmst1208Keys,
    file_index: u16,
    depth: usize,
    budget: &mut usize,
    image_count: &mut usize,
) -> Result<()> {
    if depth > MAX_DEPTH {
        return Err(WzError::Format(format!(
            "디렉터리 중첩이 상한({MAX_DEPTH})을 넘는다"
        )));
    }

    let encrypted_count = cursor.read_compressed_i64()?;
    let count = keys.decrypt_entry_count(encrypted_count)?;
    if count as u64 > cursor.remaining() / MIN_ENTRY_BYTES_PKG2 + 1 {
        return Err(WzError::Format(format!(
            "PKG2 디렉터리 엔트리 수가 남은 데이터와 맞지 않는다: {count} (위치 {:#x}, 남은 {}바이트)",
            cursor.absolute(),
            cursor.remaining()
        )));
    }

    let mut entries: Vec<Pkg2Entry> = Vec::with_capacity(count);
    for _ in 0..count {
        *budget = budget
            .checked_sub(1)
            .ok_or_else(|| WzError::Format("노드 수가 상한을 넘는다".to_owned()))?;

        let type_position = position_u32(cursor)?;
        let encrypted_type = cursor.read_u8()?;
        let node_type = keys.decrypt_node_type(type_position, encrypted_type);
        if node_type != 0x03 && node_type != 0x04 {
            return Err(WzError::Format(format!(
                "PKG2 디렉터리에 알 수 없는 노드 타입이 있다: {node_type:#04x} (위치 {type_position:#x})"
            )));
        }

        let checksum_position = position_u32(cursor)?;
        let encrypted_checksum = cursor.read_compressed_i32()?;
        let checksum = keys.decrypt_field(checksum_position, encrypted_checksum);

        let name = read_pkg2_name(cursor, keys)?;

        let size_position = position_u32(cursor)?;
        let encrypted_size = cursor.read_compressed_i32()?;
        let size = keys.decrypt_field(size_position, encrypted_size);

        entries.push(Pkg2Entry {
            node_type,
            name,
            size,
            checksum,
        });
    }

    // 오프셋 필드는 엔트리 뒤에 몰려 있고, 엔트리와 **거꾸로** 짝지어진다(원본 1208 규칙).
    let mut offsets: Vec<(u32, u32)> = Vec::with_capacity(count);
    for _ in 0..count {
        let position = position_u32(cursor)?;
        let hashed = cursor.read_u32()?;
        offsets.push((position, hashed));
    }

    let mut directories: Vec<Pkg2Entry> = Vec::new();
    for (index, entry) in entries.into_iter().enumerate() {
        let Some(&(position, hashed)) = offsets.get(count - 1 - index) else {
            return Err(WzError::Format(
                "PKG2 오프셋 배열과 엔트리 수가 맞지 않는다".to_owned(),
            ));
        };
        let offset = keys.image_offset(position, hashed);
        if entry.node_type == 0x04 {
            // 오프셋 필드의 **절대** 파일 위치를 남긴다(PKG1과 같은 의미).
            let hashed_offset_position = u32::try_from(cursor.start() + u64::from(position))
                .map_err(|_| WzError::Format("디렉터리 위치가 4GB를 넘는다".to_owned()))?;
            parent.push(WzNode::new(
                entry.name,
                WzValue::Image(WzImageRef {
                    offset,
                    size: entry.size,
                    checksum: entry.checksum,
                    hashed_offset: hashed,
                    hashed_offset_position,
                    file_index,
                }),
            ));
            *image_count += 1;
        } else {
            directories.push(entry);
        }
    }

    for directory in directories {
        parent.push(WzNode::directory(directory.name));
        let index = parent.children.len() - 1;
        read_dir_tree_pkg2(
            cursor,
            &mut parent.children[index],
            keys,
            file_index,
            depth + 1,
            budget,
            image_count,
        )?;
    }

    Ok(())
}

/// PKG2 디렉터리 엔트리 하나(오프셋은 뒤에서 짝을 맞춘다).
#[derive(Debug)]
struct Pkg2Entry {
    node_type: u8,
    name: String,
    size: i32,
    checksum: i32,
}

/// 원본 `WzBinaryReader.ReadPkg2DirStringV2`: 16비트 길이(음수 = UTF-16 문자 수) + 암호화된 문자.
fn read_pkg2_name(cursor: &mut DirCursor<'_>, keys: &Kmst1208Keys) -> Result<String> {
    let position = position_u32(cursor)?;
    let raw_length = cursor.read_i16()?;
    if raw_length > 0 {
        return Err(WzError::Format(format!(
            "PKG2 디렉터리 이름 길이가 양수다: {raw_length} (위치 {position:#x})"
        )));
    }
    let count = i32::from(raw_length).unsigned_abs();
    let byte_len = u64::from(count) * 2;
    let mut bytes = cursor.read_bytes(byte_len)?;
    keys.decrypt_name(position, &mut bytes);

    let units: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u16::from_le_bytes(*pair))
        .collect();
    Ok(String::from_utf16_lossy(&units))
}

fn position_u32(cursor: &DirCursor<'_>) -> Result<u32> {
    u32::try_from(cursor.position())
        .map_err(|_| WzError::Format("디렉터리 위치가 4GB를 넘는다".to_owned()))
}

/// PKG1 파일 하나를 열어 트리를 만든다(이미지 노드에는 `file_index`를 새긴다).
fn open_pkg1_file(path: &Path, mut header: WzHeader, file_index: u16) -> Result<OpenedTree> {
    let mut file = File::open(path)?;
    let pre = pre_read(&mut file, header.data_start, header.file_size)?;

    let key_kind = match &pre.first_string {
        Some((raw, encoding)) => detect_key_kind(raw, *encoding).ok_or_else(|| {
            WzError::Crypto(format!(
                "{}: 디렉터리 문자열 키를 판별하지 못했다 (첫 문자열 {}바이트, {encoding:?})",
                path.display(),
                raw.len()
            ))
        })?,
        None => KeyKind::Unknown,
    };

    let mut cipher = match key_kind {
        KeyKind::Unknown => DirCipher::Identity,
        other => DirCipher::for_kind(other)?,
    };

    let (wz_version, hash_version) = detect_version_and_hash(&header, &pre)?;
    let header_len = header.header_size as u32;
    let calc = Pkg1OffsetCalc {
        header_len,
        hash_version,
    };
    header.wz_version = Some(wz_version);

    let mut file = File::open(path)?;
    let mut cursor = DirCursor::new(&mut file, header.data_start, header.file_size);
    let name = path.file_name().map_or_else(
        || "WZ".to_owned(),
        |name| name.to_string_lossy().into_owned(),
    );
    let mut root = WzNode::directory(name);
    let mut image_count = 0;
    let mut budget = MAX_NODES;
    read_dir_tree(
        &mut cursor,
        &mut root,
        &mut cipher,
        calc,
        header.encver_missing,
        file_index,
        0,
        &mut budget,
        &mut image_count,
    )?;

    Ok(OpenedTree {
        header,
        root,
        key_kind,
        image_count,
    })
}

/// PKG1 이미지 오프셋 계산(`Pkg1OffsetCalc`).
#[derive(Debug, Clone, Copy)]
struct Pkg1OffsetCalc {
    header_len: u32,
    hash_version: u32,
}

impl Pkg1OffsetCalc {
    /// 해시된 오프셋을 실제 파일 오프셋으로 바꾼다(원본과 같은 32비트 래핑 연산).
    fn calc(&self, file_position: u32, hashed_offset: u32) -> u32 {
        let mut offset = file_position.wrapping_sub(self.header_len);
        offset = !offset;
        offset = offset.wrapping_mul(self.hash_version);
        offset = offset.wrapping_sub(0x581C_3F6D);
        let distance = offset & 0x1F;
        let rotated = offset.rotate_left(distance);
        (rotated ^ hashed_offset).wrapping_add(self.header_len.wrapping_mul(2))
    }
}

/// 원본 `WzVersionHasher.ComputePkg1HashVersion`.
pub(crate) fn compute_pkg1_hash_version(version: i32) -> u32 {
    let mut sum = 0_u32;
    for ch in version.to_string().chars() {
        sum = sum.wrapping_shl(5);
        sum = sum.wrapping_add((ch as u32).wrapping_add(1));
    }
    sum
}

/// 원본 `Pkg1VersionIterator.CalcEncryptedVersion`.
pub(crate) fn encrypted_version_byte(hash_version: u32) -> u8 {
    let mut value = 0xff_u8;
    for shift in [24, 16, 8, 0] {
        value ^= ((hash_version >> shift) & 0xff) as u8;
    }
    value
}

/// encver에 맞는 wz 버전 후보(오름차순).
fn version_candidates(encver: u8) -> Vec<i32> {
    (0..=0x7fff)
        .filter(|version| encrypted_version_byte(compute_pkg1_hash_version(*version)) == encver)
        .collect()
}

/// 오프셋 검증을 통과하는 첫 후보의 (wz 버전, 해시 버전)을 고른다.
///
/// 원본 `WzFormatDetector`는 encver와 일치하는 버전들을 오름차순으로 시도하며,
/// 각 후보의 이미지 오프셋이 파일 범위·디렉터리 경계·상호 비겹침을 만족하는지 본다.
fn detect_version_and_hash(header: &WzHeader, pre: &PreRead) -> Result<(i32, u32)> {
    if header.encver_missing {
        return Ok((777, compute_pkg1_hash_version(777)));
    }

    let encver = header
        .encver
        .ok_or_else(|| WzError::Format("PKG1 encver가 없다".to_owned()))? as u8;
    let candidates = version_candidates(encver);
    if candidates.is_empty() {
        return Err(WzError::Format(format!(
            "encver {encver:#04x}에 해당하는 wz 버전을 찾지 못했다"
        )));
    }

    for version in candidates {
        let hash_version = compute_pkg1_hash_version(version);
        let calc = Pkg1OffsetCalc {
            header_len: header.header_size as u32,
            hash_version,
        };
        if pre.nodes.is_empty() || validate_offsets(&pre.nodes, header, pre.dir_end, calc) {
            return Ok((version, hash_version));
        }
    }

    Err(WzError::Format(
        "PKG1 이미지 오프셋 검증을 통과하는 버전이 없다(손상된 파일일 수 있다)".to_owned(),
    ))
}

/// 원본 `WzFormatDetector.ValidateOffsets`의 PKG1 부분.
fn validate_offsets(
    nodes: &[PreNode],
    header: &WzHeader,
    dir_end: u64,
    calc: Pkg1OffsetCalc,
) -> bool {
    let file_len = header.file_size;
    let dir_start = header.data_start;
    let mut ranges: Vec<(u64, u64)> = Vec::new();

    for node in nodes {
        let offset = u64::from(calc.calc(node.position, node.hashed));
        match node.node_type {
            0x02 | 0x04 => {
                if node.data_length < 0 {
                    return false;
                }
                let length = node.data_length as u64;
                if offset < dir_end || offset.saturating_add(length) > file_len {
                    return false;
                }
                ranges.push((offset, offset.saturating_add(length)));
            }
            0x03 => {
                if offset < dir_start || offset.saturating_add(1) > dir_end {
                    return false;
                }
                ranges.push((offset, offset.saturating_add(1)));
            }
            _ => return false,
        }
    }

    ranges.sort_unstable();
    ranges.windows(2).all(|pair| pair[0].1 <= pair[1].0)
}

/// 디렉터리 구조 사전 읽기 결과(복호 없이).
#[derive(Debug)]
struct PreRead {
    nodes: Vec<PreNode>,
    first_string: Option<(Vec<u8>, StringEncoding)>,
    dir_end: u64,
}

/// 사전 읽기에서 기록하는 엔트리 하나.
#[derive(Debug)]
struct PreNode {
    node_type: u8,
    data_length: i32,
    position: u32,
    hashed: u32,
}

fn pre_read(file: &mut File, dir_start: u64, file_len: u64) -> Result<PreRead> {
    let mut cursor = DirCursor::new(file, dir_start, file_len);
    let mut result = PreRead {
        nodes: Vec::new(),
        first_string: None,
        dir_end: dir_start,
    };
    let mut budget = MAX_NODES;
    pre_read_tree(&mut cursor, &mut result, 0, &mut budget)?;
    result.dir_end = cursor.absolute();
    Ok(result)
}

fn pre_read_tree(
    cursor: &mut DirCursor<'_>,
    result: &mut PreRead,
    depth: usize,
    budget: &mut usize,
) -> Result<()> {
    if depth > MAX_DEPTH {
        return Err(WzError::Format(format!(
            "디렉터리 중첩이 상한({MAX_DEPTH})을 넘는다"
        )));
    }

    let count = cursor.read_compressed_i32()?;
    if count < 0 {
        return Err(WzError::Format(format!(
            "디렉터리 엔트리 수가 음수다: {count}"
        )));
    }
    let count = count as u64;
    if count > cursor.remaining() / MIN_ENTRY_BYTES + 1 {
        return Err(WzError::Format(format!(
            "디렉터리 엔트리 수가 남은 데이터와 맞지 않는다(사전 읽기): {count} (pos={:#x}, start={:#x}, rel={}, 남은 {}바이트)",
            cursor.absolute(),
            cursor.start(),
            cursor.position(),
            cursor.remaining()
        )));
    }

    let mut dir_count = 0_u64;
    for _ in 0..count {
        *budget = budget
            .checked_sub(1)
            .ok_or_else(|| WzError::Format("노드 수가 상한을 넘는다".to_owned()))?;

        let node_type = cursor.read_u8()?;
        match node_type {
            0x02 => {
                let _ = cursor.read_i32()?;
            }
            0x03 | 0x04 => {
                if result.first_string.is_none() {
                    result.first_string = Some(cursor.read_string_raw()?);
                } else {
                    cursor.skip_string()?;
                }
            }
            other => {
                return Err(WzError::Format(format!(
                    "디렉터리에 알 수 없는 노드 타입이 있다: {other:#04x}"
                )));
            }
        }

        let data_length = cursor.read_compressed_i32()?;
        let _checksum = cursor.read_compressed_i32()?;
        let position = u32::try_from(cursor.absolute())
            .map_err(|_| WzError::Format("파일 오프셋이 4GB를 넘는다".to_owned()))?;
        let hashed = cursor.read_u32()?;

        result.nodes.push(PreNode {
            node_type,
            data_length,
            position,
            hashed,
        });
        if node_type == 0x03 {
            dir_count += 1;
        }
    }

    for _ in 0..dir_count {
        pre_read_tree(cursor, result, depth + 1, budget)?;
    }
    Ok(())
}

/// 실제 트리 읽기. 이미지 노드는 엔트리 순서대로, 디렉터리는 그 뒤에 붙인다(원본과 같다).
#[allow(clippy::too_many_arguments)]
fn read_dir_tree(
    cursor: &mut DirCursor<'_>,
    parent: &mut WzNode,
    cipher: &mut DirCipher,
    calc: Pkg1OffsetCalc,
    encver_missing: bool,
    file_index: u16,
    depth: usize,
    budget: &mut usize,
    image_count: &mut usize,
) -> Result<()> {
    if depth > MAX_DEPTH {
        return Err(WzError::Format(format!(
            "디렉터리 중첩이 상한({MAX_DEPTH})을 넘는다"
        )));
    }

    let count = cursor.read_compressed_i32()?;
    if count < 0 {
        return Err(WzError::Format(format!(
            "디렉터리 엔트리 수가 음수다: {count}"
        )));
    }
    let count = count as u64;
    if count > cursor.remaining() / MIN_ENTRY_BYTES + 1 {
        return Err(WzError::Format(format!(
            "디렉터리 엔트리 수가 남은 데이터와 맞지 않는다(트리 읽기): {count} (위치 {:#x}, 남은 {}바이트)",
            cursor.absolute(),
            cursor.remaining()
        )));
    }

    let mut directories: Vec<DirEntry> = Vec::new();

    for _ in 0..count {
        *budget = budget
            .checked_sub(1)
            .ok_or_else(|| WzError::Format("노드 수가 상한을 넘는다".to_owned()))?;

        let node_type = cursor.read_u8()?;
        let name = match node_type {
            0x02 => {
                let stored = cursor.read_i32()?;
                let adjust = if encver_missing { 2_i64 } else { -1_i64 };
                let target = i64::from(stored) + adjust;
                if target < 0 {
                    return Err(WzError::Format(format!(
                        "이름 오프셋이 음수다: {stored}{adjust:+}"
                    )));
                }
                cursor.read_string_at(target as u64, cipher)?
            }
            0x03 | 0x04 => cursor.read_string(cipher)?,
            other => {
                return Err(WzError::Format(format!(
                    "디렉터리에 알 수 없는 노드 타입이 있다: {other:#04x}"
                )));
            }
        };

        let size = cursor.read_compressed_i32()?;
        let checksum = cursor.read_compressed_i32()?;
        let position = u32::try_from(cursor.absolute())
            .map_err(|_| WzError::Format("파일 오프셋이 4GB를 넘는다".to_owned()))?;
        let hashed_offset = cursor.read_u32()?;
        let offset = calc.calc(position, hashed_offset);

        match node_type {
            0x02 | 0x04 => {
                parent.push(WzNode::new(
                    name,
                    WzValue::Image(WzImageRef {
                        offset,
                        size,
                        checksum,
                        hashed_offset,
                        hashed_offset_position: position,
                        file_index,
                    }),
                ));
                *image_count += 1;
            }
            0x03 => directories.push(DirEntry {
                name,
                _size: size,
                _checksum: checksum,
                _hashed_offset: hashed_offset,
                _position: position,
                _offset: offset,
            }),
            other => {
                return Err(WzError::Format(format!(
                    "디렉터리에 알 수 없는 노드 타입이 있다: {other:#04x}"
                )));
            }
        }
    }

    for directory in directories {
        parent.push(WzNode::directory(directory.name));
        let index = parent.children.len() - 1;
        read_dir_tree(
            cursor,
            &mut parent.children[index],
            cipher,
            calc,
            encver_missing,
            file_index,
            depth + 1,
            budget,
            image_count,
        )?;
    }

    Ok(())
}

/// 디렉터리 엔트리(트리 구성용 메타데이터 — 지금은 노드 이름만 쓴다).
#[derive(Debug)]
struct DirEntry {
    name: String,
    _size: i32,
    _checksum: i32,
    _hashed_offset: u32,
    _position: u32,
    _offset: u32,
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
}
