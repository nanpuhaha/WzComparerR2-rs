//! 합성 `.ms` 컨테이너 생성기(테스트 전용, WZ-10).
//!
//! 게임 자산 대신 **합성 MS 파일**로 v1(Snow2)·v2(ChaCha20) 골든 기준선을 만든다.
//! 쓰기는 읽기의 역순이다:
//!
//! 1. 파일명에서 난수 길이·엔트리 시작 위치를 같은 식으로 계산한다.
//! 2. 소금 문자열을 무작위 바이트와 XOR해 감춘다.
//! 3. 헤더(`hash`/`version`/`entryCount`)를 v1은 Snow2, v2는 ChaCha20으로 감싼다.
//! 4. 엔트리 테이블(이름·체크섬·플래그·위치·크기·키)을 별도 키로 감싼다.
//! 5. 이미지 본문을 엔트리 키로 감싼다(v1은 앞 1024바이트 두 번, v2는 앞 1024바이트만).
//!
//! 읽기 코드와 같은 상수·식을 쓰므로, 파서가 이 파일을 그대로 복원하면 양쪽 규칙이 맞는다.
//! (실제 데이터 검증은 `tests/real_wz.rs`의 `real_ms_containers_parse`가 따로 한다.)

use crate::crypto::chacha20::{BLOCK_LEN, ChaCha20, KEY_LEN, NONCE_LEN};
use crate::crypto::snow2::Snow2;
use crate::ms::{MsEntry, MsVersion};

/// v2 키 난독화 상수(읽기 쪽과 같은 값이어야 한다).
const OBSCURE: [u8; 32] = [
    0x7B, 0x2F, 0x35, 0x48, 0x43, 0x95, 0x02, 0xB9, 0xAE, 0x91, 0xA6, 0xE1, 0xD8, 0xD6, 0x24, 0xB4,
    0x33, 0x10, 0x1D, 0x3D, 0xC1, 0xBB, 0xC6, 0xF4, 0xA5, 0xFE, 0xB3, 0x69, 0x6B, 0x56, 0xE4, 0x75,
];

/// 소금 문자열(읽기 쪽이 복원할 수 있는 임의의 ASCII).
const KEY_SALT: &str = "p1ckleMSfixture#2026";

/// 엔트리 하나(이름 + 복호 전 이미지 바이트).
pub(crate) struct MsFixtureEntry {
    /// `Mob/0100000.img` 같은 경로 이름.
    pub name: &'static str,
    /// 이미지 바이트(암호화 전).
    pub payload: Vec<u8>,
}

fn random_byte_count(file_name: &str) -> usize {
    let sum: usize = file_name.encode_utf16().map(usize::from).sum();
    sum % 312 + 30
}

fn entry_slack(file_name: &str, version: MsVersion) -> usize {
    let sum: usize = file_name
        .encode_utf16()
        .map(|unit| usize::from(unit) * 3)
        .sum();
    match version {
        MsVersion::V1 => sum % 212 + 33,
        MsVersion::V2 => sum % 212 + 64,
    }
}

fn align_1024(position: usize) -> usize {
    if position & 0x3ff == 0 {
        position
    } else {
        position - (position & 0x3ff) + 0x400
    }
}

fn key_hash(salt: &[u16]) -> u32 {
    let mut hash: u32 = 0x811C_9DC5;
    for unit in salt {
        hash = (hash ^ u32::from(*unit)).wrapping_mul(0x0100_0193);
    }
    hash
}

fn digits(value: u32) -> Vec<u8> {
    value.to_string().bytes().map(|byte| byte - b'0').collect()
}

/// 엔트리 이름과 16바이트 키로 이미지 키를 만든다(읽기 쪽 `entry_key`와 같은 식).
fn image_key(salt: &[u16], entry_name: &str, entry_key: &[u8; 16], length: usize) -> Vec<u8> {
    let hash = key_hash(salt);
    let digits = digits(hash);
    let name: Vec<u16> = entry_name.encode_utf16().collect();
    let mut key = vec![0_u8; length];
    for (index, byte) in key.iter_mut().enumerate() {
        let name_unit = u32::from(name[index % name.len()]);
        let d0 = u32::from(digits[index % digits.len()]);
        let d1 = u32::from(digits[(index + 1) % digits.len()]);
        let d2 = usize::from(digits[(index + 2) % digits.len()]);
        let key_byte = u32::from(entry_key[(d2 + index) % entry_key.len()]);
        *byte = (index as u32)
            .wrapping_add(name_unit.wrapping_mul(d0 % 2 + key_byte + (d1 + index as u32) % 5))
            as u8;
    }
    key
}

/// v2 논스·카운터(읽기 쪽 `chacha20_nonce_counter`와 같은 식).
fn chacha_nonce_counter(salt: &[u16]) -> ([u8; NONCE_LEN], u32) {
    let hash = key_hash(salt);
    let hash2 = hash >> 1;
    let hash3 = hash2 ^ 0x6C;
    let mut data = [0_u8; 12];
    data[0..4].copy_from_slice(&hash.to_le_bytes());
    data[4..8].copy_from_slice(&hash2.to_le_bytes());
    data[8..12].copy_from_slice(&hash3.to_le_bytes());
    let mut a: i64 = 0;
    let mut b: i64 = 0;
    let mut c: i64 = 90;
    let mut d: i64 = 0;
    for (index, byte) in data.iter_mut().enumerate() {
        let index_i = index as i64;
        let mixed = d + 11 * (index_i / 11) + (c ^ ((index as u32) >> 2) as i64) + (a ^ b);
        *byte ^= mixed as u8;
        d -= 1;
        a += 8;
        b += 17;
        c += 43;
    }
    let mut nonce = [0_u8; NONCE_LEN];
    nonce[4..].copy_from_slice(&data[0..8]);
    let counter = u32::from_le_bytes([data[8], data[9], data[10], data[11]]);
    (nonce, counter)
}

fn name_with_salt(file_name: &str, salt: &str) -> Vec<u16> {
    let mut units: Vec<u16> = file_name.encode_utf16().collect();
    units.extend(salt.encode_utf16());
    units
}

fn entry_table_key(units: &[u16], version: MsVersion) -> Vec<u8> {
    let length = match version {
        MsVersion::V1 => 16,
        MsVersion::V2 => KEY_LEN,
    };
    let mut key = vec![0_u8; length];
    for (index, byte) in key.iter_mut().enumerate() {
        let unit = units[units.len() - 1 - index % units.len()];
        let mixed = (index as u32 + (index as u32 % 3 + 2) * u32::from(unit)) as u8;
        *byte = match version {
            MsVersion::V1 => mixed,
            MsVersion::V2 => mixed ^ OBSCURE[index],
        };
    }
    key
}

fn write_i32(out: &mut Vec<u8>, value: i32) {
    out.extend_from_slice(&value.to_le_bytes());
}

/// 합성 MS 컨테이너를 만든다.
///
/// `file_name`의 대소문자는 원본처럼 소문자로 키를 만든다.
#[must_use]
pub(crate) fn build_ms(file_name: &str, version: MsVersion, entries: &[MsFixtureEntry]) -> Vec<u8> {
    let key_name = file_name.to_ascii_lowercase();
    let salt_units: Vec<u16> = KEY_SALT.encode_utf16().collect();
    let salt_bytes_len = salt_units.len() * 2;
    let random_len = random_byte_count(&key_name);
    let units = name_with_salt(&key_name, KEY_SALT);

    // 1) 난수. v2는 읽을 때 `(sbyte >> 1)`을 하므로 0~63 값만 만들 수 있다.
    let effective: Vec<u8> = (0..random_len)
        .map(|index| u8::try_from((index * 37 + 11) % 64).unwrap_or(1))
        .collect();
    let randomness: Vec<u8> = effective
        .iter()
        .map(|byte| match version {
            MsVersion::V2 => (byte << 1) | 1,
            MsVersion::V1 => *byte,
        })
        .collect();

    let mut file = Vec::new();
    file.extend_from_slice(&randomness);

    // 2) 버전 바이트(v2만 암호화해서 둔다).
    let file_version = version.file_version();
    let mut encrypted_version = None;
    if version == MsVersion::V2 {
        let encrypted = file_version ^ effective[0];
        file.push(encrypted);
        encrypted_version = Some(encrypted);
    }

    // 3) 소금 문자열(암호화된 길이 + XOR한 바이트).
    // 읽기는 `(byte)hashedSaltLen ^ 난수[0]`을 **문자 수**로 쓰므로 그 역으로 적는다.
    let salt_chars = u8::try_from(salt_units.len()).unwrap_or(0);
    let hashed_salt_len = i32::from(salt_chars ^ effective[0]);
    write_i32(&mut file, hashed_salt_len);
    let mut salt_bytes = Vec::with_capacity(salt_bytes_len);
    for (index, unit) in salt_units.iter().enumerate() {
        let random_byte = effective.get(index).copied().unwrap_or(0);
        let stored = match version {
            MsVersion::V1 => random_byte ^ (*unit as u8),
            MsVersion::V2 => {
                // 읽기: a = 난수 ^ 저장값; 문자 = ((a|0x4B)<<1) - a - 75.
                // OR 때문에 닫힌 역함수가 없어 256가지를 훑어 a를 찾는다(픽스처 생성 전용).
                let target = i64::from(*unit);
                let a = (0..=255_u8)
                    .find(|candidate| {
                        let value = i64::from(*candidate);
                        ((value | 0x4B) << 1) - value - 75 == target
                    })
                    .unwrap_or(0);
                random_byte ^ a
            }
        };
        // v2는 두 번째 바이트를 0으로 둔다(읽기는 짝수 바이트만 쓴다).
        salt_bytes.push(stored);
        salt_bytes.push(0);
    }
    file.extend_from_slice(&salt_bytes);

    // 4) 헤더.
    let entry_count = i32::try_from(entries.len()).unwrap_or(0);
    let salt_u16: Vec<u16> = salt_bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|chunk| u16::from_le_bytes(*chunk))
        .collect();
    let mut hash = match encrypted_version {
        Some(encrypted) => {
            hashed_salt_len + i32::from(encrypted) + i32::from(file_version) + entry_count
        }
        None => hashed_salt_len + i32::from(file_version) + entry_count,
    };
    for unit in &salt_u16 {
        hash = hash.wrapping_add(i32::from(*unit));
    }
    let header_start = file.len();
    let mut header = Vec::new();
    write_i32(&mut header, hash);
    if version == MsVersion::V1 {
        header.push(file_version);
    }
    write_i32(&mut header, entry_count);

    let encrypted_header = match version {
        MsVersion::V1 => {
            let mut key = [0_u8; 16];
            for (index, byte) in key.iter_mut().enumerate() {
                *byte = (u32::from(units[index % units.len()]) + index as u32) as u8;
            }
            let mut plain = header;
            Snow2::new(&key, &[]).expect("snow2").encrypt(&mut plain);
            plain
        }
        MsVersion::V2 => {
            let mut key = [0_u8; KEY_LEN];
            for (index, byte) in key.iter_mut().enumerate() {
                *byte =
                    ((u32::from(units[index % units.len()]) + index as u32) as u8) ^ OBSCURE[index];
            }
            let mut plain = header;
            ChaCha20::new(&key, &[0; NONCE_LEN], 0)
                .expect("chacha20")
                .apply(&mut plain);
            plain
        }
    };
    file.extend_from_slice(&encrypted_header);

    // 5) 엔트리 테이블(난수 여백 뒤).
    let entry_start = header_start + encrypted_header.len() + entry_slack(&key_name, version);
    file.extend(std::iter::repeat_n(0xEE_u8, entry_start - file.len()));

    // 이미지 본문은 엔트리 뒤 1024바이트 경계에서 시작한다. 위치는 1024 단위 블록 번호로 적는다.
    let table_plain_len = entries
        .iter()
        .map(|entry| {
            let name_bytes = entry.name.encode_utf16().count() * 2;
            let tail = if version == MsVersion::V2 { 8 } else { 0 };
            4 + name_bytes + 7 * 4 + 16 + tail
        })
        .sum::<usize>();
    let entry_end = match version {
        MsVersion::V1 => entry_start + table_plain_len.div_ceil(4) * 4,
        MsVersion::V2 => entry_start + table_plain_len.div_ceil(BLOCK_LEN) * BLOCK_LEN,
    };
    let data_start = align_1024(entry_end);

    // 엔트리마다 키와 이미지 본문을 준비한다.
    struct Prepared {
        entry: MsEntry,
        payload: Vec<u8>,
    }
    let mut prepared: Vec<Prepared> = Vec::new();
    let mut offset_blocks: u32 = 0;
    for (index, source) in entries.iter().enumerate() {
        let mut key = [0u8; 16];
        for (position, byte) in key.iter_mut().enumerate() {
            *byte = u8::try_from((index * 17 + position * 7 + 3) % 251).unwrap_or(1);
        }
        let size = source.payload.len();
        // MS는 본문을 1024바이트 블록으로 자르므로 정렬 크기도 1024의 배수다.
        let size_aligned = size.div_ceil(1024) * 1024;
        let calculated = 6
            + i32::try_from(offset_blocks).unwrap_or(0)
            + i32::try_from(size).unwrap_or(0)
            + i32::try_from(size_aligned).unwrap_or(0)
            + key.iter().map(|byte| i32::from(*byte)).sum::<i32>();

        // 이미지 본문 암호화.
        let mut payload = source.payload.clone();
        match version {
            MsVersion::V1 => {
                let image_key = image_key(&salt_units, source.name, &key, 16);
                let doubled = payload.len().min(1024);
                let mut first = Snow2::new(&image_key, &[]).expect("snow2");
                let mut second = Snow2::new(&image_key, &[]).expect("snow2");
                first.encrypt(&mut payload[..doubled]);
                second.encrypt(&mut payload[..doubled]);
                if payload.len() > doubled {
                    first.encrypt(&mut payload[doubled..]);
                }
            }
            MsVersion::V2 => {
                let mut image_key = image_key(&salt_units, source.name, &key, KEY_LEN);
                for (byte, obscure) in image_key.iter_mut().zip(OBSCURE.iter()) {
                    *byte ^= obscure;
                }
                let (nonce, counter) = chacha_nonce_counter(&salt_units);
                let head = payload.len().min(1024);
                ChaCha20::new(&image_key, &nonce, counter)
                    .expect("chacha20")
                    .apply(&mut payload[..head]);
            }
        }

        prepared.push(Prepared {
            entry: MsEntry {
                name: source.name.to_owned(),
                checksum: calculated,
                flags: 6,
                start_pos: u64::from(offset_blocks),
                size: u32::try_from(size).unwrap_or(0),
                size_aligned: u32::try_from(size_aligned).unwrap_or(0),
                unknown1: 0,
                unknown2: 0,
                key,
                unknown3: 0,
                unknown4: 0,
                calculated_checksum: calculated,
            },
            payload,
        });
        offset_blocks += u32::try_from(size_aligned / 1024).unwrap_or(0);
    }

    // 엔트리 테이블. v2는 읽기 쪽 `ChaCha20Reader`의 레코드 경계 카운터 초기화까지 그대로 흉내 낸다.
    let table_key = entry_table_key(&units, version);
    let mut table = Vec::new();
    let mut writer = TableWriter::new(version, &table_key);
    for prepared in &prepared {
        let name: Vec<u16> = prepared.entry.name.encode_utf16().collect();
        let mut name_len = Vec::new();
        write_i32(&mut name_len, i32::try_from(name.len()).unwrap_or(0));
        writer.field(&name_len);
        let mut name_bytes = Vec::new();
        for unit in &name {
            name_bytes.extend_from_slice(&unit.to_le_bytes());
        }
        writer.field(&name_bytes);

        let mut ints = Vec::new();
        write_i32(&mut ints, prepared.entry.checksum);
        writer.field(&ints);
        let mut ints = Vec::new();
        write_i32(&mut ints, prepared.entry.flags);
        writer.field(&ints);
        let mut ints = Vec::new();
        write_i32(
            &mut ints,
            i32::try_from(prepared.entry.start_pos).unwrap_or(0),
        );
        writer.field(&ints);
        let mut ints = Vec::new();
        write_i32(&mut ints, i32::try_from(prepared.entry.size).unwrap_or(0));
        writer.field(&ints);
        let mut ints = Vec::new();
        write_i32(
            &mut ints,
            i32::try_from(prepared.entry.size_aligned).unwrap_or(0),
        );
        writer.field(&ints);
        let mut ints = Vec::new();
        write_i32(&mut ints, prepared.entry.unknown1);
        writer.field(&ints);
        let mut ints = Vec::new();
        write_i32(&mut ints, prepared.entry.unknown2);
        writer.field(&ints);
        writer.field(&prepared.entry.key);
        if version == MsVersion::V2 {
            let mut ints = Vec::new();
            write_i32(&mut ints, prepared.entry.unknown3);
            writer.field(&ints);
            let mut ints = Vec::new();
            write_i32(&mut ints, prepared.entry.unknown4);
            writer.field(&ints);
        }
    }
    writer.finish(&mut table);
    file.extend_from_slice(&table);
    file.extend(std::iter::repeat_n(0_u8, data_start - file.len()));

    // 이미지 본문(1024 정렬 블록).
    for prepared in &prepared {
        file.extend_from_slice(&prepared.payload);
        let padded = usize::try_from(prepared.entry.size_aligned).unwrap_or(0);
        file.extend(std::iter::repeat_n(0_u8, padded - prepared.payload.len()));
    }
    file
}

/// 엔트리 테이블 쓰기(원본 읽기 리더의 역순).
///
/// v1은 4바이트 워드 단위 연속 스트림이라 표 전체를 한 번에 암호화한다(필드 경계는 무관).
/// v2는 64바이트 블록 단위이고 **필드 하나가 블록 경계에서 끝나면 카운터를 0으로 되돌린다**
/// (원본 `ChaCha20Reader`). 이 규칙을 빼면 두 번째 엔트리부터 이름·크기가 어긋난다.
struct TableWriter {
    version: MsVersion,
    key: Vec<u8>,
    chacha: Option<ChaCha20>,
    buffer: [u8; BLOCK_LEN],
    filled: usize,
    out: Vec<u8>,
}

impl TableWriter {
    fn new(version: MsVersion, key: &[u8]) -> Self {
        let chacha = match version {
            MsVersion::V1 => None,
            MsVersion::V2 => Some(ChaCha20::new(key, &[0; NONCE_LEN], 0).expect("chacha20")),
        };
        Self {
            version,
            key: key.to_vec(),
            chacha,
            buffer: [0; BLOCK_LEN],
            filled: 0,
            out: Vec::new(),
        }
    }

    fn field(&mut self, bytes: &[u8]) {
        match self.version {
            MsVersion::V1 => self.out.extend_from_slice(bytes),
            MsVersion::V2 => {
                let mut rest = bytes;
                while !rest.is_empty() {
                    let take = (BLOCK_LEN - self.filled).min(rest.len());
                    self.buffer[self.filled..self.filled + take].copy_from_slice(&rest[..take]);
                    self.filled += take;
                    rest = &rest[take..];
                    if self.filled >= BLOCK_LEN {
                        self.flush_block();
                    }
                }
                // 필드가 **정확히** 블록 경계에서 끝났을 때만 카운터를 되돌린다(원본과 같다).
                if self.filled == 0
                    && let Some(chacha) = self.chacha.as_mut()
                {
                    chacha.reset_counter();
                }
            }
        }
    }

    fn flush_block(&mut self) {
        if let Some(chacha) = self.chacha.as_mut() {
            chacha.apply(&mut self.buffer);
        }
        self.out.extend_from_slice(&self.buffer);
        self.buffer = [0; BLOCK_LEN];
        self.filled = 0;
    }

    fn finish(mut self, table: &mut Vec<u8>) {
        match self.version {
            MsVersion::V1 => {
                let mut data = self.out;
                Snow2::new(&self.key, &[])
                    .expect("snow2")
                    .encrypt(&mut data);
                table.extend_from_slice(&data);
            }
            MsVersion::V2 => {
                if self.filled > 0 {
                    self.flush_block();
                }
                table.extend_from_slice(&self.out);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{MsVersion, build_ms};
    use crate::fixture_ms::MsFixtureEntry;

    fn entries() -> Vec<MsFixtureEntry> {
        vec![
            MsFixtureEntry {
                name: "Mob/0000000.img",
                payload: b"first-image-payload".to_vec(),
            },
            MsFixtureEntry {
                name: "Mob/0000001.img",
                payload: b"second".to_vec(),
            },
        ]
    }

    #[test]
    fn synthetic_containers_round_trip() {
        for version in [MsVersion::V1, MsVersion::V2] {
            let bytes = build_ms("Mob_00000.ms", version, &entries());
            let file = crate::ms::MsFile::from_bytes("Mob_00000.ms", bytes)
                .unwrap_or_else(|err| panic!("{version:?}: {err}"));
            assert_eq!(file.header.version, version);
            assert_eq!(file.entries.len(), 2);
            assert_eq!(file.entries[0].name, "Mob/0000000.img");
            assert_eq!(file.entries[1].name, "Mob/0000001.img");
        }
    }
}
