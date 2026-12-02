//! 오류 타입.
//!
//! `unwrap`/`expect`/`panic!`은 워크스페이스 린트로 금지되어 있으므로,
//! 실패는 전부 값으로 돌려준다.

use std::fmt;

/// `wcr-wz`의 결과 타입.
pub type Result<T> = std::result::Result<T, WzError>;

/// WZ/MS 컨테이너를 읽다가 발생할 수 있는 오류.
#[derive(Debug)]
#[non_exhaustive]
pub enum WzError {
    /// 스트림 읽기 실패.
    Io(std::io::Error),
    /// 헤더·노드 구조가 규격과 다르다.
    Format(String),
    /// 아직 이식되지 않았거나 지원하지 않는 기능(구현 예정 지점).
    Unsupported(String),
    /// 암호 해제 실패(키 종류 불일치, 손상된 블록 등).
    Crypto(String),
}

impl fmt::Display for WzError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(err) => write!(f, "io: {err}"),
            Self::Format(msg) => write!(f, "format: {msg}"),
            Self::Unsupported(msg) => write!(f, "unsupported: {msg}"),
            Self::Crypto(msg) => write!(f, "crypto: {msg}"),
        }
    }
}

impl std::error::Error for WzError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(err) => Some(err),
            Self::Format(_) | Self::Unsupported(_) | Self::Crypto(_) => None,
        }
    }
}

impl From<std::io::Error> for WzError {
    fn from(err: std::io::Error) -> Self {
        Self::Io(err)
    }
}

#[cfg(test)]
mod tests {
    use super::{Result, WzError};

    #[test]
    fn formats_each_variant() {
        let err = WzError::Format("bad ident".to_owned());
        assert_eq!(err.to_string(), "format: bad ident");

        let err = WzError::Unsupported("WZ-07".to_owned());
        assert_eq!(err.to_string(), "unsupported: WZ-07");
    }

    #[test]
    fn io_error_keeps_source() {
        use std::error::Error as _;

        let err = WzError::from(std::io::Error::new(
            std::io::ErrorKind::UnexpectedEof,
            "eof",
        ));
        assert!(err.source().is_some());
        assert!(matches!(err, WzError::Io(_)));
    }

    #[test]
    fn result_alias_is_usable() {
        fn ok() -> Result<u8> {
            Ok(1)
        }
        assert_eq!(ok().map(|v| v + 1).unwrap_or(0), 2);
    }
}
