//! WZ 이진 읽기(디렉터리 블록 전용).
//!
//! 원본 `WzBinaryReader`에서 **디렉터리 트리를 읽는 데 필요한 부분만** 옮겼다.
//! 압축 정수, 암호화된 문자열, 문자열 오프셋 이동을 지원한다.
//!
//! 파일 전체를 메모리에 올리지 않고 `File` 위에서 상대 위치로 읽는다
//! (2GB 초과 WZ와 이미지 페이로드를 건드리지 않기 위해서다 — `docs/feature-map.md` P-31).

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};

use crate::crypto::{DirCipher, StringEncoding, decode_ascii_mask, decode_utf16_mask};
use crate::error::{Result, WzError};

/// 손상된 길이 필드가 거대한 할당을 만들지 않도록 두는 문자열 상한.
const MAX_STRING_BYTES: u64 = 1024 * 1024;

/// 디렉터리 블록 커서. 위치는 `start` 기준 상대 오프셋이다.
#[derive(Debug)]
pub(crate) struct DirCursor<'a> {
    file: &'a mut File,
    start: u64,
    end: u64,
    position: u64,
}

impl<'a> DirCursor<'a> {
    /// `start`부터 `end`(파일 끝)까지 읽는 커서를 만든다.
    pub(crate) fn new(file: &'a mut File, start: u64, end: u64) -> Self {
        Self {
            file,
            start,
            end,
            position: 0,
        }
    }

    /// 파일 안 절대 위치.
    pub(crate) fn absolute(&self) -> u64 {
        self.start + self.position
    }

    /// `start` 기준 현재 상대 위치.
    pub(crate) fn position(&self) -> u64 {
        self.position
    }

    /// 읽기 시작 절대 오프셋.
    pub(crate) fn start(&self) -> u64 {
        self.start
    }

    /// 남은 바이트 수.
    pub(crate) fn remaining(&self) -> u64 {
        self.end.saturating_sub(self.absolute())
    }

    /// 상대 위치로 이동한다.
    fn seek(&mut self, relative: u64) -> Result<()> {
        if relative > self.end.saturating_sub(self.start) {
            return Err(WzError::Format(format!(
                "디렉터리 오프셋이 파일 범위를 넘는다: {relative}"
            )));
        }
        self.file.seek(SeekFrom::Start(self.start + relative))?;
        self.position = relative;
        Ok(())
    }

    fn read_array<const N: usize>(&mut self) -> Result<[u8; N]> {
        if self.remaining() < N as u64 {
            return Err(WzError::Format(
                "디렉터리 데이터가 예상보다 일찍 끝났다".to_owned(),
            ));
        }
        self.file
            .seek(SeekFrom::Start(self.start + self.position))?;
        let mut buffer = [0_u8; N];
        self.file.read_exact(&mut buffer)?;
        self.position += N as u64;
        Ok(buffer)
    }

    pub(crate) fn read_u8(&mut self) -> Result<u8> {
        Ok(self.read_array::<1>()?[0])
    }

    pub(crate) fn read_i8(&mut self) -> Result<i8> {
        Ok(self.read_array::<1>()?[0] as i8)
    }

    pub(crate) fn read_i32(&mut self) -> Result<i32> {
        Ok(i32::from_le_bytes(self.read_array::<4>()?))
    }

    pub(crate) fn read_u32(&mut self) -> Result<u32> {
        Ok(u32::from_le_bytes(self.read_array::<4>()?))
    }

    pub(crate) fn read_i16(&mut self) -> Result<i16> {
        Ok(i16::from_le_bytes(self.read_array::<2>()?))
    }

    pub(crate) fn read_i64(&mut self) -> Result<i64> {
        Ok(i64::from_le_bytes(self.read_array::<8>()?))
    }

    /// 원본 `ReadCompressedInt32`: 1바이트, `-128`이면 뒤따르는 int32.
    pub(crate) fn read_compressed_i32(&mut self) -> Result<i32> {
        let first = self.read_i8()?;
        if first == -128 {
            self.read_i32()
        } else {
            Ok(i32::from(first))
        }
    }

    /// 원본 `ReadCompressedInt64`: 1바이트, `-128`이면 뒤따르는 int64(PKG2).
    pub(crate) fn read_compressed_i64(&mut self) -> Result<i64> {
        let first = self.read_i8()?;
        if first == -128 {
            self.read_i64()
        } else {
            Ok(i64::from(first))
        }
    }

    pub(crate) fn read_bytes(&mut self, bytes: u64) -> Result<Vec<u8>> {
        if bytes > self.remaining() {
            return Err(WzError::Format(format!(
                "문자열 길이 {bytes}가 남은 데이터보다 크다"
            )));
        }
        if bytes > MAX_STRING_BYTES {
            return Err(WzError::Format(format!(
                "문자열 길이 {bytes}가 상한을 넘는다"
            )));
        }
        let mut buffer = vec![0_u8; bytes as usize];
        self.file
            .seek(SeekFrom::Start(self.start + self.position))?;
        self.file.read_exact(&mut buffer)?;
        self.position += bytes;
        Ok(buffer)
    }

    /// 길이 접두사 + 원시 바이트를 읽는다(복호 전).
    ///
    /// 원본 `WzPreReadHelper.ReadStringRawBytes`와 같은 규칙이다.
    pub(crate) fn read_string_raw(&mut self) -> Result<(Vec<u8>, StringEncoding)> {
        let prefix = self.read_i8()?;
        if prefix < 0 {
            let length = if prefix == -128 {
                i64::from(self.read_i32()?)
            } else {
                -i64::from(prefix)
            };
            if length < 0 {
                return Err(WzError::Format(format!("음수 문자열 길이: {length}")));
            }
            let bytes = self.read_bytes(length as u64)?;
            Ok((bytes, StringEncoding::Ascii))
        } else if prefix > 0 {
            let count = if prefix == 127 {
                i64::from(self.read_i32()?)
            } else {
                i64::from(prefix)
            };
            if count < 0 {
                return Err(WzError::Format(format!("음수 문자열 길이: {count}")));
            }
            let bytes = self.read_bytes((count as u64).saturating_mul(2))?;
            Ok((bytes, StringEncoding::Utf16))
        } else {
            Ok((Vec::new(), StringEncoding::Unknown))
        }
    }

    /// 원본 `WzBinaryReader.ReadString`: 복호 + 마스크 해제까지 한다.
    pub(crate) fn read_string(&mut self, cipher: &mut DirCipher) -> Result<String> {
        let (mut bytes, encoding) = self.read_string_raw()?;
        if bytes.is_empty() {
            return Ok(String::new());
        }
        cipher.decrypt(&mut bytes)?;
        Ok(match encoding {
            StringEncoding::Ascii => decode_ascii_mask(&bytes),
            StringEncoding::Utf16 => decode_utf16_mask(&bytes),
            StringEncoding::Unknown => String::new(),
        })
    }

    /// 다른 상대 위치의 문자열을 읽고 커서를 되돌린다(원본 `ReadStringAt`).
    pub(crate) fn read_string_at(
        &mut self,
        relative: u64,
        cipher: &mut DirCipher,
    ) -> Result<String> {
        let saved = self.position;
        let result = self.seek(relative).and_then(|()| self.read_string(cipher));
        self.seek(saved)?;
        result
    }

    /// 원본 `SkipString`: 길이 접두사만 보고 건너뛴다.
    pub(crate) fn skip_string(&mut self) -> Result<()> {
        let (bytes, _encoding) = self.read_string_raw()?;
        // read_string_raw가 이미 바이트를 읽었으므로 추가 이동은 필요 없다.
        let _ = bytes.len();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::fs::File;
    use std::io::Write;

    use super::DirCursor;
    use crate::crypto::{DirCipher, KeyKind};

    fn temp_file(name: &str, bytes: &[u8]) -> (std::path::PathBuf, File) {
        let path =
            std::env::temp_dir().join(format!("wcr-wz-reader-{}-{name}.bin", std::process::id()));
        let mut file = File::create(&path).expect("create");
        file.write_all(bytes).expect("write");
        drop(file);
        let file = File::open(&path).expect("open");
        (path, file)
    }

    #[test]
    fn compressed_int_reads_one_byte_or_int32() {
        let (path, mut file) = temp_file("cint", &[5, 0x80, 0x2c, 0x01, 0x00, 0x00]);
        let mut cursor = DirCursor::new(&mut file, 0, 6);
        assert_eq!(cursor.read_compressed_i32().expect("5"), 5);
        assert_eq!(cursor.read_compressed_i32().expect("300"), 300);

        let mut empty = DirCursor::new(&mut file, 6, 6);
        assert!(empty.read_compressed_i32().is_err());
        std::fs::remove_file(path).ok();
    }

    #[test]
    fn string_roundtrip_with_ascii_and_utf16() {
        let mut cipher = DirCipher::for_kind(KeyKind::Kms).expect("cipher");

        // ASCII "Map" (wire mask + keystream).
        let mut ascii: Vec<u8> = b"Map"
            .iter()
            .enumerate()
            .map(|(index, byte)| byte ^ (0xAA_u8.wrapping_add(index as u8)))
            .collect();
        cipher.decrypt(&mut ascii).expect("wire");

        let mut utf16: Vec<u8> = "Mob.img"
            .encode_utf16()
            .enumerate()
            .flat_map(|(index, unit)| (unit ^ 0xAAAA_u16.wrapping_add(index as u16)).to_le_bytes())
            .collect();
        cipher.decrypt(&mut utf16).expect("wire");

        let mut bytes = vec![(-3_i8) as u8];
        bytes.extend_from_slice(&ascii);
        bytes.push(7);
        bytes.extend_from_slice(&utf16);

        let (path, mut file) = temp_file("strings", &bytes);
        let mut cursor = DirCursor::new(&mut file, 0, bytes.len() as u64);
        assert_eq!(cursor.read_string(&mut cipher).expect("ascii"), "Map");
        assert_eq!(cursor.read_string(&mut cipher).expect("utf16"), "Mob.img");

        std::fs::remove_file(path).ok();
    }

    #[test]
    fn absurd_string_length_is_an_error_not_a_panic() {
        let bytes = [0x80_u8, 0xff, 0xff, 0xff, 0x7f];
        let (path, mut file) = temp_file("absurd", &bytes);
        let mut cursor = DirCursor::new(&mut file, 0, bytes.len() as u64);
        let mut cipher = DirCipher::for_kind(KeyKind::Bms).expect("cipher");
        assert!(cursor.read_string(&mut cipher).is_err());
        std::fs::remove_file(path).ok();
    }
}
