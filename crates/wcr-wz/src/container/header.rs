//! WZ 머리말·형식 판정(WZ-01/WZ-04).
//!
//! `Wz_File.GetHeader`와 `TryReadPkg2*Header`(난수 헤더 진단)를 옮겼다.

use super::*;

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
        if header_size < HEADER_FIXED_SIZE as i32
            || header_size > MAX_HEADER_SIZE
            || header_size as u64 > file_size
        {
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
