# ADR 0007 — `wcr-app` 첫 수직 슬라이스: 문서 모델·경로 기반 트리·미리보기

- 상태: 채택 (2026-12-03)
- 기능 ID: `APP-01`(데스크톱 셸), 부수적으로 `WZ-01`(폴더 레이아웃 열기), `WZ-08`(사운드),
  `WZ-10`(`.ms`), `WZ-11`(UOL·중복 이름)의 **표시 계층** 연결
- 근거 원본: `MainForm.cs`/`MainForm.*.cs`(트리·미리보기·상태바), `Wz_Node.cs`(중복 이름 인덱서),
  `Wz_Uol.cs`(`HandleUol`), `Wz_Image.cs`(`ExtractImg`·`ExtractSound`), `Wz_Png.cs`,
  `WzComparerR2.WzLib/`의 폴더 로더

## 맥락

WZ-01·04·05·06·07·08·10·11이 끝나 파서는 단일 `.wz`, 분할 WZ, 폴더 레이아웃, PKG2 KMST1208,
`.img`(바이너리·텍스트), 텍스처, 사운드, `.ms`, UOL을 모두 다룰 수 있게 됐다. 그런데 `wcr-app`은
여전히 **고정 데모 트리**를 그리는 스타터였다(`AppState::demo`). 첫 수직 슬라이스의 목표는
"실제 파일을 열어 트리를 보고, 캔버스를 보고, 사운드와 UOL을 확인한다"를 UI에서 끝까지 잇는 것이다.

제약:

* `wcr-app`은 `egui`/`eframe`/`egui_dock`/`egui_kittest`만 쓸 수 있다(`xtask/src/arch.rs`).
  PNG 인코더(`image`), 파일 대화상자(`rfd`), 오디오 재생(`rodio`)은 **허용 목록 밖**이다.
  의존성을 늘리려면 `RULES`를 고치는 별도 커밋이 필요하다.
* 게임 자산과 원본 C#은 커밋할 수 없다. 테스트는 합성 픽스처로 돌아야 한다.
* 실제 WZ에는 **같은 이름의 자식이 여럿** 있다. 이름으로 선택·펼침을 관리하면 두 번째 `dup`이
  첫 번째와 섞인다.

## 결정

### D1. 문서는 `Document` 하나로 감싼다 (패키지 · 폴더 · `.ms`)

```rust
enum Source { Package(WzPackage), Ms(MsFile) }
pub struct Document { kind, path, title, source, images: HashMap<String, WzImage>, errors: HashMap<String, String> }
```

* 열기 판단은 경로 하나로 한다: 디렉터리 → `WzPackage::open_folder`, 확장자 `.ms` → `MsFile::open`,
  그 밖 → `WzPackage::open`.
* 이미지 내용은 **지연해서** 연다. `WzValue::Image`/`WzValue::MsImage` 노드는 트리에 있고,
  펼치거나 선택할 때 `WzPackage::open_image`/`MsFile::open_image`로 안쪽 트리를 얻어 캐시한다.
  실제 `String`·`Sound` 세트(수만 이미지)를 열어도 앱이 통째로 메모리에 올리지 않는다.
* 이미지 열기 실패는 `errors`에 그 경로 키로 남기고 **다시 시도하지 않는다**. 한 이미지가 깨져도
  트리·다른 이미지·UOL 해석은 계속 동작하고, 실패한 행에만 "이미지 오류"가 붙는다.

### D2. 선택·펼침 상태는 `NodePath`(이름 + 부모 안 색인)로 둔다

```text
PathStep { index: usize, name: String }
NodePath::key()     -> "dup#0/icon#4"   // 상태·egui Id·캐시 키
NodePath::display() -> "dup/icon"       // 사람이 읽는 경로
NodePath::name_path() -> WzPackage::resolve_uol 처럼 이름만 받는 API용
```

* 같은 이름 형제는 화면에서 `dup [0]`, `dup [3]`처럼 색인을 붙여 구분한다(유일하면 이름 그대로).
* 이름 경로 API에는 색인이 없으므로 원본 인덱서와 같은 **마지막 것**(`find_last`) 규약을 쓴다.
  프로퍼티 탭에 "같은 이름 N개 중 M번째"를 표시해 이 규약이 결과에 영향을 준다는 사실을 드러낸다.

### D3. UOL은 패키지 수준 해석을 그대로 쓰고, `.ms`만 경계를 보정한다

* WZ: `WzPackage::resolve_uol(이름 경로, 16)`(WZ-11)이 이미지 경계를 넘는다. 결과 `Found`면
  대상 값 요약까지 보여 주고, `Escaped`면 **"트리 밖 참조"** 로 안전하게 표시한다(더 따라가지 않는다).
* `.ms`: 이미지 안에서 `WzImage`의 `resolve_uol`로 먼저 풀고, `Escaped`(이미지 위로 나감)면
  이미지 노드 경로 기준으로 컨테이너 트리에서 다시 푼다(원본 `HandleUol`이 상위 트리로 이어 가는 동작).

### D4. 캔버스는 RGBA8 → `egui::TextureHandle`, 표시는 NEAREST + 정수 배율

`WzImage::decode_canvas`(WZ-07)의 RGBA8을 `ColorImage::from_rgba_unmultiplied`로 올린다.
픽셀 아트가 흐려지지 않도록 `TextureOptions::NEAREST`, 화면 배율은 정수(1~8배)로 제한한다.
치수·포맷 코드·배율·페이지·zlib 블록 크기는 프로퍼티 표에 그대로 보여 준다.

**PNG 내보내기는 이번 범위가 아니다.** 인코더 크레이트를 허용 목록에 넣는 결정이 먼저 필요하다
(`EXP-02`). 대신 사운드는 인코더가 필요 없으므로(WAV 헤더는 `wcr-wz`가 만든다) 지금 내보낸다.

### D5. 사운드는 `extract_sound` 바이트를 파일로 저장한다

`WzImage::extract_sound`(WZ-08)가 MP3 원시 바이트 또는 44바이트 WAV 헤더 + PCM을 준다.
저장 폴더 기본값은 `임시 폴더/wcr-export`(UI에 경로를 표시)이고, 파일 이름은 노드 경로를
안전한 글자로 바꾼 `<경로>.<확장자>`다. 메타데이터(종류·바이트·재생 시간·채널·주파수·비트)를 함께 표시한다.
**재생은 하지 않는다**(오디오 크레이트가 허용 목록 밖 — `MAP-11`).

### D6. 한글 폰트는 번들하지 않고 시스템에서 찾는다

`egui` 기본 폰트에 한글 글리프가 없으므로 시작할 때 OS별 표준 경로를 순서대로 찾아 폴백 패밀리에
붙인다(`fonts::install_korean`). 후보는 Windows `malgun.ttf`/`gulim.ttc`, macOS
`AppleSDGothicNeo.ttc`/`AppleGothic.ttf`, Linux `NanumGothic.ttf`/`NotoSansCJK`/`UnDotum` 등이고,
환경 변수 `WCR_KOREAN_FONT`가 있으면 그것을 먼저 쓴다.

* 폰트 파일은 저장소에 넣지 않는다(라이선스·용량, `AGENTS.md` §2.5).
* 못 찾으면 앱은 그대로 뜨고 상태 줄에 "한글 폴백 없음"을 남긴다(한글만 네모).
* epaint 0.37은 `skrifa`로 읽으므로 `.ttc`(얼굴 색인)·CFF `.otf`도 지원한다.

### D7. 바깥 통합 테스트용 합성 픽스처는 `wcr-wz`의 `fixtures` feature로 공개한다

`wcr-app` 테스트는 "파일에서 열기"까지 검증해야 하는데, 픽스처 빌더는 `wcr-wz` 안에 있고
`cfg(test)`라 밖에서 보이지 않는다. 게임 자산을 커밋할 수도 없다. 그래서:

* `wcr-wz`에 `fixtures` feature를 두고, `testkit` 모듈이 **완성된 컨테이너 바이트**
  (`sample_wz_bytes`, `sample_ms_bytes`)만 공개한다. 빌더 내부는 종전처럼 비공개다.
* `wcr-app`의 `[dev-dependencies]`만 이 feature를 켠다. 배포 빌드에는 들어가지 않는다.
* 픽스처 내용: 중복 이름, 한글 문자열, 캔버스, PCM 사운드, 이미지 안/이미지 간/트리 밖 UOL,
  깨진 이미지, `.ms` v2 두 이미지. 테스트는 이 바이트를 임시 폴더에 써서 **실제 열기 경로**를 탄다.

### D8. 네이티브 파일 대화상자 대신 경로 칸을 쓴다 (지금은)

파일 대화상자는 `rfd` 같은 새 의존성을 요구한다. 첫 슬라이스에서는 도구 모음의 경로 칸 +
`열기`/`다시 열기`로 열고, 열기 실패는 상태 줄에 남긴다. 대화상자는 의존성 결정(ADR)과 함께
다음 단계에서 붙인다.

## 결과

* 구현: `crates/wcr-app/src/{document,path,fonts}.rs`, `tabs/{wz_tree,properties,viewer}.rs`,
  `tests/{ui_smoke,real_wz_ui}.rs`, `crates/wcr-wz/src/testkit.rs`.
* 검증: `egui_kittest` 17건(트리 펼치기·경로 선택·중복 이름·검색·캔버스 텍스처·UOL 3종·사운드 저장·
  깨진 이미지·MS 트리·접근성 이름·경고 표시), 앱 단위 테스트 26건, `wcr-wz` 픽스처 3건.
  실제 세트(`WCR_REAL_WZ_DIR`)는 8세트·`.ms` 1파일·이미지 15개·캔버스 81·사운드 84를 오류 없이 열었다.
* 남은 위험: 거대한 트리(수십만 노드)에서 `모두 펼치기`/검색은 경로 수 상한(20,000)으로만 막아 두었다.
  검색은 **열린** 노드만 대상이라 이미지 안쪽은 열기 전에 검색되지 않는다(`SRCH-02`에서 인덱스 필요).
* 다음 단계: PNG/사운드 대량 내보내기(`EXP-02`), 툴팁·CharaSim 탭(`CHR-10`), 맵 렌더(`MAP-03`),
  사운드 재생(`MAP-11`), 파일 대화상자·최근 문서(`APP-02`).
