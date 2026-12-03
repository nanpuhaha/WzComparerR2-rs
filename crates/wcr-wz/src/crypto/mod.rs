//! WZ 디렉터리 문자열 암호와 스트림 암호.
//!
//! WZ(PKG1)는 디렉터리와 이미지의 **노드 이름 문자열**을 XOR 키 스트림으로 감춘다.
//! 키 스트림은 AES-256 ECB로 IV를 연쇄 암호화해 만든 블록들이다(원본 `Wz_Crypto.cs`의
//! `Wz_CryptoKey`). 이 모듈은 그 키 스트림과 문자열 마스크를 실제로 구현한다.
//!
//! # 이식 범위
//!
//! * [`KeyKind`] — 원본 `Wz_CryptoKeyType` 대응. BMS/KMS/GMS의 PKG1 키 스트림(WZ-01).
//! * [`Aes256`] — 의존성 없는 AES-256 암/복호(키 스트림 생성용).
//! * [`DirCipher`] — 문자열 XOR 복호 + 키 종류 판별([`detect_key_kind`]) (WZ-01).
//! * [`snow2::Snow2`] — `.ms` v1이 쓰는 Snow 2.0 스트림 암호(WZ-03/WZ-10).
//! * [`chacha20::ChaCha20`] — `.ms` v2가 쓰는 ChaCha20 스트림 암호(WZ-03/WZ-10).
//!
//! # 아직 아닌 것
//!
//! * `List.wz` XOR과 파일 단위 키 탐지 전체(WZ-02).
//! * PKG2(KMST1201~1206)의 해시 기반 디렉터리 문자열 키(WZ-03/WZ-04).
//!
//! 키 상수(IV·AES 키)는 원본 소스(MIT, © 2015 Kagamia Studio)에서 그대로 옮겼다.

pub mod chacha20;
pub mod snow2;

use crate::error::{Result, WzError};

/// WZ 암호 키 종류(`Wz_CryptoKeyType` 대응).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyKind {
    /// 아직 판별되지 않았다(원본 `Unknown`).
    Unknown,
    /// BMS(글로벌 구형) — 키 스트림 없음(평문).
    Bms,
    /// KMS(한국).
    Kms,
    /// GMS(북미).
    Gms,
    /// KMST 1198 프로파일(PKG2 디렉터리 문자열 키).
    Kmst1198,
    /// KMST 1199 프로파일(PKG2 디렉터리 문자열 키).
    Kmst1199,
}

impl KeyKind {
    /// 표시용 이름.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Unknown => "UNKNOWN",
            Self::Bms => "BMS",
            Self::Kms => "KMS",
            Self::Gms => "GMS",
            Self::Kmst1198 => "KMST1198",
            Self::Kmst1199 => "KMST1199",
        }
    }
}

/// 원본 `Wz_CryptoKey.aesKey`(32바이트). AES-256 키로만 쓰인다.
const AES_KEY: [u8; 32] = [
    0x13, 0x00, 0x00, 0x00, 0x08, 0x00, 0x00, 0x00, 0x06, 0x00, 0x00, 0x00, 0xB4, 0x00, 0x00, 0x00,
    0x1B, 0x00, 0x00, 0x00, 0x0F, 0x00, 0x00, 0x00, 0x33, 0x00, 0x00, 0x00, 0x52, 0x00, 0x00, 0x00,
];

/// 원본 `Wz_Crypto.iv_gms`.
const IV_GMS: [u8; 4] = [0x4d, 0x23, 0xc7, 0x2b];
/// 원본 `Wz_Crypto.iv_kms`.
const IV_KMS: [u8; 4] = [0xb9, 0x7d, 0x63, 0xe9];

/// FIPS-197 S-box.
const SBOX: [u8; 256] = [
    0x63, 0x7c, 0x77, 0x7b, 0xf2, 0x6b, 0x6f, 0xc5, 0x30, 0x01, 0x67, 0x2b, 0xfe, 0xd7, 0xab, 0x76,
    0xca, 0x82, 0xc9, 0x7d, 0xfa, 0x59, 0x47, 0xf0, 0xad, 0xd4, 0xa2, 0xaf, 0x9c, 0xa4, 0x72, 0xc0,
    0xb7, 0xfd, 0x93, 0x26, 0x36, 0x3f, 0xf7, 0xcc, 0x34, 0xa5, 0xe5, 0xf1, 0x71, 0xd8, 0x31, 0x15,
    0x04, 0xc7, 0x23, 0xc3, 0x18, 0x96, 0x05, 0x9a, 0x07, 0x12, 0x80, 0xe2, 0xeb, 0x27, 0xb2, 0x75,
    0x09, 0x83, 0x2c, 0x1a, 0x1b, 0x6e, 0x5a, 0xa0, 0x52, 0x3b, 0xd6, 0xb3, 0x29, 0xe3, 0x2f, 0x84,
    0x53, 0xd1, 0x00, 0xed, 0x20, 0xfc, 0xb1, 0x5b, 0x6a, 0xcb, 0xbe, 0x39, 0x4a, 0x4c, 0x58, 0xcf,
    0xd0, 0xef, 0xaa, 0xfb, 0x43, 0x4d, 0x33, 0x85, 0x45, 0xf9, 0x02, 0x7f, 0x50, 0x3c, 0x9f, 0xa8,
    0x51, 0xa3, 0x40, 0x8f, 0x92, 0x9d, 0x38, 0xf5, 0xbc, 0xb6, 0xda, 0x21, 0x10, 0xff, 0xf3, 0xd2,
    0xcd, 0x0c, 0x13, 0xec, 0x5f, 0x97, 0x44, 0x17, 0xc4, 0xa7, 0x7e, 0x3d, 0x64, 0x5d, 0x19, 0x73,
    0x60, 0x81, 0x4f, 0xdc, 0x22, 0x2a, 0x90, 0x88, 0x46, 0xee, 0xb8, 0x14, 0xde, 0x5e, 0x0b, 0xdb,
    0xe0, 0x32, 0x3a, 0x0a, 0x49, 0x06, 0x24, 0x5c, 0xc2, 0xd3, 0xac, 0x62, 0x91, 0x95, 0xe4, 0x79,
    0xe7, 0xc8, 0x37, 0x6d, 0x8d, 0xd5, 0x4e, 0xa9, 0x6c, 0x56, 0xf4, 0xea, 0x65, 0x7a, 0xae, 0x08,
    0xba, 0x78, 0x25, 0x2e, 0x1c, 0xa6, 0xb4, 0xc6, 0xe8, 0xdd, 0x74, 0x1f, 0x4b, 0xbd, 0x8b, 0x8a,
    0x70, 0x3e, 0xb5, 0x66, 0x48, 0x03, 0xf6, 0x0e, 0x61, 0x35, 0x57, 0xb9, 0x86, 0xc1, 0x1d, 0x9e,
    0xe1, 0xf8, 0x98, 0x11, 0x69, 0xd9, 0x8e, 0x94, 0x9b, 0x1e, 0x87, 0xe9, 0xce, 0x55, 0x28, 0xdf,
    0x8c, 0xa1, 0x89, 0x0d, 0xbf, 0xe6, 0x42, 0x68, 0x41, 0x99, 0x2d, 0x0f, 0xb0, 0x54, 0xbb, 0x16,
];

/// AES-256(블록 16바이트). WZ 키 스트림 생성에만 쓴다.
#[derive(Debug, Clone)]
pub struct Aes256 {
    /// 라운드 키 15개 × 16바이트.
    round_keys: [[u8; 16]; 15],
}

impl Aes256 {
    /// 32바이트 키로 확장한다.
    #[must_use]
    pub fn new(key: &[u8; 32]) -> Self {
        // AES-256: Nk=8, Nb=4, Nr=14 → 워드 60개.
        let mut words = [0_u32; 60];
        for (i, chunk) in key.as_chunks::<4>().0.iter().enumerate() {
            words[i] = u32::from_be_bytes(*chunk);
        }

        const RCON: [u8; 8] = [0x01, 0x02, 0x04, 0x08, 0x10, 0x20, 0x40, 0x80];
        for i in 8..60 {
            let mut temp = words[i - 1];
            if i % 8 == 0 {
                temp = sub_word(temp.rotate_left(8)) ^ u32::from(RCON[i / 8 - 1]) << 24;
            } else if i % 8 == 4 {
                temp = sub_word(temp);
            }
            words[i] = words[i - 8] ^ temp;
        }

        let mut round_keys = [[0_u8; 16]; 15];
        for (round, key) in round_keys.iter_mut().enumerate() {
            for column in 0..4 {
                key[column * 4..column * 4 + 4]
                    .copy_from_slice(&words[round * 4 + column].to_be_bytes());
            }
        }

        Self { round_keys }
    }

    /// 블록 하나를 제자리에서 암호화한다(FIPS-197).
    pub fn encrypt_block(&self, block: &mut [u8; 16]) {
        add_round_key(block, &self.round_keys[0]);

        for key in &self.round_keys[1..14] {
            sub_bytes(block);
            shift_rows(block);
            mix_columns(block);
            add_round_key(block, key);
        }

        sub_bytes(block);
        shift_rows(block);
        add_round_key(block, &self.round_keys[14]);
    }
}

fn sub_word(word: u32) -> u32 {
    let bytes = word.to_be_bytes();
    u32::from_be_bytes([
        SBOX[bytes[0] as usize],
        SBOX[bytes[1] as usize],
        SBOX[bytes[2] as usize],
        SBOX[bytes[3] as usize],
    ])
}

fn add_round_key(block: &mut [u8; 16], key: &[u8; 16]) {
    for (b, k) in block.iter_mut().zip(key.iter()) {
        *b ^= *k;
    }
}

fn sub_bytes(block: &mut [u8; 16]) {
    for byte in block.iter_mut() {
        *byte = SBOX[*byte as usize];
    }
}

/// 상태는 열 우선(`state[r + 4c]`)이다. 행 r을 왼쪽으로 r칸 회전한다.
fn shift_rows(block: &mut [u8; 16]) {
    let original = *block;
    for row in 1..4 {
        for column in 0..4 {
            block[row + 4 * column] = original[row + 4 * ((column + row) % 4)];
        }
    }
}

fn xtime(value: u8) -> u8 {
    (value << 1) ^ if value & 0x80 != 0 { 0x1b } else { 0 }
}

fn mix_columns(block: &mut [u8; 16]) {
    for column in 0..4 {
        let col = &mut block[column * 4..column * 4 + 4];
        let a0 = col[0];
        let a1 = col[1];
        let a2 = col[2];
        let a3 = col[3];
        col[0] = xtime(a0) ^ (xtime(a1) ^ a1) ^ a2 ^ a3;
        col[1] = a0 ^ xtime(a1) ^ (xtime(a2) ^ a2) ^ a3;
        col[2] = a0 ^ a1 ^ xtime(a2) ^ (xtime(a3) ^ a3);
        col[3] = (xtime(a0) ^ a0) ^ a1 ^ a2 ^ xtime(a3);
    }
}

/// WZ 키 스트림. `Wz_CryptoKey`와 같은 블록 연쇄를 만든다.
#[derive(Debug, Clone)]
pub struct KeyStream {
    aes: Aes256,
    /// IV를 네 번 반복한 첫 평문 블록.
    initial: [u8; 16],
    /// 만들어 둔 키 스트림 블록(암호문).
    blocks: Vec<[u8; 16]>,
}

impl KeyStream {
    /// IV로 키 스트림을 만든다.
    #[must_use]
    pub fn new(iv: [u8; 4]) -> Self {
        let mut initial = [0_u8; 16];
        for (index, byte) in initial.iter_mut().enumerate() {
            *byte = iv[index % 4];
        }
        Self {
            aes: Aes256::new(&AES_KEY),
            initial,
            blocks: Vec::new(),
        }
    }

    /// `offset`부터 `data`를 XOR 복호한다(암호화도 같은 연산이다).
    ///
    /// # Errors
    ///
    /// 요청 길이가 비현실적으로 크면 실패한다(손상된 문자열 길이 방어).
    pub fn xor_at(&mut self, offset: usize, data: &mut [u8]) -> Result<()> {
        let end = offset
            .checked_add(data.len())
            .ok_or_else(|| WzError::Format("키 스트림 오프셋이 넘친다".to_owned()))?;
        if end > 64 * 1024 * 1024 {
            return Err(WzError::Format(format!(
                "키 스트림 요청이 너무 크다: {end}바이트"
            )));
        }

        self.ensure_blocks(end.div_ceil(16));

        for (index, byte) in data.iter_mut().enumerate() {
            let position = offset + index;
            *byte ^= self.blocks[position / 16][position % 16];
        }
        Ok(())
    }

    fn ensure_blocks(&mut self, count: usize) {
        while self.blocks.len() < count {
            let mut block = match self.blocks.last() {
                Some(last) => *last,
                None => self.initial,
            };
            self.aes.encrypt_block(&mut block);
            self.blocks.push(block);
        }
    }
}

/// 디렉터리 문자열 복호기.
#[derive(Debug, Clone)]
pub enum DirCipher {
    /// 키 스트림 없음(BMS 평문).
    Identity,
    /// IV 기반 키 스트림(KMS/GMS).
    Stream(Box<KeyStream>),
}

impl DirCipher {
    /// 키 종류에 맞는 복호기를 만든다.
    ///
    /// # Errors
    ///
    /// 판별 전(`Unknown`)이거나 PKG2 전용 키면 실패한다.
    pub fn for_kind(kind: KeyKind) -> Result<Self> {
        match kind {
            KeyKind::Bms => Ok(Self::Identity),
            KeyKind::Kms => Ok(Self::Stream(Box::new(KeyStream::new(IV_KMS)))),
            KeyKind::Gms => Ok(Self::Stream(Box::new(KeyStream::new(IV_GMS)))),
            KeyKind::Unknown => Err(WzError::Crypto(
                "키 종류가 판별되지 않아 문자열을 복호할 수 없다".to_owned(),
            )),
            KeyKind::Kmst1198 | KeyKind::Kmst1199 => Err(WzError::Unsupported(format!(
                "{} 디렉터리 문자열 키는 PKG2(WZ-04)에서 다룬다",
                kind.label()
            ))),
        }
    }

    /// `data`를 XOR 복호한다(키 스트림은 항상 오프셋 0부터 쓴다 — 원본과 같다).
    ///
    /// # Errors
    ///
    /// 키 스트림 요청이 한도를 넘으면 실패한다.
    pub fn decrypt(&mut self, data: &mut [u8]) -> Result<()> {
        match self {
            Self::Identity => Ok(()),
            Self::Stream(stream) => stream.xor_at(0, data),
        }
    }
}

/// WZ 문자열 인코딩(원본 `WzStringEncoding`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StringEncoding {
    /// 길이 0(빈 문자열).
    Unknown,
    /// 1바이트 문자(CP1252 계열).
    Ascii,
    /// UTF-16LE.
    Utf16,
}

/// 원본 `MathHelper.DecodeWzStringAscii`: 바이트 i를 `0xAA + i`로 XOR해 char로 넓힌다.
#[must_use]
pub fn decode_ascii_mask(bytes: &[u8]) -> String {
    bytes
        .iter()
        .enumerate()
        .map(|(index, byte)| char::from(byte ^ (0xAA_u8.wrapping_add(index as u8))))
        .collect()
}

/// 원본 `MathHelper.ApplyWzStringCharMask`: UTF-16 코드 단위 i를 `0xAAAA + i`로 XOR한다.
#[must_use]
pub fn decode_utf16_mask(bytes: &[u8]) -> String {
    let units: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .enumerate()
        .map(|(index, chunk)| {
            let value = u16::from_le_bytes(*chunk);
            value ^ 0xAAAA_u16.wrapping_add(index as u16)
        })
        .collect();
    String::from_utf16_lossy(&units)
}

/// WZ 노드 이름으로 쓸 수 있는 문자열인가(원본 `IsLegalNodeName`).
///
/// `.img`/`.lua`로 끝나면 통과하고, 그 외에는 출력 가능한 ASCII만 허용한다.
#[must_use]
pub fn is_legal_node_name(name: &str) -> bool {
    if name.is_empty() {
        return false;
    }
    if name.ends_with(".img") || name.ends_with(".lua") {
        return true;
    }
    name.chars().all(|ch| ('\u{20}'..='\u{7f}').contains(&ch))
}

/// 첫 문자열의 원시 바이트와 인코딩으로 PKG1 키 종류를 판별한다.
///
/// 원본 `WzFormatProfile.DetectPkg1CryptoKeyType`과 같은 순서(BMS → KMS → GMS)로
/// 시도하고, 복호 결과가 노드 이름 규칙에 맞는 첫 후보를 고른다.
#[must_use]
pub fn detect_key_kind(raw: &[u8], encoding: StringEncoding) -> Option<KeyKind> {
    if raw.is_empty() {
        return None;
    }

    let masked: Vec<u8> = match encoding {
        StringEncoding::Ascii => raw
            .iter()
            .enumerate()
            .map(|(index, byte)| byte ^ (0xAA_u8.wrapping_add(index as u8)))
            .collect(),
        StringEncoding::Utf16 => raw
            .as_chunks::<2>()
            .0
            .iter()
            .enumerate()
            .flat_map(|(index, chunk)| {
                let value = u16::from_le_bytes(*chunk) ^ 0xAAAA_u16.wrapping_add(index as u16);
                value.to_le_bytes()
            })
            .collect(),
        StringEncoding::Unknown => return None,
    };

    for kind in [KeyKind::Bms, KeyKind::Kms, KeyKind::Gms] {
        let Ok(mut cipher) = DirCipher::for_kind(kind) else {
            continue;
        };
        let mut candidate = masked.clone();
        if cipher.decrypt(&mut candidate).is_err() {
            continue;
        }
        // 원본은 wire mask를 먼저 걷어낸 바이트를 키로 복호한 뒤, 그 바이트를
        // 곧바로 문자로 해석해 이름 규칙을 검사한다(마스크를 다시 적용하지 않는다).
        let name = match encoding {
            StringEncoding::Ascii => candidate.iter().map(|byte| char::from(*byte)).collect(),
            StringEncoding::Utf16 => {
                let units: Vec<u16> = candidate
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|chunk| u16::from_le_bytes(*chunk))
                    .collect();
                String::from_utf16_lossy(&units)
            }
            StringEncoding::Unknown => continue,
        };
        if is_legal_node_name(&name) {
            return Some(kind);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::{
        Aes256, DirCipher, KeyKind, KeyStream, StringEncoding, decode_ascii_mask,
        decode_utf16_mask, detect_key_kind, is_legal_node_name,
    };
    use crate::error::WzError;

    fn hex(text: &str) -> Vec<u8> {
        (0..text.len())
            .step_by(2)
            .map(|index| u8::from_str_radix(&text[index..index + 2], 16).expect("hex"))
            .collect()
    }

    #[test]
    fn aes256_matches_fips_197_vector() {
        let key: [u8; 32] = hex("000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f")
            .try_into()
            .expect("32바이트");
        let mut block: [u8; 16] = hex("00112233445566778899aabbccddeeff")
            .try_into()
            .expect("16바이트");

        Aes256::new(&key).encrypt_block(&mut block);

        assert_eq!(block.to_vec(), hex("8ea2b7ca516745bfeafc49904b496089"));
    }

    #[test]
    fn keystream_blocks_chain_through_aes() {
        let mut stream = KeyStream::new([0xb9, 0x7d, 0x63, 0xe9]);
        let mut data = [0_u8; 32];
        stream.xor_at(0, &mut data).expect("xor");

        // 첫 블록은 IV 반복, 다음 블록은 첫 블록의 AES 암호문이어야 한다.
        let mut iv_block = [0_u8; 16];
        for (index, byte) in iv_block.iter_mut().enumerate() {
            *byte = [0xb9, 0x7d, 0x63, 0xe9][index % 4];
        }
        let aes = Aes256::new(&super::AES_KEY);
        let mut first = iv_block;
        aes.encrypt_block(&mut first);
        assert_eq!(&data[0..16], &first);
        assert_ne!(&data[16..32], &[0_u8; 16]);
    }

    #[test]
    fn xor_is_symmetric() {
        let mut cipher = DirCipher::for_kind(KeyKind::Kms).expect("cipher");
        let original = b"Mob.img".to_vec();
        let mut bytes = original.clone();
        cipher.decrypt(&mut bytes).expect("encrypt");
        assert_ne!(bytes, original);
        cipher.decrypt(&mut bytes).expect("decrypt");
        assert_eq!(bytes, original);
    }

    #[test]
    fn masks_decode_known_strings() {
        // "Map"을 ASCII 마스크로 감쌌다가 되돌린다.
        let raw: Vec<u8> = b"Map"
            .iter()
            .enumerate()
            .map(|(index, byte)| byte ^ (0xAA_u8.wrapping_add(index as u8)))
            .collect();
        assert_eq!(decode_ascii_mask(&raw), "Map");

        // "한".img" 같은 UTF-16 이름도 코드 단위 마스크로 왕복한다.
        let name = "Map.img";
        let raw: Vec<u8> = name
            .encode_utf16()
            .enumerate()
            .flat_map(|(index, unit)| (unit ^ 0xAAAA_u16.wrapping_add(index as u16)).to_le_bytes())
            .collect();
        assert_eq!(decode_utf16_mask(&raw), name);
    }

    #[test]
    fn legal_name_rules() {
        assert!(is_legal_node_name("Mob.img"));
        assert!(is_legal_node_name("Map"));
        assert!(is_legal_node_name("Back/"));
        assert!(!is_legal_node_name(""));
        assert!(!is_legal_node_name("이상한이름.imgx"));
    }

    #[test]
    fn detects_kms_and_gms_from_first_string() {
        for kind in [KeyKind::Bms, KeyKind::Kms, KeyKind::Gms] {
            let mut cipher = DirCipher::for_kind(kind).expect("cipher");
            let name = "Mob.img";
            let mut raw: Vec<u8> = name
                .bytes()
                .enumerate()
                .map(|(index, byte)| byte ^ (0xAA_u8.wrapping_add(index as u8)))
                .collect();
            // 평문(BMS)의 wire mask는 이미 적용했으므로, 나머지는 키 스트림만 걷어낸다.
            cipher.decrypt(&mut raw).expect("wire");

            assert_eq!(
                detect_key_kind(&raw, StringEncoding::Ascii),
                Some(kind),
                "{kind:?}"
            );
        }
    }

    #[test]
    fn unknown_kind_is_not_decryptable() {
        let err = DirCipher::for_kind(KeyKind::Unknown).unwrap_err();
        assert!(matches!(err, WzError::Crypto(_)));
        let err = DirCipher::for_kind(KeyKind::Kmst1199).unwrap_err();
        assert!(matches!(err, WzError::Unsupported(_)));
    }

    #[test]
    fn labels_are_stable() {
        assert_eq!(KeyKind::Kms.label(), "KMS");
        assert_eq!(KeyKind::Unknown.label(), "UNKNOWN");
    }
}
