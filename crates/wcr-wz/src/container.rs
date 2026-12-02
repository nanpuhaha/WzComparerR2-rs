//! PKG1 / PKG2 컨테이너.
//!
//! # 이식 범위
//!
//! * [`WzHeader`] — `Wz_File.Init`이 읽는 고정 머리말(PKG1 기준). 실제 파싱 구현.
//! * [`WzPackage::open`] — 파일 열기 + 머리말 검증까지. **노드 트리 로딩은 WZ-01**이며
//!   지금은 [`WzError::Unsupported`]를 돌려준다.
//!
//! # 주의
//!
//! * PKG2는 `hash1/hash2`가 붙고, `Capabilities.Pkg2RandomHeader64`면 `ulong` 두 개(64비트 랜덤 헤더)다.
//!   이 분기는 WZ-04에서 [`PackageKind`]로 확장한다.
//! * 2GB 초과 파일은 `u64` 오프셋이 필요하다(`long` 기반 원본과 동일). 지금은 `u32`로 읽고 넓힌다.

use std::io::Read;
use std::path::Path;

use crate::error::{Result, WzError};
use crate::node::WzNode;

/// `PKG1` 식별자.
pub const IDENT_PKG1: [u8; 4] = *b"PKG1";
/// `PKG2` 식별자.
pub const IDENT_PKG2: [u8; 4] = *b"PKG2";

/// 머리말 뒤에 오는 저작권 문자열의 최대 길이(손상된 파일 방어).
const MAX_COPYRIGHT_LEN: usize = 0x1000;

/// WZ 패키지 형식.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PackageKind {
    /// 구형 PKG1(AES + IV).
    Pkg1,
    /// 신형 PKG2(해시 기반 키, Snow2/ChaCha20 조합 가능).
    Pkg2,
}

/// WZ 파일 머리말.
///
/// 레이아웃(PKG1): `ident[4] | fileSize u32 | dataStart u32 | copyrightLen u32 | copyright[..]`.
/// 원본 `WzComparerR2.WzLib/Wz_File.cs`의 `Init`과 같은 순서다.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WzHeader {
    /// 4바이트 식별자(`PKG1`/`PKG2`).
    pub ident: [u8; 4],
    /// 머리말에 기록된 파일 크기.
    pub file_size: u32,
    /// 노드 데이터 시작 오프셋.
    pub data_start: u32,
    /// 저작권 문자열.
    pub copyright: String,
}

impl WzHeader {
    /// 스트림에서 머리말을 읽는다.
    ///
    /// # Errors
    ///
    /// 스트림이 짧거나(IO), 식별자가 `PKG1`/`PKG2`가 아니거나, 저작권 길이가 비정상이면 실패한다.
    pub fn parse(reader: &mut impl Read) -> Result<Self> {
        let mut ident = [0_u8; 4];
        reader.read_exact(&mut ident)?;

        let file_size = read_u32(reader)?;
        let data_start = read_u32(reader)?;
        let copyright_len = read_u32(reader)? as usize;

        if copyright_len > MAX_COPYRIGHT_LEN {
            return Err(WzError::Format(format!(
                "copyright 길이가 비정상이다: {copyright_len}"
            )));
        }

        let mut buf = vec![0_u8; copyright_len];
        reader.read_exact(&mut buf)?;

        Ok(Self {
            ident,
            file_size,
            data_start,
            copyright: String::from_utf8_lossy(&buf).into_owned(),
        })
    }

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
}

/// 열린 WZ 패키지.
///
/// 지금은 머리말만 신뢰할 수 있는 상태다. `root`는 WZ-01이 채운다.
#[derive(Debug, Clone)]
pub struct WzPackage {
    /// 파싱된 머리말.
    pub header: WzHeader,
    /// 노출할 루트 노드(아직 비어 있음).
    pub root: WzNode,
}

impl WzPackage {
    /// 머리말로 패키지를 만든다.
    #[must_use]
    pub fn from_header(header: WzHeader) -> Self {
        let name = String::from_utf8_lossy(&header.ident).into_owned();
        Self {
            header,
            root: WzNode::directory(name),
        }
    }

    /// 파일을 열어 머리말을 검증한다.
    ///
    /// # Errors
    ///
    /// 파일을 열 수 없거나, 머리말이 규격과 다르면 실패한다.
    /// **노드 트리 로딩은 아직 구현되지 않았으므로** 성공해도 `root`는 비어 있다.
    pub fn open(path: &Path) -> Result<Self> {
        let mut file = std::fs::File::open(path)?;
        let header = WzHeader::parse(&mut file)?;

        if header.kind().is_none() {
            return Err(WzError::Format(format!(
                "알 수 없는 식별자: {:?} (PKG1/PKG2만 지원)",
                String::from_utf8_lossy(&header.ident)
            )));
        }

        Ok(Self::from_header(header))
    }

    /// 노드 트리를 읽는다.
    ///
    /// # Errors
    ///
    /// 현재는 항상 [`WzError::Unsupported`]를 돌려준다(WZ-01 구현 지점).
    pub fn read_nodes(&mut self, _reader: &mut impl Read) -> Result<()> {
        Err(WzError::Unsupported(
            "WZ 트리 파싱은 WZ-01(Wz_File/Wz_Directory/Wz_Image 이식)에서 구현한다".to_owned(),
        ))
    }
}

fn read_u32(reader: &mut impl Read) -> Result<u32> {
    let mut buf = [0_u8; 4];
    reader.read_exact(&mut buf)?;
    Ok(u32::from_le_bytes(buf))
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use super::{IDENT_PKG1, IDENT_PKG2, PackageKind, WzHeader, WzPackage};
    use crate::error::WzError;

    fn header_bytes(ident: &[u8; 4], copyright: &str) -> Vec<u8> {
        let mut bytes = Vec::new();
        bytes.extend_from_slice(ident);
        bytes.extend_from_slice(&0x1234_u32.to_le_bytes());
        bytes.extend_from_slice(&0x3C_u32.to_le_bytes());
        bytes.extend_from_slice(&(copyright.len() as u32).to_le_bytes());
        bytes.extend_from_slice(copyright.as_bytes());
        bytes
    }

    #[test]
    fn parses_pkg1_header() {
        let bytes = header_bytes(&IDENT_PKG1, "Package file v1.0 Copyright 2015 Kagamia");
        let header = WzHeader::parse(&mut Cursor::new(bytes)).unwrap();

        assert_eq!(header.kind(), Some(PackageKind::Pkg1));
        assert_eq!(header.file_size, 0x1234);
        assert_eq!(header.data_start, 0x3C);
        assert!(header.copyright.contains("Kagamia"));
    }

    #[test]
    fn parses_pkg2_ident() {
        let bytes = header_bytes(&IDENT_PKG2, "x");
        let header = WzHeader::parse(&mut Cursor::new(bytes)).unwrap();
        assert_eq!(header.kind(), Some(PackageKind::Pkg2));
    }

    #[test]
    fn rejects_unknown_ident_on_open() {
        let bytes = header_bytes(b"NOPE", "x");
        let dir = std::env::temp_dir();
        let path = dir.join(format!("wcr-wz-unknown-{}.bin", std::process::id()));
        std::fs::write(&path, bytes).unwrap();

        let err = WzPackage::open(&path).unwrap_err();
        assert!(matches!(err, WzError::Format(_)));

        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn rejects_absurd_copyright_length() {
        let mut bytes = header_bytes(&IDENT_PKG1, "");
        // copyrightLen 위치(12..16)를 거대한 값으로 덮는다.
        bytes[12..16].copy_from_slice(&u32::MAX.to_le_bytes());

        let err = WzHeader::parse(&mut Cursor::new(bytes)).unwrap_err();
        assert!(matches!(err, WzError::Format(_)));
    }

    #[test]
    fn read_nodes_reports_unimplemented_feature() {
        let mut pkg = WzPackage::from_header(WzHeader {
            ident: IDENT_PKG1,
            file_size: 0,
            data_start: 0,
            copyright: String::new(),
        });
        let err = pkg.read_nodes(&mut Cursor::new(Vec::new())).unwrap_err();
        assert!(matches!(err, WzError::Unsupported(_)));
        assert!(pkg.root.is_empty());
    }
}
