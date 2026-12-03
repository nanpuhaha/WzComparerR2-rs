# ADR 0011 — 실제 오디오 출력: `cpal` 장치 백엔드와 `symphonia` MP3 디코드 (`MAP-11`)

- 상태: 채택 (2026-12-04)
- 기능 ID: `MAP-11`(오디오/BGM/효과음)
- 선행 ADR: 0010(재생 엔진·백엔드 트레이트, WAV 디코드, `NullBackend`)

## 맥락

ADR 0010은 재생 **상태**(재생/일시정지/정지·위치·볼륨)와 백엔드 트레이트까지 만들고, 실제
장치 출력은 "다음 단계"로 남겼다. 그때 막힌 이유는 두 가지였다.

1. 워크스페이스 린트 `unsafe_code = "forbid"` — WASAPI·CoreAudio·ALSA를 직접 부를 수 없다.
   출력은 반드시 크레이트를 통해야 한다.
2. 당시 작업 환경(Linux 샌드박스)에 `pkg-config`와 ALSA 헤더가 없어 `cpal`의 Linux 빌드를
   **검증할 수 없었다**. 검증하지 않은 의존성을 `main`에 넣지 않는다는 규칙(AGENTS §2-4)에 따라
   미뤘다.

그 결과 사용자 화면에는 "오디오 출력 장치 없음 — 무음 모드"만 보였고, MP3는 재생 시간만 알 뿐
디코드하지 않았다. MAP-11의 남은 절반이 이것이다.

## 결정

### D1. 의존성 경계를 두 크레이트로 넓힌다 (별도 커밋)

| 크레이트 | 버전 | 기능 | 선택 | 이유 |
|---|---|---|---|---|
| `symphonia` | 0.6 | `mp3`, `wav`, `pcm` | 아니오 | 100% 순수 Rust 디코더. `unsafe_code = "forbid"`에서 MP3를 풀 수 있는 사실상 표준 |
| `cpal` | 0.18 | 기본 | **예** (`audio-cpal`, 기본 켜짐) | ALSA·CoreAudio·WASAPI를 하나의 API로. Linux 빌드에만 `libasound2-dev`+`pkg-config`가 필요 |

* `wcr-render`의 `allowed_deps`에 둘을 추가하고(`xtask/src/arch.rs`), AGENTS.md §1 표를 고친다.
* `symphonia`는 항상 켠다: 순수 Rust라 헤드리스 CI·로컬·3개 OS에서 같은 코드가 돈다. 기본
  기능(flac·ogg·mkv 등)은 끄고 필요한 세 가지만 켜 빌드 시간을 줄인다.
* `cpal`은 `audio-cpal` 기능으로 둔다. 이 기능이 없으면 MAP-11은 무음 백엔드로만 동작하며,
  상태·위치·테스트는 그대로다. 기본 기능에 포함하되 `--no-default-features`로 빼고 검사할 수
  있다(경계 테스트, ALSA 헤더가 없는 환경).

### D2. 디코드는 `decode` 모듈 하나로 모은다

`decode_clip(&AudioClip) -> Result<PcmAudio, AudioError>`

* **WAV** — 기존 수동 디코더([`decode_pcm_wav`])를 먼저 쓴다(8/16/24/32비트 정수·float32·
  extensible, 청크 경계 검사). 실패하면(예: float64) symphonia로 넘긴다.
* **MP3** — symphonia. ID3·Xing·VBR을 라이브러리가 처리하므로 프레임 헤더를 직접 훑지 않는다.
* 손상 패킷(`DecodeError`)은 **건너뛰고 계속**한다. WZ에는 잘린 사운드가 섞여 있고, 앞부분이라도
  들리는 편이 낫다. 파일 끝(`UnexpectedEof`)은 정상 종료다.
* 디코드 상한은 48kHz 기준 **10분**(`MAX_DECODED_FRAMES`). 손상된 헤더가 "65시간"을 선언해도
  메모리가 터지지 않는다.
* 재생 도중 포맷(레이트·채널)이 바뀌는 스트림은 앞 포맷만 재생한다(교체는 백엔드의 일이 아니다).

### D3. 채널·샘플레이트는 장치에 맞춰 **한 번** 변환한다

`mix::to_device_format(&PcmAudio, device_rate, device_channels) -> Vec<f32>`

* 샘플레이트가 다르면 **선형 보간**으로 리샘플한다. 이걸 빼면 8kHz 효과음이 48kHz 장치에서
  6배 빠르게 지나간다(속도·피치가 모두 틀어진다).
* 채널: 같으면 그대로, 모노→N은 복제, N→모노는 평균, 그 밖은 소스 채널을 돌려 채운다.
  WZ 사운드는 모노/스테레오뿐이고 장치는 1/2채널이 대부분이다.
* 길이는 `round(src_frames / ratio)`로 맞춘다: 8kHz 80프레임(10ms) ↔ 48kHz 480프레임.
* 변환은 `open`에서 한 번뿐이다. 콜백은 변환된 버퍼를 읽기만 하므로 실시간 제약을 지킨다.

### D4. `cpal` 스트림은 **전용 스레드**가 소유한다

`cpal::Stream`은 플랫폼에 따라 `Send`가 아니다. 엔진은 UI 스레드에 있으므로:

* 백엔드가 `wcr-audio-out` 스레드를 만들고 그 안에서 장치를 열고 스트림을 살아 있는 동안 유지한다.
* UI 쪽은 `mpsc` 명령(`Load`/`Play`/`Pause`/`Stop`/`Volume`/`Quit`)만 보낸다. 백엔드 구조체는
  `Sender`·`JoinHandle`·`Arc<Mutex<Shared>>`뿐이라 `Send`를 만족한다.
* 스트림은 한 번 열면 **계속 `play`**하고, 콜백이 `playing`일 때만 샘플을 내보낸다(아니면 0).
  `stream.pause()`는 백엔드마다 지원이 달라 "일시정지했는데 소리가 나는" 경우가 생긴다.
  플래그 하나면 3개 OS에서 동작이 같다.
* 콜백은 공유 상태를 한 번 잠근다(경쟁 없는 짧은 구간). 독은 무시하고 값은 계속 쓴다.
* 스트림 오류(장치 제거 등)는 공유 상태에 기록하고 재생을 멈춘다. 다음 명령이 오류로 보고된다.

### D5. 장치가 없으면 패닉하지 않고 `NullBackend`로 폴백한다

* `CpalBackend::try_new() -> Option<Self>`: 기본 장치 없음·설정 읽기 실패·스트림 열기 실패·
  시작 실패 어느 경우에도 `None`. 초기화는 3초(`INIT_TIMEOUT`), `build_output_stream`에는
  500ms 타임아웃을 걸어 헤드리스 CI가 붙잡히지 않게 한다.
* `AudioEngine::with_device(volume)`가 `Some`이면 장치 백엔드, `None`이면 `NullBackend`.
* **테스트·헤드리스는 `AudioEngine::new()`(무음)를 그대로 쓴다** — `AppState::empty()`가 그것이고,
  앱 실행 경로(`WcrApp::new`)만 `AppState::enable_device_audio()`를 부른다. 그래야 3개 OS의
  `egui_kittest`가 장치 유무와 무관하게 결정적이다.
* 장치가 열리면 상태 표시줄·뷰어에 `cpal 출력 장치 (장치명 · 48000Hz · 2ch · f32)`가 보이고,
  아니면 기존의 "오디오 출력 장치 없음 — 무음 모드(재생 상태만 진행합니다)"가 그대로 보인다.

## 검증

* 단위 테스트: 디코드 9건(합성 MP3 10·4·3프레임, 모노/스테레오, WAV, 깨진 바이트, 빈 입력,
  잘린 파일), 변환 8건(무변환·모노↔스테레오·6채널 업믹스·8k↔48k 길이·1kHz 사인 주파수 유지·
  피크·0 레이트), cpal 2건(장치 없음에서도 패닉 없음, 엔진 폴백). `wcr-render` 합계 40건.
* 실제 게임 자산(로컬 전용, 커밋 금지): `Sound.wz`의 `AchievementEff.img/GradeUp`(44.1kHz
  스테레오 2,403ms), `Ambience.img/clock`(44.1kHz 모노 444ms), `Android.img/0`(22.05kHz 모노
  3,291ms)를 추출→디코드→48kHz/2ch 변환. 세 건 모두 **메타데이터 시간 = 디코드 시간 = 변환 후
  시간**(오차 0ms), 무음 아님(RMS 0.04~0.18).
* CI: GitHub Actions `ubuntu-latest`(ALSA 헤더 설치)·`windows-latest`·`macos-latest`에서
  `cargo xtask gate`.

### 작업 환경의 한계(정직하게 남긴다)

이 샌드박스에는 `pkg-config`도 ALSA 헤더도 C 컴파일러도 없다. 그래서 `cpal` 코드는
`pkg-config` 대체 스크립트로 **타입 검사·링크**(빈 ALSA 스텁 라이브러리)까지만 로컬에서 확인했고,
실제 장치 열기·재생은 CI와 사용자 PC에서만 검증된다. 실제 WZ 사운드의 디코드·변환은 순수
Rust라 로컬에서 끝까지 확인했다(위 수치).

## 결과

* 구현: `crates/wcr-render/src/audio/decode.rs`, `audio/mix.rs`, `audio/cpal_backend.rs`,
  `AudioEngine::with_device`, `AppState::enable_device_audio`, `WcrApp::new` 연결.
  트레이트에 `description()`(기본 `None`)을 더해 상태 표시줄이 장치를 보여 준다.
* 이제 MP3 사운드가 **실제 스피커로** 원래 속도·피치로 재생된다. UI 상태 전환은 종전과 같다.
* 남은 위험 / 미완:
  * 장치 핫플러그 후 자동 재열기(지금은 오류를 남기고 무음).
  * 재생 위치는 UI 프레임 시간 기준이다(장치 클럭과 수십 ms 어긋날 수 있다). 드리프트 보정은
    BGM 크로스페이드와 함께 다룬다.
  * 샘플 캐시·BGM 크로스페이드(원본 `Music.cs`), SIMD 리샘플은 다음 단계.
