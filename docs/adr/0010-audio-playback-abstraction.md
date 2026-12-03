# ADR 0010 — 사운드 재생: 재생 엔진·백엔드 트레이트, 장치 출력은 다음 단계 (`MAP-11`)

- 상태: 채택 (2026-12-03). 실제 장치 출력은 **ADR 0011에서 완료**(`cpal`+`symphonia`).
- 기능 ID: `MAP-11`(오디오/BGM/효과음)
- 근거 원본: `Music.cs`, `SoundPlayer/BassSoundPlayer.cs`, `FrmMapRender2`의 사운드 캐시,
  `Wz_Sound.cs`(WZ-08, 추출은 완료)

## 맥락

WZ-08이 `Sound_DX8` 노드에서 MP3 원시 바이트와 PCM(WAV 헤더 합성) 바이트를 뽑아 준다.
앱은 그 바이트를 파일로 저장하고 메타데이터를 보여 주지만 **재생은 하지 않는다**(ADR 0007 D5).
원본은 Bass(`bass.dll`)로 BGM/효과음을 재생하고 샘플을 캐시한다.

제약:

* 워크스페이스 린트 `unsafe_code = "forbid"`. Windows WASAPI·macOS CoreAudio·Linux ALSA를
  직접 부르는 FFI는 **불가능**하다. 실제 출력은 반드시 크레이트를 통해야 한다.
* 후보 `cpal`(또는 `rodio`)은 Linux에서 빌드 시 `libasound2-dev` + `pkg-config`를 요구한다.
  CI 워크플로는 이미 `libasound2-dev`를 설치하지만(eframe용), 이 작업 환경에는
  `pkg-config`·ALSA 헤더가 없어 **의존성을 추가한 빌드를 검증할 수 없었다**.
  검증하지 않은 의존성을 `main`에 넣으면 3OS CI를 깨뜨릴 수 있다.
* CI·`egui_kittest`에는 오디오 장치가 없다. 패닉도, 조용한 실패도 없어야 하고,
  UI 상태 전환(재생/일시정지/정지/볼륨)은 테스트로 검증되어야 한다.

## 결정

### D1. 계층을 셋으로 나눈다 (`crates/wcr-render/src/audio.rs`)

| 계층 | 책임 | 구현 |
|---|---|---|
| 디코드·메타데이터 | WAV(PCM)→f32 샘플, MP3 프레임→재생 시간 | `decode_pcm_wav`, `AudioClip::new` |
| 재생 상태 | 재생/일시정지/정지, 위치, 볼륨, 자동 종료 | `AudioEngine` |
| 장치 출력 | 열기/재생/일시정지/정지/볼륨 | `trait AudioBackend` (지금은 `NullBackend`) |

```rust
trait AudioBackend: Debug + Send {
    fn name(&self) -> &'static str;
    fn available(&self) -> bool;
    fn open(&mut self, clip: &AudioClip) -> Result<(), AudioError>;
    fn play(&mut self) -> Result<(), AudioError>;
    fn pause(&mut self) -> Result<(), AudioError>;
    fn stop(&mut self) -> Result<(), AudioError>;
    fn set_volume(&mut self, volume: f32) -> Result<(), AudioError>;
}
```

* `AudioEngine`가 진실(상태·위치)을 갖고, 백엔드는 "장치에 명령을 전달"만 한다.
  백엔드 오류는 `last_error`에 남고 상태는 바뀌지 않는다(패닉 없음).
* 재생 위치는 **프레임 시간**(`tick(Duration)`)으로 흐른다. UI가 매 프레임 호출하므로
  `egui_kittest`에서 상태를 관찰할 수 있고, 벽시계 지터에도 흔들리지 않는다.
* 재생 시간에 도달하면 스스로 정지한다(위치 0). 시간을 모르는 클립(0ms)은 사용자가 멈출 때까지
  재생 중으로 둔다.
* WAV: RIFF/WAVE, `fmt `(태그 1 PCM·3 float·0xFFFE extensible), 8/16/24/32비트 정수와 32비트
  float. 청크 경계·짝수 정렬·범위 초과를 모두 검사한다.
* MP3: ID3v2(크기 syncsafe)를 건너뛰고 프레임 헤더를 따라가며 **프레임별 샘플 수를 합산**해
  시간을 낸다(CBR/VBR 모두 정확, Xing 불필요). 프레임 상한 400만(≈65시간)으로 폭주를 막는다.

### D2. 장치가 없으면 `NullBackend`로 안전하게 폴백한다

* `available() == false`, 이름 `"무음(장치 없음)"`. UI는 노란 안내
  "오디오 출력 장치 없음 — 무음 모드(재생 상태만 진행합니다)"를 보여 준다.
* 상태 전환·볼륨·위치는 그대로 동작한다(테스트·사용자 화면 모두에서 "무엇이 일어나는지" 보인다).

### D3. 장치 출력은 다음 단계에서 붙였다 (ADR 0011)

이번 단계에서는 실제 소리가 나지 않는다. 이 결정은 **ADR 0011**에서 확장되었다:

1. `wcr-render` 허용 의존성에 `cpal`을 추가하는 **경계 변경 커밋**(+ ADR 갱신),
2. Linux CI에 `libasound2-dev`(이미 있음)·`pkg-config`(이미 있음) 확인,
3. `AudioBackend` 구현: `cpal` 스트림을 열고 PCM 샘플을 큐에 넣는다(WAV는 `decode_pcm_wav`
   결과를, MP3는 디코더가 필요하므로 `symphonia`(순수 Rust) 추가).

준비된 것: 백엔드 트레이트, 디코드된 PCM, 정확한 재생 시간, 위치/볼륨 상태, 테스트용
`RecordingBackend`. 남은 것은 **출력 장치 어댑터 하나**다.

## 결과

* 구현: `crates/wcr-render/src/audio.rs`(엔진·WAV 디코드·MP3 시간·NullBackend),
  `AppState`의 재생/일시정지/정지/볼륨/틱, 뷰어의 사운드 컨트롤, 상태 표시줄의 재생 상태.
* 테스트: `wcr-render` 단위 14건(상태 전이·일시정지 위치 유지·끝에서 자동 정지·볼륨 클램프·
  NaN·WAV 디코드·메타데이터·MP3 프레임 시간·ID3 건너뛰기·백엔드 호출 전달), `egui_kittest` 2건
  (재생→일시정지→정지, 장치 없음 안내), 설정 왕복에 볼륨 포함.
* 남은 위험 / 미완: **실제로 소리가 나지 않는다**(위 D3). MP3는 재생 시간만 알고 디코드하지
  않는다. 픽스처 사운드는 8kHz 8비트 모노 60초로 늘렸다(테스트가 여러 프레임 뒤에도 "재생 중"을
  관찰할 수 있게).
* 다음 단계: `cpal` + `symphonia` 도입 ADR, Linux CI 링크 확인, 장치 핫플러그(장치 제거 시
  정지), BGM 크로스페이드·샘플 캐시(원본 `Music.cs`).
