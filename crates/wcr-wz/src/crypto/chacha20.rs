//! ChaCha20 스트림 암호(WZ-03/WZ-10).
//!
//! `.ms` v2 컨테이너의 헤더·엔트리 테이블·이미지 앞부분이 이 암호로 감싸인다.
//! 원본 `WzComparerR2.WzLib.Cryptography.ChaCha20CryptoTransform`(MIT, © 2015 Kagamia Studio,
//! `CSharp-ChaCha20-NetStandard` 이식)을 옮겼다.
//!
//! # 규칙(원본과 같음)
//!
//! * 키 32바이트, 논스 12바이트, 카운터 32비트(RFC 7539 배치: 상태 12가 카운터, 13~15가 논스).
//! * 64바이트 블록마다 카운터를 1씩 올린다.
//! * 원본의 `ChaCha20Reader`는 **레코드가 64바이트 경계에서 끝나면 카운터를 0으로 되돌린다**
//!   (`ResetCounter`). 엔트리 테이블이 그 리더로 복호되므로 여기서도 [`ChaCha20::reset_counter`]로
//!   같은 동작을 제공한다(이 규칙을 빼면 이름·길이가 전부 어긋난다).

use crate::error::{Result, WzError};

/// ChaCha20 키 길이(바이트).
pub const KEY_LEN: usize = 32;
/// ChaCha20 논스 길이(바이트).
pub const NONCE_LEN: usize = 12;
/// 한 번에 처리하는 블록 크기(바이트).
pub const BLOCK_LEN: usize = 64;

/// ChaCha20 상태(스트림 위치 포함).
#[derive(Clone)]
pub struct ChaCha20 {
    state: [u32; 16],
}

impl std::fmt::Debug for ChaCha20 {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // 키 스트림 상태는 로그에 남기지 않는다.
        f.debug_struct("ChaCha20")
            .field("counter", &self.state[12])
            .finish_non_exhaustive()
    }
}

impl ChaCha20 {
    /// 키·논스·시작 카운터로 상태를 만든다.
    ///
    /// # Errors
    ///
    /// 키가 32바이트가 아니거나 논스가 12바이트가 아니면 [`WzError::Crypto`].
    pub fn new(key: &[u8], nonce: &[u8], counter: u32) -> Result<Self> {
        if key.len() != KEY_LEN {
            return Err(WzError::Crypto(format!(
                "ChaCha20 키 길이가 32가 아니다({}바이트)",
                key.len()
            )));
        }
        if nonce.len() != NONCE_LEN {
            return Err(WzError::Crypto(format!(
                "ChaCha20 논스 길이가 12가 아니다({}바이트)",
                nonce.len()
            )));
        }
        let mut state = [0_u32; 16];
        state[0] = 0x6170_7865; // "expa"
        state[1] = 0x3320_646e; // "nd 3"
        state[2] = 0x7962_2d32; // "2-by"
        state[3] = 0x6b20_6574; // "te k"
        for (index, chunk) in key.as_chunks::<4>().0.iter().enumerate() {
            state[4 + index] = u32::from_le_bytes(*chunk);
        }
        for (index, chunk) in nonce.as_chunks::<4>().0.iter().enumerate() {
            state[13 + index] = u32::from_le_bytes(*chunk);
        }
        state[12] = counter;
        Ok(Self { state })
    }

    /// 현재 블록 카운터.
    #[must_use]
    pub const fn counter(&self) -> u32 {
        self.state[12]
    }

    /// 블록 카운터를 0으로 되돌린다(원본 `ChaCha20Reader.ResetCounter`).
    pub fn reset_counter(&mut self) {
        self.state[12] = 0;
    }

    /// 다음 64바이트 키 스트림 블록(카운터를 올린다).
    #[must_use]
    pub fn next_block(&mut self) -> [u8; BLOCK_LEN] {
        let mut working = self.state;
        for _ in 0..10 {
            quarter_round(&mut working, 0, 4, 8, 12);
            quarter_round(&mut working, 1, 5, 9, 13);
            quarter_round(&mut working, 2, 6, 10, 14);
            quarter_round(&mut working, 3, 7, 11, 15);
            quarter_round(&mut working, 0, 5, 10, 15);
            quarter_round(&mut working, 1, 6, 11, 12);
            quarter_round(&mut working, 2, 7, 8, 13);
            quarter_round(&mut working, 3, 4, 9, 14);
        }
        let mut block = [0_u8; BLOCK_LEN];
        for index in 0..16 {
            let word = working[index].wrapping_add(self.state[index]);
            block[index * 4..index * 4 + 4].copy_from_slice(&word.to_le_bytes());
        }
        let (next, carry) = self.state[12].overflowing_add(1);
        self.state[12] = next;
        if carry {
            // 2^70바이트 제한은 사용자 몫(원본 Util.AddOne과 같다).
            self.state[13] = self.state[13].wrapping_add(1);
        }
        block
    }

    /// 데이터를 제자리에서 변환한다(암복호 동일: XOR).
    ///
    /// 64바이트 블록 단위로 처리하고 남은 꼬리는 같은 블록의 앞부분으로 XOR한다.
    pub fn apply(&mut self, data: &mut [u8]) {
        for chunk in data.chunks_mut(BLOCK_LEN) {
            let block = self.next_block();
            for (byte, key) in chunk.iter_mut().zip(block.iter()) {
                *byte ^= key;
            }
        }
    }
}

fn quarter_round(x: &mut [u32; 16], a: usize, b: usize, c: usize, d: usize) {
    x[a] = x[a].wrapping_add(x[b]);
    x[d] = (x[d] ^ x[a]).rotate_left(16);

    x[c] = x[c].wrapping_add(x[d]);
    x[b] = (x[b] ^ x[c]).rotate_left(12);

    x[a] = x[a].wrapping_add(x[b]);
    x[d] = (x[d] ^ x[a]).rotate_left(8);

    x[c] = x[c].wrapping_add(x[d]);
    x[b] = (x[b] ^ x[c]).rotate_left(7);
}

#[cfg(test)]
mod tests {
    use super::ChaCha20;

    /// RFC 7539 §2.4.2 테스트 벡터(카운터 1, 첫 64바이트).
    #[test]
    fn matches_rfc7539_block_vector() {
        let key: Vec<u8> = (0..32_u8).collect();
        let nonce = [
            0x00, 0x00, 0x00, 0x09, 0x00, 0x00, 0x00, 0x4a, 0x00, 0x00, 0x00, 0x00,
        ];
        let mut cipher = ChaCha20::new(&key, &nonce, 1).expect("chacha20");
        let block = cipher.next_block();
        assert_eq!(
            &block[..8],
            &[0x10, 0xf1, 0xe7, 0xe4, 0xd1, 0x3b, 0x59, 0x15]
        );
        assert_eq!(
            &block[56..],
            &[0xcb, 0xd0, 0x83, 0xe8, 0xa2, 0x50, 0x3c, 0x4e]
        );
    }

    #[test]
    fn round_trips_arbitrary_lengths() {
        let key = [0x42_u8; 32];
        let nonce = [0x01_u8; 12];
        for length in [0_usize, 1, 63, 64, 65, 130] {
            let mut data: Vec<u8> = (0..length).map(|index| (index as u8) ^ 0x5a).collect();
            let original = data.clone();
            ChaCha20::new(&key, &nonce, 0)
                .expect("chacha20")
                .apply(&mut data);
            ChaCha20::new(&key, &nonce, 0)
                .expect("chacha20")
                .apply(&mut data);
            assert_eq!(data, original, "length={length}");
        }
    }

    #[test]
    fn counter_reset_restarts_keystream() {
        let key = [0x11_u8; 32];
        let nonce = [0_u8; 12];
        let mut cipher = ChaCha20::new(&key, &nonce, 0).expect("chacha20");
        let first = cipher.next_block();
        let _second = cipher.next_block();
        cipher.reset_counter();
        assert_eq!(cipher.counter(), 0);
        assert_eq!(cipher.next_block(), first);
    }

    #[test]
    fn lengths_are_validated() {
        assert!(ChaCha20::new(&[0; 32], &[0; 12], 0).is_ok());
        assert!(ChaCha20::new(&[0; 31], &[0; 12], 0).is_err());
        assert!(ChaCha20::new(&[0; 32], &[0; 11], 0).is_err());
    }
}
