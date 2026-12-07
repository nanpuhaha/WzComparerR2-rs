//! `cpal` 장치 출력 백엔드 (MAP-11).
//!
//! # 구조: 스트림은 전용 스레드가 소유한다
//!
//! `cpal::Stream`은 플랫폼에 따라 `Send`가 아니다. 그래서 [`AudioEngine`](super::AudioEngine)이
//! 들고 있는 동안에는 같은 스레드에서만 만질 수 있는데, 엔진은 UI 스레드에 있다.
//! 해결은 **소유를 옮기는 것**이다: 이 백엔드가 스레드를 하나 만들고, 그 안에서 스트림을 열고
//! 살아 있는 동안 계속 돌린다. UI 쪽은 명령만 채널로 보낸다.
//!
//! ```text
//! UI 스레드            ┌─ 오디오 스레드 ─────────────────────────┐
//! AudioEngine ─ 명령 → │ 스트림(항상 play) ─ 콜백 ─ shared 버퍼 읽기 │
//!              Arc<Mutex<Shared>> ←──────────────┘               │
//! ```
//!
//! # 재생/일시정지는 "소리를 낼지"로 구현한다
//!
//! 스트림은 한 번 열면 계속 돌리고, 콜백이 `playing`일 때만 샘플을 내보낸다(아니면 0).
//! `stream.pause()`를 쓰지 않는 이유: 백엔드마다 지원 여부가 다르고, 실패해도 조용히
//! 무시되면 "일시정지했는데 소리가 난다"가 된다. 플래그 하나면 3개 OS에서 같은 동작이다.
//!
//! # 장치가 없으면 패닉하지 않고 `None`을 돌려준다
//!
//! GitHub Actions 러너·`egui_kittest`에는 오디오 장치가 없다. ALSA는 장치 목록은 주지만
//! 열지 못하는 경우도 흔하다. [`CpalBackend::try_new`]는 어떤 실패에서도 `None`을 돌려주고,
//! 엔진은 [`NullBackend`](super::NullBackend)로 폴백한다(무음 모드 안내). 스트림을 여는
//! 호출에는 타임아웃을 걸어 CI가 몇 초 이상 붙잡히지 않게 한다.
//!
//! # 디코드·변환은 여기서 한 번
//!
//! [`AudioBackend::open`]에서 MP3/WAV를 PCM으로 풀고([`super::decode`]) 장치의
//! 샘플레이트·채널로 바꾼다([`super::mix`]). 콜백 안에서는 변환된 버퍼를 읽기만 한다.

use std::fmt;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SampleFormat, SizedSample, StreamConfig};

use super::decode::decode_clip;
use super::mix::to_device_format;
use super::{AudioBackend, AudioClip, AudioError, DEFAULT_VOLUME};

/// 장치를 열고 스트림을 시작할 때까지 기다리는 시간.
///
/// 장치가 없는 환경(CI)에서도 이 시간 안에 실패가 확정되고, 백엔드는 `None`을 돌려준다.
const INIT_TIMEOUT: Duration = Duration::from_secs(3);

/// `build_output_stream`에 넘기는 백엔드 초기화 타임아웃(ms).
const STREAM_TIMEOUT_MS: u64 = 500;

/// 콜백과 UI가 함께 보는 재생 상태.
#[derive(Debug)]
struct Shared {
    /// 장치 포맷으로 변환된 인터리브 샘플.
    samples: Vec<f32>,
    /// 다음에 낼 샘플 위치(샘플 단위).
    cursor: usize,
    /// 지금 소리를 내는가(일시정지·정지면 `false`).
    playing: bool,
    /// 0.0~1.0.
    volume: f32,
    /// 아직 보고되지 않은 스트림 오류(장치 제거 등). `tick()`/`check_error()`로 꺼낸다.
    error: Option<String>,
    /// 스트림 오류가 발생한 뒤 장치 사용 불가 상태를 유지하기 위한 사유.
    failed_reason: Option<String>,
}

impl Default for Shared {
    fn default() -> Self {
        Self {
            samples: Vec::new(),
            cursor: 0,
            playing: false,
            volume: DEFAULT_VOLUME,
            error: None,
            failed_reason: None,
        }
    }
}

/// 오디오 스레드에 보내는 명령.
#[derive(Debug)]
enum Command {
    /// 디코드·변환된 샘플을 올린다(재생은 하지 않는다).
    Load { samples: Vec<f32> },
    /// 재생(끝에 있었으면 처음부터).
    Play,
    /// 일시정지(위치 유지).
    Pause,
    /// 정지(위치 0).
    Stop,
    /// 볼륨(0.0~1.0).
    Volume(f32),
    /// 스레드 종료.
    Quit,
}

/// 열린 장치의 정보.
#[derive(Debug, Clone)]
struct DeviceInfo {
    /// 화면에 보여 줄 한 줄(장치 이름·샘플레이트·채널·샘플 포맷).
    label: String,
    sample_rate: u32,
    channels: u16,
}

/// `cpal`로 기본 출력 장치에 소리를 내는 백엔드.
///
/// 생성은 [`CpalBackend::try_new`]로만 한다(장치가 없으면 `None`).
pub struct CpalBackend {
    /// 오디오 스레드로 가는 명령 채널(`None`이면 이미 끝났다).
    commands: Option<Sender<Command>>,
    /// 스트림을 소유한 스레드.
    worker: Option<JoinHandle<()>>,
    /// 콜백과 공유하는 상태.
    shared: Arc<Mutex<Shared>>,
    /// 장치 설명(상태 표시줄용).
    label: String,
    /// 장치 샘플레이트.
    sample_rate: u32,
    /// 장치 채널 수.
    channels: u16,
    /// 현재 볼륨(엔진이 진실을 갖지만, 백엔드도 마지막 값을 안다).
    volume: f32,
}

impl fmt::Debug for CpalBackend {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("CpalBackend")
            .field("label", &self.label)
            .field("available", &self.available())
            .finish_non_exhaustive()
    }
}

impl CpalBackend {
    /// 기본 출력 장치를 열어 백엔드를 만든다. 장치가 없거나 열지 못하면 `None`.
    ///
    /// 오디오 장치가 없는 헤드리스 환경(GitHub Actions, `egui_kittest`)에서 이 함수는
    /// 패닉 대신 `None`을 돌려주고, 호출자(엔진)가 무음 백엔드로 폴백한다.
    #[must_use]
    pub fn try_new() -> Option<Self> {
        let shared = Arc::new(Mutex::new(Shared::default()));
        let (command_tx, command_rx) = mpsc::channel();
        let (ready_tx, ready_rx) = mpsc::channel();

        let worker_shared = Arc::clone(&shared);
        let worker = thread::Builder::new()
            .name("wcr-audio-out".to_owned())
            .spawn(move || run_stream(command_rx, &ready_tx, &worker_shared))
            .ok()?;

        match ready_rx.recv_timeout(INIT_TIMEOUT) {
            Ok(Ok(info)) => Some(Self {
                commands: Some(command_tx),
                worker: Some(worker),
                shared,
                label: info.label,
                sample_rate: info.sample_rate,
                channels: info.channels,
                volume: DEFAULT_VOLUME,
            }),
            // 장치 없음·열기 실패·시간 초과: 스레드는 스스로 끝난다. join하지 않는다(막히지 않게).
            _ => {
                let _ = command_tx.send(Command::Quit);
                None
            }
        }
    }

    /// 오디오 스레드에 명령을 보낸다.
    fn send(&self, command: Command) -> Result<(), AudioError> {
        match &self.commands {
            Some(sender) => sender
                .send(command)
                .map_err(|_| AudioError::Backend("오디오 스레드가 끝났다".to_owned())),
            None => Err(AudioError::Backend("출력 장치가 없다".to_owned())),
        }
    }

    /// 스트림 오류(장치 제거 등)가 있었으면 오류로 돌려준다.
    fn check_error(&self) -> Result<(), AudioError> {
        let mut state = lock(&self.shared);
        if let Some(message) = state.error.take() {
            if state.failed_reason.is_none() {
                state.failed_reason = Some(message.clone());
            }
            return Err(AudioError::Backend(message));
        }
        if let Some(message) = state.failed_reason.as_ref() {
            return Err(AudioError::Backend(message.clone()));
        }
        Ok(())
    }
}

impl Drop for CpalBackend {
    fn drop(&mut self) {
        if let Some(commands) = self.commands.take() {
            let _ = commands.send(Command::Quit);
        }
        if let Some(worker) = self.worker.take() {
            // 스트림이 사라져 장치가 닫힌다(다음 클립을 위해 장치를 붙잡지 않는다).
            let _ = worker.join();
        }
    }
}

impl AudioBackend for CpalBackend {
    fn name(&self) -> &'static str {
        "cpal 출력 장치"
    }

    fn available(&self) -> bool {
        if self.commands.is_none() || self.worker.as_ref().is_some_and(JoinHandle::is_finished) {
            return false;
        }
        let state = lock(&self.shared);
        state.error.is_none() && state.failed_reason.is_none()
    }

    fn description(&self) -> Option<String> {
        Some(self.label.clone())
    }

    fn open(&mut self, clip: &AudioClip) -> Result<(), AudioError> {
        self.check_error()?;
        let pcm = decode_clip(clip)?;
        let samples = to_device_format(&pcm, self.sample_rate, self.channels);
        if samples.is_empty() {
            return Err(AudioError::Format("재생할 샘플이 없다".to_owned()));
        }
        self.send(Command::Load { samples })
    }

    fn play(&mut self) -> Result<(), AudioError> {
        self.check_error()?;
        self.send(Command::Play)
    }

    fn pause(&mut self) -> Result<(), AudioError> {
        self.check_error()?;
        self.send(Command::Pause)
    }

    fn stop(&mut self) -> Result<(), AudioError> {
        self.check_error()?;
        self.send(Command::Stop)
    }

    fn set_volume(&mut self, volume: f32) -> Result<(), AudioError> {
        let volume = if volume.is_nan() {
            self.volume
        } else {
            volume.clamp(0.0, 1.0)
        };
        self.volume = volume;
        self.check_error()?;
        self.send(Command::Volume(volume))
    }

    fn poll_error(&mut self) -> Option<AudioError> {
        let mut state = lock(&self.shared);
        if let Some(message) = state.error.take() {
            if state.failed_reason.is_none() {
                state.failed_reason = Some(message.clone());
            }
            return Some(AudioError::Backend(message));
        }
        None
    }
}

/// 오디오 스레드 본체: 스트림을 열어 끝까지 소유하고, 명령을 받아 상태를 바꾼다.
fn run_stream(
    commands: Receiver<Command>,
    ready: &Sender<Result<DeviceInfo, String>>,
    shared: &Arc<Mutex<Shared>>,
) {
    let (stream, info) = match build_stream(shared) {
        Ok(built) => built,
        Err(message) => {
            let _ = ready.send(Err(message));
            return;
        }
    };
    if let Err(error) = stream.play() {
        let _ = ready.send(Err(format!("출력 스트림을 시작하지 못했다: {error}")));
        return;
    }
    let _ = ready.send(Ok(info));

    while let Ok(command) = commands.recv() {
        let mut dropped_samples: Option<Vec<f32>> = None;
        {
            let mut state = lock(shared);
            match command {
                Command::Load { samples } => {
                    dropped_samples = Some(std::mem::replace(&mut state.samples, samples));
                    state.cursor = 0;
                    state.playing = false;
                }
                Command::Play => {
                    if state.cursor >= state.samples.len() {
                        state.cursor = 0;
                    }
                    state.playing = !state.samples.is_empty();
                }
                Command::Pause => state.playing = false,
                Command::Stop => {
                    state.playing = false;
                    state.cursor = 0;
                }
                Command::Volume(volume) => state.volume = volume,
                Command::Quit => break,
            }
        }
        drop(dropped_samples);
    }
    // 여기서 스트림이 drop되면 장치가 닫힌다.
    drop(stream);
}

/// 기본 출력 장치를 열어 스트림을 만든다(항상 `play` 상태로 돌려준다).
fn build_stream(shared: &Arc<Mutex<Shared>>) -> Result<(cpal::Stream, DeviceInfo), String> {
    let host = cpal::default_host();
    let device = host
        .default_output_device()
        .ok_or_else(|| "기본 출력 장치가 없다".to_owned())?;
    let supported = device
        .default_output_config()
        .map_err(|error| format!("출력 설정을 읽지 못했다: {error}"))?;
    let sample_format = supported.sample_format();
    let config: StreamConfig = supported.config();
    let sample_rate = config.sample_rate;
    let channels = config.channels;
    if sample_rate == 0 || channels == 0 {
        return Err("장치가 샘플레이트/채널 0을 보고했다".to_owned());
    }

    let label = format!(
        "{} · {sample_rate}Hz · {channels}ch · {sample_format}",
        device_label(&device)
    );
    let stream = match sample_format {
        SampleFormat::F32 => build_typed::<f32>(&device, config, shared),
        SampleFormat::F64 => build_typed::<f64>(&device, config, shared),
        SampleFormat::I16 => build_typed::<i16>(&device, config, shared),
        SampleFormat::I32 => build_typed::<i32>(&device, config, shared),
        SampleFormat::I8 => build_typed::<i8>(&device, config, shared),
        SampleFormat::U16 => build_typed::<u16>(&device, config, shared),
        SampleFormat::U8 => build_typed::<u8>(&device, config, shared),
        other => return Err(format!("지원하지 않는 샘플 포맷: {other}")),
    }?;

    Ok((
        stream,
        DeviceInfo {
            label,
            sample_rate,
            channels,
        },
    ))
}

/// 샘플 타입을 정해 스트림을 만든다(포맷마다 콜백 타입이 다르다).
fn build_typed<T>(
    device: &cpal::Device,
    config: StreamConfig,
    shared: &Arc<Mutex<Shared>>,
) -> Result<cpal::Stream, String>
where
    T: SizedSample + FromSample<f32>,
{
    let data_shared = Arc::clone(shared);
    let error_shared = Arc::clone(shared);
    device
        .build_output_stream::<T, _, _>(
            config,
            move |data: &mut [T], _: &cpal::OutputCallbackInfo| {
                fill::<T>(data, &data_shared);
            },
            move |error: cpal::Error| note_error(&error_shared, &error),
            Some(Duration::from_millis(STREAM_TIMEOUT_MS)),
        )
        .map_err(|error| format!("출력 스트림을 열지 못했다: {error}"))
}

/// 오디오 콜백: 재생 중이면 다음 인터리브 샘플을 슬롯마다 하나씩 내보내고, 아니면 무음을 채운다.
///
/// `samples`는 이미 장치 채널 수로 인터리브된 버퍼(`[L0, R0, L1, R1, ...]`)다.
/// 잠금은 콜백마다 한 번, 경쟁이 없는 짧은 구간이다(UI는 명령을 보낼 때만 잠근다).
fn fill<T>(data: &mut [T], shared: &Arc<Mutex<Shared>>)
where
    T: SizedSample + FromSample<f32>,
{
    let mut state = lock(shared);
    for slot in data.iter_mut() {
        let value = if state.playing && state.cursor < state.samples.len() {
            let sample = state.samples[state.cursor];
            state.cursor += 1;
            let scaled = sample * state.volume;
            if scaled.is_finite() {
                scaled.clamp(-1.0, 1.0)
            } else {
                0.0
            }
        } else {
            0.0
        };
        *slot = T::from_sample(value);
    }
}

/// 스트림 오류를 기록하고 재생을 멈춘다(장치 제거 후 무한 반복을 막는다).
fn note_error(shared: &Arc<Mutex<Shared>>, error: &cpal::Error) {
    let message = format!("출력 장치 오류: {error}");
    let mut state = lock(shared);
    state.error = Some(message.clone());
    state.failed_reason = Some(message);
    state.playing = false;
}

/// 장치의 사람이 읽는 이름.
fn device_label(device: &cpal::Device) -> String {
    device
        .description()
        .map(|description| description.to_string())
        .unwrap_or_else(|_| "기본 출력".to_owned())
}

/// 공유 상태 잠금(콜백이 패닉해 생긴 독은 무시한다 — 값 자체는 유효하다).
fn lock(shared: &Arc<Mutex<Shared>>) -> MutexGuard<'_, Shared> {
    match shared.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}

#[cfg(test)]
mod tests {
    use super::CpalBackend;
    use crate::audio::{AudioBackend, AudioClip, AudioEngine, AudioFormat, PlaybackState};

    #[test]
    fn opening_a_device_never_panics_without_audio_hardware() {
        // CI·헤드리스에서는 `None`이 정상이다. 장치가 있는 개발기에서는 열려야 한다.
        let Some(mut backend) = CpalBackend::try_new() else {
            return;
        };
        assert!(backend.available());
        assert!(
            backend.description().is_some_and(|label| !label.is_empty()),
            "장치 설명이 있어야 상태 표시줄에 보인다"
        );

        // 빈 클립은 디코드 단계에서 거부된다(패닉 아님).
        let empty = AudioClip::new("empty", AudioFormat::Mp3, Vec::new());
        assert!(backend.open(&empty).is_err());
        backend.pause().ok();
        backend.stop().ok();
        backend.set_volume(0.5).ok();
    }

    #[test]
    fn engine_with_device_keeps_working_without_hardware() {
        let mut engine = AudioEngine::with_device(0.5);
        assert!((engine.volume() - 0.5).abs() < 1e-6);
        assert!(!engine.backend_name().is_empty());
        // 클립 없이 재생하면 오류(패닉 아님), 상태는 그대로.
        assert!(engine.play().is_err());
        assert_eq!(engine.state(), PlaybackState::Stopped);
        // 장치가 있으면 상태 표시줄에 장치 이름이 들어간다.
        if engine.device_available() {
            assert!(engine.status_text().contains("cpal"));
        }
    }

    #[test]
    fn fill_consumes_one_interleaved_sample_per_stereo_slot() {
        use std::sync::{Arc, Mutex};

        let shared = Arc::new(Mutex::new(super::Shared {
            samples: vec![0.2, -0.4, 0.6, -0.8],
            cursor: 0,
            playing: true,
            volume: 0.5,
            error: None,
            failed_reason: None,
        }));
        let mut out = [99.0_f32; 6];
        super::fill(&mut out, &shared);
        assert!((out[0] - 0.1).abs() < 1e-6);
        assert!((out[1] + 0.2).abs() < 1e-6);
        assert!((out[2] - 0.3).abs() < 1e-6);
        assert!((out[3] + 0.4).abs() < 1e-6);
        // 남은 슬롯은 무음(0.0)이어야 한다.
        assert_eq!(out[4], 0.0);
        assert_eq!(out[5], 0.0);
        let guard = super::lock(&shared);
        assert_eq!(guard.cursor, 4);
    }

    #[test]
    fn stream_error_marks_backend_unavailable_and_surfaces_via_tick_and_check_error() {
        use std::sync::{Arc, Mutex, mpsc};

        let (tx, _rx) = mpsc::channel();
        let shared = Arc::new(Mutex::new(super::Shared {
            samples: vec![0.5; 8],
            cursor: 0,
            playing: true,
            volume: 1.0,
            error: None,
            failed_reason: None,
        }));
        let mut backend = CpalBackend {
            commands: Some(tx),
            worker: None,
            shared: Arc::clone(&shared),
            label: "테스트".to_owned(),
            sample_rate: 48_000,
            channels: 2,
            volume: 1.0,
        };
        assert!(backend.available());

        super::note_error(
            &shared,
            &cpal::Error::new(cpal::ErrorKind::DeviceNotAvailable),
        );
        assert!(!backend.available());
        assert!(backend.poll_error().is_some());
        assert!(!backend.available());
        assert!(backend.check_error().is_err());
        assert!(backend.play().is_err());

        // AudioEngine::tick으로 백엔드 오류가 전파되고 재생이 정지되는지 확인한다.
        let (tx2, _rx2) = mpsc::channel();
        let shared2 = Arc::new(Mutex::new(super::Shared {
            samples: vec![0.5; 8_000],
            cursor: 0,
            playing: false,
            volume: 1.0,
            error: None,
            failed_reason: None,
        }));
        let backend2 = CpalBackend {
            commands: Some(tx2),
            worker: None,
            shared: Arc::clone(&shared2),
            label: "테스트2".to_owned(),
            sample_rate: 8_000,
            channels: 1,
            volume: 1.0,
        };
        let mut engine = AudioEngine::with_backend(Box::new(backend2), 1.0);
        let clip = AudioClip::new(
            "sfx",
            AudioFormat::Wav,
            vec![
                b'R', b'I', b'F', b'F', 40, 0, 0, 0, b'W', b'A', b'V', b'E', b'f', b'm', b't',
                b' ', 16, 0, 0, 0, 1, 0, 1, 0, 64, 31, 0, 0, 128, 62, 0, 0, 2, 0, 16, 0, b'd',
                b'a', b't', b'a', 4, 0, 0, 0, 0, 0, 0, 0,
            ],
        );
        engine.load("k", clip).expect("로드");
        engine.play().expect("재생");
        assert!(engine.device_available());

        super::note_error(
            &shared2,
            &cpal::Error::new(cpal::ErrorKind::DeviceNotAvailable),
        );
        assert!(!engine.device_available());
        engine.tick(std::time::Duration::from_millis(16));
        assert_eq!(engine.state(), PlaybackState::Stopped);
        assert!(engine.last_error().is_some());
    }
}
