//! `.ms` 컨테이너(WZ-10): v1(Snow2)·v2(ChaCha20) 헤더·엔트리·이미지 복호.
//!
//! MS는 WZ와 별개의 컨테이너로, 이미지 하나가 `이름/경로.img` 엔트리 하나에 대응한다.
//! 키는 **파일명 + 헤더의 소금 문자열**에서 유도하고, 엔트리마다 16바이트 키가 따로 있다.
//!
//! # 원본 대조
//!
//! * `Ms_File.cs` / `Ms_FileV2.cs` — 헤더(난수 건너뛰기, 소금 복호, 해시 검증), 엔트리 테이블
//!   복호, `GetDirTree`.
//! * `Ms_Image.cs` / `Ms_ImageV2.cs` — 엔트리 키 유도와 이미지 복호(v1은 앞 1024바이트를 두 번,
//!   v2는 앞 1024바이트만 ChaCha20, 나머지는 평문).
//! * `Ms_Entry.cs` / `Ms_Header.cs` — 필드 구성.
//!
//! # 원본과 다른 점(의도)
//!
//! * 원본은 v1을 먼저 시도하고 실패하면 v2를 시도한다([`MsFile::open`]). 여기서도 같다.
//! * 원본 `Ms_File`은 파일 스트림을 열어 두고 임의 위치를 읽는다. 여기서는 필요한 구간만
//!   읽는다(`MsSource`). 큰 파일(수백 MB)을 통째로 들고 있지 않으려는 선택이다.
//! * 원본 `Wz_Image.CalcCheckSum`은 MS에서 `CalculatedCheckSum`(플래그·위치·크기·키 합)을
//!   돌려준다. 여기서는 [`MsEntry::calculated_checksum`]으로 미리 계산해 두고 이미지를 열 때
//!   비교한다.

use std::fs::File;
use std::io::{ErrorKind, Read, Seek, SeekFrom};
use std::path::Path;

use crate::crypto::chacha20::{BLOCK_LEN, ChaCha20, KEY_LEN, NONCE_LEN};
use crate::crypto::snow2::Snow2;
use crate::error::{Result, WzError};
use crate::image::WzImage;
use crate::node::{MsImageRef, WzNode, WzValue};

/// MS 컨테이너 버전.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MsVersion {
    /// v1 — Snow2(Snow 2.0), 헤더 파일 버전 2.
    V1,
    /// v2 — ChaCha20, 헤더 파일 버전 4.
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

    /// 헤더에 기록되는 파일 버전.
    #[must_use]
    pub const fn file_version(self) -> u8 {
        match self {
            Self::V1 => 2,
            Self::V2 => 4,
        }
    }
}

/// 엔트리 테이블 앞에 오는 난수 길이(원본 `ReadHeader`의 `randByteCount`).
///
/// C# `string`의 `char` 합이므로 UTF-16 코드 단위(`u16`)를 기준으로 합산한다.
fn random_byte_count(file_name: &str) -> u64 {
    let sum: u64 = file_name.encode_utf16().map(u64::from).sum();
    sum % 312 + 30
}

/// 엔트리 테이블 시작까지의 여분(원본의 `... % 212 + 33` / `... % 212 + 64`).
fn entry_start_slack(file_name: &str, version: MsVersion) -> u64 {
    let sum: u64 = file_name
        .encode_utf16()
        .map(|unit| u64::from(unit) * 3)
        .sum();
    match version {
        MsVersion::V1 => sum % 212 + 33,
        MsVersion::V2 => sum % 212 + 64,
    }
}

/// 엔트리 이름 UTF-16 코드 단위 상한(악의적 길이 필드로 인한 OOM 방어).
const MAX_ENTRY_NAME_UNITS: usize = 65_536;
/// MS 엔트리 하나의 최소 직렬화 길이(이름 길이 4 + 정수 7개 28 + 키 16 = 48바이트).
const MIN_ENTRY_BYTES: u64 = 48;

/// v2 이미지 키·논스에 쓰는 난독화 상수(원본 `Ms_FileV2.chacha20KeyObscure`).
const CHACHA20_KEY_OBSCURE: [u8; 32] = [
    0x7B, 0x2F, 0x35, 0x48, 0x43, 0x95, 0x02, 0xB9, 0xAE, 0x91, 0xA6, 0xE1, 0xD8, 0xD6, 0x24, 0xB4,
    0x33, 0x10, 0x1D, 0x3D, 0xC1, 0xBB, 0xC6, 0xF4, 0xA5, 0xFE, 0xB3, 0x69, 0x6B, 0x56, 0xE4, 0x75,
];

/// MS 헤더 정보(원본 `Ms_Header`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MsHeader {
    /// 컨테이너 버전.
    pub version: MsVersion,
    /// 파일에 기록된 버전(2 또는 4).
    pub file_version: u8,
    /// 헤더에 담긴 소금 문자열(표시용, 잘못된 UTF-16은 치환 문자로 바뀐다).
    pub key_salt: String,
    /// 소금의 UTF-16 코드 단위(키 유도는 이 값을 쓴다 — 원본은 `char`).
    pub key_salt_units: Vec<u16>,
    /// 해시 검증에 성공한 값.
    pub header_hash: i32,
    /// 엔트리 수.
    pub entry_count: i32,
    /// 9바이트(v1)/8바이트(v2) 헤더의 파일 위치.
    pub header_start: u64,
    /// 엔트리 테이블 시작 위치.
    pub entry_start: u64,
    /// 이미지 데이터 시작 위치(1024바이트 정렬).
    pub data_start: u64,
}

impl MsHeader {
    /// 키 유도에 쓰는 "파일명 + 소금"의 UTF-16 코드 단위.
    #[must_use]
    pub fn name_with_salt_units(&self, file_name: &str) -> Vec<u16> {
        let mut units: Vec<u16> = file_name.encode_utf16().collect();
        units.extend_from_slice(&self.key_salt_units);
        units
    }
}

/// MS 안의 이미지 엔트리 하나(원본 `Ms_Entry`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MsEntry {
    /// `Mob/0100000.img` 같은 전체 경로 이름.
    pub name: String,
    /// 엔트리에 기록된 체크섬.
    pub checksum: i32,
    /// 플래그.
    pub flags: i32,
    /// 데이터 시작 위치(1024 정렬 뒤 절대 위치로 바뀐 값).
    pub start_pos: u64,
    /// 데이터 길이(바이트).
    pub size: u32,
    /// 1024 정렬된 길이.
    pub size_aligned: u32,
    /// 원본이 해석하지 않는 필드 1.
    pub unknown1: i32,
    /// 원본이 해석하지 않는 필드 2.
    pub unknown2: i32,
    /// 엔트리별 16바이트 키.
    pub key: [u8; 16],
    /// v2 전용 미해석 필드 3(v1은 0).
    pub unknown3: i32,
    /// v2 전용 미해석 필드 4(v1은 0).
    pub unknown4: i32,
    /// 원본 `CalculatedCheckSum`(플래그·위치·크기·키 합).
    pub calculated_checksum: i32,
}

impl MsEntry {
    /// 마지막 경로 조각(이미지 이름). 예: `Mob/0100000.img` → `0100000.img`.
    #[must_use]
    pub fn image_name(&self) -> &str {
        self.name.rsplit('/').next().unwrap_or(self.name.as_str())
    }
}

/// MS 파일 바이트 공급원.
#[derive(Debug)]
enum MsSource {
    /// 디스크 파일(열어 둔 핸들로 필요한 구간만 읽는다).
    File {
        file: std::sync::Mutex<File>,
        len: u64,
    },
    /// 메모리(합성 픽스처 테스트용).
    Memory(Vec<u8>),
}

impl MsSource {
    fn open(path: &Path) -> Result<Self> {
        let file = File::open(path)?;
        let len = file.metadata()?.len();
        Ok(Self::File {
            file: std::sync::Mutex::new(file),
            len,
        })
    }

    fn len(&self) -> u64 {
        match self {
            Self::File { len, .. } => *len,
            Self::Memory(data) => data.len() as u64,
        }
    }

    fn read_at(&self, offset: u64, out: &mut [u8]) -> Result<()> {
        let end = offset
            .checked_add(out.len() as u64)
            .ok_or_else(|| WzError::Format("MS 읽기 범위가 넘친다".to_owned()))?;
        if end > self.len() {
            return Err(short_read());
        }
        match self {
            Self::File { file, .. } => {
                let mut guard = file
                    .lock()
                    .map_err(|_| WzError::Io(std::io::Error::other("MS 파일 잠금이 손상됐다")))?;
                guard.seek(SeekFrom::Start(offset))?;
                guard.read_exact(out)?;
                Ok(())
            }
            Self::Memory(data) => {
                out.copy_from_slice(&data[offset as usize..end as usize]);
                Ok(())
            }
        }
    }

    fn read(&self, offset: u64, length: usize) -> Result<Vec<u8>> {
        let end = offset
            .checked_add(length as u64)
            .ok_or_else(|| WzError::Format("MS 읽기 범위가 넘친다".to_owned()))?;
        if end > self.len() {
            return Err(short_read());
        }
        let mut buffer = vec![0_u8; length];
        self.read_at(offset, &mut buffer)?;
        Ok(buffer)
    }
}

/// MS 엔트리 테이블을 64 KiB 청크로 순차 스트리밍하는 버퍼 리더.
struct MsStream<'a> {
    source: &'a MsSource,
    offset: u64,
    end: u64,
    buf: Vec<u8>,
    buf_pos: usize,
    buf_len: usize,
}

impl<'a> MsStream<'a> {
    const BUF_CAP: usize = 64 * 1024;

    fn new(source: &'a MsSource, start: u64) -> Self {
        Self {
            source,
            offset: start,
            end: source.len(),
            buf: Vec::new(),
            buf_pos: 0,
            buf_len: 0,
        }
    }

    fn remaining(&self) -> u64 {
        let buffered = (self.buf_len - self.buf_pos) as u64;
        let unbuffered = self.end.saturating_sub(self.offset);
        buffered.saturating_add(unbuffered)
    }

    fn read_exact(&mut self, mut out: &mut [u8]) -> Result<()> {
        if (out.len() as u64) > self.remaining() {
            return Err(short_read());
        }
        while !out.is_empty() {
            if self.buf_pos < self.buf_len {
                let avail = self.buf_len - self.buf_pos;
                let take = avail.min(out.len());
                out[..take].copy_from_slice(&self.buf[self.buf_pos..self.buf_pos + take]);
                self.buf_pos += take;
                out = &mut out[take..];
            } else if out.len() >= Self::BUF_CAP {
                let len = out.len() as u64;
                self.source.read_at(self.offset, out)?;
                self.offset += len;
                break;
            } else {
                let unbuffered = self.end.saturating_sub(self.offset);
                if unbuffered == 0 {
                    return Err(short_read());
                }
                let to_read =
                    usize::try_from(unbuffered.min(Self::BUF_CAP as u64)).unwrap_or(Self::BUF_CAP);
                if self.buf.len() < to_read {
                    self.buf.resize(to_read, 0);
                }
                self.source.read_at(self.offset, &mut self.buf[..to_read])?;
                self.offset += to_read as u64;
                self.buf_pos = 0;
                self.buf_len = to_read;
            }
        }
        Ok(())
    }
}

/// 구간이 짧아 더 읽어야 함을 알리는 오류.
fn short_read() -> WzError {
    WzError::Io(std::io::Error::new(
        ErrorKind::UnexpectedEof,
        "MS 구간이 짧다",
    ))
}

/// 파싱된 MS 파일.
#[derive(Debug)]
pub struct MsFile {
    /// 표시용 파일 이름(원본 대소문자 유지).
    pub file_name: String,
    /// 헤더.
    pub header: MsHeader,
    /// 엔트리 목록.
    pub entries: Vec<MsEntry>,
    /// `GetDirTree`가 만든 루트(자식은 경로 디렉터리, 잎은 이미지 노드).
    pub root: WzNode,
    source: MsSource,
}

impl MsFile {
    /// 파일을 연다(v1 → v2 순서로 시도, 원본 `Wz_Structure`와 같다).
    ///
    /// # Errors
    ///
    /// 두 버전 모두 헤더·엔트리 검증에 실패하면 [`WzError::Format`].
    pub fn open(path: &Path) -> Result<Self> {
        let file_name = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .ok_or_else(|| WzError::Format(format!("{}: 파일 이름이 없다", path.display())))?;
        let source = MsSource::open(path)?;
        Self::parse_with_source(source, &file_name)
    }

    /// 메모리 바이트로 연다(합성 픽스처·테스트용).
    ///
    /// # Errors
    ///
    /// [`Self::open`]과 같다.
    pub fn from_bytes(file_name: impl Into<String>, data: Vec<u8>) -> Result<Self> {
        let file_name = file_name.into();
        Self::parse_with_source(MsSource::Memory(data), &file_name)
    }

    fn parse_with_source(source: MsSource, file_name: &str) -> Result<Self> {
        if file_name.is_empty() {
            return Err(WzError::Format("MS 파일 이름이 비어 있다".to_owned()));
        }
        let mut errors = Vec::new();
        for version in [MsVersion::V1, MsVersion::V2] {
            match Self::parse_version(&source, file_name, version) {
                Ok(parsed) => {
                    return Ok(Self {
                        file_name: parsed.file_name,
                        header: parsed.header,
                        entries: parsed.entries,
                        root: parsed.root,
                        source,
                    });
                }
                Err(err) => errors.push(format!("{}: {err}", version.label())),
            }
        }
        Err(WzError::Format(format!(
            "{file_name}: MS v1/v2 어느 쪽으로도 열지 못했다({})",
            errors.join(" / ")
        )))
    }

    fn parse_version(source: &MsSource, file_name: &str, version: MsVersion) -> Result<ParsedMs> {
        let key_name = file_name.to_ascii_lowercase();
        let header = read_header(source, &key_name, version)?;
        let (entries, consumed) = read_entries(source, &key_name, &header, version)?;

        let mut header = header;
        let entry_end = header.entry_start + consumed;
        header.data_start = align_1024(entry_end);

        let mut entries = entries;
        for entry in &mut entries {
            let offset = entry.start_pos;
            entry.start_pos = header
                .data_start
                .checked_add(offset.checked_mul(1024).ok_or_else(|| {
                    WzError::Format(format!("{}: 엔트리 위치가 넘친다", entry.name))
                })?)
                .ok_or_else(|| WzError::Format(format!("{}: 엔트리 위치가 넘친다", entry.name)))?;
        }

        let root = build_tree(file_name, &entries)?;
        Ok(ParsedMs {
            file_name: file_name.to_owned(),
            header,
            entries,
            root,
        })
    }

    /// 경로 이름으로 엔트리를 찾는다(`Mob/0100000.img`).
    #[must_use]
    pub fn entry(&self, name: &str) -> Option<&MsEntry> {
        self.entries.iter().find(|entry| entry.name == name)
    }

    /// 트리 노드(이미지 노드)로 엔트리 색인을 찾는다.
    ///
    /// # Errors
    ///
    /// 노드가 MS 이미지가 아니거나 색인이 범위를 벗어나면 오류.
    pub fn entry_index_of(&self, node: &WzNode) -> Result<usize> {
        let WzValue::MsImage(image) = &node.value else {
            return Err(WzError::Format(format!(
                "{}: MS 이미지 노드가 아니다({})",
                node.name,
                node.value.type_name()
            )));
        };
        let index = usize::try_from(image.entry)
            .map_err(|_| WzError::Format("엔트리 색인이 범위를 벗어났다".to_owned()))?;
        if index >= self.entries.len() {
            return Err(WzError::Format(format!(
                "{}: 엔트리 색인 {index}이 없다(총 {})",
                node.name,
                self.entries.len()
            )));
        }
        Ok(index)
    }

    /// 엔트리 하나의 **복호된** `.img` 바이트(원본 `Ms_Image.OpenRead`).
    ///
    /// # Errors
    ///
    /// 체크섬이 맞지 않거나, 파일 범위를 벗어나거나, 키 유도에 실패하면 오류.
    pub fn image_bytes(&self, index: usize) -> Result<Vec<u8>> {
        let entry = self
            .entries
            .get(index)
            .ok_or_else(|| WzError::Format(format!("MS 엔트리 {index}이 없다")))?;
        if entry.calculated_checksum != entry.checksum {
            return Err(WzError::Format(format!(
                "{}: 엔트리 체크섬이 맞지 않는다(기록 {}, 계산 {})",
                entry.name, entry.checksum, entry.calculated_checksum
            )));
        }
        let size = usize::try_from(entry.size)
            .map_err(|_| WzError::Format(format!("{}: 크기가 범위를 벗어났다", entry.name)))?;
        let mut data = self.source.read(entry.start_pos, size)?;

        match self.header.version {
            MsVersion::V1 => self.decrypt_image_v1(entry, &mut data)?,
            MsVersion::V2 => self.decrypt_image_v2(entry, &mut data)?,
        }
        Ok(data)
    }

    /// 트리 노드로 `.img`를 연다(체크섬 뒤 문자열 키를 BMS→KMS→GMS 순서로 판별).
    ///
    /// # Errors
    ///
    /// [`Self::image_bytes`]나 [`WzImage::parse`]가 실패하면 오류.
    pub fn open_image(&self, node: &WzNode) -> Result<WzImage> {
        let index = self.entry_index_of(node)?;
        self.open_image_entry(index)
    }

    /// 엔트리 색인으로 `.img`를 연다.
    ///
    /// # Errors
    ///
    /// [`Self::image_bytes`]나 [`WzImage::parse`]가 실패하면 오류.
    pub fn open_image_entry(&self, index: usize) -> Result<WzImage> {
        let entry = self
            .entries
            .get(index)
            .ok_or_else(|| WzError::Format(format!("MS 엔트리 {index}이 없다")))?;
        let data = self.image_bytes(index)?;
        let name = entry.image_name().to_owned();
        let mut first_error = None;
        for kind in [
            crate::crypto::KeyKind::Bms,
            crate::crypto::KeyKind::Kms,
            crate::crypto::KeyKind::Gms,
        ] {
            match WzImage::parse_for_probe(name.clone(), 0, None, data.clone(), kind) {
                Ok(image) => return Ok(image),
                Err(err @ WzError::Unsupported(_)) => return Err(err),
                Err(err) => {
                    if first_error.is_none() {
                        first_error = Some(err);
                    }
                }
            }
        }
        Err(first_error.unwrap_or_else(|| {
            WzError::Format(format!("{name}: 어떤 키로도 MS 이미지를 풀지 못했다"))
        }))
    }

    /// v1 이미지 복호: 앞 1024바이트는 **두 번**, 나머지는 한 번 Snow2로 뺀다.
    ///
    /// 원본은 `CryptoStream`을 겹쳐 읽어 같은 키 스트림을 두 번 적용한다. 여기서는 같은 키의
    /// [`Snow2`]를 두 개 만들어 앞부분을 두 번 복호하고, 첫 번째 인스턴스로 나머지를 이어 복호한다
    /// (키 스트림 위치가 이어져야 하므로 인스턴스를 새로 만들지 않는다).
    fn decrypt_image_v1(&self, entry: &MsEntry, data: &mut [u8]) -> Result<()> {
        let key = self.entry_key(entry, 16)?;
        let doubled = data.len().min(1024);
        let mut first = Snow2::new(&key, &[])?;
        let mut second = Snow2::new(&key, &[])?;
        first.decrypt(&mut data[..doubled]);
        second.decrypt(&mut data[..doubled]);
        if data.len() > doubled {
            first.decrypt(&mut data[doubled..]);
        }
        Ok(())
    }

    /// v2 이미지 복호: 앞 1024바이트만 ChaCha20, 나머지는 평문(원본 `Ms_ImageV2.OpenRead`).
    fn decrypt_image_v2(&self, entry: &MsEntry, data: &mut [u8]) -> Result<()> {
        let mut key = self.entry_key(entry, KEY_LEN)?;
        for (byte, obscure) in key.iter_mut().zip(CHACHA20_KEY_OBSCURE.iter()) {
            *byte ^= obscure;
        }
        let (nonce, counter) = self.chacha20_nonce_counter(entry)?;
        let head = data.len().min(1024);
        ChaCha20::new(&key, &nonce, counter)?.apply(&mut data[..head]);
        Ok(())
    }

    /// 엔트리 키(원본 `Ms_Image.OpenRead` / `Ms_ImageV2.OpenRead`).
    ///
    /// `length`는 v1이 16, v2가 32다. 유도식은 같고 v2만 뒤에 난독화 상수를 XOR한다.
    fn entry_key(&self, entry: &MsEntry, length: usize) -> Result<Vec<u8>> {
        if entry.name.is_empty() {
            return Err(WzError::Format(format!(
                "{}: 엔트리 이름이 비어 키를 만들 수 없다",
                self.file_name
            )));
        }
        let key_hash = key_hash(&self.header.key_salt_units);
        let digits = decimal_digits(key_hash);
        if digits.is_empty() {
            return Err(WzError::Crypto("소금 해시의 자릿수가 없다".to_owned()));
        }
        let name_units: Vec<u16> = entry.name.encode_utf16().collect();
        let mut key = vec![0_u8; length];
        for (index, byte) in key.iter_mut().enumerate() {
            let name_unit = u32::from(name_units[index % name_units.len()]);
            let digit0 = u32::from(digits[index % digits.len()]);
            let digit2 = usize::from(digits[(index + 2) % digits.len()]);
            let digit1 = u32::from(digits[(index + 1) % digits.len()]);
            let entry_byte = u32::from(entry.key[(digit2 + index) % entry.key.len()]);
            let value = (index as u32).wrapping_add(
                name_unit.wrapping_mul(digit0 % 2 + entry_byte + (digit1 + index as u32) % 5),
            );
            *byte = value as u8;
        }
        Ok(key)
    }

    /// v2 이미지의 논스(12바이트)와 시작 카운터(원본 `Ms_ImageV2.OpenRead`).
    fn chacha20_nonce_counter(&self, entry: &MsEntry) -> Result<([u8; NONCE_LEN], u32)> {
        let _ = entry;
        let key_hash = key_hash(&self.header.key_salt_units);
        let key_hash2 = key_hash >> 1;
        let key_hash3 = key_hash2 ^ 0x6C;

        let mut data = [0_u8; 12];
        data[0..4].copy_from_slice(&key_hash.to_le_bytes());
        data[4..8].copy_from_slice(&key_hash2.to_le_bytes());
        data[8..12].copy_from_slice(&key_hash3.to_le_bytes());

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
        Ok((nonce, counter))
    }
}

/// 원본 `Ms_Image.OpenRead`의 FNV-1a 소금 해시(문자 단위).
fn key_hash(salt_units: &[u16]) -> u32 {
    let mut hash: u32 = 0x811C_9DC5;
    for unit in salt_units {
        hash = (hash ^ u32::from(*unit)).wrapping_mul(0x0100_0193);
    }
    hash
}

/// 해시의 10진 자릿수(원본 `keyHash.ToString().Select(v => v - '0')`).
fn decimal_digits(value: u32) -> Vec<u8> {
    value
        .to_string()
        .bytes()
        .map(|byte| byte.saturating_sub(b'0'))
        .collect()
}

fn align_1024(position: u64) -> u64 {
    if position & 0x3ff == 0 {
        position
    } else {
        position - (position & 0x3ff) + 0x400
    }
}

struct ParsedMs {
    file_name: String,
    header: MsHeader,
    entries: Vec<MsEntry>,
    root: WzNode,
}

/// 헤더를 읽고 검증한다(원본 `Ms_File.ReadHeader` / `Ms_FileV2.ReadHeader`).
fn read_header(source: &MsSource, key_name: &str, version: MsVersion) -> Result<MsHeader> {
    let random_len = random_byte_count(key_name);
    // 필요한 최대 길이: 난수 + 버전 1 + 길이 4 + 소금(255×2) + 헤더 9. 넉넉히 읽는다.
    let probe_len = usize::try_from(source.len().min(random_len + 1024)).unwrap_or(0);
    let probe = source.read(0, probe_len)?;

    let mut random: Vec<u8> = probe
        .get(..usize::try_from(random_len).unwrap_or(0))
        .ok_or_else(|| WzError::Format(format!("{key_name}: 헤더 난수 구간이 잘렸다")))?
        .to_vec();
    if version == MsVersion::V2 {
        for byte in &mut random {
            *byte = ((*byte as i8) >> 1) as u8;
        }
    }
    let first_random = *random
        .first()
        .ok_or_else(|| WzError::Format(format!("{key_name}: 헤더 난수가 비었다")))?;

    let mut position = usize::try_from(random_len).unwrap_or(0);
    let mut file_version = version.file_version();
    // v2는 암호화된 버전 바이트가 해시에 함께 들어간다(원본 `actualHash`).
    let mut encrypted_version: i32 = 0;
    if version == MsVersion::V2 {
        let encrypted = *probe
            .get(position)
            .ok_or_else(|| WzError::Format(format!("{key_name}: 버전 바이트가 잘렸다")))?;
        encrypted_version = i32::from(encrypted);
        file_version = encrypted ^ first_random;
        if file_version != version.file_version() {
            return Err(WzError::Format(format!(
                "{key_name}: 버전이 다르다(기대 {}, 실제 {file_version})",
                version.file_version()
            )));
        }
        position += 1;
    }

    let hashed_salt_len = read_i32_at(&probe, position, key_name)?;
    position += 4;
    let salt_len = (hashed_salt_len as u8) ^ first_random;
    let salt_len = usize::from(salt_len);
    let salt_bytes = probe
        .get(position..position + salt_len * 2)
        .ok_or_else(|| WzError::Format(format!("{key_name}: 소금 문자열이 잘렸다")))?
        .to_vec();
    position += salt_len * 2;

    let mut salt_units = Vec::with_capacity(salt_len);
    for index in 0..salt_len {
        let random_byte = *random
            .get(index)
            .ok_or_else(|| WzError::Format(format!("{key_name}: 소금 난수가 모자란다")))?;
        let xored = i64::from(random_byte ^ salt_bytes[index * 2]);
        let unit = match version {
            MsVersion::V1 => xored,
            MsVersion::V2 => ((xored | 0x4B) << 1) - xored - 75,
        };
        salt_units.push(unit as u16);
    }
    let key_salt = String::from_utf16_lossy(&salt_units);

    let header_start = position as u64;
    let header_len = match version {
        MsVersion::V1 => 9,
        MsVersion::V2 => 8,
    };
    let encrypted_header = probe
        .get(position..position + header_len)
        .ok_or_else(|| WzError::Format(format!("{key_name}: 헤더가 잘렸다")))?
        .to_vec();

    let mut units: Vec<u16> = key_name.encode_utf16().collect();
    units.extend_from_slice(&salt_units);

    let (hash, entry_count) = decrypt_header(version, &units, &encrypted_header)?;

    let salt_u16_bytes: Vec<u16> = salt_bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|chunk| u16::from_le_bytes(*chunk))
        .collect();
    // 원본 C#의 `int actualHash`는 32비트 부호 있는 정수로 래핑 덧셈한다.
    let mut actual = hashed_salt_len
        .wrapping_add(encrypted_version)
        .wrapping_add(i32::from(file_version))
        .wrapping_add(entry_count);
    for unit in &salt_u16_bytes {
        actual = actual.wrapping_add(i32::from(*unit));
    }
    if hash != actual {
        return Err(WzError::Format(format!(
            "{key_name}: 헤더 해시가 다르다(기록 {hash}, 계산 {actual}; salt_len={salt_len}, hashed_salt_len={hashed_salt_len}, version={file_version}, entries={entry_count})"
        )));
    }

    let entry_start = header_start
        .checked_add(header_len as u64)
        .and_then(|value| value.checked_add(entry_start_slack(key_name, version)))
        .ok_or_else(|| WzError::Format(format!("{key_name}: 엔트리 위치가 넘친다")))?;

    Ok(MsHeader {
        version,
        file_version,
        key_salt,
        key_salt_units: salt_units,
        header_hash: hash,
        entry_count,
        header_start,
        entry_start,
        data_start: 0,
    })
}

/// 헤더 9바이트(v1)/8바이트(v2)를 복호해 `(hash, entryCount)`를 꺼낸다.
fn decrypt_header(version: MsVersion, units: &[u16], encrypted: &[u8]) -> Result<(i32, i32)> {
    if units.is_empty() {
        return Err(WzError::Crypto(
            "MS 헤더 키를 만들 이름+소금이 없다".to_owned(),
        ));
    }
    match version {
        MsVersion::V1 => {
            let mut key = [0_u8; 16];
            for (index, byte) in key.iter_mut().enumerate() {
                let unit = units[index % units.len()];
                *byte = (u32::from(unit) + index as u32) as u8;
            }
            let mut plain = encrypted.to_vec();
            Snow2::new(&key, &[])?.decrypt(&mut plain);
            let hash = read_i32_at(&plain, 0, "MS v1 헤더")?;
            let file_version = *plain
                .get(4)
                .ok_or_else(|| WzError::Format("MS v1 헤더에 버전이 없다".to_owned()))?;
            if file_version != MsVersion::V1.file_version() {
                return Err(WzError::Format(format!(
                    "MS v1 헤더 버전이 다르다(기대 2, 실제 {file_version})"
                )));
            }
            let entry_count = read_i32_at(&plain, 5, "MS v1 헤더")?;
            Ok((hash, entry_count))
        }
        MsVersion::V2 => {
            let mut key = [0_u8; KEY_LEN];
            for (index, byte) in key.iter_mut().enumerate() {
                let unit = units[index % units.len()];
                *byte = ((u32::from(unit) + index as u32) as u8) ^ CHACHA20_KEY_OBSCURE[index];
            }
            let mut plain = encrypted.to_vec();
            ChaCha20::new(&key, &[0_u8; NONCE_LEN], 0)?.apply(&mut plain);
            let hash = read_i32_at(&plain, 0, "MS v2 헤더")?;
            let entry_count = read_i32_at(&plain, 4, "MS v2 헤더")?;
            Ok((hash, entry_count))
        }
    }
}

fn read_i32_at(data: &[u8], offset: usize, name: &str) -> Result<i32> {
    let bytes = data.get(offset..offset + 4).ok_or_else(|| {
        WzError::Format(format!("{name}: 4바이트를 읽을 수 없다(offset {offset})"))
    })?;
    Ok(i32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}

/// 엔트리 테이블을 스트리밍으로 한 번만 복호하며 읽는다.
///
/// 반환값은 `(엔트리들, 실제로 소비한 바이트 수)`. 원본은 기반 스트림 위치(블록 단위로 앞서 나간
/// 위치)를 데이터 시작 계산에 쓰므로, 여기서도 같은 의미의 값을 돌려준다.
fn read_entries(
    source: &MsSource,
    key_name: &str,
    header: &MsHeader,
    version: MsVersion,
) -> Result<(Vec<MsEntry>, u64)> {
    let count = header.entry_count;
    if count < 0 {
        return Err(WzError::Format(format!(
            "{key_name}: 엔트리 수가 음수다({count})"
        )));
    }
    if count == 0 {
        return Ok((Vec::new(), 0));
    }
    let available = source.len().saturating_sub(header.entry_start);
    let count_usize = usize::try_from(count)
        .map_err(|_| WzError::Format(format!("{key_name}: 엔트리 수가 범위를 벗어났다")))?;
    if (count_usize as u64) > available / MIN_ENTRY_BYTES {
        return Err(WzError::Format(format!(
            "{key_name}: 엔트리 수({count_usize})가 남은 파일 크기({available}바이트)와 맞지 않는다"
        )));
    }

    let units = header.name_with_salt_units(key_name);
    if units.is_empty() {
        return Err(WzError::Crypto(format!(
            "{key_name}: 엔트리 키를 만들 이름+소금이 없다"
        )));
    }
    let stream = MsStream::new(source, header.entry_start);
    let mut reader: Box<dyn MsEntryReader + '_> = match version {
        MsVersion::V1 => {
            let mut key = [0_u8; 16];
            for (index, byte) in key.iter_mut().enumerate() {
                let unit = units[units.len() - 1 - index % units.len()];
                *byte = (index as u32 + (index as u32 % 3 + 2) * u32::from(unit)) as u8;
            }
            Box::new(Snow2EntryReader::new(stream, &key)?)
        }
        MsVersion::V2 => {
            let mut key = [0_u8; KEY_LEN];
            for (index, byte) in key.iter_mut().enumerate() {
                let unit = units[units.len() - 1 - index % units.len()];
                *byte = ((index as u32 + (index as u32 % 3 + 2) * u32::from(unit)) as u8)
                    ^ CHACHA20_KEY_OBSCURE[index];
            }
            Box::new(ChaChaEntryReader::new(stream, &key)?)
        }
    };

    let mut entries = Vec::with_capacity(count_usize.min(4096));
    for index in 0..count_usize {
        let name = reader.read_name()?;
        let checksum = reader.read_i32()?;
        let flags = reader.read_i32()?;
        let start = reader.read_i32()?;
        let size = reader.read_i32()?;
        let size_aligned = reader.read_i32()?;
        let unknown1 = reader.read_i32()?;
        let unknown2 = reader.read_i32()?;
        let mut key = [0_u8; 16];
        reader.read_exact(&mut key)?;
        let (unknown3, unknown4) = if version == MsVersion::V2 {
            (reader.read_i32()?, reader.read_i32()?)
        } else {
            (0, 0)
        };
        if size < 0 || size_aligned < 0 || start < 0 {
            return Err(WzError::Format(format!(
                "{key_name}: 엔트리 {index}({name})의 위치·크기가 음수다(start {start}, size {size}, aligned {size_aligned})"
            )));
        }
        let calculated = flags
            .wrapping_add(start)
            .wrapping_add(size)
            .wrapping_add(size_aligned)
            .wrapping_add(unknown1)
            .wrapping_add(key.iter().map(|byte| i32::from(*byte)).sum::<i32>());
        entries.push(MsEntry {
            name,
            checksum,
            flags,
            start_pos: u64::try_from(start)
                .map_err(|_| WzError::Format("엔트리 위치가 음수다".to_owned()))?,
            size: u32::try_from(size)
                .map_err(|_| WzError::Format("엔트리 크기가 범위를 벗어났다".to_owned()))?,
            size_aligned: u32::try_from(size_aligned)
                .map_err(|_| WzError::Format("정렬 크기가 범위를 벗어났다".to_owned()))?,
            unknown1,
            unknown2,
            key,
            unknown3,
            unknown4,
            calculated_checksum: calculated,
        });
    }
    Ok((entries, reader.consumed()))
}

/// 엔트리 테이블을 순서대로 복호하는 리더.
trait MsEntryReader {
    fn read_exact(&mut self, out: &mut [u8]) -> Result<()>;
    fn remaining(&self) -> u64;
    fn consumed(&self) -> u64;

    fn read_i32(&mut self) -> Result<i32> {
        let mut buffer = [0_u8; 4];
        self.read_exact(&mut buffer)?;
        Ok(i32::from_le_bytes(buffer))
    }

    fn read_name(&mut self) -> Result<String> {
        let length = self.read_i32()?;
        if length < 0 {
            return Err(WzError::Format(format!(
                "엔트리 이름 길이가 음수다({length})"
            )));
        }
        let length = usize::try_from(length)
            .map_err(|_| WzError::Format("엔트리 이름 길이가 범위를 벗어났다".to_owned()))?;
        if length > MAX_ENTRY_NAME_UNITS {
            return Err(WzError::Format(format!(
                "엔트리 이름 길이가 상한({MAX_ENTRY_NAME_UNITS})을 넘는다({length})"
            )));
        }
        let byte_len = length
            .checked_mul(2)
            .ok_or_else(|| WzError::Format("엔트리 이름 바이트 길이가 넘친다".to_owned()))?;
        if (byte_len as u64) > self.remaining() {
            return Err(short_read());
        }
        let mut bytes = vec![0_u8; byte_len];
        self.read_exact(&mut bytes)?;
        let units: Vec<u16> = bytes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|chunk| u16::from_le_bytes(*chunk))
            .collect();
        Ok(String::from_utf16_lossy(&units))
    }
}

/// v1 엔트리 리더: Snow2(4바이트 워드) 복호.
struct Snow2EntryReader<'a> {
    stream: MsStream<'a>,
    cipher: Snow2,
    /// 아직 쓰지 않은 복호된 워드.
    pending: [u8; 4],
    pending_len: usize,
    pending_pos: usize,
    /// 기반 스트림 위치(4바이트 정렬로 앞서 나간다 — 원본 `CryptoStream`과 같다).
    position: u64,
}

impl<'a> Snow2EntryReader<'a> {
    fn new(stream: MsStream<'a>, key: &[u8]) -> Result<Self> {
        Ok(Self {
            stream,
            cipher: Snow2::new(key, &[])?,
            pending: [0; 4],
            pending_len: 0,
            pending_pos: 0,
            position: 0,
        })
    }
}

impl MsEntryReader for Snow2EntryReader<'_> {
    fn read_exact(&mut self, out: &mut [u8]) -> Result<()> {
        let mut written = 0;
        while written < out.len() {
            if self.pending_pos >= self.pending_len {
                self.stream.read_exact(&mut self.pending)?;
                self.cipher.decrypt(&mut self.pending);
                self.pending_len = 4;
                self.pending_pos = 0;
                self.position += 4;
            }
            let take = (out.len() - written).min(self.pending_len - self.pending_pos);
            out[written..written + take]
                .copy_from_slice(&self.pending[self.pending_pos..self.pending_pos + take]);
            self.pending_pos += take;
            written += take;
        }
        Ok(())
    }

    fn remaining(&self) -> u64 {
        (self.pending_len - self.pending_pos) as u64 + self.stream.remaining()
    }

    fn consumed(&self) -> u64 {
        self.position
    }
}

/// v2 엔트리 리더: ChaCha20(64바이트 블록, 경계에서 카운터 초기화 — 원본 `ChaCha20Reader`).
struct ChaChaEntryReader<'a> {
    stream: MsStream<'a>,
    cipher: ChaCha20,
    buffer: [u8; BLOCK_LEN],
    read: usize,
    position: u64,
}

impl<'a> ChaChaEntryReader<'a> {
    fn new(stream: MsStream<'a>, key: &[u8]) -> Result<Self> {
        Ok(Self {
            stream,
            cipher: ChaCha20::new(key, &[0_u8; NONCE_LEN], 0)?,
            buffer: [0; BLOCK_LEN],
            read: BLOCK_LEN,
            position: 0,
        })
    }
}

impl MsEntryReader for ChaChaEntryReader<'_> {
    fn read_exact(&mut self, out: &mut [u8]) -> Result<()> {
        let mut written = 0;
        while written < out.len() {
            if self.read >= BLOCK_LEN {
                self.stream.read_exact(&mut self.buffer)?;
                self.cipher.apply(&mut self.buffer);
                self.read = 0;
                self.position += BLOCK_LEN as u64;
            }
            let take = (out.len() - written).min(BLOCK_LEN - self.read);
            out[written..written + take].copy_from_slice(&self.buffer[self.read..self.read + take]);
            self.read += take;
            written += take;
        }
        if self.read >= BLOCK_LEN {
            // 원본은 레코드가 블록 경계에서 끝나면 카운터를 0으로 되돌린다.
            self.cipher.reset_counter();
        }
        Ok(())
    }

    fn remaining(&self) -> u64 {
        (BLOCK_LEN - self.read) as u64 + self.stream.remaining()
    }

    fn consumed(&self) -> u64 {
        self.position
    }
}

/// 엔트리 경로로 디렉터리 트리를 만든다(원본 `GetDirTree`).
///
/// 같은 경로가 여러 번 나오면 마지막 것이 이긴다(원본도 값을 덮어쓴다).
fn build_tree(file_name: &str, entries: &[MsEntry]) -> Result<WzNode> {
    let mut root = WzNode::directory(file_name);
    for (index, entry) in entries.iter().enumerate() {
        let segments: Vec<&str> = entry
            .name
            .split('/')
            .filter(|part| !part.is_empty())
            .collect();
        if segments.is_empty() {
            return Err(WzError::Format(format!(
                "{file_name}: 빈 엔트리 이름(색인 {index})"
            )));
        }
        let mut current = &mut root;
        for segment in &segments[..segments.len() - 1] {
            let position = current
                .children
                .iter()
                .position(|child| child.name == *segment);
            let next = match position {
                Some(position) => &mut current.children[position],
                None => {
                    current.children.push(WzNode::directory(*segment));
                    let last = current.children.len() - 1;
                    &mut current.children[last]
                }
            };
            current = next;
        }
        let leaf_name = segments[segments.len() - 1];
        let leaf_value = WzValue::MsImage(MsImageRef {
            entry: u32::try_from(index)
                .map_err(|_| WzError::Format("엔트리 색인이 u32를 넘는다".to_owned()))?,
            offset: entry.start_pos,
            size: entry.size,
            checksum: entry.checksum,
        });
        match current
            .children
            .iter_mut()
            .find(|child| child.name == leaf_name)
        {
            Some(existing) => existing.value = leaf_value,
            None => current.children.push(WzNode::new(leaf_name, leaf_value)),
        }
    }
    Ok(root)
}

#[cfg(test)]
mod tests {
    use super::{MsEntry, MsFile, MsVersion, align_1024, decimal_digits, key_hash};

    #[test]
    fn version_labels() {
        assert_eq!(MsVersion::V1.label(), "MS v1 (Snow2)");
        assert_eq!(MsVersion::V2.label(), "MS v2 (ChaCha20)");
        assert_eq!(MsVersion::V1.file_version(), 2);
        assert_eq!(MsVersion::V2.file_version(), 4);
    }

    #[test]
    fn data_start_aligns_up_to_1024() {
        assert_eq!(align_1024(0), 0);
        assert_eq!(align_1024(1024), 1024);
        assert_eq!(align_1024(1025), 2048);
        assert_eq!(align_1024(2047), 2048);
    }

    #[test]
    fn key_hash_is_fnv1a_over_units() {
        // "abc"의 FNV-1a(32비트)는 0x1a47e90b.
        assert_eq!(
            key_hash(&[u16::from(b'a'), u16::from(b'b'), u16::from(b'c')]),
            0x1a47_e90b
        );
        assert_eq!(key_hash(&[]), 0x811C_9DC5);
    }

    #[test]
    fn decimal_digits_split_number() {
        assert_eq!(decimal_digits(0), vec![0]);
        assert_eq!(
            decimal_digits(3_437_843_742),
            vec![3, 4, 3, 7, 8, 4, 3, 7, 4, 2]
        );
    }

    #[test]
    fn unknown_version_bytes_are_rejected() {
        // 아무 바이트나 넣으면 v1도 v2도 아니므로 명시적으로 실패해야 한다.
        let data = vec![0_u8; 4096];
        let err = MsFile::from_bytes("Empty.ms", data).unwrap_err();
        assert!(err.to_string().contains("MS v1/v2"), "{err}");
    }

    #[test]
    fn entry_helpers() {
        let entry = MsEntry {
            name: "Mob/0100000.img".to_owned(),
            checksum: 1,
            flags: 6,
            start_pos: 0,
            size: 207,
            size_aligned: 256,
            unknown1: 0,
            unknown2: 0,
            key: [0; 16],
            unknown3: 0,
            unknown4: 0,
            calculated_checksum: 1,
        };
        assert_eq!(entry.image_name(), "0100000.img");
    }

    #[test]
    fn empty_file_name_and_empty_units_do_not_panic() {
        assert!(MsFile::from_bytes("", vec![0_u8; 43]).is_err());
        assert!(super::decrypt_header(MsVersion::V1, &[], &[0_u8; 9]).is_err());
        assert!(super::decrypt_header(MsVersion::V2, &[], &[0_u8; 8]).is_err());
    }

    #[test]
    fn read_name_rejects_absurd_length_before_allocating() {
        use super::{MsEntryReader, MsSource, MsStream, Snow2EntryReader};
        use crate::crypto::snow2::Snow2;

        // `length = i32::MAX` (4 GiB * 2)
        let mut plain = Vec::new();
        plain.extend_from_slice(&i32::MAX.to_le_bytes());
        let key = [0x11_u8; 16];
        let mut cipher = Snow2::new(&key, &[]).expect("snow2");
        let mut encrypted = plain;
        cipher.encrypt(&mut encrypted);

        let source = MsSource::Memory(encrypted);
        let mut reader = Snow2EntryReader::new(MsStream::new(&source, 0), &key).expect("reader");
        let err = reader.read_name().unwrap_err();
        assert!(matches!(err, crate::WzError::Format(_)), "{err}");

        // `length = 1000` (상한 이내이지만 4바이트 남은 입력보다 큼 → short_read로 거부)
        let mut plain2 = Vec::new();
        plain2.extend_from_slice(&1000_i32.to_le_bytes());
        let mut cipher2 = Snow2::new(&key, &[]).expect("snow2");
        let mut encrypted2 = plain2;
        cipher2.encrypt(&mut encrypted2);

        let source2 = MsSource::Memory(encrypted2);
        let mut reader2 = Snow2EntryReader::new(MsStream::new(&source2, 0), &key).expect("reader");
        let err2 = reader2.read_name().unwrap_err();
        assert!(matches!(err2, crate::WzError::Io(_)), "{err2}");
    }

    #[test]
    fn wrapping_32bit_header_hash_is_accepted() {
        use crate::crypto::chacha20::{ChaCha20, KEY_LEN, NONCE_LEN};
        use crate::crypto::snow2::Snow2;

        // `hashed_salt_len` 상위 3바이트에 큰 난수를 넣어 32비트 합이 반드시 래핑되게 만든다.
        let file_name = "wrap_test.ms";
        let key_name = file_name.to_ascii_lowercase();
        let random_len = usize::try_from(super::random_byte_count(&key_name)).expect("len");
        let random: Vec<u8> = (0..random_len).map(|i| ((i * 13 + 7) % 64) as u8).collect();
        let salt = "LongSaltToWrap32Bits";
        let salt_units: Vec<u16> = salt.encode_utf16().collect();

        for version in [MsVersion::V1, MsVersion::V2] {
            let mut file = Vec::new();
            let raw_random: Vec<u8> = random
                .iter()
                .map(|b| match version {
                    MsVersion::V2 => (b << 1) | 1,
                    MsVersion::V1 => *b,
                })
                .collect();
            file.extend_from_slice(&raw_random);

            let file_version = version.file_version();
            let mut enc_ver: i32 = 0;
            if version == MsVersion::V2 {
                let ev = file_version ^ random[0];
                file.push(ev);
                enc_ver = i32::from(ev);
            }

            let low_byte = u8::try_from(salt_units.len()).expect("len") ^ random[0];
            // 상위 3바이트 = 0x7FFF_FF00 → `salt_u16`와 더하면 32비트 signed overflow 발생!
            let hashed_salt_len = ((0x7FFF_FF00_u32) | u32::from(low_byte)) as i32;
            file.extend_from_slice(&hashed_salt_len.to_le_bytes());

            let mut salt_bytes = Vec::new();
            for (index, unit) in salt_units.iter().enumerate() {
                let r = random[index];
                let stored = match version {
                    MsVersion::V1 => r ^ (*unit as u8),
                    MsVersion::V2 => {
                        let target = i64::from(*unit);
                        let a = (0..=255_u8)
                            .find(|c| {
                                let v = i64::from(*c);
                                ((v | 0x4B) << 1) - v - 75 == target
                            })
                            .expect("solve");
                        r ^ a
                    }
                };
                salt_bytes.push(stored);
                salt_bytes.push(0);
            }
            file.extend_from_slice(&salt_bytes);

            let entry_count = 0_i32;
            let mut hash = hashed_salt_len
                .wrapping_add(enc_ver)
                .wrapping_add(i32::from(file_version))
                .wrapping_add(entry_count);
            for chunk in salt_bytes.as_chunks::<2>().0 {
                hash = hash.wrapping_add(i32::from(u16::from_le_bytes(*chunk)));
            }
            // 래핑이 실제로 일어났는지 확인한다.
            assert!(hash < 0, "expected 32-bit wraparound: hash={hash}");

            let mut plain = Vec::new();
            plain.extend_from_slice(&hash.to_le_bytes());
            if version == MsVersion::V1 {
                plain.push(file_version);
            }
            plain.extend_from_slice(&entry_count.to_le_bytes());

            let mut units: Vec<u16> = key_name.encode_utf16().collect();
            units.extend_from_slice(&salt_units);
            match version {
                MsVersion::V1 => {
                    let mut key = [0_u8; 16];
                    for (index, byte) in key.iter_mut().enumerate() {
                        *byte = (u32::from(units[index % units.len()]) + index as u32) as u8;
                    }
                    Snow2::new(&key, &[]).expect("snow2").encrypt(&mut plain);
                }
                MsVersion::V2 => {
                    let mut key = [0_u8; KEY_LEN];
                    for (index, byte) in key.iter_mut().enumerate() {
                        *byte = ((u32::from(units[index % units.len()]) + index as u32) as u8)
                            ^ super::CHACHA20_KEY_OBSCURE[index];
                    }
                    ChaCha20::new(&key, &[0_u8; NONCE_LEN], 0)
                        .expect("chacha20")
                        .apply(&mut plain);
                }
            }
            file.extend_from_slice(&plain);

            let parsed = MsFile::from_bytes(file_name, file).expect("wrapping hash should open");
            assert_eq!(parsed.header.version, version);
            assert_eq!(parsed.header.header_hash, hash);
        }
    }

    #[test]
    fn non_bmp_file_name_uses_utf16_code_units_and_large_entry_table_streams_cleanly() {
        use crate::fixture_ms::{MsFixtureEntry, build_ms};

        // 비BMP(이모지: UTF-16 서로게이트 쌍 2단위) 파일명으로 라운드트립.
        let emoji_name = "mob_😀.ms";
        let bytes = build_ms(
            emoji_name,
            MsVersion::V1,
            &[MsFixtureEntry {
                name: "Mob/0100000.img",
                payload: b"ok".to_vec(),
            }],
        );
        let parsed = MsFile::from_bytes(emoji_name, bytes).expect("emoji ms");
        assert_eq!(parsed.entries.len(), 1);
        assert_eq!(parsed.image_bytes(0).expect("bytes"), b"ok");

        // 256 KiB를 넘는 큰 엔트리 테이블(스트리밍 다중 청크)을 디스크 파일로 열어 검증.
        let mut entries = Vec::with_capacity(4500);
        for i in 0..4500 {
            let name: &'static str = Box::leak(format!("Mob/{i:07}.img").into_boxed_str());
            entries.push(MsFixtureEntry {
                name,
                payload: vec![(i & 0xff) as u8; 8],
            });
        }
        let big = build_ms("Big_00000.ms", MsVersion::V2, &entries);
        let dir = std::env::temp_dir().join(format!("wcr-wz-ms-big-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("mkdir");
        let path = dir.join("Big_00000.ms");
        std::fs::write(&path, big).expect("write big ms");
        let file = MsFile::open(&path).expect("open big ms");
        assert_eq!(file.entries.len(), 4500);
        assert_eq!(
            file.image_bytes(4499).expect("last entry"),
            vec![(4499 & 0xff) as u8; 8]
        );
        std::fs::remove_dir_all(dir).ok();
    }
}
