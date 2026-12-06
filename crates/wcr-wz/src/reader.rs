//! WZ 이진 읽기(디렉터리 블록 전용).
//!
//! 원본 `WzBinaryReader`에서 **디렉터리 트리를 읽는 데 필요한 부분만** 옮겼다.
//! 압축 정수, 암호화된 문자열, 문자열 오프셋 이동을 지원한다.
//!
//! 파일 전체를 메모리에 올리지 않고 `File` 위에서 상대 위치로 읽는다
//! (2GB 초과 WZ와 이미지 페이로드를 건드리지 않기 위해서다 — `docs/feature-map.md` P-31).

use std::fs::File;
use std::io::{ErrorKind, Read, Seek, SeekFrom};

use crate::crypto::{DirCipher, StringEncoding, decode_ascii_mask, decode_utf16_mask};
use crate::error::{Result, WzError};

/// 손상된 길이 필드가 거대한 할당을 만들지 않도록 두는 문자열 상한.
const MAX_STRING_BYTES: u64 = 1024 * 1024;
/// 순차 디렉터리 읽기 버퍼 크기(64 KiB).
const SEQ_BUF_CAP: usize = 64 * 1024;
/// `read_string_at` 문자열 풀 조회용 버퍼 크기(4 KiB).
const POOL_BUF_CAP: usize = 4 * 1024;

/// 디렉터리 블록 커서. 위치는 `start` 기준 상대 오프셋이다.
#[derive(Debug)]
pub(crate) struct DirCursor<'a> {
    file: &'a mut File,
    start: u64,
    end: u64,
    position: u64,
    buf: Vec<u8>,
    buf_start: u64,
    buf_len: usize,
    active_cap: usize,
    pool_buf: Vec<u8>,
    pool_start: u64,
    pool_len: usize,
}

impl<'a> DirCursor<'a> {
    /// `start`부터 `end`(파일 끝)까지 읽는 커서를 만든다.
    pub(crate) fn new(file: &'a mut File, start: u64, end: u64) -> Self {
        Self {
            file,
            start,
            end,
            position: 0,
            buf: Vec::new(),
            buf_start: 0,
            buf_len: 0,
            active_cap: SEQ_BUF_CAP,
            pool_buf: Vec::new(),
            pool_start: 0,
            pool_len: 0,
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

    /// 상대 위치로 이동한다(실제 `seek` 시스콜은 버퍼 미스 시에만 수행).
    fn seek(&mut self, relative: u64) -> Result<()> {
        if relative > self.end.saturating_sub(self.start) {
            return Err(WzError::Format(format!(
                "디렉터리 오프셋이 파일 범위를 넘는다: {relative}"
            )));
        }
        self.position = relative;
        Ok(())
    }

    fn read_exact_into(&mut self, mut out: &mut [u8]) -> Result<()> {
        if (out.len() as u64) > self.remaining() {
            return Err(WzError::Format(
                "디렉터리 데이터가 예상보다 일찍 끝났다".to_owned(),
            ));
        }
        while !out.is_empty() {
            let abs = self.absolute();
            let buf_end = self.buf_start.saturating_add(self.buf_len as u64);
            if abs >= self.buf_start && abs < buf_end {
                let offset = (abs - self.buf_start) as usize;
                let take = (self.buf_len - offset).min(out.len());
                out[..take].copy_from_slice(&self.buf[offset..offset + take]);
                self.position += take as u64;
                out = &mut out[take..];
            } else if out.len() >= self.active_cap {
                self.file.seek(SeekFrom::Start(abs))?;
                self.file.read_exact(out)?;
                self.position += out.len() as u64;
                break;
            } else {
                let to_read = usize::try_from(self.remaining().min(self.active_cap as u64))
                    .unwrap_or(self.active_cap);
                if to_read == 0 {
                    return Err(WzError::Format(
                        "디렉터리 데이터가 예상보다 일찍 끝났다".to_owned(),
                    ));
                }
                if self.buf.len() < to_read {
                    self.buf.resize(to_read, 0);
                }
                self.file.seek(SeekFrom::Start(abs))?;
                let mut filled = 0;
                while filled < to_read {
                    match self.file.read(&mut self.buf[filled..to_read]) {
                        Ok(0) => break,
                        Ok(n) => filled += n,
                        Err(err) if err.kind() == ErrorKind::Interrupted => {}
                        Err(err) => return Err(err.into()),
                    }
                }
                if filled == 0 {
                    return Err(WzError::Io(std::io::Error::new(
                        ErrorKind::UnexpectedEof,
                        "디렉터리 파일이 예상보다 일찍 끝났다",
                    )));
                }
                self.buf_start = abs;
                self.buf_len = filled;
            }
        }
        Ok(())
    }

    fn read_array<const N: usize>(&mut self) -> Result<[u8; N]> {
        let mut buffer = [0_u8; N];
        self.read_exact_into(&mut buffer)?;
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
        self.read_exact_into(&mut buffer)?;
        Ok(buffer)
    }

    fn read_string_header(&mut self) -> Result<(u64, StringEncoding)> {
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
            Ok((length as u64, StringEncoding::Ascii))
        } else if prefix > 0 {
            let count = if prefix == 127 {
                i64::from(self.read_i32()?)
            } else {
                i64::from(prefix)
            };
            if count < 0 {
                return Err(WzError::Format(format!("음수 문자열 길이: {count}")));
            }
            Ok(((count as u64).saturating_mul(2), StringEncoding::Utf16))
        } else {
            Ok((0, StringEncoding::Unknown))
        }
    }

    /// 길이 접두사 + 원시 바이트를 읽는다(복호 전).
    ///
    /// 원본 `WzPreReadHelper.ReadStringRawBytes`와 같은 규칙이다.
    pub(crate) fn read_string_raw(&mut self) -> Result<(Vec<u8>, StringEncoding)> {
        let (byte_len, encoding) = self.read_string_header()?;
        if byte_len == 0 {
            return Ok((Vec::new(), encoding));
        }
        let bytes = self.read_bytes(byte_len)?;
        Ok((bytes, encoding))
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

    fn with_position_at<T>(
        &mut self,
        relative: u64,
        op: impl FnOnce(&mut Self) -> Result<T>,
    ) -> Result<T> {
        if relative > self.end.saturating_sub(self.start) {
            return Err(WzError::Format(format!(
                "디렉터리 오프셋이 파일 범위를 넘는다: {relative}"
            )));
        }
        let saved = self.position;
        let abs = self.start + relative;
        let in_seq_buf =
            abs >= self.buf_start && abs < self.buf_start.saturating_add(self.buf_len as u64);
        if in_seq_buf {
            self.position = relative;
            let result = op(self);
            self.position = saved;
            return result;
        }

        // 순차 버퍼를 밀어내지 않도록 별도의 문자열 풀 버퍼로 교체한 뒤 읽고 복원한다.
        std::mem::swap(&mut self.buf, &mut self.pool_buf);
        std::mem::swap(&mut self.buf_start, &mut self.pool_start);
        std::mem::swap(&mut self.buf_len, &mut self.pool_len);
        self.active_cap = POOL_BUF_CAP;

        let result = self.seek(relative).and_then(|()| op(self));

        std::mem::swap(&mut self.buf, &mut self.pool_buf);
        std::mem::swap(&mut self.buf_start, &mut self.pool_start);
        std::mem::swap(&mut self.buf_len, &mut self.pool_len);
        self.active_cap = SEQ_BUF_CAP;
        self.position = saved;
        result
    }

    /// 다른 상대 위치의 원시 문자열을 읽고 커서를 되돌린다.
    pub(crate) fn read_string_raw_at(
        &mut self,
        relative: u64,
    ) -> Result<(Vec<u8>, StringEncoding)> {
        self.with_position_at(relative, Self::read_string_raw)
    }

    /// 다른 상대 위치의 문자열을 읽고 커서를 되돌린다(원본 `ReadStringAt`).
    pub(crate) fn read_string_at(
        &mut self,
        relative: u64,
        cipher: &mut DirCipher,
    ) -> Result<String> {
        self.with_position_at(relative, |cursor| cursor.read_string(cipher))
    }

    /// 원본 `SkipString`: 길이 접두사만 보고 할당 없이 건너뛴다.
    pub(crate) fn skip_string(&mut self) -> Result<()> {
        let (byte_len, _) = self.read_string_header()?;
        if byte_len > self.remaining() {
            return Err(WzError::Format(format!(
                "문자열 길이 {byte_len}가 남은 데이터보다 크다"
            )));
        }
        if byte_len > MAX_STRING_BYTES {
            return Err(WzError::Format(format!(
                "문자열 길이 {byte_len}가 상한을 넘는다"
            )));
        }
        self.position += byte_len;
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

    #[test]
    fn buffered_cursor_crosses_64k_boundary_and_preserves_seq_buffer_on_read_string_at() {
        // 64 KiB 순차 버퍼 경계를 넘는 읽기 + 풀 영역(70 KiB)에서의 read_string_at 왕복 검증.
        let mut cipher = DirCipher::for_kind(KeyKind::Bms).expect("cipher");
        let pool_offset = 70 * 1024_usize;
        let mut bytes = vec![0_u8; pool_offset + 64];

        // 0..70 KiB 구간에 경계를 가로지르는 i32 값 기록
        let boundary_pos = 64 * 1024 - 2;
        bytes[boundary_pos..boundary_pos + 4].copy_from_slice(&0x1234_5678_i32.to_le_bytes());

        // pool_offset 위치에 ASCII "Pool" (wire mask만, BMS) 기록
        let mut pool_str = Vec::new();
        pool_str.push((-4_i8) as u8);
        for (i, b) in b"Pool".iter().enumerate() {
            pool_str.push(b ^ (0xAA_u8.wrapping_add(i as u8)));
        }
        bytes[pool_offset..pool_offset + pool_str.len()].copy_from_slice(&pool_str);

        let (path, mut file) = temp_file("buf64k", &bytes);
        let mut cursor = DirCursor::new(&mut file, 0, bytes.len() as u64);

        // 경계 직전까지 이동
        for _ in 0..(boundary_pos / 4) {
            let _ = cursor.read_i32().expect("skip");
        }
        assert_eq!(cursor.read_u8().expect("b0"), 0);
        assert_eq!(cursor.read_u8().expect("b1"), 0);
        // 여기서 pool 영역(64 KiB 밖)의 문자열을 읽고 돌아와도 다음 순차 읽기가 정확해야 한다.
        assert_eq!(
            cursor
                .read_string_at(pool_offset as u64, &mut cipher)
                .expect("pool"),
            "Pool"
        );
        assert_eq!(cursor.position(), boundary_pos as u64);
        assert_eq!(cursor.read_i32().expect("across boundary"), 0x1234_5678);

        std::fs::remove_file(path).ok();
    }
}
