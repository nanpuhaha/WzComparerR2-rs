Closes #34

## 기능 ID

CMP-01 · CMP-02 · CMP-03 · CMP-04 · EXP-01 · EXP-03 (그리고 CHR-11의 좌우 합성 보강)

## 무엇을 했나

### 비교 엔진 (CMP-01)

`crates/wcr-core/src/compare/tree.rs` — 원본 `WzFileComparer`를 옮겼다.

* **정렬 후 병합 비교**: `StrCmpLogicalW`(자연 정렬)로 자식을 정렬하고 두 목록을 따라가며
  추가/제거/변경을 낸다. 추가·제거된 디렉터리는 자식도 같은 종류로 낸다.
* **중복 이름**: 원본은 정렬 결과 순서에 기대며 `TODO: Group duplicate node names`를 남겼다.
  여기서는 같은 이름을 **나타난 순서대로 짝짓는다**(같은 입력 → 같은 결과).
* **스킵 노드**(`SelectedNodes`), **`IgnoreWzFile`**(폴더 레이아웃 하위 `.wz`), **`ResolvePngLink`**
  (1×1 자리표시자 + `_inlink`/`_outlink`를 따라 실제 그림 비교 — 링크 유무만 바뀌고 그림이 같으면
  차이를 내지 않는다), UOL·벡터·볼록·소리·이미지(크기·체크섬) 값 비교.
* `CompareSource` 트레이트(GAT): 컨테이너 트리(`DocumentPair`)와 이미지 내부(`ImageSource`)를
  같은 엔진으로 비교한다. 이미지 안쪽은 리포트가 "바뀐 이미지"만 열어 비교한다(원본 `CompareImg`).

### PNG 비교 3단계 (CMP-02)

`PngComparison::{SizeOnly, SizeAndDataLength, Pixel}`. 픽셀 모드는 폭·높이·포맷·배율이 같아야 하고
`WzImage::canvas_pixels`(zlib 해제 원시 바이트, 다중 페이지는 이어 붙임)를 바이트 비교한다.
원본처럼 **페이지 수는 보지 않는다**(KMST가 모든 PNG의 `pages`를 1로 쓴다).

### HTML 리포트 (CMP-03 · CMP-04)

`crates/wcr-core/src/compare/report.rs` — `EasyComparer.OutputFile`·`CompareImg`·`OutputImg`·
`OutputNodeValue`·`CreateStyleSheet` 이식.

* `index.html` → `<종류>.html`(머리말 표 + `m_*`/`a_*` 앵커 목차 + 이미지별 노드 표) → `style.css`
* `-OutputPng`: `<종류>_files/*.png`·`*.mp3`, 이름은 경로의 구분자를 `.`로(`_new`/`_old`),
  `_Canvas`는 하위 폴더, `HashPngFileName`은 **MD5 32자**(원본과 같은 이름), 255자를 넘으면 자동 해시
* `OutputAddedImg`/`OutputRemovedImg`: 추가·제거 이미지의 전체 노드 표
* 색상표 기본값은 원본 `CustomCSSConfig.Default` 9색, `CustomCSS`는 style.css 뒤에 덧붙인다
* 앱은 **백그라운드 워커**로 만들어 진행률·취소를 보여 준다(이미지 수백 개에서 창이 멈추지 않게).

### XML 덤프 (EXP-01)

`crates/wcr-core/src/export/xml.rs` — `Wz_Node.DumpAsXml(writer, filterTags)` 이식.
태그는 값의 .NET 형식 이름 소문자(`dir`·`png`·`uol`·`vector`·`sound`·`convex`·`rawdata`·`video`·
`int16`·`int32`·`uint32`·`int64`·`boolean`·`single`·`double`·`string`), `png`는
`width/height/format/scale/pages`와 페이지별 base64(`value`·`value2`…), `filterTags`는 자식까지 거른다.
뷰어 `XML로 저장`이 선택한 이미지(또는 이미지 안 노드)를 내보낸다.

### GIF/APNG (EXP-03)

원본은 GDI+·`libapng.dll`·`libgif.dll`·`ImageManipulation.OctreeQuantizer`에 기댄다. 여기서는 직접 쓴다.

* `export::gif`: GIF89a, 프레임별 256색 로컬 팔레트 + **중앙값 분할 양자화**(255색 이하면 원색 그대로,
  결정적), NETSCAPE2.0 무한 반복, 처분 2·1비트 알파·1/100초 지연, LZW 코드 폭 9→12
* `export::apng`: IHDR·acTL·fcTL·IDAT·fdAT·IEND, 알파 보존, 지연 `num/den`(1/1000 또는 1/100)
* 뷰어 `GIF로 저장`/`APNG로 저장`: `stand/0`,`stand/1`,… 프레임을 `origin`·`delay`로 공통 기준점에
  합성해 내보낸다(합성 픽스처의 `0/canvas` 모양도 받는다).

### 앱

* **비교 탭이 실제 문서 두 벌을 연다** — A(구버전) 경로/폴더/`.ms`를 골라 지금 문서와 비교한다.
  예전에는 `fixture::demo_tree()` 두 개를 비교하는 데모였다(이슈가 지목한 첫 결함).
* 옵션: PNG 비교 3단계, 링크 해석, 하위 `.wz` 무시, 최상위 이름 스킵, 리포트 옵션(PNG·추가/제거 덤프·
  이름 해시·추가 CSS), 차이 목록 종류/경로 필터.
* EasyComparer: A·B 카드를 고정할 때 함께 그려 `A|B 나란히 PNG 저장`(원본 `SaveTooltip`의 "구 | 신").

## 근거 C# 파일

* `Comparer/WzFileComparer.cs`(714) · `WzPngComparison.cs` · `CompareDifference.cs` · `DifferenceType.cs`
* `Comparer/EasyComparer.cs`(2,187): `OutputFile`·`CompareImg`·`OutputImg`·`OutputNodeValue`·
  `CreateStyleSheet`·`MD5Hash`·`ToHexString`
* `WzComparerR2.WzLib/Wz_Node.cs` `DumpAsXml`(635~750), `Common/Wz_NodeExtension2.cs`(`GetLinkedSourceNode`)
* `Common/Encoders/BuildInGifEncoder.cs`·`BuildInApngEncoder.cs`·`GifEncoder.cs`, `Common/Gif*.cs`
* `Config/CustomCSSConfig.cs`(색 기본값), `FrmPatcher.cs:560`(ColorTable 순서)

## 골든 (`cargo xtask verify-golden --update` → 64개 엔트리)

* `golden/compare/tree_diff.txt` — 컨테이너 차이 순서·분류
* `golden/compare/inner_image_diff.txt` — 중복 이름·값·캔버스
* `golden/compare/report_index.html` · `report_page.html` · `report_style.css` — 리포트 문서 전체
* `golden/export/xml_dump.xml` — 태그·속성·base64·convex·uol

## 검증

로컬은 2코어 + `cc` 심(shim) 링크 제약으로 `wcr-app` 테스트 바이너리 링크가 300초를 넘겨,
`CARGO_PROFILE_TEST_DEBUG=0 CARGO_PROFILE_DEV_DEBUG=0`으로 돌렸다(디버그 정보만 끔). 최종 3-OS CI가
기본 프로파일로 같은 테스트를 돈다.

* `cargo fmt --all --check` — 통과
* `cargo clippy --workspace --all-targets -- -D warnings`(ALSA가 없는 환경이라
  `--no-default-features --features wcr-render/gpu`) — 통과
* `cargo test --workspace`(같은 플래그) — 41개 테스트 바이너리 전부 ok
  (`compare_export` 5건: 두 문서 비교·픽셀 모드·리포트 폴더의 index/Cap.html/PNG 시그니처·XML·GIF/APNG)
* `cargo xtask verify-arch` — 통과, `cargo xtask verify-golden` — 64개 일치
* `cargo doc --workspace --no-deps` + `RUSTDOCFLAGS=-D warnings` — 통과
* `cargo xtask verify-ui` 대상에 `compare_export` 등록

### 실데이터(`/workspace/wz-real`)

* `Character/Cap/Cap.wz`(3,189 이미지) 자기 비교: 차이 0 · 6ms — 거짓 차이 없음
* `MobMs/Mob_00000.ms` `0100120.img/stand`: GIF/APNG 4프레임, 지연 210ms×4 (APNG를 우리 디코더로 되읽음)
* `Item/Etc/Etc.wz` ↔ `Item/Special/Special.wz` 추가/제거 덤프 리포트: **실제 캔버스 PNG 12,381개**,
  경고 0건, 3.2초
* `Character/Cap/Cap.wz`의 `01000000.img` XML 덤프 17,565바이트(`dir`·`png`·base64 포함)

### 독립 디코더 확인(인코더)

* **PIL 13.0**: GIF — 프레임 3 · 지연 100/250/1000ms · 루프 0 · 투명 픽셀 `(0,0,0,0)` 유지,
  APNG — 3프레임 · 지연 100/250/1000ms · 픽셀 완전 일치(무손실)
* **ffmpeg**: GIF `nb_frames=3`, `duration=1.35`

## 원본과 다른 점 (의도)

* 중복 이름: 나타난 순서 짝짓기(원본은 정렬 순서 의존 + TODO).
* `byte[]` 값: 내용 비교(원본 `object.Equals`는 참조 비교라 항상 다름).
* 경로 구분자 `/`, XML 줄바꿈 `\n`, XML `byte[]` 태그는 `byte_array`(원본 태그는 XML 이름이 될 수 없다).
* 리포트는 파일을 직접 쓰지 않고 `ReportFile` 목록을 돌려주며, 한 번에 훑은 차이를 이미지별로 묶는다.
* GIF/APNG는 네이티브 대신 자체 인코더(양자화 결과는 원본 옥트리와 다를 수 있다 — 팔레트 차이 허용).

## 남은 위험

* **리포트 안의 타입별 툴팁 이미지**(원본 `SaveGearTooltip`/`SaveItemTooltip` …)는 아직 없다.
  카드 생성이 문서·폰트(`CharaSimState`)에 묶여 있어 리포트 워커로 옮기지 않았다. 같은 목적의
  좌우 합성은 EasyComparer 탭의 `A|B 나란히 PNG 저장`으로 확인할 수 있다.
* MP4/FFmpeg 경로는 없다(원본 `FFmpegEncoder`).
* HTML `index.html` 행은 항상 `<페이지>.wz`로 링크 이름을 쓴다(문서 종류와 무관).
* 픽셀 비교는 페이지가 2장 이상인 캔버스에서 **이어 붙인 바이트 전체**를 비교한다(원본은 첫 페이지).
* 비교는 컨테이너 수준에서 이미지를 크기·체크섬으로만 본다 — 이미지 내용 차이는 리포트/이미지 내부
  비교에서만 드러난다(원본과 같다).

## 판정자

작성자와 다른 에이전트의 `/interrogate` 교차 리뷰를 받은 뒤 머지한다(작성: Claude 서브에이전트, 2026-12-08).
