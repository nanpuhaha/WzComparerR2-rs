//! `.ms` 컨테이너 스켈레톤.
//!
//! MS는 WZ와 별개의 컨테이너로, v1은 Snow2, v2는 ChaCha20으로 이미지를 감싼다.
//! 키는 파일명(`keySalt`)에서 유도된다.
//!
//! # 이식 지점
//!
//! * WZ-10: `Ms_File.cs` / `Ms_FileV2.cs` / `Ms_Image.cs` / `Ms_ImageV2.cs` / `Ms_Entry.cs`.
//! * 엔트리 테이블 레이아웃은 원본 소스를 확인하기 전까지 추정하지 않는다.

use crate::error::{Result, WzError};

/// MS 컨테이너 버전.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MsVersion {
    /// v1 — Snow2.
    V1,
    /// v2 — ChaCha20.
    V2,
}

impl MsVersion {
    /// 표시용 이름.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::V1 => "MS v1 (Snow2)",
            Self::V2 => "MS v2 (ChaCha20)",
        }
    }
}

/// MS 안의 이미지 엔트리 하나.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MsEntry {
    /// 엔트리 이름.
    pub name: String,
    /// 원본 파일 안에서의 오프셋.
    pub offset: u64,
    /// 압축된 크기(바이트).
    pub size: u32,
}

/// 엔트리 테이블을 읽는다.
///
/// # Errors
///
/// 아직 이식되지 않았으므로 항상 [`WzError::Unsupported`]다(WZ-10).
pub fn read_entry_table(_version: MsVersion, _data: &[u8]) -> Result<Vec<MsEntry>> {
    Err(WzError::Unsupported(
        "MS 엔트리 테이블 파싱은 WZ-10에서 구현한다".to_owned(),
    ))
}

#[cfg(test)]
mod tests {
    use super::{MsEntry, MsVersion, read_entry_table};
    use crate::error::WzError;

    #[test]
    fn version_labels() {
        assert_eq!(MsVersion::V1.label(), "MS v1 (Snow2)");
    }

    #[test]
    fn entry_table_not_implemented() {
        let err = read_entry_table(MsVersion::V2, &[]).unwrap_err();
        assert!(matches!(err, WzError::Unsupported(_)));
    }

    #[test]
    fn entry_is_comparable() {
        let a = MsEntry {
            name: "Map/100000000".to_owned(),
            offset: 0,
            size: 128,
        };
        assert_eq!(a.clone(), a);
    }
}
