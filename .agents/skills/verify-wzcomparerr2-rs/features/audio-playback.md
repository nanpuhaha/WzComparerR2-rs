# 사운드 재생(MAP-11)

WZ 사운드 노드(`Sound_DX8`)를 추출·디코드해 실제 스피커로 재생하고, WAV/MP3로 저장한다.

## Sub-features

- **메타 표시** — `사운드: MP3 · N바이트 · Nms`, 채널·샘플레이트·비트.
- **재생/일시정지/정지** — `재생`·`일시정지`·`정지`, 위치 0으로 되돌리기.
- **볼륨** — 0.0~1.0 슬라이더(설정에 저장).
- **내보내기** — `사운드 내보내기` → PCM은 44바이트 RIFF/WAV 헤더를 합성, MP3는 원시 바이트.
- **무음 폴백** — 오디오 장치가 없으면 `오디오 출력 장치 없음 — 무음 모드(재생 상태만 진행합니다)`.

## How to get to it (user POV)

1. 문서를 열고 `Mob.img`를 펼쳐 `sfx` 행을 누른다.
2. 뷰어에 `사운드: PCM (WAV) · 480000바이트 · 60000ms`와 `재생`·`일시정지`·`정지`·`볼륨`이 나온다.
3. `재생`을 누르면 상태 줄이 `사운드: …`로 바뀌고, `일시정지`·`정지`가 상태를 바꾼다.
4. `사운드 내보내기`를 누르면 `export_dir/<경로>.wav`가 생긴다(`RIFF`로 시작).

## Driving it with egui_kittest

```bash
cargo test -p wcr-app --test ui_smoke sound_play_pause_stop_changes_engine_state -- --nocapture
cargo test -p wcr-app --test ui_smoke sound_node_exports_file_from_viewer -- --nocapture

# 디코드·믹스·백엔드 단위(장치 없이 결정적)
cargo test -p wcr-render audio -- --nocapture
```

```rust
harness.get_by_label("sfx").click();
harness.run();
assert!(harness.state().state().audio.device_available() == false);   // 테스트는 무음 모드
harness.get_by_label("재생").click();
harness.run();
assert_eq!(harness.state().state().audio.state(), wcr_render::audio::PlaybackState::Playing);
harness.get_by_label("정지").click();
harness.run();
assert_eq!(harness.state().state().audio.position_ms(), 0);
```

## Gotchas

- **테스트에는 오디오 장치가 없다.** `AppState::empty()`의 엔진은 무음 백엔드이고 재생 위치는
  **프레임 시간(`stable_dt`)** 으로 흐른다. 상태(Playing/Paused/Stopped)와 위치로 단언하고,
  "소리가 들렸다"로 단언하지 않는다.
- **픽스처 `sfx`는 60초 PCM**이다. 짧은 소리로 바꾸면 여러 프레임 뒤에 이미 끝나 상태를 볼 수 없다.
- 실제 장치 출력(`cpal`)은 **앱 실행 경로에서만** 켜진다(`WcrApp::new` → `enable_device_audio`).
  테스트에서 켜면 CI에서 장치가 없어 결과가 흔들린다.
- 볼륨은 설정 파일에 저장된다. 실제 사용자 설정을 건드리지 않으려면 `with_settings_path(임시)`를 쓴다.
- Linux CI는 `libasound2-dev`·`pkg-config`가 필요하다(`.github/workflows/ci.yml`).
