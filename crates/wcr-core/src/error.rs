//! `wcr-core` 오류 타입.

use std::fmt;

use wcr_wz::WzError;

/// `wcr-core`의 결과 타입.
pub type Result<T> = std::result::Result<T, CoreError>;

/// 도메인 계층 오류.
#[derive(Debug)]
#[non_exhaustive]
pub enum CoreError {
    /// 하위 파서(`wcr-wz`) 오류.
    Wz(WzError),
    /// 노드 구조가 모델이 기대하는 모양이 아니다.
    Invalid(String),
    /// 아직 이식되지 않은 기능(구현 예정 지점).
    Unsupported(String),
}

impl fmt::Display for CoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Wz(err) => write!(f, "wz: {err}"),
            Self::Invalid(msg) => write!(f, "invalid: {msg}"),
            Self::Unsupported(msg) => write!(f, "unsupported: {msg}"),
        }
    }
}

impl std::error::Error for CoreError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Wz(err) => Some(err),
            Self::Invalid(_) | Self::Unsupported(_) => None,
        }
    }
}

impl From<WzError> for CoreError {
    fn from(err: WzError) -> Self {
        Self::Wz(err)
    }
}

#[cfg(test)]
mod tests {
    use super::CoreError;
    use wcr_wz::WzError;

    #[test]
    fn wraps_wz_error() {
        let err = CoreError::from(WzError::Format("x".to_owned()));
        assert_eq!(err.to_string(), "wz: format: x");
    }

    #[test]
    fn invalid_message() {
        assert_eq!(
            CoreError::Invalid("info 없음".to_owned()).to_string(),
            "invalid: info 없음"
        );
    }
}
