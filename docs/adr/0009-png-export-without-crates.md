# ADR 0009 — PNG 내보내기를 의존성 없이 직접 인코드 (`EXP-02`)

- 상태: 채택 (2026-12-03)
- 기능 ID: `EXP-02`(PNG/사운드 출력)
- 근거 원본: `MainForm` "PNG, 오디오 파일 출력"(`Bitmap.Save(..., ImageFormat.Png)`),
  `Wz_Png.cs`(디코드, WZ-07)

## 맥락

WZ-07이 캔버스를 RGBA8로 디코드하고(`WzImage::decode_canvas`), 앱은 그 버퍼를 화면에 그린다.
원본은 같은 비트맵을 `ImageFormat.Png`으로 저장한다. 우리에게 남은 일은 **RGBA8 → PNG 파일**
하나다.

제약:

* `wcr-core`는 `wcr-wz`에만 의존한다(`verify-arch`). `png`/`image` 크레이트는 이 경계 밖이다.
  (`png`는 `egui` 계열의 전이 의존으로 `Cargo.lock`에 있지만, 직접 의존을 선언하면 `RULES`를
  고쳐야 하고 `wcr-core`가 "도메인 계층"이라는 성격을 잃는다.)
* 골든(L2)으로 "같은 픽셀이면 같은 파일"을 검증하고 싶다. 인코더가 결정적이어야 한다.
* 압축률은 중요하지 않다(스크린샷 한 장, 수백 KB 차이).

## 결정

### D1. PNG를 직접 쓴다 — 스캔라인 필터 0 + zlib 저장 블록 (`crates/wcr-core/src/export/png.rs`)

```rust
pub fn encode_rgba8(width: u32, height: u32, rgba: &[u8]) -> Result<Vec<u8>, PngError>
```

* 청크: `IHDR`(bit depth 8, color type 6 = RGBA, interlace 0) → `IDAT` → `IEND`.
* 각 스캔라인 앞에 **필터 타입 0**(없음)을 붙인다. 픽셀 아트는 행 예측 이득이 거의 없다.
* `IDAT`은 zlib 스트림이되 **저장(stored) 블록만** 쓴다: `0x78 0x01` + 블록(최대 65,535바이트)
  + adler32. 압축 라이브러리가 필요 없고, 모든 표준 디코더(브라우저·뷰어·GDI+)가 읽는다.
  대가는 크기(원본 대비 +0.1% 수준)뿐이다.
* CRC32(IEEE, 청크용)는 256엔트리 표를 **컴파일 시점**에 만들어 쓴다(`const fn`, `unsafe` 없음).
  adler32는 `wcr-wz::inflate::adler32`를 그대로 쓴다(같은 값을 두 번 구현하지 않는다).
* 크기 검사: 0×0 거부, `width*height*4 != rgba.len()` 거부, 곱셈 넘침은 할당 전에 거부.

### D2. 골든은 "바이트 그대로" (`golden/export/rgba8_4x4.png`)

4×4 그라데이션을 인코드한 136바이트 파일을 커밋하고, 단위 테스트가 같은 입력의 출력과
바이트 비교한다. PNG는 청크 순서·필터·블록 경계가 인코더마다 다르므로 **바이트 골든**이
가장 강한 회귀 방지다(다른 인코더로 만든 파일과는 비교하지 않는다 — 그건 디코더 테스트다).

## 결과

* 구현: `crates/wcr-core/src/export/{mod,png}.rs`, `AppState::export_selected_canvas_png`,
  뷰어의 "PNG로 저장" 버튼, `golden/export/rgba8_4x4.png`, `golden/checksums.txt`.
* 테스트: 인코더 단위 6건(1×1, 여러 행, 저장 블록 3개 분할(200×200), 길이 불일치, 0 크기/거대 크기,
  골든 바이트), `wcr-wz::inflate`로 IDAT를 풀어 **픽셀 왕복**까지 확인. `egui_kittest` 1건이
  뷰어 버튼 → 파일 저장 → PNG 시그니처·IHDR 폭/높이(8×8)를 검증한다.
* 남은 위험: 저장 블록만 쓰므로 큰 캔버스(수천 px)는 파일이 커진다(압축이 필요해지면
  `deflate`를 직접 구현하거나 `png` 크레이트를 feature로 들인다). 인터레이스·16비트·팔레트는
  쓰지 않는다(캔버스는 항상 RGBA8).
* 다음 단계: `EXP-03`(GIF/APNG)도 같은 방식으로 "팔레트/프레임 지연"을 골든 기준으로 삼는다.
