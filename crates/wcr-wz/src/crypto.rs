//! 암호 해제 경계.
//!
//! WZ는 배포판마다 키 종류가 다르고(BMS/KMS/GMS) 최신 PKG2는 해시 기반 키에
//! Snow2/ChaCha20을 조합한다. 이 모듈은 **키 종류를 값으로 표현하고, 실제 블록 암호는
//! 트레이트로 갈아끼울 수 있게** 경계만 잡아 둔다.
//!
//! # 이식 지점
//!
//! * WZ-02: `Wz_Crypto.cs`, `Wz_CryptoKey` — AES-128 ECB 블록 복호 + IV, `List.wz` XOR.
//! * WZ-03: `Snow2CryptoTransform.cs`, `ChaCha20CryptoTransform.cs`.
//!
//! 키 상수는 원본 소스(MIT)에서 옮겨 오되, 이 스타터에는 **넣지 않았다**.
//! 잘못된 상수를 넣어 두면 "동작하는 것처럼 보이는" 결과가 나오기 때문이다.

use crate::error::{Result, WzError};

/// WZ 암호 키 종류(`Wz_CryptoKeyType` 대응).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyKind {
    /// BMS(글로벌 구형).
    Bms,
    /// KMS(한국).
    Kms,
    /// GMS(북미).
    Gms,
    /// KMST 1198 프로파일.
    Kmst1198,
    /// KMST 1199 프로파일.
    Kmst1199,
}

impl KeyKind {
    /// 표시용 이름.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Bms => "BMS",
            Self::Kms => "KMS",
            Self::Gms => "GMS",
            Self::Kmst1198 => "KMST1198",
            Self::Kmst1199 => "KMST1199",
        }
    }
}

/// 16바이트 블록 복호기.
///
/// AES-128 ECB 경로(WZ-02)와 Snow2(WZ-03)를 같은 인터페이스로 다루기 위한 최소 계약이다.
pub trait BlockCipher {
    /// 블록 하나를 제자리에서 복호한다.
    fn decrypt_block(&self, block: &mut [u8; 16]);
}

/// 아무것도 하지 않는 복호기(테스트·평문 경로용).
#[derive(Debug, Clone, Copy, Default)]
pub struct IdentityCipher;

impl BlockCipher for IdentityCipher {
    fn decrypt_block(&self, _block: &mut [u8; 16]) {}
}

/// 키 종류에 해당하는 IV를 돌려준다.
///
/// # Errors
///
/// 키 테이블이 아직 이식되지 않았으므로 항상 [`WzError::Unsupported`]다(WZ-02).
pub fn iv_for(kind: KeyKind) -> Result<[u8; 16]> {
    Err(WzError::Unsupported(format!(
        "{} IV/key 테이블은 WZ-02에서 이식한다",
        kind.label()
    )))
}

#[cfg(test)]
mod tests {
    use super::{BlockCipher, IdentityCipher, KeyKind, iv_for};
    use crate::error::WzError;

    #[test]
    fn labels_are_stable() {
        assert_eq!(KeyKind::Kms.label(), "KMS");
        assert_eq!(KeyKind::Kmst1199.label(), "KMST1199");
    }

    #[test]
    fn identity_cipher_leaves_block() {
        let mut block = *b"0123456789abcdef";
        IdentityCipher.decrypt_block(&mut block);
        assert_eq!(&block, b"0123456789abcdef");
    }

    #[test]
    fn iv_lookup_is_not_implemented_yet() {
        let err = iv_for(KeyKind::Kms).unwrap_err();
        assert!(matches!(err, WzError::Unsupported(_)));
    }
}
