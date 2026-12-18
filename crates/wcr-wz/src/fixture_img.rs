//! 합성 `.img` 픽스처 생성기(테스트 전용).
//!
//! 게임 자산 대신 **합성 바이너리**로 WZ-05 골든 기준선을 만든다. 구조는 원본과 같다:
//! 태그 문자열(`0x73` 또는 오프셋 `0x1B`) → 값 플래그 → 노드들 → 문자열 풀.
//!
//! 문자열은 원본과 같은 순서로 감싼다: 평문 → 마스크(`0xAA+i` / `0xAAAA+i`) → 키 스트림 XOR.
//! 읽기가 그 역순이므로, 이 빌더가 만든 바이트를 파서가 그대로 복원하면 양쪽 규칙이 맞는다.
//! (그래도 실제 데이터 검증은 `tests/real_wz.rs`가 따로 한다 — 빌더와 파서가 같은 오해를
//! 공유하는 경우를 잡기 위해서다.)

use crate::crypto::{DirCipher, KeyKind};

/// 캔버스 픽셀을 zlib **저장 블록**으로 감싼다(압축기 없이 유효한 zlib 스트림을 만든다).
#[must_use]
pub(crate) fn zlib_stored(data: &[u8]) -> Vec<u8> {
    let mut out = vec![0x78, 0x01];
    let mut offset = 0;
    loop {
        let length = (data.len() - offset).min(0xFFFF);
        let final_block = offset + length >= data.len();
        out.push(u8::from(final_block));
        let len = u16::try_from(length).unwrap_or(0);
        out.extend_from_slice(&len.to_le_bytes());
        out.extend_from_slice(&(!len).to_le_bytes());
        out.extend_from_slice(&data[offset..offset + length]);
        offset += length;
        if final_block {
            break;
        }
    }
    out.extend_from_slice(&adler32(data).to_be_bytes());
    out
}

fn adler32(data: &[u8]) -> u32 {
    const MOD: u32 = 65_521;
    let mut a: u32 = 1;
    let mut b: u32 = 0;
    for byte in data {
        a = (a + u32::from(*byte)) % MOD;
        b = (b + a) % MOD;
    }
    (b << 16) | a
}

/// WAVEFORMATEX의 원본 바이트(Pack=1, 18바이트).
#[must_use]
pub(crate) fn wave_format_pcm(channels: u16, samples_per_sec: u32, bits: u16) -> Vec<u8> {
    let block_align = channels * (bits / 8);
    let avg = samples_per_sec * u32::from(block_align);
    let mut out = Vec::new();
    out.extend_from_slice(&1_u16.to_le_bytes());
    out.extend_from_slice(&channels.to_le_bytes());
    out.extend_from_slice(&samples_per_sec.to_le_bytes());
    out.extend_from_slice(&avg.to_le_bytes());
    out.extend_from_slice(&block_align.to_le_bytes());
    out.extend_from_slice(&bits.to_le_bytes());
    out.extend_from_slice(&0_u16.to_le_bytes());
    out
}

/// `MEDIATYPE_Stream` / `MEDIASUBTYPE_WAVE` GUID 원시 바이트.
#[must_use]
pub(crate) fn media_type_wave() -> ([u8; 16], [u8; 16], [u8; 16]) {
    let stream = [
        0x83, 0xeb, 0x36, 0xe4, 0x4f, 0x52, 0xce, 0x11, 0x9f, 0x53, 0x00, 0x20, 0xaf, 0x0b, 0xa7,
        0x70,
    ];
    let wave = [
        0x8b, 0xeb, 0x36, 0xe4, 0x4f, 0x52, 0xce, 0x11, 0x9f, 0x53, 0x00, 0x20, 0xaf, 0x0b, 0xa7,
        0x70,
    ];
    let format = [
        0x81, 0x9f, 0x58, 0x05, 0x56, 0xc3, 0xce, 0x11, 0xbf, 0x01, 0x00, 0xaa, 0x00, 0x55, 0x59,
        0x5a,
    ];
    (stream, wave, format)
}

/// 픽스처 노드 값.
pub(crate) enum ImgValue<'a> {
    /// `0x00`.
    Null,
    /// `0x02`.
    Short(i16),
    /// `0x03`.
    Int(i32),
    /// `0x0B`.
    Bool(bool),
    /// `0x04`(비트 패턴을 그대로 넣는다).
    Float(f32),
    /// `0x05`.
    Double(f64),
    /// `0x08`.
    String(&'a str),
    /// `0x13`.
    UInt(u32),
    /// `0x14`.
    Long(i64),
    /// `0x09` 확장 객체(자식 목록).
    Object(Vec<(&'a str, ImgValue<'a>)>),
    /// `Shape2D#Vector2D`.
    Vector(i32, i32),
    /// `Shape2D#Convex2D`.
    Convex(Vec<(i32, i32)>),
    /// `Canvas`(픽셀은 저장 블록 zlib으로 감싼다).
    Canvas {
        /// 폭.
        width: i32,
        /// 높이.
        height: i32,
        /// 포맷 코드(`2` = ARGB8888).
        format: i32,
        /// 배율 지수.
        scale: i32,
        /// 페이지 수(0이면 1).
        pages: i32,
        /// 비압축 픽셀.
        pixels: &'a [u8],
    },
    /// `Canvas` + 자식 속성(`origin`, `_outlink` …). 실제 장비 아이콘의 모양이다.
    CanvasWithChildren {
        /// 폭.
        width: i32,
        /// 높이.
        height: i32,
        /// 포맷 코드.
        format: i32,
        /// 배율 지수.
        scale: i32,
        /// 페이지 수(0이면 1).
        pages: i32,
        /// 비압축 픽셀.
        pixels: &'a [u8],
        /// 캔버스의 자식 속성.
        children: Vec<(&'a str, ImgValue<'a>)>,
    },
    /// `Sound_DX8`(PCM).
    Sound {
        /// 재생 시간(ms).
        duration_ms: i32,
        /// PCM 샘플.
        samples: &'a [u8],
    },
    /// `Sound_DX8`(MP3 스트림: WAVEFORMATEX 없이 `MEDIASUBTYPE_MPEG1Audio`).
    SoundMp3Stream {
        /// 재생 시간(ms).
        duration_ms: i32,
        /// MP3 프레임 데이터.
        data: &'a [u8],
    },
    /// `Sound_DX8`(바이너리 예외: PCM인데 `ms == 1000`이고 주파수 == 데이터 길이).
    SoundBinary(&'a [u8]),
    /// `Sound_DX8`(WAVEFORMATEX 바이트를 직접 준다).
    SoundWave {
        /// 재생 시간(ms).
        duration_ms: i32,
        /// WAVEFORMATEX(복호 전 평문 바이트).
        wave_format: &'a [u8],
        /// 오디오 샘플.
        samples: &'a [u8],
    },
    /// `RawData`.
    RawData(&'a [u8]),
    /// `Canvas#Video`(속성 없음, MCV 블록을 그대로 넣는다).
    Video(&'a [u8]),
    /// `UOL`.
    Uol(&'a str),
}

/// `Sound_DX8` 본문(테스트 전용).
struct SoundBody<'a> {
    /// 재생 시간(ms).
    duration_ms: i32,
    /// 형식 선언(2면 WAVEFORMATEX 뒤따름).
    decl: u8,
    /// WAVEFORMATEX(평문).
    wave_format: Option<&'a [u8]>,
    /// 오디오 데이터.
    samples: &'a [u8],
}

/// 이미지 이름을 문자열 풀 오프셋으로 쓸지 여부.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NameMode {
    /// 직접(길이 + 바이트).
    Direct,
    /// `0x01` + 오프셋(문자열 풀).
    Ref,
    /// `0x04` + 8바이트(이름 없음).
    Empty,
}

/// `.img` 바이트 빌더.
pub(crate) struct ImgBuilder {
    key: KeyKind,
    ciphers: Vec<(KeyKind, DirCipher)>,
    out: Vec<u8>,
    patches: Vec<(usize, String)>,
    pool: Vec<(String, usize)>,
}

impl ImgBuilder {
    /// 키 종류를 지정해 빌더를 만든다.
    pub(crate) fn new(key: KeyKind) -> Self {
        Self {
            key,
            ciphers: Vec::new(),
            out: Vec::new(),
            patches: Vec::new(),
            pool: Vec::new(),
        }
    }

    fn cipher(&mut self) -> &mut DirCipher {
        let index = match self.ciphers.iter().position(|(kind, _)| *kind == self.key) {
            Some(index) => index,
            None => {
                let cipher = DirCipher::for_kind(self.key).unwrap_or(DirCipher::Identity);
                self.ciphers.push((self.key, cipher));
                self.ciphers.len() - 1
            }
        };
        &mut self.ciphers[index].1
    }

    /// 문자열을 지금 위치에 쓴다(길이 접두사 + 마스크 + 키 스트림).
    fn write_string(&mut self, text: &str, utf16: bool) {
        // 비ASCII는 실제 WZ처럼 UTF-16으로 쓴다(ASCII 경로는 바이트를 문자로 넓힌다).
        let utf16 = utf16 || !text.is_ascii();
        let mut out = std::mem::take(&mut self.out);
        write_wz_string(&mut out, text, utf16, self.cipher());
        self.out = out;
    }

    /// 확장 객체(`0x09` + 길이)를 시작하고 길이 패치 위치를 돌려준다.
    fn begin_object(&mut self) -> usize {
        self.out.push(0x09);
        let position = self.out.len();
        self.out.extend_from_slice(&0_i32.to_le_bytes());
        position
    }

    /// 확장 객체 길이를 채운다.
    fn end_object(&mut self, position: usize) {
        let length = i32::try_from(self.out.len().saturating_sub(position + 4)).unwrap_or(0);
        if let Some(slice) = self.out.get_mut(position..position + 4) {
            slice.copy_from_slice(&length.to_le_bytes());
        }
    }

    /// 문자열 풀에 문자열을 넣고 `0x01` + 오프셋을 쓴다(패치 예약).
    fn write_string_ref(&mut self, text: &str) {
        self.out.push(0x01);
        let position = self.out.len();
        self.out.extend_from_slice(&0_i32.to_le_bytes());
        self.patches.push((position, text.to_owned()));
    }

    fn write_name(&mut self, name: &str, mode: NameMode) {
        match mode {
            NameMode::Direct => {
                self.out.push(0x00);
                self.write_string(name, false);
            }
            NameMode::Ref => self.write_string_ref(name),
            NameMode::Empty => {
                self.out.push(0x04);
                self.out.extend_from_slice(&[0_u8; 8]);
            }
        }
    }

    /// 태그를 쓴다(`0x73` 직접 / `0x1B` 오프셋).
    fn write_tag(&mut self, tag: &str, by_offset: bool) {
        if by_offset {
            self.out.push(0x1B);
            let position = self.out.len();
            self.out.extend_from_slice(&0_i32.to_le_bytes());
            self.patches.push((position, tag.to_owned()));
        } else {
            self.out.push(0x73);
            self.write_string(tag, false);
        }
    }

    /// 속성 객체(`Property`)를 쓴다.
    pub(crate) fn property(&mut self, children: &[(&str, ImgValue<'_>)]) {
        self.write_tag("Property", false);
        self.out.extend_from_slice(&[0, 0]);
        write_compressed_i32(&mut self.out, i32::try_from(children.len()).unwrap_or(0));
        for (name, value) in children {
            self.value(name, NameMode::Direct, value);
        }
    }

    /// 이름 모드를 지정해 속성 객체를 쓴다(문자열 풀 참조·이름 없음 시험용).
    pub(crate) fn property_with(&mut self, children: &[(&str, NameMode, ImgValue<'_>)]) {
        self.write_tag("Property", false);
        self.out.extend_from_slice(&[0, 0]);
        write_compressed_i32(&mut self.out, i32::try_from(children.len()).unwrap_or(0));
        for (name, mode, value) in children {
            self.value(name, *mode, value);
        }
    }

    /// 값 하나를 쓴다.
    pub(crate) fn value(&mut self, name: &str, mode: NameMode, value: &ImgValue<'_>) {
        self.write_name(name, mode);
        match value {
            ImgValue::Null => self.out.push(0x00),
            ImgValue::Short(number) => {
                self.out.push(0x02);
                self.out.extend_from_slice(&number.to_le_bytes());
            }
            ImgValue::Int(number) => {
                self.out.push(0x03);
                write_compressed_i32(&mut self.out, *number);
            }
            ImgValue::Bool(flag) => {
                self.out.push(0x0B);
                let raw = i16::from(*flag);
                self.out.extend_from_slice(&raw.to_le_bytes());
            }
            ImgValue::Float(number) => {
                self.out.push(0x04);
                write_compressed_i32(&mut self.out, number.to_bits() as i32);
            }
            ImgValue::Double(number) => {
                self.out.push(0x05);
                self.out.extend_from_slice(&number.to_le_bytes());
            }
            ImgValue::String(text) => {
                self.out.push(0x08);
                self.out.push(0x00);
                self.write_string(text, false);
            }
            ImgValue::UInt(number) => {
                self.out.push(0x13);
                write_compressed_i32(&mut self.out, *number as i32);
            }
            ImgValue::Long(number) => {
                self.out.push(0x14);
                if (-127..=127).contains(number) {
                    self.out.push(*number as i8 as u8);
                } else {
                    self.out.push(0x80);
                    self.out.extend_from_slice(&number.to_le_bytes());
                }
            }
            ImgValue::Object(children) => {
                let length_position = self.begin_object();
                self.property(children);
                self.end_object(length_position);
            }
            ImgValue::Vector(x, y) => {
                let length_position = self.begin_object();
                self.object_tag("Shape2D#Vector2D");
                write_compressed_i32(&mut self.out, *x);
                write_compressed_i32(&mut self.out, *y);
                self.end_object(length_position);
            }
            ImgValue::Convex(points) => {
                let length_position = self.begin_object();
                self.object_tag("Shape2D#Convex2D");
                write_compressed_i32(&mut self.out, i32::try_from(points.len()).unwrap_or(0));
                for (x, y) in points {
                    self.object_tag("Shape2D#Vector2D");
                    write_compressed_i32(&mut self.out, *x);
                    write_compressed_i32(&mut self.out, *y);
                }
                self.end_object(length_position);
            }
            ImgValue::Canvas {
                width,
                height,
                format,
                scale,
                pages,
                pixels,
            } => {
                let length_position = self.begin_object();
                self.object_tag("Canvas");
                self.out.push(0x00);
                self.out.push(0x00);
                write_compressed_i32(&mut self.out, *width);
                write_compressed_i32(&mut self.out, *height);
                write_compressed_i32(&mut self.out, *format);
                self.out.push(u8::try_from(*scale).unwrap_or(0));
                write_compressed_i32(&mut self.out, *pages);
                write_compressed_i32(&mut self.out, 0);
                self.out.extend_from_slice(&[0, 0]);
                let block = {
                    let mut block = vec![0x00];
                    block.extend_from_slice(&zlib_stored(pixels));
                    block
                };
                self.out
                    .extend_from_slice(&i32::try_from(block.len()).unwrap_or(0).to_le_bytes());
                self.out.extend_from_slice(&block);
                self.end_object(length_position);
            }
            ImgValue::CanvasWithChildren {
                width,
                height,
                format,
                scale,
                pages,
                pixels,
                children,
            } => {
                let length_position = self.begin_object();
                self.object_tag("Canvas");
                self.out.push(0x00);
                // 자식 있음 표시(원본 `Wz_Png`의 `hasChild`).
                self.out.push(0x01);
                self.out.extend_from_slice(&[0, 0]);
                write_compressed_i32(&mut self.out, i32::try_from(children.len()).unwrap_or(0));
                for (name, value) in children {
                    self.value(name, NameMode::Direct, value);
                }
                write_compressed_i32(&mut self.out, *width);
                write_compressed_i32(&mut self.out, *height);
                write_compressed_i32(&mut self.out, *format);
                self.out.push(u8::try_from(*scale).unwrap_or(0));
                write_compressed_i32(&mut self.out, *pages);
                write_compressed_i32(&mut self.out, 0);
                self.out.extend_from_slice(&[0, 0]);
                let block = {
                    let mut block = vec![0x00];
                    block.extend_from_slice(&zlib_stored(pixels));
                    block
                };
                self.out
                    .extend_from_slice(&i32::try_from(block.len()).unwrap_or(0).to_le_bytes());
                self.out.extend_from_slice(&block);
                self.end_object(length_position);
            }
            ImgValue::Sound {
                duration_ms,
                samples,
            } => {
                let wave = wave_format_pcm(1, 8000, 8);
                self.sound(&wave, *duration_ms, samples);
            }
            ImgValue::SoundMp3Stream { duration_ms, data } => {
                let (major, _wave, format) = media_type_wave();
                let sub = [
                    0x87, 0xeb, 0x36, 0xe4, 0x4f, 0x52, 0xce, 0x11, 0x9f, 0x53, 0x00, 0x20, 0xaf,
                    0x0b, 0xa7, 0x70,
                ];
                self.sound_raw(
                    (&major, &sub, &format),
                    SoundBody {
                        duration_ms: *duration_ms,
                        decl: 0,
                        wave_format: None,
                        samples: data,
                    },
                );
            }
            ImgValue::SoundBinary(data) => {
                // PCM 8비트 모노인데 주파수를 데이터 길이와 같게 둬 원본의 바이너리 예외를 만든다.
                let wave = wave_format_pcm(1, u32::try_from(data.len()).unwrap_or(0), 8);
                self.sound(&wave, 1000, data);
            }
            ImgValue::SoundWave {
                duration_ms,
                wave_format,
                samples,
            } => {
                self.sound(wave_format, *duration_ms, samples);
            }
            ImgValue::RawData(bytes) => {
                let length_position = self.begin_object();
                self.object_tag("RawData");
                self.out.push(0x01);
                self.out.push(0x00);
                write_compressed_i32(&mut self.out, i32::try_from(bytes.len()).unwrap_or(0));
                self.out.extend_from_slice(bytes);
                self.end_object(length_position);
            }
            ImgValue::Video(bytes) => {
                let length_position = self.begin_object();
                self.object_tag("Canvas#Video");
                // 원본: SkipBytes(1), 속성 플래그(0 = 없음), 미지 1바이트, 압축 길이, 데이터.
                self.out.push(0x00);
                self.out.push(0x00);
                self.out.push(0x07);
                write_compressed_i32(&mut self.out, i32::try_from(bytes.len()).unwrap_or(0));
                self.out.extend_from_slice(bytes);
                self.end_object(length_position);
            }
            ImgValue::Uol(target) => {
                let length_position = self.begin_object();
                self.object_tag("UOL");
                // 원본: SkipBytes(1) 뒤 ReadImageString(플래그 + 문자열).
                self.out.push(0x00);
                self.out.push(0x00);
                self.write_string(target, false);
                self.end_object(length_position);
            }
        }
    }

    /// 자식 값 안에 들어가는 태그(확장 객체 본문) — 항상 직접 문자열이다.
    fn object_tag(&mut self, tag: &str) {
        self.out.push(0x73);
        self.write_string(tag, false);
    }

    /// `Sound_DX8` 노드 하나를 쓴다(키로 감싼 WAVEFORMATEX 포함).
    fn sound(&mut self, wave_format: &[u8], duration_ms: i32, samples: &[u8]) {
        let (major, sub, format_type) = media_type_wave();
        self.sound_raw(
            (&major, &sub, &format_type),
            SoundBody {
                duration_ms,
                decl: 2,
                wave_format: Some(wave_format),
                samples,
            },
        );
    }

    /// `Sound_DX8` 노드를 미디어 타입까지 지정해 쓴다(`decl`이 2면 WAVEFORMATEX가 뒤따른다).
    fn sound_raw(&mut self, meta: (&[u8; 16], &[u8; 16], &[u8; 16]), sound: SoundBody<'_>) {
        let (major, sub, format_type) = meta;
        let SoundBody {
            duration_ms,
            decl,
            wave_format,
            samples,
        } = sound;
        let length_position = self.begin_object();
        self.object_tag("Sound_DX8");
        self.out.push(0x01);
        self.out.push(0x00);
        write_compressed_i32(&mut self.out, i32::try_from(samples.len()).unwrap_or(0));
        write_compressed_i32(&mut self.out, duration_ms);
        self.out.push(decl);
        self.out.extend_from_slice(major);
        self.out.extend_from_slice(sub);
        self.out.push(1);
        self.out.push(0);
        self.out.extend_from_slice(format_type);
        if let Some(wave_format) = wave_format {
            let mut wave = wave_format.to_vec();
            self.cipher().decrypt(&mut wave).unwrap_or(());
            write_compressed_i32(&mut self.out, i32::try_from(wave.len()).unwrap_or(0));
            self.out.extend_from_slice(&wave);
        }
        self.out.extend_from_slice(samples);
        self.end_object(length_position);
    }

    /// 최상위 태그를 오프셋 참조(`0x1B`)로 쓰기 시작한다.
    pub(crate) fn tag_by_offset(&mut self, tag: &str) {
        self.write_tag(tag, true);
    }

    /// 테스트에서 원시 바이트를 직접 덧붙인다.
    pub(crate) fn out_bytes_for_test(&mut self, bytes: &[u8]) {
        self.out.extend_from_slice(bytes);
    }

    /// 테스트용: 알 수 없는 태그를 최상위에 쓴다.
    pub(crate) fn raw_tag_for_test(&mut self, tag: &str) {
        self.object_tag(tag);
    }

    /// 테스트용: 미리 만든 블록으로 `Canvas` 노드를 쓴다(블록은 첫 바이트까지 포함).
    pub(crate) fn canvas_block_for_test(
        &mut self,
        width: i32,
        height: i32,
        format: i32,
        block: &[u8],
    ) {
        self.object_tag("Canvas");
        self.out.push(0x00);
        self.out.push(0x00);
        write_compressed_i32(&mut self.out, width);
        write_compressed_i32(&mut self.out, height);
        write_compressed_i32(&mut self.out, format);
        self.out.push(0);
        write_compressed_i32(&mut self.out, 0);
        write_compressed_i32(&mut self.out, 0);
        self.out.extend_from_slice(&[0, 0]);
        self.out
            .extend_from_slice(&i32::try_from(block.len()).unwrap_or(0).to_le_bytes());
        self.out.extend_from_slice(block);
    }

    /// 문자열 풀을 덧붙이고 예약된 오프셋을 채운 뒤 바이트를 돌려준다.
    pub(crate) fn finish(mut self) -> Vec<u8> {
        for (position, text) in std::mem::take(&mut self.patches) {
            let offset = match self
                .pool
                .iter()
                .find(|(cached, _)| *cached == text)
                .map(|(_, offset)| *offset)
            {
                Some(offset) => offset,
                None => {
                    let offset = self.out.len();
                    let mut out = std::mem::take(&mut self.out);
                    write_wz_string(&mut out, &text, false, self.cipher());
                    self.out = out;
                    self.pool.push((text, offset));
                    offset
                }
            };
            let encoded = i32::try_from(offset).unwrap_or(0);
            self.out[position..position + 4].copy_from_slice(&encoded.to_le_bytes());
        }
        self.out
    }
}

/// 원본 `WzBinaryReader.ReadString`의 역(마스크 → 키 스트림).
pub(crate) fn write_wz_string(out: &mut Vec<u8>, text: &str, utf16: bool, cipher: &mut DirCipher) {
    if utf16 {
        let units: Vec<u16> = text.encode_utf16().collect();
        if units.len() > 127 {
            out.push(127);
            out.extend_from_slice(&i32::try_from(units.len()).unwrap_or(0).to_le_bytes());
        } else {
            out.push(u8::try_from(units.len()).unwrap_or(0));
        }
        let mut bytes: Vec<u8> = units
            .iter()
            .enumerate()
            .flat_map(|(index, unit)| (unit ^ 0xAAAA_u16.wrapping_add(index as u16)).to_le_bytes())
            .collect();
        cipher.decrypt(&mut bytes).unwrap_or(());
        out.extend_from_slice(&bytes);
    } else {
        let bytes = text.as_bytes();
        if bytes.len() > 127 {
            out.push(0x80);
            out.extend_from_slice(&i32::try_from(bytes.len()).unwrap_or(0).to_le_bytes());
        } else {
            out.push((-(bytes.len() as i16)) as i8 as u8);
        }
        let mut masked: Vec<u8> = bytes
            .iter()
            .enumerate()
            .map(|(index, byte)| byte ^ (0xAA_u8.wrapping_add(index as u8)))
            .collect();
        cipher.decrypt(&mut masked).unwrap_or(());
        out.extend_from_slice(&masked);
    }
}

fn write_compressed_i32(out: &mut Vec<u8>, value: i32) {
    if (-127..=127).contains(&value) {
        out.push(value as i8 as u8);
    } else {
        out.push(0x80);
        out.extend_from_slice(&value.to_le_bytes());
    }
}
