//! 사운드를 f32 PCM으로 푸는 디코더 (MAP-11, `symphonia`).
//!
//! WZ-08이 `Sound_DX8` 노드에서 뽑아 준 **MP3 원시 바이트**를 재생 가능한 PCM으로 만든다.
//! WAV(PCM)는 [`super::decode_pcm_wav`]가 이미 다루지만(8/16/24/32비트 정수·float32·extensible),
//! 그 밖의 WAVE 변형(float64 등)은 여기로 넘어와 symphonia가 처리한다.
//!
//! # 왜 symphonia인가
//!
//! 워크스페이스 린트가 `unsafe_code = "forbid"`라 FFI를 쓸 수 없다. symphonia는 100% 순수 Rust
//! 디코더라 그 제약 안에서 MP3를 풀 수 있고, 같은 코드가 로컬·3개 OS CI·헤드리스 테스트에서
//! 그대로 돈다(ADR 0011).
//!
//! # 언제 디코드하는가
//!
//! 재생을 시작하는 순간 **한 번만** 디코드하고(백엔드 `open`), 결과는 장치 포맷으로 변환해
//! 둔다([`super::mix::to_device_format`]). 재생 중에는 변환된 버퍼를 읽기만 하므로 콜백이
//! 가볍고, 위치·볼륨 같은 상태는 엔진이 계속 진실을 갖는다.

use std::io::{Read, Seek, SeekFrom};

use symphonia::core::audio::sample::Sample;
use symphonia::core::codecs::audio::AudioDecoderOptions;
use symphonia::core::errors::Error as SymphoniaError;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, TrackType};
use symphonia::core::io::{MediaSource, MediaSourceStream};
use symphonia::core::meta::MetadataOptions;

use super::{
    AudioClip, AudioError, AudioFormat, MAX_AUDIO_CHANNELS, MAX_AUDIO_SAMPLE_RATE,
    MAX_AUDIO_SAMPLES, PcmAudio,
};

/// 디코드 상한(프레임). 48kHz 기준 10분 분량.
///
/// 손상되었거나 장난스러운 헤더가 "65시간"을 선언해도 메모리가 터지지 않게 한다.
/// WZ의 BGM·효과음은 이 상한 안에 넉넉히 들어온다.
pub const MAX_DECODED_FRAMES: u64 = 28_800_000;

/// 클립을 재생 가능한 PCM으로 푼다.
///
/// * WAV → [`super::decode_pcm_wav`](crate::audio::decode_pcm_wav)가 먼저, 미지원 WAVE 변형이면 symphonia.
/// * MP3 → symphonia.
/// * 그 밖의 바이너리 → [`AudioError::Unsupported`].
///
/// # Errors
///
/// 컨테이너·코덱을 알아보지 못하거나, 디코드된 샘플이 하나도 없으면 [`AudioError`].
pub fn decode_clip(clip: &AudioClip) -> Result<PcmAudio, AudioError> {
    match clip.format() {
        AudioFormat::Wav => match super::decode_pcm_wav(clip.bytes()) {
            Ok(audio) => Ok(audio),
            // 수동 디코더가 모르는 WAVE 변형(float64 등)만 symphonia에 맡긴다.
            // 크기/포맷 오류는 큰 파일을 다시 복사하지 않도록 그대로 돌려준다.
            Err(AudioError::Unsupported(_)) => decode_with_symphonia(clip.bytes()),
            Err(error) => Err(error),
        },
        AudioFormat::Mp3 => decode_with_symphonia(clip.bytes()),
        AudioFormat::Other => Err(AudioError::Unsupported(
            "바이너리 노드는 소리가 아니다".to_owned(),
        )),
    }
}

/// symphonia로 컨테이너를 열어 오디오 트랙을 끝까지 디코드한다.
///
/// 재생 중 손상된 패킷(`DecodeError`)은 건너뛰고 계속한다 — WZ에 섞인 잘린 사운드도 앞부분은
/// 들리게 하는 편이 낫다. 읽기 오류는 거기서 멈춘다(부분 결과를 돌려준다).
fn decode_with_symphonia(bytes: &[u8]) -> Result<PcmAudio, AudioError> {
    let source = Box::new(BytesSource::new(bytes));
    let stream = MediaSourceStream::new(source, Default::default());
    let mut format = symphonia::default::get_probe()
        .probe(
            &Hint::new(),
            stream,
            FormatOptions::default(),
            MetadataOptions::default(),
        )
        .map_err(|error| AudioError::Format(format!("컨테이너를 알아보지 못했다: {error}")))?;

    let track = format
        .default_track(TrackType::Audio)
        .ok_or_else(|| AudioError::Format("오디오 트랙이 없다".to_owned()))?;
    let track_id = track.id;
    let params = track
        .codec_params
        .as_ref()
        .and_then(|params| params.audio())
        .ok_or_else(|| AudioError::Unsupported("오디오 코덱 정보가 없다".to_owned()))?
        .clone();

    let mut decoder = symphonia::default::get_codecs()
        .make_audio_decoder(&params, &AudioDecoderOptions::default())
        .map_err(|error| AudioError::Unsupported(format!("코덱을 열 수 없다: {error}")))?;

    let mut samples: Vec<f32> = Vec::new();
    let mut sample_rate = 0_u32;
    let mut channels = 0_u16;
    let mut frames = 0_u64;

    loop {
        let packet = match format.next_packet() {
            Ok(Some(packet)) => packet,
            Ok(None) => break,
            // 잘린 파일은 정상적인 끝으로 본다(디코드된 만큼 재생).
            Err(SymphoniaError::IoError(error))
                if error.kind() == std::io::ErrorKind::UnexpectedEof =>
            {
                break;
            }
            Err(error) => {
                return Err(AudioError::Format(format!("사운드를 읽지 못했다: {error}")));
            }
        };
        if packet.track_id != track_id {
            continue;
        }
        let buffer = match decoder.decode(&packet) {
            Ok(buffer) => buffer,
            Err(SymphoniaError::DecodeError(_)) => continue,
            Err(SymphoniaError::IoError(_)) => break,
            Err(error) => {
                return Err(AudioError::Format(format!("디코드 실패: {error}")));
            }
        };

        let spec = buffer.spec();
        let buffer_rate = spec.rate();
        // `u16`은 장치·PCM 표현과 같은 폭이다. 채널 상한을 넘는 사운드는 거부한다.
        let buffer_channels = u16::try_from(spec.channels().count()).unwrap_or(0);
        if buffer_rate == 0
            || buffer_rate > MAX_AUDIO_SAMPLE_RATE
            || buffer_channels == 0
            || buffer_channels > MAX_AUDIO_CHANNELS
        {
            if sample_rate == 0 {
                return Err(AudioError::Format(
                    "지원하지 않는 오디오 샘플레이트 또는 채널 수다".to_owned(),
                ));
            }
            continue;
        }
        if sample_rate == 0 {
            sample_rate = buffer_rate;
            channels = buffer_channels;
        }
        // 재생 도중 포맷이 바뀌는 스트림은 앞 포맷으로만 재생한다(교체는 백엔드의 일이 아니다).
        if buffer_rate != sample_rate || buffer_channels != channels {
            continue;
        }

        let chunk_len = buffer.samples_interleaved();
        if chunk_len == 0 {
            continue;
        }
        if samples.len().saturating_add(chunk_len) > MAX_AUDIO_SAMPLES {
            if samples.is_empty() {
                return Err(AudioError::Format(format!(
                    "오디오 샘플 수가 상한({MAX_AUDIO_SAMPLES})을 넘는다"
                )));
            }
            break;
        }

        let mut chunk = vec![f32::MID; chunk_len];
        buffer.copy_to_slice_interleaved(&mut chunk);
        for sample in &mut chunk {
            if !sample.is_finite() {
                *sample = 0.0;
            }
        }
        frames = frames.saturating_add((chunk.len() / usize::from(channels)) as u64);
        samples.extend_from_slice(&chunk);
        if frames >= MAX_DECODED_FRAMES || samples.len() >= MAX_AUDIO_SAMPLES {
            break;
        }
    }

    if sample_rate == 0 || channels == 0 || samples.is_empty() {
        return Err(AudioError::Format("디코드된 샘플이 없다".to_owned()));
    }
    Ok(PcmAudio {
        sample_rate,
        channels,
        samples,
    })
}

/// 메모리 바이트를 symphonia의 [`MediaSource`]로 감싼다.
///
/// `MediaSourceStream`은 `'static` 소스를 요구하므로 바이트를 한 번 복사한다. 클립은 이미
/// 메모리에 있고(수 MB) 디코드는 재생 직전 한 번뿐이라, 대여 수명을 억지로 늘리는 것보다 낫다.
#[derive(Debug, Clone)]
struct BytesSource {
    cursor: std::io::Cursor<Vec<u8>>,
}

impl BytesSource {
    fn new(bytes: &[u8]) -> Self {
        Self {
            cursor: std::io::Cursor::new(bytes.to_vec()),
        }
    }
}

impl Read for BytesSource {
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        self.cursor.read(buffer)
    }
}

impl Seek for BytesSource {
    fn seek(&mut self, position: SeekFrom) -> std::io::Result<u64> {
        self.cursor.seek(position)
    }
}

impl MediaSource for BytesSource {
    fn is_seekable(&self) -> bool {
        true
    }

    fn byte_len(&self) -> Option<u64> {
        Some(self.cursor.get_ref().len() as u64)
    }
}

#[cfg(test)]
mod tests {
    use super::{decode_clip, decode_with_symphonia};
    use crate::audio::{AudioClip, AudioError, AudioFormat, PcmAudio};

    /// MPEG1 Layer III 128kbps 44.1kHz 스테레오 프레임 N개.
    ///
    /// 페이로드는 0(무음)이지만 헤더·프레임 길이는 실제와 같아서 symphonia가 정상적으로
    /// 디코드한다(프레임당 1,152샘플). 실제 WZ의 MP3도 같은 경로로 들어온다.
    fn mp3_frames(count: usize) -> Vec<u8> {
        // 0xFF 0xFB: MPEG1, Layer III, 보호 비트 없음.
        // 0x90: bitrate index 9(128kbps), sample rate index 0(44,100), padding 0. 0x00: 스테레오.
        let header = [0xFF_u8, 0xFB, 0x90, 0x00];
        let frame_length = 144 * 128_000 / 44_100; // 417바이트
        let mut out = Vec::with_capacity(count * frame_length);
        for _ in 0..count {
            out.extend_from_slice(&header);
            out.extend(std::iter::repeat_n(0_u8, frame_length - header.len()));
        }
        out
    }

    /// 16비트 PCM WAV 바이트.
    fn wav_bytes(sample_rate: u32, channels: u16, samples: &[i16]) -> Vec<u8> {
        let bits = 16_u16;
        let block_align = channels.saturating_mul(bits / 8);
        let byte_rate = sample_rate.saturating_mul(u32::from(block_align));
        let data_len = (samples.len() * 2) as u32;
        let mut out = Vec::new();
        out.extend_from_slice(b"RIFF");
        out.extend_from_slice(&(36 + data_len).to_le_bytes());
        out.extend_from_slice(b"WAVE");
        out.extend_from_slice(b"fmt ");
        out.extend_from_slice(&16_u32.to_le_bytes());
        out.extend_from_slice(&1_u16.to_le_bytes());
        out.extend_from_slice(&channels.to_le_bytes());
        out.extend_from_slice(&sample_rate.to_le_bytes());
        out.extend_from_slice(&byte_rate.to_le_bytes());
        out.extend_from_slice(&block_align.to_le_bytes());
        out.extend_from_slice(&bits.to_le_bytes());
        out.extend_from_slice(b"data");
        out.extend_from_slice(&data_len.to_le_bytes());
        for sample in samples {
            out.extend_from_slice(&sample.to_le_bytes());
        }
        out
    }

    #[test]
    fn decodes_synthetic_mp3_to_pcm() {
        let audio = decode_with_symphonia(&mp3_frames(10)).expect("MP3 디코드");
        assert_eq!(audio.sample_rate, 44_100);
        assert_eq!(audio.channels, 2);
        // 10프레임 × 1,152샘플 × 2채널. 프레임 수 세기(`mp3_info`)와 같은 길이다.
        assert_eq!(audio.samples.len(), 10 * 1_152 * 2);
        assert_eq!(pcm_frames(&audio), 10 * 1_152);
    }

    #[test]
    fn mp3_clip_is_decoded_through_the_same_path() {
        let clip = AudioClip::new("Sound/Game/bgm.mp3", AudioFormat::Mp3, mp3_frames(4));
        let audio = decode_clip(&clip).expect("클립 디코드");
        assert_eq!(pcm_frames(&audio), 4 * 1_152);
        // 메타데이터(프레임 합산)와 디코드 결과가 같은 길이를 말해야 한다.
        assert_eq!(clip.duration_ms(), audio_frames_ms(&audio));
    }

    #[test]
    fn mono_mp3_reports_one_channel() {
        // 0xC0: 모노(채널 모드 3).
        let header = [0xFF_u8, 0xFB, 0x90, 0xC0];
        let frame_length = 144 * 128_000 / 44_100;
        let mut bytes = Vec::new();
        for _ in 0..3 {
            bytes.extend_from_slice(&header);
            bytes.extend(std::iter::repeat_n(0_u8, frame_length - header.len()));
        }
        let audio = decode_with_symphonia(&bytes).expect("모노 MP3");
        assert_eq!(audio.channels, 1);
        assert_eq!(audio.samples.len(), pcm_frames(&audio));
    }

    #[test]
    fn wav_clip_decodes_without_symphonia() {
        let clip = AudioClip::new(
            "Sound/sfx.wav",
            AudioFormat::Wav,
            wav_bytes(8_000, 1, &[0, 16_384, -16_384]),
        );
        let audio = decode_clip(&clip).expect("WAV 디코드");
        assert_eq!(audio.sample_rate, 8_000);
        assert_eq!(audio.channels, 1);
        assert_eq!(audio.samples.len(), 3);
    }

    #[test]
    fn binary_clip_is_rejected() {
        let clip = AudioClip::new("Sound/raw", AudioFormat::Other, vec![0, 1, 2, 3]);
        assert!(matches!(
            decode_clip(&clip).expect_err("바이너리"),
            AudioError::Unsupported(_)
        ));
    }

    #[test]
    fn garbage_bytes_are_a_format_error_not_a_panic() {
        let error = decode_with_symphonia(&[0x11; 64]).expect_err("깨진 바이트");
        assert!(matches!(error, AudioError::Format(_)));
    }

    #[test]
    fn empty_mp3_is_a_format_error() {
        assert!(matches!(
            decode_with_symphonia(&[]).expect_err("빈 바이트"),
            AudioError::Format(_)
        ));
    }

    #[test]
    fn truncated_mp3_returns_what_it_could_decode() {
        let mut bytes = mp3_frames(6);
        bytes.truncate(bytes.len() - 200); // 마지막 프레임을 자른다.
        let audio = decode_with_symphonia(&bytes).expect("잘린 MP3도 앞부분은 재생");
        assert!(pcm_frames(&audio) >= 5 * 1_152);
    }

    /// 인터리브 샘플 → 프레임 수.
    fn pcm_frames(audio: &PcmAudio) -> usize {
        audio.samples.len() / usize::from(audio.channels.max(1))
    }

    /// 디코드된 PCM의 길이(ms) — 엔진의 프레임 합산 시간과 같은 식.
    fn audio_frames_ms(audio: &PcmAudio) -> u64 {
        (pcm_frames(audio) as u64) * 1000 / u64::from(audio.sample_rate.max(1))
    }

    #[test]
    fn absurd_channel_count_wav_is_rejected_without_symphonia_oom() {
        let clip = AudioClip::new(
            "Sound/huge_channels.wav",
            AudioFormat::Wav,
            wav_bytes(48_000, u16::MAX, &[0; 4]),
        );
        assert!(matches!(
            decode_clip(&clip).expect_err("비정상 채널 수 거부"),
            AudioError::Format(_)
        ));
    }
}
