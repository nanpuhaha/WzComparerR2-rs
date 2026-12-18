//! `.img` 단위 파싱(WZ-05): 태그별 노드 트리, zlib 픽셀 해제, 메타데이터.
//!
//! WZ 안의 `*.img`는 컨테이너의 이미지 오프셋에서 시작하는 **독립 바이트 블록**이다.
//! 블록 안의 위치(오프셋)는 모두 img 시작 기준 상대값이다(원본 `Wz_Image.OpenRead`의
//! `PartialStream(FileStream, Offset, Size)`).
//!
//! # 원본 대조
//!
//! `Wz_Image.cs`의 `TryExtract`/`ExtractImg`/`ExtractValue`/`ExtractLua`, `WzBinaryReader.cs`의
//! `ReadImageObjectTypeName`/`ReadImageString`, `Wz_Png.cs`(`UnsafeOpenRead`, `GetUncompressedDataSize`),
//! `Wz_Sound.cs`, `Wz_Uol.cs`, `Wz_Convex.cs`, `Wz_RawData.cs`, `Wz_Video.cs`를 기준으로 옮겼다.
//!
//! # 이식 범위
//!
//! * **바이너리 img**: 태그 `Property`, `Shape2D#Vector2D`, `Canvas`, `Shape2D#Convex2D`,
//!   `Sound_DX8`, `UOL`, `RawData`, `Canvas#Video`.
//! * **노드 값 타입**: `0x00/0x02/0x03/0x04/0x05/0x08/0x09/0x0B/0x13/0x14`.
//! * **문자열 참조**: 타입 이름 `0x73`(직접) / `0x1B`(오프셋), 노드 이름 `0x00`/`0x01`/`0x04`.
//! * **체크섬**(바이트 합) 검증과 무시 옵션.
//! * **zlib 해제**: `Canvas` 픽셀 블록과 청크 암호화 폴백(`ChunkedEncryptedInputStream`).
//! * **`.lua` 이미지** 본문.
//! * **텍스트 이미지**(WZ-06, `text` 모듈 — 크레이트 내부): V1(`#Property`), V2(`Root`), `.txt` 원문.
//!
//! # 아직 아닌 것
//!
//! * 텍스트 이미지의 `<Canvas>`/`<Sound>`/`<UOL>`/`<Convex>`/`<RawData>` 노드 타입 — 원본도
//!   지원하지 않아 [`WzError::Unsupported`]로 알린다.
//! * 픽셀 **포맷 해석**은 여기서 하지 않고 [`crate::texture::decode`]가 맡는다(WZ-07).
//!   여기서는 zlib을 푼 원시 바이트와, 포맷·페이지 단위로 RGBA8을 돌려주는 얇은 다리만 둔다.

use std::collections::HashMap;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;
use std::sync::Arc;

use crate::container::WzPackage;
use crate::crypto::{DirCipher, KeyKind, StringEncoding, decode_ascii_mask, decode_utf16_mask};
use crate::error::{Result, WzError};
use crate::inflate::{decompress_zlib_partial, is_zlib_header};
use crate::node::{
    UolResolution, WzCanvas, WzImageRef, WzNode, WzRawData, WzSound, WzValue, WzVideo, WzWaveFormat,
};

pub(crate) mod text;

/// 노드 중첩 상한(손상 파일의 재귀 폭주 방어).
const MAX_DEPTH: usize = 64;
/// 이미지 하나에서 만들 수 있는 노드 수 상한.
const MAX_NODES: usize = 4_000_000;
/// 문자열 길이 상한(손상된 길이 필드 방어).
const MAX_STRING_BYTES: usize = 4 * 1024 * 1024;
/// 이미지 하나가 할당할 수 있는 누적 문자열 바이트 상한(문자열 풀 증폭 "billion laughs" 방어).
const MAX_TOTAL_STRING_BYTES: usize = 128 * 1024 * 1024;
/// WAVEFORMATEX 버퍼 상한.
const MAX_WAVE_FORMAT_BYTES: usize = 64 * 1024;
/// img 하나의 크기 상한(2GB 초과 파일은 `u32` 오프셋 전제와 맞지 않는다).
const MAX_IMAGE_BYTES: u64 = 1 << 30;
/// zlib 픽셀 해제 상한.
const MAX_PIXEL_BYTES: usize = 256 * 1024 * 1024;

/// 텍스트 이미지 종류(`Wz_Image.TryExtract`가 고르는 판독기).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TextKind {
    /// `.txt` — 본문 전체를 한 값으로.
    Raw,
    /// V1 — `#Property`.
    V1,
    /// V2 — `Root <Property>`.
    V2,
}

/// 파싱된 `.img`.
#[derive(Debug, Clone)]
pub struct WzImage {
    /// img 이름(`Mob.img` 등).
    pub name: String,
    /// 컨테이너 안에서의 오프셋.
    pub offset: u32,
    /// 압축된 상태의 크기(바이트).
    pub compressed_size: u32,
    /// 머리말에 기록된 체크섬(검사했으면 실제 값과 같다).
    pub checksum: i32,
    /// 문자열 복호에 쓴 키 종류.
    pub key_kind: KeyKind,
    /// 압축을 푼 노드 루트.
    pub root: WzNode,
    data: Vec<u8>,
}

impl WzImage {
    /// 노드 트리만으로 이미지를 만든다(테스트 전용 — 픽셀 블록이 없다).
    ///
    /// `wcr-core`의 애니메이션 모델은 노드 구조만 보므로, 픽셀 없는 이미지로도 충분하다.
    #[cfg(feature = "fixtures")]
    #[must_use]
    pub fn from_root_for_test(root: WzNode) -> Self {
        Self {
            name: root.name.clone(),
            offset: 0,
            compressed_size: 0,
            checksum: 0,
            key_kind: KeyKind::Kms,
            root,
            data: Vec::new(),
        }
    }

    /// img 블록 바이트로 노드 트리를 만든다.
    ///
    /// `expected_checksum`이 `Some`이면 바이트 합 체크섬을 검증한다(원본은
    /// `ImgCheckDisabled`가 아니면 검증하고, 실패하면 추출을 거부한다).
    ///
    /// # Errors
    ///
    /// 체크섬 불일치, 알 수 없는 태그·값 타입, 잘린 데이터, 텍스트 이미지(WZ-06)에서 실패한다.
    pub fn parse(
        name: impl Into<String>,
        offset: u32,
        expected_checksum: Option<i32>,
        data: Vec<u8>,
        key_kind: KeyKind,
    ) -> Result<Self> {
        Self::parse_inner(name, offset, expected_checksum, data, key_kind, false)
    }

    /// 키 자동 탐색(`BMS`/`KMS`/`GMS`)용 엄격한 `.img`/`.lua` 파싱.
    pub(crate) fn parse_for_probe(
        name: impl Into<String>,
        offset: u32,
        expected_checksum: Option<i32>,
        data: Vec<u8>,
        key_kind: KeyKind,
    ) -> Result<Self> {
        Self::parse_inner(name, offset, expected_checksum, data, key_kind, true)
    }

    fn parse_inner(
        name: impl Into<String>,
        offset: u32,
        expected_checksum: Option<i32>,
        data: Vec<u8>,
        key_kind: KeyKind,
        strict_lua: bool,
    ) -> Result<Self> {
        let name = name.into();
        let checksum = checksum_of(&data);
        if let Some(expected) = expected_checksum
            && expected != checksum
        {
            return Err(WzError::Format(format!(
                "{name}: img 체크섬이 맞지 않는다(기록 {expected}, 실제 {checksum}, offset {offset:#x})"
            )));
        }

        // 판별 순서는 원본 `Wz_Image.TryExtract`와 같다: `.txt` → V1 → V2 → 바이너리.
        let is_txt = name.to_ascii_lowercase().ends_with(".txt");
        let text_kind = if is_txt {
            Some(TextKind::Raw)
        } else if text::is_v1(&data) {
            Some(TextKind::V1)
        } else if text::is_v2(&data) {
            Some(TextKind::V2)
        } else {
            None
        };

        let compressed_size = u32::try_from(data.len())
            .map_err(|_| WzError::Format(format!("{name}: img 크기가 4GB를 넘는다")))?;

        let root = if let Some(kind) = text_kind {
            match kind {
                TextKind::Raw => text::parse_txt(&name, &data),
                TextKind::V1 => text::parse_v1(&name, &data)?,
                TextKind::V2 => text::parse_v2(&name, &data)?,
            }
        } else {
            let is_lua = name.to_ascii_lowercase().ends_with(".lua");
            let mut parser = ImageParser::new(&name, &data, key_kind);
            let mut root = WzNode::directory(name.clone());
            if is_lua {
                parser.parse_lua(&mut root, strict_lua)?;
            } else {
                parser.parse_object(&mut root, 0)?;
            }
            root
        };

        Ok(Self {
            name,
            offset,
            compressed_size,
            checksum,
            key_kind,
            root,
            data,
        })
    }

    /// img 원본 바이트(컨테이너에서 읽은 그대로).
    #[must_use]
    pub fn raw(&self) -> &[u8] {
        &self.data
    }

    /// 루트의 노드 수.
    #[must_use]
    pub fn node_count(&self) -> usize {
        self.root.node_count()
    }

    /// `Canvas` 픽셀 블록을 zlib 해제해 돌려준다(원본 `Wz_Png.GetRawData`).
    ///
    /// 반환값은 **포맷 해석 전** 원시 픽셀 바이트다(페이지가 여러 개면 이어 붙인다).
    /// 포맷별 변환은 WZ-07(`wcr-wz::texture`)이 한다.
    ///
    /// # Errors
    ///
    /// 픽셀 블록 위치·길이가 img 범위를 벗어나거나, zlib 스트림이 손상됐거나,
    /// 해제 크기가 포맷 기대값과 다르면 실패한다.
    pub fn canvas_pixels(&self, canvas: &WzCanvas) -> Result<Vec<u8>> {
        let pages = usize::try_from(canvas.actual_pages()).map_err(|_| {
            WzError::Format(format!(
                "{}: 페이지 수가 비정상이다({})",
                self.name, canvas.pages
            ))
        })?;
        if pages > crate::texture::decode::MAX_CANVAS_PAGES {
            return Err(WzError::Format(format!(
                "{}: 페이지 수가 상한({})을 넘는다({pages})",
                self.name,
                crate::texture::decode::MAX_CANVAS_PAGES
            )));
        }
        let expected = expected_pixel_bytes(canvas);
        if expected == Some(0) && pages > 1 {
            return Err(WzError::Format(format!(
                "{}: 0바이트 캔버스에 다중 페이지({pages})를 지정할 수 없다",
                self.name
            )));
        }

        let block = self.block(canvas.data_offset, canvas.data_length, &self.name)?;
        let payload = block.get(1..).ok_or_else(|| {
            WzError::Format(format!(
                "{}: 캔버스 블록이 비어 있다(offset {:#x})",
                self.name, canvas.data_offset
            ))
        })?;

        // 실제 WZ 캔버스에는 마지막 블록·트레일러가 생략된 zlib 스트림이 있다(1x1 투명 캔버스가
        // 그렇다). .NET `DeflateStream`은 그 경우 지금까지 만든 바이트를 그대로 돌려주므로,
        // 원본과 같게 **부분 해제**를 허용하고 기대 픽셀 크기로 검증한다.
        // 또한 청크 암호화 스트림의 첫 청크 길이가 우연히 zlib 헤더(`0x78 0x01` 등)와 겹칠 수
        // 있으므로, 직접 해제가 실패하거나 기대 크기와 다르면 청크 복호 폴백도 시도한다.
        let matches_expected = |raw: &[u8]| expected.is_none_or(|exp| raw.len() == exp);
        let raw = if is_zlib_header(payload) {
            match decompress_zlib_partial(payload, MAX_PIXEL_BYTES) {
                Ok((raw, _)) if matches_expected(&raw) => raw,
                direct_result => {
                    if let Ok(decrypted) = self.decrypt_chunks(payload)
                        && let Ok((raw, _)) = decompress_zlib_partial(&decrypted, MAX_PIXEL_BYTES)
                        && matches_expected(&raw)
                    {
                        raw
                    } else {
                        direct_result?.0
                    }
                }
            }
        } else {
            // 원본 `ChunkedEncryptedInputStream` 폴백: 청크 단위 XOR 복호 뒤 zlib.
            let decrypted = self.decrypt_chunks(payload)?;
            decompress_zlib_partial(&decrypted, MAX_PIXEL_BYTES)?.0
        };

        if let Some(expected) = expected
            && raw.len() != expected
        {
            return Err(WzError::Format(format!(
                "{}: 캔버스 픽셀 크기가 다르다(기대 {expected}, 실제 {}) — format={}, scale={}, pages={}, {}x{}",
                self.name,
                raw.len(),
                canvas.format,
                canvas.scale,
                canvas.pages,
                canvas.width,
                canvas.height
            )));
        }
        Ok(raw)
    }

    /// 캔버스의 첫 페이지를 RGBA8로 디코드한다(WZ-07).
    ///
    /// # Errors
    ///
    /// [`Self::canvas_pixels`]와 포맷·크기 검증에서 실패할 수 있다.
    pub fn decode_canvas(
        &self,
        canvas: &WzCanvas,
    ) -> Result<crate::texture::decode::DecodedPixels> {
        self.decode_canvas_page(canvas, 0)
    }

    /// 캔버스의 `page` 페이지를 RGBA8로 디코드한다.
    ///
    /// 다중 페이지 캔버스(원본 `Wz_Png.Pages` > 1, KMST1186+)는 페이지마다 크기가 같다.
    ///
    /// # Errors
    ///
    /// 페이지가 범위를 벗어나거나, 포맷·배율 조합이 지원 밖이거나, 바이트 수가 다르면 실패한다.
    pub fn decode_canvas_page(
        &self,
        canvas: &WzCanvas,
        page: usize,
    ) -> Result<crate::texture::decode::DecodedPixels> {
        let raw = self.canvas_pixels(canvas)?;
        crate::texture::decode::decode_canvas_page(&raw, canvas, page)
    }

    /// 캔버스의 모든 페이지를 차례로 디코드한다.
    ///
    /// # Errors
    ///
    /// [`Self::decode_canvas_page`]와 같다.
    pub fn decode_canvas_pages(
        &self,
        canvas: &WzCanvas,
    ) -> Result<Vec<crate::texture::decode::DecodedPixels>> {
        let pages = usize::try_from(canvas.actual_pages())
            .map_err(|_| WzError::Format(format!("페이지 수가 비정상이다({})", canvas.pages)))?;
        if pages > crate::texture::decode::MAX_CANVAS_PAGES {
            return Err(WzError::Format(format!(
                "페이지 수가 상한({})을 넘는다({pages})",
                crate::texture::decode::MAX_CANVAS_PAGES
            )));
        }
        let raw = self.canvas_pixels(canvas)?;
        if raw.is_empty() && pages > 1 {
            return Err(WzError::Format(format!(
                "0바이트 캔버스에 다중 페이지({pages})를 지정할 수 없다"
            )));
        }
        let mut decoded = Vec::with_capacity(pages.min(16));
        let mut total_bytes = 0_usize;
        for page in 0..pages {
            let pixels = crate::texture::decode::decode_canvas_page(&raw, canvas, page)?;
            total_bytes = total_bytes
                .checked_add(pixels.rgba8.len())
                .ok_or_else(|| WzError::Format("다중 페이지 디코드 크기가 넘친다".to_owned()))?;
            if total_bytes > crate::texture::decode::MAX_DECODED_BYTES {
                return Err(WzError::Format(format!(
                    "다중 페이지 디코드 총 크기가 상한({})을 넘는다: {total_bytes}",
                    crate::texture::decode::MAX_DECODED_BYTES
                )));
            }
            decoded.push(pixels);
        }
        Ok(decoded)
    }

    /// `RawData` 노드의 원시 바이트(원본 `Wz_RawData.CopyTo`).
    ///
    /// # Errors
    ///
    /// 데이터 위치가 img 범위를 벗어나면 실패한다.
    pub fn raw_data_bytes(&self, data: &WzRawData) -> Result<Vec<u8>> {
        Ok(self
            .block(data.data_offset, data.data_length, &self.name)?
            .to_vec())
    }

    /// `Sound_DX8` 노드의 오디오 바이트(원본 `Wz_Sound.CopyTo`).
    ///
    /// # Errors
    ///
    /// 데이터 위치가 img 범위를 벗어나거나, 길이가 상한
    /// ([`crate::sound::MAX_SOUND_BYTES`])을 넘으면 실패한다.
    pub fn sound_bytes(&self, sound: &WzSound) -> Result<Vec<u8>> {
        if sound.data_length < 0 {
            return Err(WzError::Format(format!(
                "{}: 소리 길이가 음수다({})",
                self.name, sound.data_length
            )));
        }
        let length = usize::try_from(sound.data_length)
            .map_err(|_| WzError::Format(format!("{}: 소리 길이가 범위를 벗어났다", self.name)))?;
        if length > crate::sound::MAX_SOUND_BYTES {
            return Err(WzError::Format(format!(
                "{}: 소리가 상한({}바이트)을 넘는다: {length}",
                self.name,
                crate::sound::MAX_SOUND_BYTES
            )));
        }
        Ok(self
            .block(sound.data_offset, sound.data_length, &self.name)?
            .to_vec())
    }

    /// `Canvas#Video` 노드의 MCV 바이트.
    ///
    /// # Errors
    ///
    /// 데이터 위치가 img 범위를 벗어나면 실패한다.
    pub fn video_bytes(&self, video: &WzVideo) -> Result<Vec<u8>> {
        Ok(self
            .block(video.data_offset, video.data_length, &self.name)?
            .to_vec())
    }

    pub(crate) fn block(&self, offset: u32, length: i32, name: &str) -> Result<&[u8]> {
        if length < 0 {
            return Err(WzError::Format(format!(
                "{name}: 데이터 길이가 음수다({length})"
            )));
        }
        let start = usize::try_from(offset)
            .map_err(|_| WzError::Format(format!("{name}: 오프셋이 범위를 벗어났다")))?;
        let end =
            start
                .checked_add(usize::try_from(length).map_err(|_| {
                    WzError::Format(format!("{name}: 데이터 길이가 범위를 벗어났다"))
                })?)
                .ok_or_else(|| WzError::Format(format!("{name}: 데이터 범위가 넘친다")))?;
        self.data.get(start..end).ok_or_else(|| {
            WzError::Format(format!(
                "{name}: 데이터 범위가 img를 벗어났다({start:#x}..{end:#x}, img {}바이트)",
                self.data.len()
            ))
        })
    }

    /// 청크 단위 암호화 스트림을 복호한다(원본 `ChunkedEncryptedInputStream`).
    fn decrypt_chunks(&self, data: &[u8]) -> Result<Vec<u8>> {
        let mut cipher = cipher_for(self.key_kind)?;
        let mut out = Vec::new();
        let mut pos = 0_usize;
        loop {
            if pos == data.len() {
                break;
            }
            let header_end = pos
                .checked_add(4)
                .ok_or_else(|| WzError::Format("청크 오프셋이 넘친다".to_owned()))?;
            let header = data.get(pos..header_end).ok_or_else(|| {
                WzError::Format(format!(
                    "{}: 청크 암호화 스트림의 길이 필드가 잘렸다(offset {pos})",
                    self.name
                ))
            })?;
            let length = i32::from_le_bytes([header[0], header[1], header[2], header[3]]);
            pos = header_end;
            if length <= 0 {
                break;
            }
            let length = usize::try_from(length)
                .map_err(|_| WzError::Format("청크 길이가 범위를 벗어났다".to_owned()))?;
            let chunk_end = pos
                .checked_add(length)
                .ok_or_else(|| WzError::Format("청크 범위가 넘친다".to_owned()))?;
            let mut chunk = data
                .get(pos..chunk_end)
                .ok_or_else(|| {
                    WzError::Format(format!(
                        "{}: 청크 데이터가 잘렸다(offset {pos}, 길이 {length})",
                        self.name
                    ))
                })?
                .to_vec();
            cipher.decrypt(&mut chunk)?;
            out.extend_from_slice(&chunk);
            pos = chunk_end;
        }
        Ok(out)
    }
}

impl WzPackage {
    /// 패키지 안 이미지 노드의 `.img`를 연다.
    ///
    /// 이미지가 속한 **원본 파일**은 [`WzImageRef::file_index`]로 찾는다(분할 WZ·확장 WZ 병합 때문에
    /// 노드가 루트에 있어도 파일은 다를 수 있다).
    ///
    /// # Errors
    ///
    /// 노드가 이미지가 아니거나, 파일을 읽지 못하거나, 파싱·체크섬이 실패하면 오류.
    pub fn open_image(&self, node: &WzNode) -> Result<WzImage> {
        let WzValue::Image(image) = &node.value else {
            return Err(WzError::Format(format!(
                "{}: 이미지 노드가 아니다({})",
                node.name,
                node.value.type_name()
            )));
        };
        self.open_image_ref(&node.name, image)
    }

    /// 컨테이너 좌표의 UOL을 해석한다(이미지 경계를 넘는 참조 포함, WZ-11).
    ///
    /// `from`은 패키지 루트 기준 경로다. 이미지 안 노드는 `String/Consume.img/2000/name`처럼
    /// 이미지 노드를 디렉터리처럼 지나서 쓴다(원본 C#도 이미지 내용을 이미지 노드 아래에 붙여
    /// 한 트리로 본다).
    ///
    /// 원본 `Wz_Uol.HandleUol`처럼 **부모 노드**를 기준으로 상대경로를 풀고, `..`로 이미지 밖으로
    /// 나가면 컨테이너 트리로 이어 간다. 다음 조각이 이미지(`*.img`)면 그 이미지를 열어 안쪽으로
    /// 들어간다. 순환·상한은 [`crate::node::UolResolution`]으로 알린다.
    ///
    /// # Errors
    ///
    /// 지나가는 이미지를 열지 못하면 오류(경로가 없으면 [`UolResolution::Missing`]).
    pub fn resolve_uol(&self, from: &str, max_hops: usize) -> Result<UolResolution> {
        let mut current = from
            .trim_matches(['/', '\\'])
            .split(['/', '\\'])
            .filter(|segment| !segment.is_empty())
            .collect::<Vec<_>>()
            .join("/");
        let mut visited: Vec<String> = Vec::new();
        // 이미지 하나를 열어 둔 상태(패키지 트리에서 이미지 노드 아래로 들어간 경우).
        let mut open: Option<(String, WzImage)> = None;

        for hop in 0..=max_hops {
            if visited.iter().any(|seen| seen == &current) {
                return Ok(UolResolution::Cycle(current));
            }
            // 현재 위치를 (이미지 경로, 이미지 안쪽 경로)로 가른다. 이미지 밖으로 나왔으면 닫는다.
            let (image_path, inner) = match &open {
                Some((image_path, _)) if current == *image_path => {
                    (image_path.clone(), String::new())
                }
                Some((image_path, _)) if current.starts_with(&format!("{image_path}/")) => {
                    let inner = current[image_path.len() + 1..].to_owned();
                    (image_path.clone(), inner)
                }
                _ => {
                    open = None;
                    match split_image_path(self, &current) {
                        Some((image_path, inner)) => (image_path, inner),
                        None => (String::new(), current.clone()),
                    }
                }
            };

            // 노드를 빌려 값만 꺼낸다(하위 트리를 통째로 복제하지 않는다).
            let uol_target: Option<String> = if image_path.is_empty() {
                match self.root.find_path(&inner) {
                    Some(node) => match &node.value {
                        WzValue::Uol(target) => Some(target.clone()),
                        _ => None,
                    },
                    None => return Ok(UolResolution::Missing(current)),
                }
            } else {
                if open
                    .as_ref()
                    .map(|(path, _)| path != &image_path)
                    .unwrap_or(true)
                {
                    let image_node = match self.root.find_path(&image_path) {
                        Some(node) => node,
                        None => return Ok(UolResolution::Missing(current)),
                    };
                    open = Some((image_path.clone(), self.open_image(image_node)?));
                }
                let image = &open
                    .as_ref()
                    .ok_or_else(|| WzError::Format("이미지를 열지 못했다".to_owned()))?
                    .1;
                match image.root.find_path(&inner) {
                    Some(node) => match &node.value {
                        WzValue::Uol(target) => Some(target.clone()),
                        _ => None,
                    },
                    None => return Ok(UolResolution::Missing(current)),
                }
            };

            let Some(target) = uol_target else {
                return Ok(UolResolution::Found(current));
            };
            if hop == max_hops {
                return Ok(UolResolution::Cycle(current));
            }

            visited.push(current.clone());

            let parent = match current.rfind('/') {
                Some(index) => &current[..index],
                None => "",
            };
            match crate::node::WzNode::normalize_path(parent, &target) {
                Some(next) if !next.is_empty() => current = next,
                Some(_) => return Ok(UolResolution::Found(String::new())),
                None => {
                    // 루트 위로 나가는 UOL은 이 트리 밖을 가리킨다(이미지 경계 처리 대상).
                    return Ok(UolResolution::Escaped);
                }
            }
        }
        Ok(UolResolution::Cycle(current))
    }

    /// 이미지 참조로 `.img`를 연다.
    ///
    /// # Errors
    ///
    /// [`Self::open_image`]와 같다.
    pub fn open_image_ref(&self, name: &str, image: &WzImageRef) -> Result<WzImage> {
        let source = self
            .files
            .get(usize::from(image.file_index))
            .ok_or_else(|| {
                WzError::Format(format!(
                    "{name}: 이미지가 가리키는 파일 색인 {}이 없다",
                    image.file_index
                ))
            })?;
        let data = read_image_block(&source.path, image)?;
        // PKG2는 파일 키가 헤더에 없어 이미지마다 판별해야 한다(원본 `Wz_Image.TryDetectEnc`와
        // 같은 BMS→KMS→GMS 순서). 텍스트 이미지(`Unsupported`)는 키와 무관하므로 그대로 돌려준다.
        if source.key_kind == KeyKind::Unknown {
            let mut first_error = None;
            for kind in [KeyKind::Bms, KeyKind::Kms, KeyKind::Gms] {
                match WzImage::parse_for_probe(
                    name,
                    image.offset,
                    Some(image.checksum),
                    data.clone(),
                    kind,
                ) {
                    Ok(parsed) => return Ok(parsed),
                    Err(err @ WzError::Unsupported(_)) => return Err(err),
                    Err(err) => {
                        if first_error.is_none() {
                            first_error = Some(err);
                        }
                    }
                }
            }
            return Err(first_error.unwrap_or_else(|| {
                WzError::Format(format!("{name}: 어떤 키로도 img를 풀지 못했다"))
            }));
        }
        WzImage::parse(
            name,
            image.offset,
            Some(image.checksum),
            data,
            source.key_kind,
        )
    }
}

/// 컨테이너 경로에서 이미지 노드 경로와 그 안쪽 경로를 가른다.
///
/// 예: `String/Consume.img/2000/name` → (`String/Consume.img`, `2000/name`).
/// 확장자(`.img`/`.lua`/`.txt`/무확장자)에 의존하지 않고 `WzValue::Image` 노드를 기준으로 나눈다.
fn split_image_path(package: &WzPackage, path: &str) -> Option<(String, String)> {
    let parts: Vec<&str> = path.split('/').filter(|part| !part.is_empty()).collect();
    let mut current = &package.root;
    for (index, part) in parts.iter().enumerate() {
        current = current.find(part)?;
        if matches!(current.value, WzValue::Image(_)) {
            let image_path = parts[..=index].join("/");
            let inner = parts[index + 1..].join("/");
            return Some((image_path, inner));
        }
    }
    None
}

fn read_image_block(path: &Path, image: &WzImageRef) -> Result<Vec<u8>> {
    if image.size < 0 {
        return Err(WzError::Format(format!(
            "{}: 이미지 크기가 음수다({})",
            path.display(),
            image.size
        )));
    }
    let size = u64::try_from(image.size)
        .map_err(|_| WzError::Format("이미지 크기가 범위를 벗어났다".to_owned()))?;
    if size > MAX_IMAGE_BYTES {
        return Err(WzError::Format(format!(
            "{}: 이미지가 상한({MAX_IMAGE_BYTES}바이트)을 넘는다: {size}",
            path.display()
        )));
    }
    let mut file = File::open(path)?;
    // 읽기 전에 파일 길이로 범위를 확인한다. 손상된 디렉터리가 거대한 `size`를 주장해도
    // 실제로 그 바이트가 없으면 버퍼를 할당하지 않고 실패한다(메모리 폭탄 방어).
    let file_len = file.metadata()?.len();
    let end = u64::from(image.offset)
        .checked_add(size)
        .ok_or_else(|| WzError::Format("이미지 범위가 넘친다".to_owned()))?;
    if end > file_len {
        return Err(WzError::Format(format!(
            "{}: 이미지 범위가 파일 끝을 넘는다(offset {:#x}, size {size}, 파일 {file_len}바이트)",
            path.display(),
            image.offset
        )));
    }
    file.seek(SeekFrom::Start(u64::from(image.offset)))?;
    let mut data = vec![
        0_u8;
        usize::try_from(size).map_err(|_| {
            WzError::Format("이미지 크기가 usize 범위를 벗어났다".to_owned())
        })?
    ];
    file.read_exact(&mut data)?;
    Ok(data)
}

/// 원본 `Wz_Image.CalcCheckSum`: 바이트 합(32비트 래핑).
#[must_use]
pub fn checksum_of(data: &[u8]) -> i32 {
    let mut sum = 0_i32;
    for byte in data {
        sum = sum.wrapping_add(i32::from(*byte));
    }
    sum
}

/// 포맷별 기대 픽셀 바이트 수. 알 수 없는 포맷이면 `None`(검증 생략).
fn expected_pixel_bytes(canvas: &WzCanvas) -> Option<usize> {
    let format = crate::texture::TextureFormat::from_code(canvas.format)?;
    let pages = usize::try_from(canvas.actual_pages()).ok()?;
    let per_page = format.uncompressed_data_size(
        canvas.actual_scale(),
        u32::try_from(canvas.width).ok()?,
        u32::try_from(canvas.height).ok()?,
    )?;
    per_page.checked_mul(pages)
}

fn cipher_for(kind: KeyKind) -> Result<DirCipher> {
    DirCipher::for_kind(kind)
}

/// 이미지 안 문자열·구조를 읽는 커서.
struct ImageParser<'a> {
    name: &'a str,
    data: &'a [u8],
    pos: usize,
    key: KeyKind,
    ciphers: Vec<(KeyKind, DirCipher)>,
    strings: HashMap<usize, Arc<str>>,
    total_string_bytes: usize,
    nodes: usize,
}

impl<'a> ImageParser<'a> {
    fn new(name: &'a str, data: &'a [u8], key: KeyKind) -> Self {
        Self {
            name,
            data,
            pos: 0,
            key,
            ciphers: Vec::new(),
            strings: HashMap::new(),
            total_string_bytes: 0,
            nodes: 0,
        }
    }

    fn error(&self, message: impl std::fmt::Display) -> WzError {
        WzError::Format(format!("{}: {message} (offset {:#x})", self.name, self.pos))
    }

    fn remaining(&self) -> usize {
        self.data.len().saturating_sub(self.pos)
    }

    fn read(&mut self, count: usize) -> Result<&'a [u8]> {
        let end = self
            .pos
            .checked_add(count)
            .ok_or_else(|| self.error("길이가 넘친다"))?;
        let slice = self
            .data
            .get(self.pos..end)
            .ok_or_else(|| self.error(format!("데이터가 잘렸다({count}바이트 필요)")))?;
        self.pos = end;
        Ok(slice)
    }

    fn skip(&mut self, count: usize) -> Result<()> {
        let _ = self.read(count)?;
        Ok(())
    }

    fn read_u8(&mut self) -> Result<u8> {
        Ok(self.read(1)?[0])
    }

    fn read_i16(&mut self) -> Result<i16> {
        let bytes = self.read(2)?;
        Ok(i16::from_le_bytes([bytes[0], bytes[1]]))
    }

    fn read_i32(&mut self) -> Result<i32> {
        let bytes = self.read(4)?;
        Ok(i32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }

    fn read_f64(&mut self) -> Result<f64> {
        let bytes = self.read(8)?;
        let mut array = [0_u8; 8];
        array.copy_from_slice(bytes);
        Ok(f64::from_le_bytes(array))
    }

    /// 원본 `ReadCompressedInt32`.
    fn read_compressed_i32(&mut self) -> Result<i32> {
        let first = self.read_u8()? as i8;
        if first == -128 {
            self.read_i32()
        } else {
            Ok(i32::from(first))
        }
    }

    /// 원본 `ReadCompressedInt64`.
    fn read_compressed_i64(&mut self) -> Result<i64> {
        let first = self.read_u8()? as i8;
        if first == -128 {
            let bytes = self.read(8)?;
            let mut array = [0_u8; 8];
            array.copy_from_slice(bytes);
            Ok(i64::from_le_bytes(array))
        } else {
            Ok(i64::from(first))
        }
    }

    /// 원본 `ReadCompressedSingle`: `-128`이면 4바이트 IEEE-754 float, 아니면 `f32::from(first)`.
    fn read_compressed_f32(&mut self) -> Result<f32> {
        let first = self.read_u8()? as i8;
        if first == -128 {
            let bytes = self.read(4)?;
            Ok(f32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
        } else {
            Ok(f32::from(first))
        }
    }

    fn cipher(&mut self, kind: KeyKind) -> Result<&mut DirCipher> {
        let index = match self.ciphers.iter().position(|(cached, _)| *cached == kind) {
            Some(index) => index,
            None => {
                let cipher = match cipher_for(kind) {
                    Ok(cipher) => cipher,
                    Err(err) => return Err(self.error(err)),
                };
                self.ciphers.push((kind, cipher));
                self.ciphers.len() - 1
            }
        };
        Ok(&mut self.ciphers[index].1)
    }

    fn charge_string_bytes(&mut self, bytes: usize) -> Result<()> {
        let next = self
            .total_string_bytes
            .checked_add(bytes)
            .ok_or_else(|| self.error("누적 문자열 크기가 넘친다"))?;
        if next > MAX_TOTAL_STRING_BYTES {
            return Err(self.error(format!(
                "누적 문자열 크기가 상한({MAX_TOTAL_STRING_BYTES}바이트)을 넘는다"
            )));
        }
        self.total_string_bytes = next;
        Ok(())
    }

    /// 길이 접두사 + 원시 바이트(복호 전). 할당 전에 `MAX_STRING_BYTES`를 검사한다.
    fn read_string_raw(&mut self) -> Result<(Vec<u8>, StringEncoding)> {
        let prefix = self.read_u8()? as i8;
        if prefix < 0 {
            let length = if prefix == -128 {
                i64::from(self.read_i32()?)
            } else {
                -i64::from(prefix)
            };
            if length < 0 {
                return Err(self.error(format!("음수 문자열 길이({length})")));
            }
            let length =
                usize::try_from(length).map_err(|_| self.error("문자열 길이가 범위를 벗어났다"))?;
            if length > MAX_STRING_BYTES {
                return Err(self.error(format!("문자열이 상한을 넘는다({length}바이트)")));
            }
            Ok((self.read(length)?.to_vec(), StringEncoding::Ascii))
        } else if prefix > 0 {
            let count = if prefix == 127 {
                i64::from(self.read_i32()?)
            } else {
                i64::from(prefix)
            };
            if count < 0 {
                return Err(self.error(format!("음수 문자열 길이({count})")));
            }
            let bytes = usize::try_from(count)
                .ok()
                .and_then(|count| count.checked_mul(2))
                .ok_or_else(|| self.error("문자열 길이가 넘친다"))?;
            if bytes > MAX_STRING_BYTES {
                return Err(self.error(format!("문자열이 상한을 넘는다({bytes}바이트)")));
            }
            Ok((self.read(bytes)?.to_vec(), StringEncoding::Utf16))
        } else {
            Ok((Vec::new(), StringEncoding::Unknown))
        }
    }

    /// 현재 위치의 문자열을 주어진 키로 복호해 읽는다.
    fn read_string_with(&mut self, kind: KeyKind) -> Result<String> {
        let (mut bytes, encoding) = self.read_string_raw()?;
        if bytes.is_empty() {
            return Ok(String::new());
        }
        self.cipher(kind)?.decrypt(&mut bytes)?;
        Ok(match encoding {
            StringEncoding::Ascii => decode_ascii_mask(&bytes),
            StringEncoding::Utf16 => decode_utf16_mask(&bytes),
            StringEncoding::Unknown => String::new(),
        })
    }

    /// img 안 절대 오프셋의 문자열(원본 `ReadStringAt`).
    fn read_string_at(&mut self, offset: i32) -> Result<Arc<str>> {
        let target = usize::try_from(offset)
            .map_err(|_| self.error(format!("문자열 오프셋이 음수다({offset})")))?;
        if target >= self.data.len() {
            return Err(self.error(format!(
                "문자열 오프셋이 img 범위를 넘는다({target:#x}/{}바이트)",
                self.data.len()
            )));
        }
        if let Some(cached) = self.strings.get(&target) {
            return Ok(Arc::clone(cached));
        }
        let saved = self.pos;
        self.pos = target;
        let kind = self.key;
        let result = self.read_string_with(kind);
        self.pos = saved;
        let text = result?;
        self.charge_string_bytes(text.len())?;
        let arc: Arc<str> = Arc::from(text);
        self.strings.insert(target, Arc::clone(&arc));
        Ok(arc)
    }

    /// 원본 `ReadImageObjectTypeName`: 태그 플래그 `0x73`/`0x1B`.
    fn read_object_type(&mut self) -> Result<Arc<str>> {
        let flag = self.read_u8()?;
        match flag {
            0x73 => {
                let kind = self.key;
                Ok(Arc::from(self.read_string_with(kind)?))
            }
            0x1B => {
                let offset = self.read_i32()?;
                self.read_string_at(offset)
            }
            other => Err(self.error(format!("태그 플래그가 잘못됐다({other:#04x})"))),
        }
    }

    /// 원본 `ReadImageString`: 플래그 `0x00`/`0x01`/`0x04`.
    fn read_image_string(&mut self) -> Result<Option<String>> {
        let flag = self.read_u8()?;
        match flag {
            0x00 => {
                let kind = self.key;
                let text = self.read_string_with(kind)?;
                self.charge_string_bytes(text.len())?;
                Ok(Some(text))
            }
            0x01 => {
                let offset = self.read_i32()?;
                let text = self.read_string_at(offset)?;
                self.charge_string_bytes(text.len())?;
                Ok(Some(text.as_ref().to_owned()))
            }
            0x04 => {
                self.skip(8)?;
                Ok(None)
            }
            other => Err(self.error(format!("문자열 플래그가 잘못됐다({other:#04x})"))),
        }
    }

    fn count_node(&mut self) -> Result<()> {
        self.nodes = self
            .nodes
            .checked_add(1)
            .ok_or_else(|| self.error("노드 수가 넘친다"))?;
        if self.nodes > MAX_NODES {
            return Err(self.error(format!("노드 수가 상한({MAX_NODES})을 넘는다")));
        }
        Ok(())
    }

    /// 원본 `ExtractImg`: 태그를 읽고 `node`의 값·자식을 채운다.
    fn parse_object(&mut self, node: &mut WzNode, depth: usize) -> Result<()> {
        if depth > MAX_DEPTH {
            return Err(self.error(format!("중첩이 상한({MAX_DEPTH})을 넘는다")));
        }
        self.count_node()?;

        let tag = self.read_object_type()?;
        match &*tag {
            "Property" => {
                self.skip(2)?;
                let entries = self.read_compressed_i32()?;
                if entries < 0 {
                    return Err(self.error(format!("속성 수가 음수다({entries})")));
                }
                let entries = usize::try_from(entries)
                    .map_err(|_| self.error("속성 수가 범위를 벗어났다"))?;
                self.check_entry_budget(entries)?;
                for _ in 0..entries {
                    self.parse_value(node, depth + 1)?;
                }
                Ok(())
            }
            "Shape2D#Vector2D" => {
                let x = self.read_compressed_i32()?;
                let y = self.read_compressed_i32()?;
                node.value = WzValue::Vector { x, y };
                Ok(())
            }
            "Canvas" => {
                self.skip(1)?;
                if self.read_u8()? == 0x01 {
                    self.skip(2)?;
                    let entries = self.read_compressed_i32()?;
                    if entries < 0 {
                        return Err(self.error(format!("캔버스 속성 수가 음수다({entries})")));
                    }
                    let entries = usize::try_from(entries)
                        .map_err(|_| self.error("캔버스 속성 수가 범위를 벗어났다"))?;
                    self.check_entry_budget(entries)?;
                    for _ in 0..entries {
                        self.parse_value(node, depth + 1)?;
                    }
                }
                let width = self.read_compressed_i32()?;
                let height = self.read_compressed_i32()?;
                let format = self.read_compressed_i32()?;
                let scale = i32::from(self.read_u8()?);
                let pages = self.read_compressed_i32()?;
                let unknown1 = self.read_compressed_i32()?;
                self.skip(2)?;
                let data_length = self.read_i32()?;
                if data_length < 0 {
                    return Err(self.error(format!("캔버스 데이터 길이가 음수다({data_length})")));
                }
                let data_offset = u32::try_from(self.pos)
                    .map_err(|_| self.error("캔버스 오프셋이 4GB를 넘는다"))?;
                node.value = WzValue::Canvas(WzCanvas {
                    width,
                    height,
                    format,
                    scale,
                    pages,
                    unknown1,
                    data_offset,
                    data_length,
                });
                self.skip(
                    usize::try_from(data_length)
                        .map_err(|_| self.error("캔버스 데이터 길이가 범위를 벗어났다"))?,
                )?;
                Ok(())
            }
            "Shape2D#Convex2D" => {
                let entries = self.read_compressed_i32()?;
                if entries < 0 {
                    return Err(self.error(format!("다각형 꼭짓점 수가 음수다({entries})")));
                }
                let entries = usize::try_from(entries)
                    .map_err(|_| self.error("다각형 꼭짓점 수가 범위를 벗어났다"))?;
                self.check_entry_budget(entries)?;
                let mut points = Vec::with_capacity(entries.min(4096));
                for _ in 0..entries {
                    let mut point_node = WzNode::directory(String::new());
                    self.parse_object(&mut point_node, depth + 1)?;
                    match &point_node.value {
                        WzValue::Vector { x, y } => points.push((*x, *y)),
                        other => {
                            return Err(self.error(format!(
                                "다각형에 벡터가 아닌 값이 있다({})",
                                other.type_name()
                            )));
                        }
                    }
                }
                node.value = WzValue::Convex { points };
                Ok(())
            }
            "Sound_DX8" => self.parse_sound(node, depth),
            "UOL" => {
                self.skip(1)?;
                let target = self.read_image_string()?.unwrap_or_default();
                node.value = WzValue::Uol(target);
                Ok(())
            }
            "RawData" => {
                let version = self.read_u8()?;
                if version == 1 && self.read_u8()? == 0x01 {
                    self.skip(2)?;
                    let entries = self.read_compressed_i32()?;
                    if entries < 0 {
                        return Err(self.error(format!("RawData 속성 수가 음수다({entries})")));
                    }
                    let entries = usize::try_from(entries)
                        .map_err(|_| self.error("RawData 속성 수가 범위를 벗어났다"))?;
                    self.check_entry_budget(entries)?;
                    for _ in 0..entries {
                        self.parse_value(node, depth + 1)?;
                    }
                }
                let data_length = self.read_compressed_i32()?;
                if data_length < 0 {
                    return Err(self.error(format!("RawData 길이가 음수다({data_length})")));
                }
                let data_offset = u32::try_from(self.pos)
                    .map_err(|_| self.error("RawData 오프셋이 4GB를 넘는다"))?;
                node.value = WzValue::RawData(WzRawData {
                    data_offset,
                    data_length,
                });
                self.skip(
                    usize::try_from(data_length)
                        .map_err(|_| self.error("RawData 길이가 범위를 벗어났다"))?,
                )?;
                Ok(())
            }
            "Canvas#Video" => {
                self.skip(1)?;
                if self.read_u8()? == 0x01 {
                    self.skip(2)?;
                    let entries = self.read_compressed_i32()?;
                    if entries < 0 {
                        return Err(self.error(format!("동영상 속성 수가 음수다({entries})")));
                    }
                    let entries = usize::try_from(entries)
                        .map_err(|_| self.error("동영상 속성 수가 범위를 벗어났다"))?;
                    self.check_entry_budget(entries)?;
                    for _ in 0..entries {
                        self.parse_value(node, depth + 1)?;
                    }
                }
                let unknown = self.read_u8()?;
                let data_length = self.read_compressed_i32()?;
                if data_length < 0 {
                    return Err(self.error(format!("동영상 길이가 음수다({data_length})")));
                }
                let data_offset = u32::try_from(self.pos)
                    .map_err(|_| self.error("동영상 오프셋이 4GB를 넘는다"))?;
                node.value = WzValue::Video(WzVideo {
                    unknown,
                    data_offset,
                    data_length,
                });
                self.skip(
                    usize::try_from(data_length)
                        .map_err(|_| self.error("동영상 길이가 범위를 벗어났다"))?,
                )?;
                Ok(())
            }
            other => Err(self.error(format!("알 수 없는 img 태그: {other}"))),
        }
    }

    /// 한 번에 만들 자식 수가 남은 바이트와 맞는지 싼 검사(손상된 개수 폭주 방어).
    fn check_entry_budget(&self, entries: usize) -> Result<()> {
        // 엔트리 하나는 최소 이름 플래그(1) + 값 플래그(1) = 2바이트다.
        if entries > self.remaining() / 2 + 1 {
            return Err(self.error(format!(
                "자식 수가 남은 데이터와 맞지 않는다({entries}, 남은 {}바이트)",
                self.remaining()
            )));
        }
        Ok(())
    }

    /// 원본 `ExtractValue`.
    fn parse_value(&mut self, parent: &mut WzNode, depth: usize) -> Result<()> {
        if depth > MAX_DEPTH {
            return Err(self.error(format!("중첩이 상한({MAX_DEPTH})을 넘는다")));
        }
        self.count_node()?;

        let name = self.read_image_string()?.unwrap_or_default();
        self.check_name_budget(&name)?;
        let flag = self.read_u8()?;
        let mut node = WzNode::new(name, WzValue::None);
        match flag {
            0x00 => node.value = WzValue::Null,
            0x02 => node.value = WzValue::Short(self.read_i16()?),
            0x03 => node.value = WzValue::Int(self.read_compressed_i32()?),
            0x0B => node.value = WzValue::Bool(self.read_i16()? != 0),
            0x04 => node.value = WzValue::Float(self.read_compressed_f32()?),
            0x05 => node.value = WzValue::Double(self.read_f64()?),
            0x08 => {
                node.value = match self.read_image_string()? {
                    Some(text) => WzValue::String(text),
                    None => WzValue::Null,
                };
            }
            0x09 => {
                let length = self.read_i32()?;
                if length < 0 {
                    return Err(self.error(format!("확장 객체 길이가 음수다({length})")));
                }
                let end = self
                    .pos
                    .checked_add(
                        usize::try_from(length)
                            .map_err(|_| self.error("확장 객체 길이가 범위를 벗어났다"))?,
                    )
                    .ok_or_else(|| self.error("확장 객체 범위가 넘친다"))?;
                self.parse_object(&mut node, depth + 1)?;
                if self.pos != end {
                    return Err(self.error(format!(
                        "확장 객체를 다 읽었는데 위치가 다르다({:#x} != {end:#x})",
                        self.pos
                    )));
                }
            }
            0x13 => node.value = WzValue::UInt(self.read_compressed_i32()? as u32),
            0x14 => node.value = WzValue::Long(self.read_compressed_i64()?),
            other => return Err(self.error(format!("알 수 없는 값 타입({other:#04x})"))),
        }
        parent.children.push(node);
        Ok(())
    }

    fn check_name_budget(&self, name: &str) -> Result<()> {
        if name.len() > MAX_STRING_BYTES {
            return Err(self.error(format!("노드 이름이 상한을 넘는다({}바이트)", name.len())));
        }
        Ok(())
    }

    /// 원본 `ExtractImg`의 `Sound_DX8` 분기.
    fn parse_sound(&mut self, node: &mut WzNode, depth: usize) -> Result<()> {
        let version = self.read_u8()?;
        if version == 1 && self.read_u8()? == 0x01 {
            self.skip(2)?;
            let entries = self.read_compressed_i32()?;
            if entries < 0 {
                return Err(self.error(format!("소리 속성 수가 음수다({entries})")));
            }
            let entries = usize::try_from(entries)
                .map_err(|_| self.error("소리 속성 수가 범위를 벗어났다"))?;
            self.check_entry_budget(entries)?;
            for _ in 0..entries {
                self.parse_value(node, depth + 1)?;
            }
        }

        let data_length = self.read_compressed_i32()?;
        let duration_ms = self.read_compressed_i32()?;
        let sound_decl = self.read_u8()?;

        let mut major = [0_u8; 16];
        major.copy_from_slice(self.read(16)?);
        let mut sub = [0_u8; 16];
        sub.copy_from_slice(self.read(16)?);
        let _fixed_size_samples = self.read_u8()?;
        let _temporal_compression = self.read_u8()?;
        let mut media_format = [0_u8; 16];
        media_format.copy_from_slice(self.read(16)?);

        let mut wave_format = None;
        let mut mpeg_layer3 = false;
        if sound_decl == 2 {
            let format_length = self.read_compressed_i32()?;
            if format_length < 0 {
                return Err(self.error(format!("WAVEFORMATEX 길이가 음수다({format_length})")));
            }
            let format_length = usize::try_from(format_length)
                .map_err(|_| self.error("WAVEFORMATEX 길이가 범위를 벗어났다"))?;
            if format_length > MAX_WAVE_FORMAT_BYTES {
                return Err(self.error(format!(
                    "WAVEFORMATEX 길이가 상한({MAX_WAVE_FORMAT_BYTES})을 넘는다({format_length})"
                )));
            }
            let mut format_data = self.read(format_length)?.to_vec();
            let (parsed, is_mpeg) = self.try_decrypt_wave_format(&mut format_data)?;
            wave_format = Some(parsed);
            mpeg_layer3 = is_mpeg;
        }

        if data_length < 0 {
            return Err(self.error(format!("소리 데이터 길이가 음수다({data_length})")));
        }
        let data_offset =
            u32::try_from(self.pos).map_err(|_| self.error("소리 오프셋이 4GB를 넘는다"))?;
        node.value = WzValue::Sound(WzSound {
            data_offset,
            data_length,
            duration_ms,
            sound_decl,
            media_major: major,
            media_sub: sub,
            media_format,
            wave_format,
            mpeg_layer3,
        });
        self.skip(
            usize::try_from(data_length).map_err(|_| self.error("소리 길이가 범위를 벗어났다"))?,
        )?;
        Ok(())
    }

    /// 원본 `TryDecryptWaveFormatEx`: BMS→KMS→GMS 키로 시도해 그럴듯한 구조를 고른다.
    ///
    /// GMS v256부터 노드 이름과 WAVEFORMATEX가 **서로 다른 키**로 암호화되기 때문에
    /// 파일 키와 별개로 세 키를 모두 시도한다.
    fn try_decrypt_wave_format(&mut self, data: &mut [u8]) -> Result<(WzWaveFormat, bool)> {
        for kind in [KeyKind::Bms, KeyKind::Kms, KeyKind::Gms] {
            let mut candidate = data.to_vec();
            self.cipher(kind)?.decrypt(&mut candidate)?;
            let Some(format) = WzWaveFormat::parse(&candidate) else {
                continue;
            };
            let length = candidate.len();
            let is_full = usize::from(format.extra_size) + 18 == length;
            // KMST1185 우회: cbSize가 18인데 길이도 18인 MP3 헤더.
            let is_mpeg_short = length == usize::from(format.extra_size)
                && format.format_tag == WzWaveFormat::MPEGLAYER3;
            if is_full || is_mpeg_short {
                data.copy_from_slice(&candidate);
                // 원본은 `FormatTag`로 `PbFormat` 타입을 고른다: PCM은 `WAVEFORMATEX`,
                // MPEGLAYER3은 18바이트(KMST1185 우회)든 30바이트 전체든
                // `MPEGLAYER3WAVEFORMAT`이 된다. 그래서 길이가 아니라 태그로 판정한다.
                return Ok((format, format.format_tag == WzWaveFormat::MPEGLAYER3));
            }
        }
        Err(self.error("WAVEFORMATEX를 어떤 키로도 해독하지 못했다(BMS/KMS/GMS 모두 실패)"))
    }

    /// 원본 `ExtractLua`: `0x01` 플래그 + 길이 + 본문을 반복한다.
    fn parse_lua(&mut self, root: &mut WzNode, strict_utf8: bool) -> Result<()> {
        let mut raw = Vec::new();
        while self.pos < self.data.len() {
            let flag = self.read_u8()?;
            match flag {
                0x01 => {
                    let length = self.read_compressed_i32()?;
                    if length < 0 {
                        return Err(self.error(format!("Lua 길이가 음수다({length})")));
                    }
                    let length = usize::try_from(length)
                        .map_err(|_| self.error("Lua 길이가 범위를 벗어났다"))?;
                    let mut body = self.read(length)?.to_vec();
                    let kind = self.key;
                    self.cipher(kind)?.decrypt(&mut body)?;
                    raw.extend_from_slice(&body);
                }
                other => return Err(self.error(format!("알 수 없는 Lua 플래그({other:#04x})"))),
            }
        }
        let text = if strict_utf8 {
            let valid = std::str::from_utf8(&raw)
                .map_err(|_| self.error("Lua 본문이 유효한 UTF-8이 아니다"))?;
            if valid
                .chars()
                .any(|ch| ch.is_control() && !matches!(ch, '\t' | '\n' | '\r'))
            {
                return Err(self.error("Lua 본문에 제어 문자가 포함되어 있다"));
            }
            valid.to_owned()
        } else {
            String::from_utf8_lossy(&raw).into_owned()
        };
        root.value = WzValue::Lua(text);
        Ok(())
    }
}

#[cfg(test)]
mod tests;
