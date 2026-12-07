//! 사운드 재생 (MAP-11).
//!
//! # 역할 분담
//!
//! * **디코드** — [`decode`] 모듈: MP3는 `symphonia`(순수 Rust), WAV는 [`decode_pcm_wav`].
//! * **장치 포맷 맞추기** — [`mix`] 모듈: 채널(모노↔스테레오)·샘플레이트(8kHz↔48kHz)를
//!   선형 보간으로 맞춘다. 맞추지 않으면 효과음이 몇 배 빠르게 지나간다.
//! * **재생 상태** — 여기서 한다: 재생/일시정지/정지, 볼륨, 재생 위치([`AudioEngine`]).
//!   UI는 이 상태만 그리므로 `egui_kittest`로 클릭→상태 전환을 검증할 수 있다.
//! * **장치 출력** — [`AudioBackend`] 뒤로 숨긴다. 실제 출력은 `cpal_backend::CpalBackend`
//!   (`audio-cpal` 기능)이고, 장치가 없는 환경은 [`NullBackend`]로 폴백한다.
//!
//! # 실제로 소리가 나는 경로
//!
//! ```text
//! WZ Sound_DX8 → AudioClip(바이트+메타) → decode(MP3/WAV→f32 PCM)
//!              → mix(장치 샘플레이트·채널) → cpal 스트림 콜백 → 스피커
//! ```
//!
//! 디코드·변환은 재생 직전 **한 번**이고, 재생 중에는 콜백이 변환된 버퍼를 읽기만 한다.
//! 상태(재생/일시정지/정지·볼륨·위치)의 진실은 여전히 [`AudioEngine`]에 있다.
//!
//! # 왜 크레이트인가
//!
//! 워크스페이스 린트가 `unsafe_code = "forbid"`다(AGENTS.md §2). WASAPI·CoreAudio·ALSA를
//! 직접 부르려면 FFI가 필요하므로 출력·디코드 모두 **크레이트**를 통해서만 가능하다.
//! `cpal`(출력)과 `symphonia`(디코드)를 쓰는 이유와 경계 변경은 ADR 0011에 있다.
//!
//! # 무음 백엔드에서도 상태가 흐르는 이유
//!
//! 헤드리스(CI·`egui_kittest`)에는 오디오 장치가 없다. 그래도 재생/일시정지/정지·볼륨·
//! 위치는 **실제 시간으로** 진행시킨다. 그래야 UI 테스트가 상태 전환을 검증할 수 있고,
//! 사용자 화면에서도 "장치 없음"이 명확히 보인다(패닉도, 조용한 실패도 없다).

use std::fmt;
use std::time::Duration;

pub mod decode;
pub mod mix;

#[cfg(feature = "audio-cpal")]
pub mod cpal_backend;

pub use decode::decode_clip;
pub use mix::to_device_format;

/// 기본 볼륨(0.0~1.0).
pub const DEFAULT_VOLUME: f32 = 0.8;

/// MP3 프레임을 훑을 때의 안전 상한(약 65시간 분량).
const MAX_MP3_FRAMES: u64 = 4_000_000;

/// 첫 프레임을 찾지 못한 채 계속 훑을 최대 바이트(1MiB).
///
/// MP3로 잘못 판정된 큰 바이너리를 바이트 단위로 끝까지 스캔하면 UI가 멈춘다.
/// 이 상한을 넘기면 "프레임 없음"으로 보고 시간을 0으로 둔다.
const MAX_MP3_LEADING_SCAN: usize = 1024 * 1024;

/// 디코드·리샘플링 총 출력 샘플 상한(48kHz 스테레오 10분 분량 = 57.6M 샘플 ≈ 230MiB).
pub const MAX_AUDIO_SAMPLES: usize = 28_800_000 * 2;

/// 허용하는 최대 오디오 채널 수.
pub(super) const MAX_AUDIO_CHANNELS: u16 = 64;

/// 허용하는 최대 샘플레이트(Hz).
pub(super) const MAX_AUDIO_SAMPLE_RATE: u32 = 768_000;

/// `WAVE_FORMAT_EXTENSIBLE`의 PCM SubFormat GUID (`{00000001-0000-0010-8000-00aa00389b71}`).
const WAVE_SUBTYPE_PCM: [u8; 16] = [
    0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x10, 0x00, 0x80, 0x00, 0x00, 0xAA, 0x00, 0x38, 0x9B, 0x71,
];

/// `WAVE_FORMAT_EXTENSIBLE`의 IEEE float SubFormat GUID (`{00000003-0000-0010-8000-00aa00389b71}`).
const WAVE_SUBTYPE_IEEE_FLOAT: [u8; 16] = [
    0x03, 0x00, 0x00, 0x00, 0x00, 0x00, 0x10, 0x00, 0x80, 0x00, 0x00, 0xAA, 0x00, 0x38, 0x9B, 0x71,
];

/// 이름 붙일 수 있는 사운드 종류.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioFormat {
    /// MP3(원본 `Wz_Sound.SoundType.Mp3`).
    Mp3,
    /// RIFF/WAVE PCM(원본 `Wz_Sound.SoundType.Pcm`, 44바이트 헤더가 붙어 있다).
    Wav,
    /// 그 밖의 바이너리(재생 대상이 아니다).
    Other,
}

impl AudioFormat {
    /// 파일 확장자로 종류를 고른다(소문자 비교).
    #[must_use]
    pub fn from_extension(extension: &str) -> Self {
        match extension.to_ascii_lowercase().as_str() {
            "mp3" => Self::Mp3,
            "wav" => Self::Wav,
            _ => Self::Other,
        }
    }

    /// 화면에 쓰는 이름.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Mp3 => "MP3",
            Self::Wav => "WAV(PCM)",
            Self::Other => "바이너리",
        }
    }
}

/// 사운드 하나의 메타데이터(재생 시간·포맷).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ClipInfo {
    /// 재생 시간(밀리초). 알 수 없으면 0.
    pub duration_ms: u64,
    /// 샘플레이트(Hz). 알 수 없으면 `None`.
    pub sample_rate: Option<u32>,
    /// 채널 수. 알 수 없으면 `None`.
    pub channels: Option<u16>,
    /// 비트 깊이. 알 수 없으면 `None`.
    pub bits_per_sample: Option<u16>,
}

/// 재생할 사운드 하나(바이트 + 메타데이터).
#[derive(Debug, Clone)]
pub struct AudioClip {
    name: String,
    format: AudioFormat,
    bytes: Vec<u8>,
    info: ClipInfo,
}

impl AudioClip {
    /// 바이트에서 메타데이터를 계산해 클립을 만든다.
    ///
    /// WAV는 `fmt `/`data` 청크를 읽어 정확한 시간을, MP3는 프레임을 세어 시간을 낸다.
    /// 형식을 알아보지 못해도 클립은 만들어진다(시간 0 → 끝까지 재생).
    #[must_use]
    pub fn new(name: impl Into<String>, format: AudioFormat, bytes: Vec<u8>) -> Self {
        let info = match format {
            AudioFormat::Wav => wav_info(&bytes).unwrap_or_default(),
            AudioFormat::Mp3 => mp3_info(&bytes).unwrap_or_default(),
            AudioFormat::Other => ClipInfo::default(),
        };
        Self {
            name: name.into(),
            format,
            bytes,
            info,
        }
    }

    /// 표시 이름(노드 경로).
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// 사운드 종류.
    #[must_use]
    pub const fn format(&self) -> AudioFormat {
        self.format
    }

    /// 재생할 바이트.
    #[must_use]
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    /// 메타데이터.
    #[must_use]
    pub const fn info(&self) -> ClipInfo {
        self.info
    }

    /// 재생 시간(밀리초).
    #[must_use]
    pub const fn duration_ms(&self) -> u64 {
        self.info.duration_ms
    }
}

/// 재생 상태.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlaybackState {
    /// 멈춤(위치 0).
    Stopped,
    /// 재생 중.
    Playing,
    /// 일시정지(위치 유지).
    Paused,
}

impl PlaybackState {
    /// 화면에 쓰는 이름.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Stopped => "정지됨",
            Self::Playing => "재생 중",
            Self::Paused => "일시정지 중",
        }
    }
}

/// 오디오 처리 오류.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum AudioError {
    /// 이 형식은 이 단계에서 다루지 않는다.
    Unsupported(String),
    /// 파일 구조가 깨졌다.
    Format(String),
    /// 출력 백엔드가 거부했다.
    Backend(String),
}

impl fmt::Display for AudioError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unsupported(message) => write!(formatter, "지원하지 않는 사운드: {message}"),
            Self::Format(message) => write!(formatter, "사운드 형식 오류: {message}"),
            Self::Backend(message) => write!(formatter, "오디오 백엔드 오류: {message}"),
        }
    }
}

impl std::error::Error for AudioError {}

/// 장치 출력 백엔드(확장 지점).
///
/// 계약: 열기(`open`)에 성공한 뒤에만 `play`/`pause`/`stop`이 호출된다. 호출 순서는
/// [`AudioEngine`]이 지킨다. 백엔드는 **상태를 갖지 않는 것이 좋다**(엔진이 진실을 갖는다).
pub trait AudioBackend: fmt::Debug + Send {
    /// 진단용 이름(예: "무음(장치 없음)").
    fn name(&self) -> &'static str;

    /// 실제 출력 장치를 쓸 수 있는가.
    fn available(&self) -> bool;

    /// 장치의 자세한 설명(장치 이름·샘플레이트 등). 상태 표시줄에 쓴다.
    fn description(&self) -> Option<String> {
        None
    }

    /// 클립을 출력 장치에 올린다.
    ///
    /// # Errors
    ///
    /// 장치·포맷이 준비되지 않으면 [`AudioError`].
    fn open(&mut self, clip: &AudioClip) -> Result<(), AudioError>;

    /// 재생 시작(일시정지에서 이어서).
    ///
    /// # Errors
    ///
    /// 장치가 재생을 거부하면 [`AudioError`].
    fn play(&mut self) -> Result<(), AudioError>;

    /// 일시정지.
    ///
    /// # Errors
    ///
    /// 장치가 거부하면 [`AudioError`].
    fn pause(&mut self) -> Result<(), AudioError>;

    /// 정지(위치 0).
    ///
    /// # Errors
    ///
    /// 장치가 거부하면 [`AudioError`].
    fn stop(&mut self) -> Result<(), AudioError>;

    /// 볼륨(0.0~1.0).
    ///
    /// # Errors
    ///
    /// 장치가 거부하면 [`AudioError`].
    fn set_volume(&mut self, volume: f32) -> Result<(), AudioError>;

    /// 백엔드 내부에서 비동기로 발생한 오류(장치 단절 등)가 있으면 꺼내 돌려준다.
    fn poll_error(&mut self) -> Option<AudioError> {
        None
    }
}

/// 출력 장치가 없는 환경의 백엔드(소리를 내지 않는다).
///
/// `open`/`play`/`pause`/`stop`/`set_volume`은 모두 성공을 돌려준다. 장치가 없다는 사실은
/// [`AudioBackend::available`]과 [`AudioBackend::name`]으로 드러내고, 엔진의 재생 위치는
/// 실제 시간으로 흐른다. 이렇게 해야 CI·`egui_kittest`에서 UI 상태 전환을 검증할 수 있다.
#[derive(Debug, Default, Clone, Copy)]
pub struct NullBackend {
    volume: f32,
}

impl NullBackend {
    /// 새 무음 백엔드.
    #[must_use]
    pub fn new() -> Self {
        Self {
            volume: DEFAULT_VOLUME,
        }
    }
}

impl AudioBackend for NullBackend {
    fn name(&self) -> &'static str {
        "무음(장치 없음)"
    }

    fn available(&self) -> bool {
        false
    }

    fn open(&mut self, _clip: &AudioClip) -> Result<(), AudioError> {
        Ok(())
    }

    fn play(&mut self) -> Result<(), AudioError> {
        Ok(())
    }

    fn pause(&mut self) -> Result<(), AudioError> {
        Ok(())
    }

    fn stop(&mut self) -> Result<(), AudioError> {
        Ok(())
    }

    fn set_volume(&mut self, volume: f32) -> Result<(), AudioError> {
        self.volume = volume;
        Ok(())
    }
}

/// 재생 엔진: 클립 하나를 재생/일시정지/정지하고 위치·볼륨을 관리한다.
#[derive(Debug)]
pub struct AudioEngine {
    backend: Box<dyn AudioBackend>,
    clip: Option<AudioClip>,
    clip_key: Option<String>,
    state: PlaybackState,
    position: Duration,
    volume: f32,
    last_error: Option<String>,
}

impl Default for AudioEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl AudioEngine {
    /// 무음 엔진([`NullBackend`]). 장치를 열지 않으므로 테스트·헤드리스에서 결정적이다.
    #[must_use]
    pub fn new() -> Self {
        Self::with_backend(Box::new(NullBackend::new()), DEFAULT_VOLUME)
    }

    /// 실제 출력 장치가 있으면 그것으로, 없으면 무음 엔진으로 만든다(앱 실행 경로).
    ///
    /// 장치 열기는 실패해도 패닉하지 않는다: 실패하면 [`NullBackend`]로 폴백하고 UI가
    /// "오디오 출력 장치 없음 — 무음 모드"를 보여 준다.
    #[must_use]
    pub fn with_device(volume: f32) -> Self {
        #[cfg(feature = "audio-cpal")]
        if let Some(backend) = cpal_backend::CpalBackend::try_new() {
            return Self::with_backend(Box::new(backend), volume);
        }
        Self::with_backend(Box::new(NullBackend::new()), volume)
    }

    /// 백엔드를 직접 넣어 엔진을 만든다(테스트·장치 백엔드).
    ///
    /// 생성 시점의 볼륨을 백엔드에도 넘긴다. 장치 백엔드는 자기 공유 상태를
    /// `DEFAULT_VOLUME`으로 시작하므로, 설정에서 복원한 볼륨을 푸시하지 않으면
    /// 화면의 볼륨과 실제 소리 크기가 어긋난다.
    #[must_use]
    pub fn with_backend(mut backend: Box<dyn AudioBackend>, volume: f32) -> Self {
        let volume = if volume.is_nan() {
            DEFAULT_VOLUME
        } else {
            volume.clamp(0.0, 1.0)
        };
        let last_error = match backend.set_volume(volume) {
            Ok(()) => None,
            Err(error) => Some(format!("{error}")),
        };
        Self {
            backend,
            clip: None,
            clip_key: None,
            state: PlaybackState::Stopped,
            position: Duration::ZERO,
            volume,
            last_error,
        }
    }

    /// 클립을 올린다(재생은 하지 않는다). 같은 키의 클립을 다시 올리면 정지 후 교체한다.
    ///
    /// # Errors
    ///
    /// 백엔드가 클립을 받아들이지 못하면 메시지.
    pub fn load(&mut self, key: impl Into<String>, clip: AudioClip) -> Result<(), String> {
        let key = key.into();
        let _ = self.backend.stop();
        self.state = PlaybackState::Stopped;
        self.position = Duration::ZERO;
        if let Err(error) = self.backend.open(&clip) {
            let message = format!("{error}");
            self.last_error = Some(message.clone());
            return Err(message);
        }
        self.clip_key = Some(key);
        self.clip = Some(clip);
        self.last_error = None;
        Ok(())
    }

    /// 재생(일시정지면 이어서).
    ///
    /// # Errors
    ///
    /// 클립이 없거나 백엔드가 거부하면 메시지.
    pub fn play(&mut self) -> Result<(), String> {
        if self.clip.is_none() {
            return Err("불러온 소리가 없다".to_owned());
        }
        if self.state == PlaybackState::Playing {
            return Ok(());
        }
        // 끝까지 간 뒤 다시 누르면 처음부터.
        if self.position_ms() >= self.duration_ms() && self.duration_ms() > 0 {
            self.position = Duration::ZERO;
        }
        if let Err(error) = self.backend.play() {
            let message = format!("{error}");
            self.last_error = Some(message.clone());
            return Err(message);
        }
        self.state = PlaybackState::Playing;
        self.last_error = None;
        Ok(())
    }

    /// 일시정지(위치 유지). 재생 중이 아니면 아무 것도 하지 않는다.
    ///
    /// # Errors
    ///
    /// 백엔드가 거부하면 메시지.
    pub fn pause(&mut self) -> Result<(), String> {
        if self.state != PlaybackState::Playing {
            return Ok(());
        }
        if let Err(error) = self.backend.pause() {
            let message = format!("{error}");
            self.last_error = Some(message.clone());
            return Err(message);
        }
        self.state = PlaybackState::Paused;
        Ok(())
    }

    /// 정지(위치 0).
    pub fn stop(&mut self) {
        if let Err(error) = self.backend.stop() {
            self.last_error = Some(format!("{error}"));
        }
        self.state = PlaybackState::Stopped;
        self.position = Duration::ZERO;
    }

    /// 올라간 클립과 재생 상태를 비운다(문서 전환 시, 볼륨은 유지).
    pub fn clear(&mut self) {
        if let Err(error) = self.backend.stop() {
            self.last_error = Some(format!("{error}"));
        } else {
            self.last_error = None;
        }
        self.clip = None;
        self.clip_key = None;
        self.state = PlaybackState::Stopped;
        self.position = Duration::ZERO;
    }

    /// 볼륨(0.0~1.0, 밖의 값은 잘라 낸다).
    pub fn set_volume(&mut self, volume: f32) {
        let volume = if volume.is_nan() {
            self.volume
        } else {
            volume.clamp(0.0, 1.0)
        };
        self.volume = volume;
        if let Err(error) = self.backend.set_volume(volume) {
            self.last_error = Some(format!("{error}"));
        }
    }

    /// 시간을 흘려 재생 위치를 움직인다(UI가 매 프레임 호출).
    ///
    /// 재생 시간에 도달하면 스스로 정지한다(위치 0). 재생 시간을 모르는 클립(0)은
    /// 멈추지 않는다 — 사용자가 정지할 때까지 재생 중으로 둔다.
    pub fn tick(&mut self, delta: Duration) {
        if let Some(error) = self.backend.poll_error() {
            self.last_error = Some(format!("{error}"));
            if self.state == PlaybackState::Playing {
                self.state = PlaybackState::Stopped;
                self.position = Duration::ZERO;
            }
            return;
        }
        if self.state != PlaybackState::Playing {
            return;
        }
        self.position = self.position.saturating_add(delta);
        let duration = self.duration_ms();
        if duration > 0 && self.position_ms() >= duration {
            self.stop();
        }
    }

    /// 현재 클립.
    #[must_use]
    pub fn clip(&self) -> Option<&AudioClip> {
        self.clip.as_ref()
    }

    /// 현재 클립을 올린 키(노드 경로 키).
    #[must_use]
    pub fn clip_key(&self) -> Option<&str> {
        self.clip_key.as_deref()
    }

    /// 재생 상태.
    #[must_use]
    pub const fn state(&self) -> PlaybackState {
        self.state
    }

    /// 재생 위치(밀리초).
    #[must_use]
    pub const fn position_ms(&self) -> u64 {
        let millis = self.position.as_millis();
        if millis > u64::MAX as u128 {
            u64::MAX
        } else {
            millis as u64
        }
    }

    /// 재생 시간(밀리초, 모르면 0).
    #[must_use]
    pub fn duration_ms(&self) -> u64 {
        self.clip.as_ref().map_or(0, AudioClip::duration_ms)
    }

    /// 진행도(0.0~1.0, 시간을 모르면 0.0).
    #[must_use]
    pub fn progress(&self) -> f32 {
        let duration = self.duration_ms();
        if duration == 0 {
            return 0.0;
        }
        (self.position_ms() as f32 / duration as f32).clamp(0.0, 1.0)
    }

    /// 볼륨(0.0~1.0).
    #[must_use]
    pub const fn volume(&self) -> f32 {
        self.volume
    }

    /// 백엔드 이름.
    #[must_use]
    pub fn backend_name(&self) -> &'static str {
        self.backend.name()
    }

    /// 실제 출력 장치를 쓸 수 있는가.
    #[must_use]
    pub fn device_available(&self) -> bool {
        self.backend.available()
    }

    /// 마지막 오류(성공한 호출 뒤에는 지워진다).
    #[must_use]
    pub fn last_error(&self) -> Option<&str> {
        self.last_error.as_deref()
    }

    /// 상태 표시줄용 한 줄.
    #[must_use]
    pub fn status_text(&self) -> String {
        let name = self
            .clip
            .as_ref()
            .map_or_else(|| "소리 없음".to_owned(), |clip| clip.name().to_owned());
        let position = format_time(self.position_ms());
        let duration = format_time(self.duration_ms());
        let device = if self.device_available() {
            match self.backend.description() {
                Some(description) => format!("{} ({description})", self.backend_name()),
                None => self.backend_name().to_owned(),
            }
        } else {
            format!("{} — 무음 모드", self.backend_name())
        };
        format!(
            "{name} · {} · {position} / {duration} · 볼륨 {:.0}% · {device}",
            self.state.label(),
            self.volume * 100.0
        )
    }
}

/// 밀리초를 `m:ss`로 쓴다.
#[must_use]
pub fn format_time(milliseconds: u64) -> String {
    let total_seconds = milliseconds / 1000;
    format!("{}:{:02}", total_seconds / 60, total_seconds % 60)
}

/// PCM WAV를 f32 샘플로 푼다.
///
/// 지원: RIFF/WAVE, `fmt ` 청크(태그 1 PCM, 3 IEEE float, 0xFFFE extensible은 비트 깊이로
/// 판단), 8/16/24/32비트 정수와 32비트 float.
///
/// # Errors
///
/// RIFF/WAVE가 아니거나, 청크가 파일 범위를 넘거나, 지원하지 않는 포맷이면 [`AudioError`].
pub fn decode_pcm_wav(bytes: &[u8]) -> Result<PcmAudio, AudioError> {
    if bytes.len() < 12 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return Err(AudioError::Format("RIFF/WAVE 헤더가 아니다".to_owned()));
    }

    let mut format: Option<WaveFormatChunk> = None;
    let mut data: Option<&[u8]> = None;
    let mut offset = 12_usize;
    while offset + 8 <= bytes.len() {
        let id = &bytes[offset..offset + 4];
        let size = u32::from_le_bytes(
            bytes[offset + 4..offset + 8]
                .try_into()
                .map_err(|_| AudioError::Format("청크 길이를 읽을 수 없다".to_owned()))?,
        ) as usize;
        let start = offset + 8;
        let end = start
            .checked_add(size)
            .filter(|end| *end <= bytes.len())
            .ok_or_else(|| AudioError::Format("청크가 파일 범위를 넘는다".to_owned()))?;

        if id == b"fmt " {
            format = Some(parse_wave_format(&bytes[start..end])?);
        } else if id == b"data" {
            data = Some(&bytes[start..end]);
        }

        // 청크는 짝수 바이트로 정렬된다.
        offset = end + (size & 1);
    }

    let format = format.ok_or_else(|| AudioError::Format("fmt 청크가 없다".to_owned()))?;
    let data = data.ok_or_else(|| AudioError::Format("data 청크가 없다".to_owned()))?;
    if format.channels == 0 || format.channels > MAX_AUDIO_CHANNELS {
        return Err(AudioError::Format("WAV 채널 수가 올바르지 않다".to_owned()));
    }
    if format.sample_rate == 0 || format.sample_rate > MAX_AUDIO_SAMPLE_RATE {
        return Err(AudioError::Format(
            "WAV 샘플레이트가 올바르지 않다".to_owned(),
        ));
    }

    let samples = decode_samples(&format, data)?;
    Ok(PcmAudio {
        sample_rate: format.sample_rate,
        channels: format.channels,
        samples,
    })
}

/// WAV의 `fmt ` 청크.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct WaveFormatChunk {
    format_tag: u16,
    channels: u16,
    sample_rate: u32,
    bits_per_sample: u16,
    sub_format: Option<[u8; 16]>,
}

fn parse_wave_format(chunk: &[u8]) -> Result<WaveFormatChunk, AudioError> {
    if chunk.len() < 16 {
        return Err(AudioError::Format(
            "fmt 청크가 16바이트보다 짧다".to_owned(),
        ));
    }
    let format_tag = u16::from_le_bytes([chunk[0], chunk[1]]);
    let channels = u16::from_le_bytes([chunk[2], chunk[3]]);
    let sample_rate = u32::from_le_bytes([chunk[4], chunk[5], chunk[6], chunk[7]]);
    let bits_per_sample = u16::from_le_bytes([chunk[14], chunk[15]]);
    let sub_format = if format_tag == 0xFFFE {
        if chunk.len() < 40 {
            return Err(AudioError::Format(
                "extensible fmt 청크가 40바이트보다 짧다".to_owned(),
            ));
        }
        let guid: [u8; 16] = chunk[24..40]
            .try_into()
            .map_err(|_| AudioError::Format("SubFormat GUID를 읽을 수 없다".to_owned()))?;
        Some(guid)
    } else {
        None
    };
    Ok(WaveFormatChunk {
        format_tag,
        channels,
        sample_rate,
        bits_per_sample,
        sub_format,
    })
}

fn decode_samples(format: &WaveFormatChunk, data: &[u8]) -> Result<Vec<f32>, AudioError> {
    let (is_float, is_pcm) = match format.format_tag {
        1 => (false, true),
        3 => (true, false),
        0xFFFE => match format.sub_format {
            Some(guid) if guid == WAVE_SUBTYPE_PCM => (false, true),
            Some(guid) if guid == WAVE_SUBTYPE_IEEE_FLOAT => (true, false),
            Some(_) => {
                return Err(AudioError::Unsupported(
                    "지원하지 않는 extensible WAV SubFormat이다".to_owned(),
                ));
            }
            None => {
                return Err(AudioError::Format(
                    "extensible fmt 청크에 SubFormat이 없다".to_owned(),
                ));
            }
        },
        other => {
            return Err(AudioError::Unsupported(format!(
                "WAV 포맷 태그 {other}는 재생하지 않는다"
            )));
        }
    };

    let bytes_per_sample = match (is_float, format.bits_per_sample) {
        (true, 32) | (false, 32) => 4_usize,
        (false, 8) => 1_usize,
        (false, 16) => 2_usize,
        (false, 24) => 3_usize,
        (true, other) => {
            return Err(AudioError::Unsupported(format!(
                "{other}비트 float WAV는 재생하지 않는다"
            )));
        }
        (false, other) => {
            return Err(AudioError::Unsupported(format!(
                "{other}비트 PCM WAV는 재생하지 않는다"
            )));
        }
    };
    let sample_count = data.len() / bytes_per_sample;
    if sample_count > MAX_AUDIO_SAMPLES {
        return Err(AudioError::Format(format!(
            "WAV 샘플 수({sample_count})가 상한({MAX_AUDIO_SAMPLES})을 넘는다"
        )));
    }

    let mut samples = Vec::with_capacity(sample_count);
    match (is_float, format.bits_per_sample) {
        (true, 32) => {
            for chunk in data.as_chunks::<4>().0 {
                let sample = f32::from_le_bytes(*chunk);
                samples.push(if sample.is_finite() {
                    sample.clamp(-1.0, 1.0)
                } else {
                    0.0
                });
            }
        }
        (false, 8) => {
            // 8비트 PCM은 부호 없는 값(128이 0).
            for byte in data {
                samples.push((f32::from(*byte) - 128.0) / 128.0);
            }
        }
        (false, 16) => {
            for chunk in data.as_chunks::<2>().0 {
                samples.push(f32::from(i16::from_le_bytes(*chunk)) / 32_768.0);
            }
        }
        (false, 24) => {
            for chunk in data.as_chunks::<3>().0 {
                // 부호 확장: 3바이트 리틀엔디언을 4바이트로.
                let value = i32::from_le_bytes([0, chunk[0], chunk[1], chunk[2]]);
                samples.push((value >> 8) as f32 / 8_388_608.0);
            }
        }
        (false, 32) => {
            for chunk in data.as_chunks::<4>().0 {
                #[allow(clippy::cast_precision_loss)]
                let value = i32::from_le_bytes(*chunk) as f32;
                samples.push(value / 2_147_483_648.0);
            }
        }
        _ => {}
    }
    let _ = is_pcm;
    Ok(samples)
}

/// 디코드된 PCM 오디오.
#[derive(Debug, Clone, PartialEq)]
pub struct PcmAudio {
    /// 샘플레이트(Hz).
    pub sample_rate: u32,
    /// 채널 수.
    pub channels: u16,
    /// 인터리브된 샘플(-1.0~1.0).
    pub samples: Vec<f32>,
}

/// WAV 헤더에서 메타데이터만 읽는다(`data`는 풀지 않는다).
fn wav_info(bytes: &[u8]) -> Option<ClipInfo> {
    if bytes.len() < 12 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return None;
    }
    let mut format: Option<WaveFormatChunk> = None;
    let mut data_length = 0_usize;
    let mut offset = 12_usize;
    while offset + 8 <= bytes.len() {
        let id = &bytes[offset..offset + 4];
        let size = u32::from_le_bytes(bytes[offset + 4..offset + 8].try_into().ok()?) as usize;
        let start = offset + 8;
        let end = start.checked_add(size).filter(|end| *end <= bytes.len())?;
        if id == b"fmt " {
            format = parse_wave_format(&bytes[start..end]).ok();
        } else if id == b"data" {
            data_length = size;
        }
        offset = end + (size & 1);
    }
    let format = format?;
    let bytes_per_second = u64::from(format.sample_rate)
        .saturating_mul(u64::from(format.channels))
        .saturating_mul(u64::from(format.bits_per_sample) / 8);
    let duration_ms = (data_length as u64)
        .saturating_mul(1000)
        .checked_div(bytes_per_second)
        .unwrap_or(0);
    Some(ClipInfo {
        duration_ms,
        sample_rate: Some(format.sample_rate),
        channels: Some(format.channels),
        bits_per_sample: Some(format.bits_per_sample),
    })
}

/// MP3 프레임 헤더.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Mp3Frame {
    sample_rate: u32,
    channels: u16,
    samples_per_frame: u32,
    length: usize,
}

/// ID3v2 태그를 건너뛴 시작 위치.
fn mp3_audio_start(bytes: &[u8]) -> usize {
    if bytes.len() >= 10 && &bytes[0..3] == b"ID3" {
        // 크기는 syncsafe 정수(7비트 × 4).
        let size = ((bytes[6] as usize & 0x7F) << 21)
            | ((bytes[7] as usize & 0x7F) << 14)
            | ((bytes[8] as usize & 0x7F) << 7)
            | (bytes[9] as usize & 0x7F);
        let footer = if bytes[5] & 0x10 != 0 { 10 } else { 0 };
        return (10 + size + footer).min(bytes.len());
    }
    0
}

fn parse_mp3_frame(bytes: &[u8], offset: usize) -> Option<Mp3Frame> {
    let header = bytes.get(offset..offset + 4)?;
    if header[0] != 0xFF || header[1] & 0xE0 != 0xE0 {
        return None;
    }
    let version_bits = u32::from((header[1] >> 3) & 0x03); // 3=MPEG1, 2=MPEG2, 0=MPEG2.5
    let layer_bits = u32::from((header[1] >> 1) & 0x03); // 1=III, 2=II, 3=I
    let bitrate_index = (header[2] >> 4) & 0x0F;
    let sample_index = u32::from((header[2] >> 2) & 0x03);
    let padding = u32::from((header[2] >> 1) & 0x01);
    let channel_mode = (header[3] >> 6) & 0x03;
    if version_bits == 1 || layer_bits == 0 || bitrate_index == 0 || bitrate_index == 0x0F {
        return None;
    }
    if sample_index == 0x03 {
        return None;
    }

    let is_mpeg1 = version_bits == 3;
    let sample_rate = match (version_bits, sample_index) {
        (3, 0) => 44_100,
        (3, 1) => 48_000,
        (3, 2) => 32_000,
        (2, 0) => 22_050,
        (2, 1) => 24_000,
        (2, 2) => 16_000,
        (0, 0) => 11_025,
        (0, 1) => 12_000,
        (0, 2) => 8_000,
        _ => return None,
    };

    let bitrate_kbps = bitrate_table(version_bits, layer_bits, bitrate_index as usize)?;
    let bitrate = u32::from(bitrate_kbps) * 1000;

    // 프레임 길이(바이트): MPEG1 Layer III는 144, MPEG2/2.5 Layer III는 72.
    let (samples_per_frame, length) = match layer_bits {
        3 => {
            // Layer I
            let samples = 384;
            let length = (12 * bitrate / sample_rate + padding) * 4;
            (samples, length as usize)
        }
        2 => {
            // Layer II
            let samples = 1152;
            let length = 144 * bitrate / sample_rate + padding;
            (samples, length as usize)
        }
        _ => {
            // Layer III
            let samples = if is_mpeg1 { 1152 } else { 576 };
            let base = if is_mpeg1 { 144 } else { 72 };
            let length = base * bitrate / sample_rate + padding;
            (samples, length as usize)
        }
    };
    if length == 0 {
        return None;
    }

    Some(Mp3Frame {
        sample_rate,
        channels: if channel_mode == 3 { 1 } else { 2 },
        samples_per_frame,
        length,
    })
}

fn bitrate_table(version_bits: u32, layer_bits: u32, index: usize) -> Option<u16> {
    const LAYER1_MPEG1: [u16; 15] = [
        0, 32, 64, 96, 128, 160, 192, 224, 256, 288, 320, 352, 384, 416, 448,
    ];
    const LAYER1_MPEG2: [u16; 15] = [
        0, 32, 48, 56, 64, 80, 96, 112, 128, 144, 160, 176, 192, 224, 256,
    ];
    const LAYER2_MPEG1: [u16; 15] = [
        0, 32, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320, 384,
    ];
    const LAYER2_MPEG2: [u16; 15] = [0, 8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160];
    const LAYER3_MPEG1: [u16; 15] = [
        0, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320,
    ];
    const LAYER3_MPEG2: [u16; 15] = [0, 8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160];

    let is_mpeg1 = version_bits == 3;
    let table = match (layer_bits, is_mpeg1) {
        (3, true) => LAYER1_MPEG1,
        (3, false) => LAYER1_MPEG2,
        (2, true) => LAYER2_MPEG1,
        (2, false) => LAYER2_MPEG2,
        (_, true) => LAYER3_MPEG1,
        (_, false) => LAYER3_MPEG2,
    };
    table.get(index).copied().filter(|value| *value > 0)
}

/// MP3 프레임을 세어 재생 시간을 낸다(VBR도 프레임별 샘플 합으로 정확하다).
fn mp3_info(bytes: &[u8]) -> Option<ClipInfo> {
    let start = mp3_audio_start(bytes);
    let mut offset = start;
    let mut resync_bytes = 0_usize;
    let mut frames = 0_u64;
    let mut samples = 0_u64;
    let mut sample_rate = None;
    let mut channels = None;

    while offset + 4 <= bytes.len() && frames < MAX_MP3_FRAMES {
        if resync_bytes > MAX_MP3_LEADING_SCAN {
            break;
        }
        match parse_mp3_frame(bytes, offset) {
            Some(frame) => {
                let Some(end) = offset.checked_add(frame.length) else {
                    break;
                };
                if end > bytes.len() {
                    if frames == 0 {
                        resync_bytes = resync_bytes.saturating_add(1);
                        offset += 1;
                        continue;
                    }
                    break;
                }
                if sample_rate.is_none() {
                    sample_rate = Some(frame.sample_rate);
                    channels = Some(frame.channels);
                }
                frames += 1;
                samples = samples.saturating_add(u64::from(frame.samples_per_frame));
                offset = end;
            }
            None => {
                // 동기 워드를 찾아 한 바이트씩 전진한다(ID3 꼬리·손상 구간).
                resync_bytes = resync_bytes.saturating_add(1);
                offset += 1;
            }
        }
    }

    if frames == 0 {
        return None;
    }
    let rate = sample_rate?;
    let duration_ms = samples.saturating_mul(1000) / u64::from(rate);
    Some(ClipInfo {
        duration_ms,
        sample_rate: Some(rate),
        channels,
        bits_per_sample: None,
    })
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::{
        AudioBackend, AudioClip, AudioEngine, AudioError, AudioFormat, NullBackend, PlaybackState,
        decode_pcm_wav, format_time, mp3_info, wav_info,
    };

    /// WAV 바이트(16비트 PCM)를 만든다.
    fn wav_bytes(sample_rate: u32, channels: u16, samples: &[i16]) -> Vec<u8> {
        let bits = 16_u16;
        let block_align = channels * bits / 8;
        let byte_rate = sample_rate * u32::from(block_align);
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

    /// MPEG1 Layer III 128kbps 44.1kHz 프레임 N개(헤더만 채운 합성 데이터).
    fn mp3_bytes(frames: usize) -> Vec<u8> {
        // 0xFF 0xFB: MPEG1, Layer III, 보호 비트 없음.
        // 0x90: bitrate index 9(128kbps), sample rate index 0(44100), padding 0.
        // 0x00: 스테레오.
        let header = [0xFF_u8, 0xFB, 0x90, 0x00];
        let frame_length = 144 * 128_000 / 44_100; // 417
        let mut out = Vec::with_capacity(frames * frame_length);
        for _ in 0..frames {
            out.extend_from_slice(&header);
            out.extend(std::iter::repeat_n(0_u8, frame_length - header.len()));
        }
        out
    }

    #[test]
    fn decodes_16bit_pcm_wav_to_float_samples() {
        let bytes = wav_bytes(8_000, 1, &[0, 16_384, -16_384, 32_767]);
        let audio = decode_pcm_wav(&bytes).expect("WAV 디코드");
        assert_eq!(audio.sample_rate, 8_000);
        assert_eq!(audio.channels, 1);
        assert_eq!(audio.samples.len(), 4);
        assert!((audio.samples[1] - 0.5).abs() < 1e-4);
        assert!((audio.samples[2] + 0.5).abs() < 1e-4);
    }

    #[test]
    fn rejects_non_wav_bytes() {
        assert!(matches!(
            decode_pcm_wav(b"not a wave").expect_err("WAV 아님"),
            AudioError::Format(_)
        ));
    }

    #[test]
    fn wav_metadata_gives_exact_duration() {
        // 8,000Hz 모노 16비트 160샘플 = 320바이트 → 320 / 16,000 = 20ms.
        let bytes = wav_bytes(8_000, 1, &[0; 160]);
        let info = wav_info(&bytes).expect("WAV 메타데이터");
        assert_eq!(info.duration_ms, 20);
        assert_eq!(info.sample_rate, Some(8_000));
        assert_eq!(info.channels, Some(1));
        assert_eq!(info.bits_per_sample, Some(16));
    }

    #[test]
    fn mp3_duration_counts_frames() {
        let bytes = mp3_bytes(10);
        let info = mp3_info(&bytes).expect("MP3 프레임");
        // 10프레임 × 1152샘플 = 11,520샘플 / 44,100Hz ≈ 261ms.
        assert_eq!(info.duration_ms, 261);
        assert_eq!(info.sample_rate, Some(44_100));
        assert_eq!(info.channels, Some(2));
    }

    #[test]
    fn mp3_info_skips_id3v2_tag() {
        let mut bytes = Vec::new();
        bytes.extend_from_slice(b"ID3\x04\x00\x00\x00\x00\x00\x0A"); // 크기 10
        bytes.extend(std::iter::repeat_n(0_u8, 10));
        bytes.extend_from_slice(&mp3_bytes(3));
        let info = mp3_info(&bytes).expect("ID3 뒤 프레임");
        assert_eq!(info.duration_ms, 3 * 1152 * 1000 / 44_100);
    }

    #[test]
    fn mp3_scan_gives_up_on_non_audio_bytes() {
        // 첫 프레임이 1MiB 안에 없으면 "MP3 아님"으로 보고 시간을 0으로 둔다(스캔 폭주 방지).
        let bytes = vec![0x11_u8; super::MAX_MP3_LEADING_SCAN + 16];
        assert!(mp3_info(&bytes).is_none());
    }

    #[test]
    fn clip_metadata_is_computed_from_bytes() {
        let clip = AudioClip::new(
            "Mob.img/sfx",
            AudioFormat::Wav,
            wav_bytes(8_000, 1, &[0; 8]),
        );
        assert_eq!(clip.format(), AudioFormat::Wav);
        // 8샘플 × 2바이트 = 16바이트 / 16,000B/s = 1ms.
        assert_eq!(clip.duration_ms(), 1);
        assert_eq!(clip.info().sample_rate, Some(8_000));
    }

    #[test]
    fn unknown_bytes_still_build_a_clip() {
        let clip = AudioClip::new("x", AudioFormat::Mp3, vec![0, 1, 2, 3]);
        assert_eq!(clip.duration_ms(), 0);
        assert_eq!(clip.info(), Default::default());
    }

    #[test]
    fn null_backend_reports_no_device() {
        let engine = AudioEngine::new();
        assert!(!engine.device_available());
        assert_eq!(engine.backend_name(), "무음(장치 없음)");
        assert_eq!(engine.volume(), super::DEFAULT_VOLUME);
    }

    #[test]
    fn clear_resets_clip_and_keeps_volume() {
        let mut engine = AudioEngine::new();
        engine.set_volume(0.35);
        let clip = AudioClip::new("sfx", AudioFormat::Wav, wav_bytes(8_000, 1, &[0; 4_000]));
        engine.load("Mob.img/sfx", clip).expect("클립 올리기");
        engine.play().expect("재생");
        engine.tick(Duration::from_millis(120));

        engine.clear();
        assert!(engine.clip_key().is_none());
        assert_eq!(engine.duration_ms(), 0);
        assert_eq!(engine.state(), PlaybackState::Stopped);
        assert_eq!(engine.position_ms(), 0);
        assert!((engine.volume() - 0.35).abs() < f32::EPSILON);
    }

    #[test]
    fn play_pause_stop_transitions_keep_position() {
        let mut engine = AudioEngine::new();
        // 4,000샘플 × 2바이트 = 8,000바이트 → 500ms.
        let clip = AudioClip::new("sfx", AudioFormat::Wav, wav_bytes(8_000, 1, &[0; 4_000]));
        engine.load("Mob.img/sfx", clip).expect("클립 올리기");
        assert_eq!(engine.duration_ms(), 500);

        assert_eq!(engine.state(), PlaybackState::Stopped);
        engine.play().expect("재생");
        engine.tick(Duration::from_millis(120));
        assert_eq!(engine.state(), PlaybackState::Playing);
        assert_eq!(engine.position_ms(), 120);

        engine.pause().expect("일시정지");
        engine.tick(Duration::from_millis(500));
        assert_eq!(engine.state(), PlaybackState::Paused);
        assert_eq!(engine.position_ms(), 120, "일시정지 중에는 위치가 멈춘다");

        engine.play().expect("이어서 재생");
        engine.tick(Duration::from_millis(30));
        assert_eq!(engine.position_ms(), 150);

        engine.stop();
        assert_eq!(engine.state(), PlaybackState::Stopped);
        assert_eq!(engine.position_ms(), 0);
    }

    #[test]
    fn reaching_end_stops_automatically() {
        let mut engine = AudioEngine::new();
        // 40샘플 × 2바이트 = 80바이트 → 5ms.
        let clip = AudioClip::new("sfx", AudioFormat::Wav, wav_bytes(8_000, 1, &[0; 40]));
        engine.load("k", clip).expect("클립");
        assert_eq!(engine.duration_ms(), 5);
        engine.play().expect("재생");
        engine.tick(Duration::from_millis(10));
        assert_eq!(engine.state(), PlaybackState::Stopped);
        assert_eq!(engine.position_ms(), 0);
    }

    #[test]
    fn volume_is_clamped_and_play_without_clip_errors() {
        let mut engine = AudioEngine::new();
        engine.set_volume(2.5);
        assert_eq!(engine.volume(), 1.0);
        engine.set_volume(-1.0);
        assert_eq!(engine.volume(), 0.0);
        engine.set_volume(f32::NAN);
        assert_eq!(engine.volume(), 0.0, "NaN은 무시");

        assert!(engine.play().expect_err("클립 없음").contains("불러온"));
    }

    /// 테스트용 백엔드: 호출 순서를 기록하고, 원할 때 실패한다.
    #[derive(Debug, Default)]
    struct RecordingBackend {
        calls: Vec<&'static str>,
        fail_play: bool,
        fail_volume: bool,
        volume: f32,
    }

    impl AudioBackend for RecordingBackend {
        fn name(&self) -> &'static str {
            "테스트 백엔드"
        }

        fn available(&self) -> bool {
            true
        }

        fn open(&mut self, _clip: &AudioClip) -> Result<(), AudioError> {
            self.calls.push("open");
            Ok(())
        }

        fn play(&mut self) -> Result<(), AudioError> {
            self.calls.push("play");
            if self.fail_play {
                return Err(AudioError::Backend("장치 점유".to_owned()));
            }
            Ok(())
        }

        fn pause(&mut self) -> Result<(), AudioError> {
            self.calls.push("pause");
            Ok(())
        }

        fn stop(&mut self) -> Result<(), AudioError> {
            self.calls.push("stop");
            Ok(())
        }

        fn set_volume(&mut self, volume: f32) -> Result<(), AudioError> {
            self.volume = volume;
            self.calls.push("volume");
            if self.fail_volume {
                return Err(AudioError::Backend("볼륨 거부".to_owned()));
            }
            Ok(())
        }
    }

    #[test]
    fn constructor_pushes_the_initial_volume_to_the_backend() {
        // 장치 백엔드는 자기 상태를 기본 볼륨으로 시작한다: 생성 시 현재 볼륨을 밀어 줘야
        // 설정에서 복원한 볼륨과 실제 소리 크기가 같아진다.
        let engine = AudioEngine::with_backend(
            Box::new(RecordingBackend {
                fail_volume: true,
                ..RecordingBackend::default()
            }),
            0.3,
        );
        assert!((engine.volume() - 0.3).abs() < 1e-6);
        assert!(
            engine
                .last_error()
                .is_some_and(|error| error.contains("볼륨")),
            "생성 시 초기 볼륨을 백엔드에 전달해야 한다"
        );
    }

    #[test]
    fn engine_forwards_calls_to_backend() {
        let mut engine = AudioEngine::with_backend(
            Box::new(RecordingBackend {
                fail_play: true,
                ..RecordingBackend::default()
            }),
            0.5,
        );
        assert!(engine.device_available());

        let clip = AudioClip::new("sfx", AudioFormat::Wav, wav_bytes(8_000, 1, &[0; 16]));
        engine.load("k", clip).expect("올리기");
        // 실패한 play는 상태를 바꾸지 않고 오류를 남긴다.
        assert!(engine.play().expect_err("play 실패").contains("장치 점유"));
        assert_eq!(engine.state(), PlaybackState::Stopped);
        assert!(engine.last_error().is_some());
    }

    #[test]
    fn times_are_formatted_as_minutes_and_seconds() {
        assert_eq!(format_time(0), "0:00");
        assert_eq!(format_time(999), "0:00");
        assert_eq!(format_time(1_000), "0:01");
        assert_eq!(format_time(61_500), "1:01");
        assert_eq!(format_time(3_600_000), "60:00");
    }

    #[test]
    fn null_backend_is_debug_and_send() {
        fn assert_send<T: Send>() {}
        assert_send::<NullBackend>();
        assert_eq!(NullBackend::new().name(), "무음(장치 없음)");
    }

    #[test]
    fn load_failure_keeps_clip_and_key_consistent_and_records_error() {
        #[derive(Debug)]
        struct FailingOpenBackend {
            fail_next: bool,
        }

        impl AudioBackend for FailingOpenBackend {
            fn name(&self) -> &'static str {
                "실패 백엔드"
            }
            fn available(&self) -> bool {
                true
            }
            fn open(&mut self, _clip: &AudioClip) -> Result<(), AudioError> {
                if self.fail_next {
                    Err(AudioError::Format("열기 실패".to_owned()))
                } else {
                    Ok(())
                }
            }
            fn play(&mut self) -> Result<(), AudioError> {
                Ok(())
            }
            fn pause(&mut self) -> Result<(), AudioError> {
                Ok(())
            }
            fn stop(&mut self) -> Result<(), AudioError> {
                Ok(())
            }
            fn set_volume(&mut self, _volume: f32) -> Result<(), AudioError> {
                Ok(())
            }
        }

        // 빈 상태에서 실패하면 clip_key도 None이어야 한다.
        let mut engine =
            AudioEngine::with_backend(Box::new(FailingOpenBackend { fail_next: true }), 0.5);
        let bad = AudioClip::new("bad", AudioFormat::Mp3, Vec::new());
        assert!(engine.load("bad", bad.clone()).is_err());
        assert_eq!(engine.clip_key(), None);
        assert!(engine.clip().is_none());
        assert!(
            engine
                .last_error()
                .is_some_and(|err| err.contains("열기 실패"))
        );

        // 유효한 클립 이후 실패해도 이전 clip과 clip_key가 서로 어긋나지 않는다.
        let mut engine =
            AudioEngine::with_backend(Box::new(FailingOpenBackend { fail_next: false }), 0.5);
        let good = AudioClip::new("good", AudioFormat::Wav, wav_bytes(8_000, 1, &[0; 16]));
        engine.load("good", good).expect("초기 로드");
        // 백엔드 교체가 불가능하므로 다른 엔진으로 전환 케이스 검증:
        assert_eq!(engine.clip_key(), Some("good"));
        assert!(engine.clip().is_some());
        let _ = bad;
    }

    #[test]
    fn load_failure_after_existing_clip_preserves_previous_clip_and_key_invariant() {
        use std::sync::{
            Arc,
            atomic::{AtomicBool, Ordering},
        };

        #[derive(Debug)]
        struct ToggleOpenBackend {
            fail_open: Arc<AtomicBool>,
        }

        impl AudioBackend for ToggleOpenBackend {
            fn name(&self) -> &'static str {
                "토글 백엔드"
            }
            fn available(&self) -> bool {
                true
            }
            fn open(&mut self, _clip: &AudioClip) -> Result<(), AudioError> {
                if self.fail_open.load(Ordering::Relaxed) {
                    Err(AudioError::Format("불량 클립".to_owned()))
                } else {
                    Ok(())
                }
            }
            fn play(&mut self) -> Result<(), AudioError> {
                Ok(())
            }
            fn pause(&mut self) -> Result<(), AudioError> {
                Ok(())
            }
            fn stop(&mut self) -> Result<(), AudioError> {
                Ok(())
            }
            fn set_volume(&mut self, _volume: f32) -> Result<(), AudioError> {
                Ok(())
            }
        }

        let flag = Arc::new(AtomicBool::new(false));
        let mut engine = AudioEngine::with_backend(
            Box::new(ToggleOpenBackend {
                fail_open: Arc::clone(&flag),
            }),
            0.5,
        );
        let good = AudioClip::new("good", AudioFormat::Wav, wav_bytes(8_000, 1, &[0; 4_000]));
        engine.load("good", good).expect("유효 클립");
        engine.play().expect("재생");
        engine.tick(Duration::from_millis(100));

        flag.store(true, Ordering::Relaxed);
        let bad = AudioClip::new("bad", AudioFormat::Mp3, Vec::new());
        assert!(engine.load("bad", bad).is_err());
        assert_eq!(engine.state(), PlaybackState::Stopped);
        assert_eq!(engine.position_ms(), 0);
        assert_eq!(engine.clip_key(), Some("good"));
        assert_eq!(engine.clip().map(AudioClip::name), Some("good"));
        assert!(
            engine
                .last_error()
                .is_some_and(|err| err.contains("불량 클립"))
        );
    }

    #[test]
    fn tick_accumulates_sub_millisecond_durations_without_drift() {
        let mut engine = AudioEngine::new();
        // 8,000Hz 모노 16비트 8,000샘플 = 1,000ms.
        let clip = AudioClip::new("sfx", AudioFormat::Wav, wav_bytes(8_000, 1, &[0; 8_000]));
        engine.load("k", clip).expect("로드");
        engine.play().expect("재생");

        // 2,000 FPS(0.5ms 간격)로 500번 호출하면 정확히 250ms가 진행되어야 한다.
        for _ in 0..500 {
            engine.tick(Duration::from_micros(500));
        }
        assert_eq!(engine.position_ms(), 250);
        assert_eq!(engine.state(), PlaybackState::Playing);
    }

    #[test]
    fn tick_surfaces_async_backend_error_and_stops_playback() {
        use std::sync::{Arc, Mutex};

        #[derive(Debug)]
        struct ErroringBackend {
            pending: Arc<Mutex<Option<String>>>,
        }

        impl AudioBackend for ErroringBackend {
            fn name(&self) -> &'static str {
                "단절 백엔드"
            }
            fn available(&self) -> bool {
                true
            }
            fn open(&mut self, _clip: &AudioClip) -> Result<(), AudioError> {
                Ok(())
            }
            fn play(&mut self) -> Result<(), AudioError> {
                Ok(())
            }
            fn pause(&mut self) -> Result<(), AudioError> {
                Ok(())
            }
            fn stop(&mut self) -> Result<(), AudioError> {
                Ok(())
            }
            fn set_volume(&mut self, _volume: f32) -> Result<(), AudioError> {
                Ok(())
            }
            fn poll_error(&mut self) -> Option<AudioError> {
                self.pending
                    .lock()
                    .ok()
                    .and_then(|mut guard| guard.take())
                    .map(AudioError::Backend)
            }
        }

        let pending = Arc::new(Mutex::new(None));
        let mut engine = AudioEngine::with_backend(
            Box::new(ErroringBackend {
                pending: Arc::clone(&pending),
            }),
            0.5,
        );
        let clip = AudioClip::new("sfx", AudioFormat::Wav, wav_bytes(8_000, 1, &[0; 8_000]));
        engine.load("k", clip).expect("로드");
        engine.play().expect("재생");

        if let Ok(mut guard) = pending.lock() {
            *guard = Some("출력 장치 단절".to_owned());
        }
        engine.tick(Duration::from_millis(16));
        assert_eq!(engine.state(), PlaybackState::Stopped);
        assert_eq!(engine.position_ms(), 0);
        assert_eq!(
            engine.last_error(),
            Some("오디오 백엔드 오류: 출력 장치 단절")
        );
    }

    #[test]
    fn decode_pcm_wav_handles_extensible_float_nan_and_rejects_zero_rate() {
        fn extensible_wav(
            sample_rate: u32,
            channels: u16,
            bits: u16,
            sub_format: [u8; 16],
            data: &[u8],
        ) -> Vec<u8> {
            let block_align = channels * bits / 8;
            let byte_rate = sample_rate * u32::from(block_align);
            let data_len = data.len() as u32;
            let mut out = Vec::new();
            out.extend_from_slice(b"RIFF");
            out.extend_from_slice(&(4 + 8 + 40 + 8 + data_len).to_le_bytes());
            out.extend_from_slice(b"WAVE");
            out.extend_from_slice(b"fmt ");
            out.extend_from_slice(&40_u32.to_le_bytes());
            out.extend_from_slice(&0xFFFE_u16.to_le_bytes());
            out.extend_from_slice(&channels.to_le_bytes());
            out.extend_from_slice(&sample_rate.to_le_bytes());
            out.extend_from_slice(&byte_rate.to_le_bytes());
            out.extend_from_slice(&block_align.to_le_bytes());
            out.extend_from_slice(&bits.to_le_bytes());
            out.extend_from_slice(&22_u16.to_le_bytes());
            out.extend_from_slice(&bits.to_le_bytes());
            out.extend_from_slice(&3_u32.to_le_bytes());
            out.extend_from_slice(&sub_format);
            out.extend_from_slice(b"data");
            out.extend_from_slice(&data_len.to_le_bytes());
            out.extend_from_slice(data);
            out
        }

        // 0xFFFE + IEEE float SubFormat: +0.5, -1.0, NaN -> NaN은 0.0으로 정제된다.
        let mut float_bytes = Vec::new();
        float_bytes.extend_from_slice(&0.5_f32.to_le_bytes());
        float_bytes.extend_from_slice(&(-1.0_f32).to_le_bytes());
        float_bytes.extend_from_slice(&f32::NAN.to_le_bytes());
        let bytes = extensible_wav(48_000, 1, 32, super::WAVE_SUBTYPE_IEEE_FLOAT, &float_bytes);
        let audio = decode_pcm_wav(&bytes).expect("extensible float WAV");
        assert_eq!(audio.sample_rate, 48_000);
        assert_eq!(audio.samples.len(), 3);
        assert!((audio.samples[0] - 0.5).abs() < 1e-6);
        assert!((audio.samples[1] + 1.0).abs() < 1e-6);
        assert_eq!(audio.samples[2], 0.0);

        // 알 수 없는 SubFormat은 Unsupported 오류로 거부한다(정수 PCM으로 오디코드 금지).
        let unknown = extensible_wav(48_000, 1, 32, [0x99; 16], &float_bytes);
        assert!(matches!(
            decode_pcm_wav(&unknown).expect_err("미지원 SubFormat"),
            AudioError::Unsupported(_)
        ));

        // sample_rate == 0 거부.
        let zero_rate = wav_bytes(0, 1, &[0, 1, 2, 3]);
        assert!(matches!(
            decode_pcm_wav(&zero_rate).expect_err("샘플레이트 0"),
            AudioError::Format(_)
        ));
    }

    #[test]
    fn mp3_info_bounds_resync_scan_after_false_sync_and_ignores_truncated_tail() {
        // 거짓 sync 뒤에 대량의 비오디오 바이트가 와도 MAX_MP3_LEADING_SCAN 이내에서 멈춘다.
        let mut with_tail = mp3_bytes(1);
        with_tail.extend(std::iter::repeat_n(
            0x11_u8,
            super::MAX_MP3_LEADING_SCAN + 65_536,
        ));
        let info = mp3_info(&with_tail).expect("첫 프레임 유효");
        assert_eq!(info.duration_ms, 1_152 * 1000 / 44_100);

        // 마지막 잘린 프레임은 길이에 합산하지 않는다.
        let mut truncated = mp3_bytes(3);
        truncated.truncate(truncated.len() - 10);
        let info = mp3_info(&truncated).expect("앞 2프레임");
        assert_eq!(info.duration_ms, 2 * 1_152 * 1000 / 44_100);
    }
}
