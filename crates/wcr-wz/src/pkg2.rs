//! PKG2 KMST1208 프로파일(WZ-04): 383바이트 난수 헤더 · 64비트 해시 · 디렉터리 키.
//!
//! 이 포맷은 `PKG1`/`PKG2` 식별자가 없다. 파일 앞 383바이트 곳곳에 흩어져 있고 **위치별
//! 마스크로 가려진** 필드에서 `dataSize`·`hash1`·`hash2`를 모아(Gather) 복원한다. 판정은 두 가지다.
//!
//! 1. `dataSize == fileSize - 383`
//! 2. `hash2 == ComputeHash2(hash1, hashVersion)` — `hashVersion`은 버전 문자열
//!    `"v410_260106_1_A1F3C9E2"`의 이중 HMAC-SHA256에서 나온다.
//!
//! 디렉터리도 전부 암호화되어 있다: 엔트리 수는 64비트 압축 정수를 키와 XOR해 `>> 20`하고,
//! 노드 타입 1바이트·체크섬/길이(압축 정수)·이름(16비트 길이 + UTF-16)·이미지 오프셋이
//! 각각 **필드 위치에 따라 달라지는** 키로 감춰져 있다. 그래서 이 모듈은 값 하나가 아니라
//! "위치를 받아 키를 내는" 함수 묶음으로 둔다.
//!
//! # 원본 대조
//!
//! `Compatibility/Pkg2Kmst1208Hash.cs`, `Wz_File.cs`(`TryReadPkg2KMST1208Header`,
//! `ReadDirTreePkg2`, `GatherMask`), `Compatibility/WzOffsetCalc.cs`(`Pkg2OffsetCalc64V3`),
//! `Compatibility/WzFileReadContext.cs`(`Pkg2DirTreeReadRule1208`),
//! `Compatibility/WzDirStringReader.cs`(`Pkg2MixedKeyDirStringReader64`),
//! `Wz_Crypto.cs`(`Pkg2DirStringKeyV7`), `Utilities/WzBinaryReader.cs`(`ReadPkg2DirStringV2`),
//! `Compatibility/WzVersionHasher.cs`(`ComputePkg2HashVersion1208`).
//!
//! # 범위
//!
//! KMST1208(64비트, `v410_260106_1_A1F3C9E2`) 한 프로파일만 구현한다. KMST1201~1206의
//! 랜덤 헤더는 [`crate::container`]가 `Unsupported`로 정확히 설명만 한다.

use std::sync::OnceLock;

use crate::error::{Result, WzError};
use crate::hash::hmac_sha256;

/// KMST1208 머리말 길이(파일 앞 난수 383바이트).
pub const HEADER_LEN: usize = 383;
/// 이 프로파일의 wz 버전(원본 `Pkg2Profile64(1208, …)`).
pub const WZ_VERSION: i32 = 1208;
/// `KnownWzVersionStrings.V410`.
pub const VERSION_STRING: &str = "v410_260106_1_A1F3C9E2";
/// 디렉터리 하나의 엔트리 수 상한(원본 `Pkg2PreReaderKMST1208.MaxEntryCount`).
pub const MAX_ENTRY_COUNT: usize = 1 << 24;

/// `hash1`을 모으는 바이트 위치(원본 `TryReadPkg2KMST1208Header`).
const HASH1_OFFSETS: [usize; 8] = [0xA1, 0xBF, 0x6C, 0x150, 0x82, 0x62, 0x135, 0x10];
/// `hash2`를 모으는 바이트 위치.
const HASH2_OFFSETS: [usize; 8] = [0x10D, 0xBE, 0xE3, 0x78, 0x85, 0x35, 0x158, 0x81];
/// `dataSize`를 모으는 바이트 위치.
const DATA_SIZE_OFFSETS: [usize; 4] = [0xC3, 0x104, 0x121, 0xFD];

const MAGIC1: u64 = 0x348E_9CFE_0D83_3B4B;
const MAGIC2: u64 = 0x03D8_71A9_03B6_DBB7;
const MAGIC3: u64 = 0xA552_1FD3_FCB4_057B;
const MAGIC4: u64 = 0x5C8E_961F_7B7B_A523;
const MAGIC5: u64 = 0x8B5A_DDDC_C28F_4A1F;
const MAGIC6: u64 = 0xBF2F_2B4E_FECC_7BE1;
const MAGIC7: u64 = 0x0D64_EE10_3D36_E75B;
const MAGIC8: u64 = 0x35EE_B102_56AA_6BD7;
const MAGIC9: u64 = 0xDADB_824F_046C_2EFF;
const MAGIC10: u64 = 0x0020_7B38_132A_02EC;

/// 판정된 KMST1208 머리말.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Kmst1208 {
    /// 헤더 해시 1(난수 시드 역할).
    pub hash1: u64,
    /// 헤더 해시 2(`hash1`과 버전 문자열로 검증된다).
    pub hash2: u64,
    /// 버전 문자열에서 나온 64비트 해시 버전.
    pub hash_version: u64,
    /// 헤더에 기록된 데이터 크기(`fileSize - 383`).
    pub data_size: u32,
}

/// 위치 의존 키 도출기. 한 파일 안에서 반복 사용하므로 `shared_hash`를 미리 계산해 둔다.
#[derive(Debug, Clone, Copy)]
pub struct Kmst1208Keys {
    hash1: u64,
    hash_version: u64,
    header_len: u32,
    shared_hash: u64,
}

impl Kmst1208Keys {
    /// 파일 하나의 키 도출기를 만든다.
    #[must_use]
    pub fn new(hash1: u64, hash_version: u64, header_len: u32) -> Self {
        Self {
            hash1,
            hash_version,
            header_len,
            shared_hash: compute_shared_hash(hash1, hash_version),
        }
    }

    /// 머리말에서 키 도출기를 만든다.
    #[must_use]
    pub fn from_header(header: &Kmst1208) -> Self {
        Self::new(header.hash1, header.hash_version, HEADER_LEN as u32)
    }

    /// 엔트리 수(암호화된 64비트 압축 정수)를 푼다.
    ///
    /// # Errors
    ///
    /// 상한(2^24)을 넘거나 `usize`로 표현할 수 없으면 실패한다.
    pub fn decrypt_entry_count(&self, encrypted: i64) -> Result<usize> {
        let key = compute_directory_count_key(self.hash_version, self.hash1);
        let raw = ((key ^ (encrypted as u64)) >> 20) as u32;
        let count = usize::try_from(raw)
            .map_err(|_| WzError::Format(format!("PKG2 엔트리 수가 범위를 벗어났다: {raw}")))?;
        if count > MAX_ENTRY_COUNT {
            return Err(WzError::Format(format!(
                "PKG2 엔트리 수가 상한({MAX_ENTRY_COUNT})을 넘는다: {count}"
            )));
        }
        Ok(count)
    }

    /// 암호화된 노드 타입 바이트를 푼다.
    ///
    /// `file_pos`는 **디렉터리 데이터 시작 기준 상대 위치**다(원본의 `filePos - headerLen`).
    #[must_use]
    pub fn decrypt_node_type(&self, file_pos: u32, encrypted: u8) -> u8 {
        let key = compute_entry_field_key(
            self.hash_version,
            self.hash1,
            self.shared_hash,
            file_pos as i32,
        );
        encrypted ^ ((key >> 11) as u8)
    }

    /// 체크섬·길이처럼 필드 위치로 감춘 32비트 값을 푼다(XOR이므로 같은 함수로 감출 수도 있다).
    #[must_use]
    pub fn decrypt_field(&self, file_pos: u32, encrypted: i32) -> i32 {
        let key = compute_entry_field_key(
            self.hash_version,
            self.hash1,
            self.shared_hash,
            file_pos as i32,
        );
        encrypted ^ (key as i32)
    }

    /// 디렉터리 이름(UTF-16LE 바이트)을 제자리에서 푼다(XOR이므로 암호화에도 같다).
    ///
    /// `file_pos`는 이름 **길이 접두사의 상대 위치**다(원본 `ApplyState(reader.Position)`).
    pub fn decrypt_name(&self, file_pos: u32, bytes: &mut [u8]) {
        let name_key = compute_dir_entry_name_key(self.shared_hash, file_pos);
        for (index, pair) in bytes.as_chunks_mut::<2>().0.iter_mut().enumerate() {
            let shift = (31_u32.wrapping_add(11_u32.wrapping_mul(index as u32))) & 0x3F;
            let key = (name_key.rotate_right(shift) & 0xFFFF) as u16;
            let value = u16::from_le_bytes([pair[0], pair[1]]) ^ key;
            pair.copy_from_slice(&value.to_le_bytes());
        }
    }

    /// 암호화된 오프셋 필드에서 실제 파일 오프셋을 계산한다.
    #[must_use]
    pub fn image_offset(&self, file_pos: u32, hashed_offset: u32) -> u32 {
        self.header_len
            .wrapping_add(self.image_offset_mask(file_pos) ^ hashed_offset.rotate_right(11))
    }

    /// 오프셋 계산에서 XOR되는 키 부분(테스트 픽스처가 역산할 때 쓴다).
    fn image_offset_mask(&self, file_pos: u32) -> u32 {
        compute_image_offset_body(
            self.hash_version,
            self.hash1,
            self.shared_hash,
            file_pos as i32,
        )
    }

    /// [`Self::image_offset`]의 역: 목표 오프셋을 암호화된 필드 값으로 만든다(테스트 전용).
    #[cfg(any(test, feature = "fixtures"))]
    pub(crate) fn encode_image_offset(&self, file_pos: u32, target: u32) -> u32 {
        let mask = self.image_offset_mask(file_pos);
        (target.wrapping_sub(self.header_len) ^ mask).rotate_left(11)
    }

    /// [`Self::decrypt_entry_count`]의 역(테스트 전용).
    #[cfg(any(test, feature = "fixtures"))]
    pub(crate) fn encode_entry_count(&self, count: u64) -> i64 {
        let key = compute_directory_count_key(self.hash_version, self.hash1);
        (key ^ (count << 20)) as i64
    }
}

/// 파일 앞부분에서 KMST1208 머리말을 판정한다. 조건이 맞지 않으면 `None`.
///
/// # 판정
///
/// * `dataSize`(마스크 해제) == `file_size - 383`
/// * `hash2`(마스크 해제) == [`compute_hash2`]`(hash1, hash_version_1208())`
#[must_use]
pub fn parse_header(buffer: &[u8; HEADER_LEN], file_size: u64) -> Option<Kmst1208> {
    let data_size = gather_u32(buffer, &DATA_SIZE_OFFSETS)? ^ mask_u32(&DATA_SIZE_OFFSETS)?;
    let expected = file_size.checked_sub(HEADER_LEN as u64)?;
    if u64::from(data_size) != expected {
        return None;
    }

    let hash1 = gather_u64(buffer, &HASH1_OFFSETS)? ^ mask_u64(&HASH1_OFFSETS)?;
    let hash2 = gather_u64(buffer, &HASH2_OFFSETS)? ^ mask_u64(&HASH2_OFFSETS)?;
    let hash_version = hash_version_1208();
    if compute_hash2(hash1, hash_version) != hash2 {
        return None;
    }

    Some(Kmst1208 {
        hash1,
        hash2,
        hash_version,
        data_size,
    })
}

/// 합성 헤더 생성(테스트 픽스처 전용): `dataSize`·`hash1`을 심고 `hash2`를 계산해 넣는다.
#[cfg(any(test, feature = "fixtures"))]
pub(crate) fn build_header(hash1: u64, data_size: u32) -> [u8; HEADER_LEN] {
    let hash2 = compute_hash2(hash1, hash_version_1208());
    let mut buffer = [0_u8; HEADER_LEN];
    for (index, offset) in DATA_SIZE_OFFSETS.iter().enumerate() {
        buffer[*offset] = data_size.to_le_bytes()[index] ^ wire_mask(*offset);
    }
    for (index, offset) in HASH1_OFFSETS.iter().enumerate() {
        buffer[*offset] = hash1.to_le_bytes()[index] ^ wire_mask(*offset);
    }
    for (index, offset) in HASH2_OFFSETS.iter().enumerate() {
        buffer[*offset] = hash2.to_le_bytes()[index] ^ wire_mask(*offset);
    }
    buffer
}

/// 원본 `ComputePkg2HashVersion1208(KnownWzVersionStrings.V410)`.
///
/// `HMAC_SHA256(key1, msg=UTF16LE(버전))` → `HMAC_SHA256(그 결과, key2)`의 앞 16바이트를
/// 두 개의 64비트로 읽어 `a ^ ROL(b, 29)`를 돌려준다.
#[must_use]
pub fn hash_version_1208() -> u64 {
    static CACHE: OnceLock<u64> = OnceLock::new();
    *CACHE.get_or_init(|| {
        const KEY1: [u8; 32] = [
            0x34, 0xD0, 0xF4, 0x29, 0x59, 0x3B, 0xE8, 0xAF, 0xA4, 0x96, 0x9F, 0x14, 0xCF, 0x4E,
            0x66, 0xF0, 0x25, 0x76, 0x6D, 0x24, 0xE0, 0x2C, 0x54, 0x2F, 0xCE, 0x40, 0x0E, 0xDC,
            0x18, 0xB3, 0xB3, 0x55,
        ];
        const KEY2: [u8; 17] = [
            0x95, 0xB3, 0xDD, 0x88, 0x4A, 0xE3, 0xE4, 0x7A, 0x3B, 0xD6, 0x4A, 0xE5, 0xB0, 0x38,
            0xB4, 0x97, 0x01,
        ];
        let message: Vec<u8> = VERSION_STRING
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect();
        let inner = hmac_sha256(&KEY1, &message);
        let outer = hmac_sha256(&inner, &KEY2);
        let low = le_u64(&outer);
        let high = le_u64(&outer[8..]);
        low ^ high.rotate_left(29)
    })
}

/// 원본 `Pkg2Kmst1208Hash.ComputeHash2`.
#[must_use]
pub fn compute_hash2(hash1: u64, hash_version: u64) -> u64 {
    let shared = compute_shared_hash(hash1, hash_version);
    let mixed = mix_rol18_41(shared ^ 0xC565_BDCD_03A9_8872);
    let rotated = mix_xor34_32((shared ^ MAGIC10).rotate_left(28));
    let rotated = xor_shift_right(rotated, 31);
    mixed ^ rotated.rotate_left(29) ^ (mixed >> 27)
}

/// 원본 `Pkg2Kmst1208Hash.ComputeSharedHash`.
fn compute_shared_hash(hash1: u64, hash_version: u64) -> u64 {
    let header_hash = mix_rol27_44(hash1.wrapping_sub(0x716D_61B4_4622_4A6D));
    let header_hash = xor_shift_right(header_hash, 28);
    let version_value = (hash_version ^ 0x1E1F_8E71_B938_A7E1).rotate_left(28);
    let version_hash = xor_shift_right(mix_xor34_32(version_value), 31);
    let mixed = mix_xor31_ror27(header_hash ^ version_hash ^ MAGIC8);
    let value = version_hash ^ mixed ^ header_hash.rotate_right(19) ^ (mixed >> 30);
    xor_shift_right(mul_xor_right(value, 0x71E6_EFA7_890B_49D7, 28), 34)
}

/// 원본 `Pkg2Kmst1208Hash.ComputeDirectoryCountKey`.
fn compute_directory_count_key(hash_version: u64, hash1: u64) -> u64 {
    let header_hash = mix_rol18_41(hash1 ^ MAGIC9);
    let version_value = (hash_version ^ MAGIC10).rotate_left(28);
    let version_hash = mix_xor34_32(version_value);
    let mixed = header_hash ^ version_hash ^ ((header_hash ^ (version_hash >> 4)) >> 27);
    let value = (hash1 ^ hash_version ^ 0x067F_5742_CA97_D7F9).wrapping_add(0x7797_9B71_3DBB_074A);
    let value = mix_rol27_44(value);
    let value = xor_shift_right(value, 28) ^ mixed.wrapping_add(mixed.rotate_right(28));
    xor_shift_right(value, 28)
}

/// 원본 `Pkg2Kmst1208Hash.ComputeDirEntryNameKey`.
fn compute_dir_entry_name_key(shared_hash: u64, file_pos: u32) -> u64 {
    let mut position_hash = 0xE415_0772_966F_4E81_u64.wrapping_mul(u64::from(file_pos));
    position_hash ^= position_hash.rotate_right(25);
    let mixed = mix_xor31_ror27(position_hash.wrapping_add(shared_hash) ^ MAGIC8);
    let rotated = mix_rol18_41(shared_hash ^ position_hash.rotate_left(32) ^ MAGIC9);
    let value =
        0x56E9_5F80_4A4C_D699_u64.wrapping_mul(mixed ^ rotated ^ ((rotated ^ (mixed >> 3)) >> 27));
    xor_shift_right(value, 31)
}

/// 원본 `Pkg2Kmst1208Hash.ComputeEntryFieldKey`.
fn compute_entry_field_key(hash_version: u64, hash1: u64, shared_hash: u64, file_pos: i32) -> u32 {
    let mixed = ((shared_hash >> 7) ^ (shared_hash >> 32)) as u32;
    let position_term = xor_shift_right32(294_617_447_i32.wrapping_mul(file_pos) as u32, 12);
    let mut key = mixed
        .wrapping_add((hash1 ^ (hash_version >> 32)) as u32)
        .wrapping_add(position_term);
    let distance = (((hash1 >> 32) as u32) ^ (mixed >> 5)) & 0x1F;
    key = key.rotate_right(distance);
    key = 1_021_519_063_u32.wrapping_mul(key);
    let value = 277_150_939_u32
        .wrapping_mul(mixed)
        .wrapping_add(xor_shift_right32(key, 13));
    value ^ value.rotate_left(16)
}

/// 원본 `ComputeImageOffset`의 오프셋 부분(헤더 길이를 더하기 전).
fn compute_image_offset_body(
    hash_version: u64,
    hash1: u64,
    shared_hash: u64,
    file_pos: i32,
) -> u32 {
    let mixed = (shared_hash >> 17) as u32;
    let position_term = (-1_918_831_151_i32).wrapping_mul(file_pos) as u32;
    let mut key = mixed.wrapping_add((hash_version >> 16) as u32) ^ position_term;
    let distance = (mixed ^ ((hash1 >> 40) & 0xFF) as u32) & 0x1F;
    key = key.rotate_left(distance);
    key = 1_442_009_253_u32.wrapping_mul(key);
    xor_shift_right32(key, 15) ^ (1_030_949_161_u64.wrapping_mul(hash1) as u32)
}

fn xor_shift_right(value: u64, shift: u32) -> u64 {
    value ^ (value >> shift)
}

fn xor_shift_right32(value: u32, shift: u32) -> u32 {
    value ^ (value >> shift)
}

fn mul_xor_right(value: u64, multiplier: u64, shift: u32) -> u64 {
    multiplier.wrapping_mul(xor_shift_right(value, shift))
}

fn mix_rol27_44(value: u64) -> u64 {
    MAGIC1.wrapping_mul(value ^ value.rotate_right(27) ^ value.rotate_right(44))
}

fn mix_xor34_32(value: u64) -> u64 {
    mul_xor_right(mul_xor_right(value, MAGIC2, 34), MAGIC3, 32)
}

fn mix_xor31_ror27(value: u64) -> u64 {
    mul_xor_right(
        mul_xor_right(value, MAGIC4, 31).rotate_right(27),
        MAGIC5,
        31,
    )
}

fn mix_rol18_41(value: u64) -> u64 {
    let mixed = MAGIC6.wrapping_mul(value ^ value.rotate_left(18) ^ value.rotate_left(41));
    mul_xor_right(mixed, MAGIC7, 34)
}

/// 위치별 마스크 바이트(원본 `GatherMask`의 KMST1208 분기).
fn wire_mask(offset: usize) -> u8 {
    let offset = offset as u32;
    ((0x61_u32.wrapping_mul(offset >> 2)) ^ 0xF0_u32.wrapping_sub(0x0B_u32.wrapping_mul(offset)))
        as u8
}

fn gather_u32(buffer: &[u8; HEADER_LEN], offsets: &[usize; 4]) -> Option<u32> {
    let bytes = [
        *buffer.get(offsets[0])?,
        *buffer.get(offsets[1])?,
        *buffer.get(offsets[2])?,
        *buffer.get(offsets[3])?,
    ];
    Some(u32::from_le_bytes(bytes))
}

fn gather_u64(buffer: &[u8; HEADER_LEN], offsets: &[usize; 8]) -> Option<u64> {
    let mut bytes = [0_u8; 8];
    for (slot, offset) in bytes.iter_mut().zip(offsets) {
        *slot = *buffer.get(*offset)?;
    }
    Some(u64::from_le_bytes(bytes))
}

fn mask_u32(offsets: &[usize; 4]) -> Option<u32> {
    let mut bytes = [0_u8; 4];
    for (slot, offset) in bytes.iter_mut().zip(offsets) {
        *slot = wire_mask(*offset);
    }
    Some(u32::from_le_bytes(bytes))
}

fn mask_u64(offsets: &[usize; 8]) -> Option<u64> {
    let mut bytes = [0_u8; 8];
    for (slot, offset) in bytes.iter_mut().zip(offsets) {
        *slot = wire_mask(*offset);
    }
    Some(u64::from_le_bytes(bytes))
}

fn le_u64(bytes: &[u8]) -> u64 {
    let mut buffer = [0_u8; 8];
    if let Some(head) = bytes.get(..8) {
        buffer.copy_from_slice(head);
    }
    u64::from_le_bytes(buffer)
}

#[cfg(test)]
mod tests {
    use super::{
        HEADER_LEN, Kmst1208Keys, compute_hash2, hash_version_1208, parse_header, wire_mask,
    };

    #[test]
    fn hash_version_matches_real_header_calculation() {
        // 실제 KMST1208 파일(String.wz)의 hash2 검증에서 얻은 값.
        assert_eq!(hash_version_1208(), 0x62D3_5AC4_8C7A_7391);
    }

    #[test]
    fn mask_is_position_dependent() {
        // 같은 4바이트 gathered 값이라도 위치가 다르면 다른 마스크가 된다.
        assert_ne!(wire_mask(0xC3), wire_mask(0x104));
        assert_eq!(
            wire_mask(0xC3),
            (0x61u32.wrapping_mul(0xC3 >> 2) ^ 0xF0u32.wrapping_sub(0x0B * 0xC3)) as u8
        );
    }

    #[test]
    fn parse_header_rejects_wrong_size_and_hash() {
        let hash1 = 0x0123_4567_89AB_CDEF_u64;
        let buffer = super::build_header(hash1, 9);
        let hash2 = compute_hash2(hash1, hash_version_1208());

        let parsed = parse_header(&buffer, HEADER_LEN as u64 + 9).expect("판정");
        assert_eq!(parsed.hash1, hash1);
        assert_eq!(parsed.hash2, hash2);
        assert_eq!(parsed.data_size, 9);

        // 파일 크기가 다르면 dataSize 조건에서 걸린다.
        assert!(parse_header(&buffer, HEADER_LEN as u64 + 10).is_none());

        // hash2 한 바이트를 뒤집으면 판정이 깨진다.
        let mut broken = buffer;
        broken[super::HASH2_OFFSETS[0]] ^= 0x01;
        assert!(parse_header(&broken, HEADER_LEN as u64 + 9).is_none());
    }

    #[test]
    fn entry_count_inverse_roundtrips() {
        let keys = Kmst1208Keys::new(0xDEAD_BEEF_0123_4567, hash_version_1208(), 383);
        for count in [0_u64, 1, 2, 7, 255, 100_000] {
            let encoded = keys.encode_entry_count(count);
            assert_eq!(
                keys.decrypt_entry_count(encoded).expect("복호"),
                count as usize
            );
        }
        // 상한을 넘는 수는 오류다.
        assert!(keys.decrypt_entry_count(i64::MAX).is_err());
    }
}
