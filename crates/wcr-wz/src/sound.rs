//! 사운드 추출(WZ-08): MP3 원시 데이터, PCM의 44바이트 RIFF/WAV 헤더 합성, Binary 원시 데이터.
//!
//! # 원본 대조
//!
//! * `Wz_Sound.cs`의 `SoundType` 판정(→ [`crate::node::WzSound::sound_type`], WZ-05에서 이식)과
//!   `ExtractSound()`.
//! * `DumpSounds.lua`가 쓰는 확장자 규칙(MP3 → `.mp3`, PCM → `.wav`).
//!
//! # 원본과 다른 점(의도)
//!
//! * 원본 `ExtractSound`는 `Mp3`와 `Pcm`만 돌려주고 나머지는 `null`이다. 여기서는
//!   `Binary`(원본이 "소리가 아니라 바이너리"라고 판정한 노드)를 **원시 바이트로 돌려준다**.
//!   덤프 도구가 확장자 없이 그대로 저장할 수 있게 하려는 것이다. `Unknown`은 오류다
//!   (조용히 빈 파일을 만들지 않는다).
//! * PCM 헤더는 원본과 같은 44바이트 정규 WAV다(`fmt ` 청크 16바이트, `data` 청크 뒤 원본 데이터).

use crate::error::{Result, WzError};
use crate::image::WzImage;
use crate::node::{WzSound, WzSoundType, WzWaveFormat};

/// 사운드 데이터 하나의 상한(바이트). 손상된 길이 필드로 거대한 할당을 하지 않게 막는다.
pub const MAX_SOUND_BYTES: usize = 256 * 1024 * 1024;

/// PCM WAV 헤더 길이(바이트).
pub const WAV_HEADER_LEN: usize = 44;

/// 추출된 사운드.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExtractedSound {
    /// 판정된 종류.
    pub kind: WzSoundType,
    /// 저장할 바이트(PCM이면 RIFF/WAV 헤더가 앞에 붙는다).
    pub bytes: Vec<u8>,
}

impl ExtractedSound {
    /// 덤프할 때 붙일 확장자(원본 `DumpSounds.lua` 규칙, Binary·PCM은 `.wav`/`.bin`).
    #[must_use]
    pub const fn extension(&self) -> &'static str {
        match self.kind {
            WzSoundType::Mp3 => "mp3",
            WzSoundType::Pcm => "wav",
            WzSoundType::Binary | WzSoundType::Unknown => "bin",
        }
    }
}

/// PCM 데이터 앞에 붙일 44바이트 RIFF/WAV 헤더를 만든다(원본 `Wz_Sound.ExtractSound`).
///
/// # Errors
///
/// 데이터 길이가 4GB를 넘어 RIFF 크기 필드에 들어가지 않으면 오류.
pub fn pcm_wav_header(format: &WzWaveFormat, data_length: usize) -> Result<[u8; WAV_HEADER_LEN]> {
    let data_len = u32::try_from(data_length)
        .map_err(|_| WzError::Format(format!("PCM 길이가 너무 크다({data_length}바이트)")))?;
    let chunk_size = data_len
        .checked_add(36)
        .ok_or_else(|| WzError::Format("RIFF 크기가 넘친다".to_owned()))?;

    let mut header = [0_u8; WAV_HEADER_LEN];
    header[0..4].copy_from_slice(b"RIFF");
    header[4..8].copy_from_slice(&chunk_size.to_le_bytes());
    header[8..12].copy_from_slice(b"WAVE");
    header[12..16].copy_from_slice(b"fmt ");
    header[16..20].copy_from_slice(&16_u32.to_le_bytes());
    header[20..22].copy_from_slice(&format.format_tag.to_le_bytes());
    header[22..24].copy_from_slice(&format.channels.to_le_bytes());
    header[24..28].copy_from_slice(&format.samples_per_sec.to_le_bytes());
    header[28..32].copy_from_slice(&format.avg_bytes_per_sec.to_le_bytes());
    header[32..34].copy_from_slice(&format.block_align.to_le_bytes());
    header[34..36].copy_from_slice(&format.bits_per_sample.to_le_bytes());
    header[36..40].copy_from_slice(b"data");
    header[40..44].copy_from_slice(&data_len.to_le_bytes());
    Ok(header)
}

impl WzImage {
    /// `Sound_DX8` 노드를 재생·저장 가능한 바이트로 만든다.
    ///
    /// * `Mp3` — 데이터 그대로.
    /// * `Pcm` — 44바이트 RIFF/WAV 헤더 + 데이터.
    /// * `Binary` — 데이터 그대로(원본은 `null`을 돌려주지만 덤프를 위해 원시 바이트를 준다).
    ///
    /// # Errors
    ///
    /// 종류를 판정할 수 없거나(`Unknown`), 데이터 범위가 img를 벗어나거나, 상한을 넘으면 오류.
    pub fn extract_sound(&self, sound: &WzSound) -> Result<ExtractedSound> {
        let kind = sound.sound_type();
        match kind {
            WzSoundType::Mp3 | WzSoundType::Binary => Ok(ExtractedSound {
                kind,
                bytes: self.sound_bytes(sound)?,
            }),
            WzSoundType::Pcm => {
                let format = sound.wave_format.ok_or_else(|| {
                    WzError::Format(format!("{}: PCM인데 WAVEFORMATEX가 없다", self.name))
                })?;
                let data = self.sound_bytes(sound)?;
                let header = pcm_wav_header(&format, data.len())?;
                let mut bytes = Vec::with_capacity(WAV_HEADER_LEN + data.len());
                bytes.extend_from_slice(&header);
                bytes.extend_from_slice(&data);
                Ok(ExtractedSound { kind, bytes })
            }
            WzSoundType::Unknown => Err(WzError::Format(format!(
                "{}: 소리 종류를 판정할 수 없다(major/subtype 또는 WAVEFORMATEX 불일치)",
                self.name
            ))),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{MAX_SOUND_BYTES, WAV_HEADER_LEN, pcm_wav_header};
    use crate::node::WzWaveFormat;

    fn pcm_format() -> WzWaveFormat {
        WzWaveFormat {
            format_tag: WzWaveFormat::PCM,
            channels: 2,
            samples_per_sec: 44_100,
            avg_bytes_per_sec: 176_400,
            block_align: 4,
            bits_per_sample: 16,
            extra_size: 0,
        }
    }

    #[test]
    fn wav_header_matches_riff_layout() {
        let header = pcm_wav_header(&pcm_format(), 1000).expect("header");
        assert_eq!(header.len(), WAV_HEADER_LEN);
        assert_eq!(&header[0..4], b"RIFF");
        assert_eq!(u32::from_le_bytes(header[4..8].try_into().unwrap()), 1036);
        assert_eq!(&header[8..12], b"WAVE");
        assert_eq!(&header[12..16], b"fmt ");
        assert_eq!(u32::from_le_bytes(header[16..20].try_into().unwrap()), 16);
        assert_eq!(u16::from_le_bytes(header[20..22].try_into().unwrap()), 1);
        assert_eq!(u16::from_le_bytes(header[22..24].try_into().unwrap()), 2);
        assert_eq!(
            u32::from_le_bytes(header[24..28].try_into().unwrap()),
            44_100
        );
        assert_eq!(
            u32::from_le_bytes(header[28..32].try_into().unwrap()),
            176_400
        );
        assert_eq!(u16::from_le_bytes(header[32..34].try_into().unwrap()), 4);
        assert_eq!(u16::from_le_bytes(header[34..36].try_into().unwrap()), 16);
        assert_eq!(&header[36..40], b"data");
        assert_eq!(u32::from_le_bytes(header[40..44].try_into().unwrap()), 1000);
    }

    #[test]
    fn sound_cap_is_bounded() {
        const { assert!(MAX_SOUND_BYTES >= 1 << 20) };
        let _ = MAX_SOUND_BYTES;
    }
}
