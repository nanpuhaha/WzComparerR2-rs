---
name: verify-wzcomparerr2-rs
description: "WzComparerR2 Rust(egui) 데스크톱 앱의 동작을 사용자가 하는 그대로 구동해 증명하는 절차 — 트리 펼치기, 문서 열기, 이미지 내부 검색, PNG/WAV 내보내기, 사운드 재생. UI·파서·내보내기를 건드렸거나 '화면에서 실제로 되는지 증명해 달라'는 요청일 때 읽는다."
---

# WzComparerR2 Rust 검증 스킬

이 저장소의 앱은 **egui/eframe 데스크톱 GUI**이고, 화면은 `egui_kittest` + AccessKit으로
**창 없이** 구동한다. 그래서 검증은 "테스트가 통과했다"가 아니라 **사용자가 누르는 순서를 실행하고,
그 결과 상태·파일·상태 줄을 증거로 남겼다**는 뜻이다.

이 문서는 처음 보는 에이전트가 읽는다. 명령은 전부 이 저장소에서 실제로 도는 것이고,
셀렉터는 `crates/wcr-app/src/`의 실제 라벨이다.

---

## Launch

### 1) 실제 창(사람이 보는 확인)

```bash
cargo build -p wcr-app        # 먼저 빌드가 되는지 본다
cargo run -p wcr-app          # 데스크톱 세션(X11/Wayland/macOS/Windows)에서만 뜬다
```

준비된 상태 판정: 툴바에 `문서 없음`(문서를 안 열었을 때) 또는 열린 문서 이름이 보이고,
상태 줄이 `문서를 열지 않았습니다 — 위 경로 칸에 .wz·.ms 파일이나 폴더를 넣고 '열기'를 누르세요.`
또는 `... 열림 — ... · 트리 노드 N개`다.

> 원격/CI처럼 디스플레이가 없으면 `cargo run`은 `winit` 오류(`neither WAYLAND_DISPLAY nor
> WAYLAND_SOCKET nor DISPLAY is set`)로 끝난다. 그때는 아래 헤드리스 경로만 쓴다. 이 실패는
> 앱의 결함이 아니다.

### 2) 헤드리스(에이전트 기본 경로)

```bash
cargo test -p wcr-app --test ui_smoke -- --nocapture
```

`tests/ui_smoke.rs`가 앱 전체(메뉴·툴바·도킹·상태 줄)를 프로세스 안에서 띄운다.
**준비 판정**은 `dock_layout_exposes_named_panels` 통과다 — 접근성 트리에 `WZ 트리`·`뷰어`·
`프로퍼티`·`비교` 네 패널이 있다는 뜻이다.

### 4) 한 번에 전부: `cargo xtask gate`

```bash
cargo xtask gate     # verify-arch → fmt → clippy(-D warnings) → test → doc(-D warnings) → golden
```

완료의 정의다(AGENTS.md §2.4). 출력 전체를 증거로 남긴다 — 마지막 줄이 `== gate PASS ==`여야 한다.
처음 돌리면 의존성 빌드로 수 분, 캐시가 있으면 1~2분이다.

### 3) 데이터 격리(사용자 상태를 건드리지 않는다)

| 대상 | 검증에서 쓰는 것 | 실제 사용자 것 |
|---|---|---|
| 설정 파일(`settings.txt`: 최근 문서·창 크기·패널 비율·볼륨) | `WcrApp::demo()`, `AppState::empty()`, `WcrApp::with_settings_path(임시경로)` | OS 설정 폴더(`Settings::default_path()`) |
| 내보내기 폴더 | `state.export_dir = 임시폴더` | `%TEMP%/wcr-export` 기본값 |
| 게임 자산 | `wcr_wz::testkit` 합성 픽스처(임시 폴더에 씀) 또는 `WCR_REAL_WZ_DIR`(저장소 밖) | 저장소에 커밋하지 않는다 |

`WcrApp::demo()`는 설정 파일을 **읽지도 쓰지도 않는다**(`settings_path: None`).
GUI 한 인스턴스는 설정 파일 하나를 공유하므로, 두 창을 동시에 띄워 "같은 화면"을 가정하지 않는다.
헤드리스 테스트는 프로세스마다 임시 폴더(`wcr-ui-*`, `wcr-stage2-*`)를 따로 쓴다.

---

## Doctor (읽기 전용, 30초)

무엇이든 이상하면 먼저 이 네 줄을 본다. 상태를 바꾸지 않는다.

```bash
cargo xtask verify-arch        # 크레이트 경계(매니페스트 + use 경로)
cargo xtask verify-golden      # 골든 체크섬(`--update` 없이)
git status --porcelain         # 작업 트리가 깨끗한가(내 변경 외 파일이 없는가)
git ls-files '*.wz' '*.ms' | wc -l   # 0 — 게임 자산이 추적되면 안 된다(AGENTS.md §2.5)
```

`cargo xtask gate`(fmt·clippy·test·arch·golden)는 Doctor가 아니라 **최종 판정**이다.
빌드 캐시가 식어 있으면 수 분 걸린다.

---

## Drive — 실제 사용자 흐름 구동

셀렉터는 전부 접근성 라벨이다. `harness.get_by_label("...")` 로 찾고, 클릭 뒤 `harness.run()`으로
프레임을 돌린다(클릭은 다음 프레임에 처리된다).

### 이미 있는 여정(그대로 실행)

```bash
# 트리: 이미지 행 펼치기 → 안쪽 노드가 보인다
cargo test -p wcr-app --test ui_smoke expanding_image_node_reveals_inner_nodes -- --nocapture

# 문서 열기(경로 칸) → 상태 줄 "열림"
cargo test -p wcr-app --test ui_smoke opening_document_from_path_field_replaces_start_screen -- --nocapture

# 캔버스 선택 → 미리보기 치수 라벨
cargo test -p wcr-app --test ui_smoke canvas_selection_builds_texture_and_shows_dimensions -- --nocapture

# PNG 내보내기 → 파일 시그니처·IHDR 확인
cargo test -p wcr-app --test ui_smoke png_export_writes_a_valid_file_from_the_viewer -- --nocapture

# 이미지 내부 검색 → 결과 점프
cargo test -p wcr-app --test ui_smoke clicking_a_search_result_jumps_and_expands_the_tree -- --nocapture

# 2단계 리뷰 회귀(접기·모두 펼치기·점프·내보내기)
cargo test -p wcr-app --test stage2_regressions -- --nocapture

# CharaSim 탭: 스킬 카드와 레벨 입력(접근성 이름·역할 SpinButton·0레벨)
cargo test -p wcr-app --test charsim_ui -- --nocapture

# CharaSim 사용자 경로(장비·아이템·몹·NPC·세트·`_inlink` 아이콘)
cargo test -p wcr-app --test charsim_slice2 -- --nocapture

# 실제 CharaSim 세트(저장소 밖, 있을 때만 — 캐릭터·아이템 카드 **샘플**: `WCR_REAL_WZ_IMAGE_LIMIT`
# 기본값 3으로 세트당 이미지 수를 줄인다. `#[ignore]`가 붙은 테스트라 `--ignored` 없이는 실행되지 않는다.)
WCR_REAL_WZ_DIR=/workspace/wz-real cargo test -p wcr-app --test real_wz_charsim -- --ignored --nocapture

# 실제 WZ 세트(저장소 밖, 있을 때만)
WCR_REAL_WZ_DIR=/workspace/wz-real cargo test -p wcr-app --test real_wz_ui -- --nocapture
```

`WCR_REAL_WZ_IMAGE_LIMIT`(기본 3)로 세트당 여는 이미지 수를 줄인다. 실데이터 테스트는
`WCR_REAL_WZ_DIR`가 없으면 **즉시 반환**하므로, 통과를 "실데이터 확인"으로 읽지 않는다.

### 새 흐름을 구동하는 최소 코드

`crates/wcr-app/tests/`에 테스트를 하나 더한다(게임 자산 없이).

```rust
use egui_kittest::Harness;
use kittest::Queryable as _;

let mut app = wcr_app::WcrApp::demo();
app.open_path(&path).expect("합성 픽스처 열기");     // path: 임시 폴더의 String.wz

let mut harness = Harness::builder()
    .with_size(egui::vec2(1400.0, 1200.0))
    .allow_missing_glyphs()          // 테스트 환경엔 한글 글리프가 없다
    .with_accessibility_check(false) // egui_dock 내부 위젯(우리 코드 아님)만 예외
    .build_ui_state(|ui, app: &mut wcr_app::WcrApp| app.ui_all(ui), app);

harness.run();
harness.get_by_label("Mob.img 펼치기").click();   // 사용자가 누르는 그 버튼
harness.run();
assert!(harness.query_by_label("name").is_some());
assert!(harness.state().status().contains("열림"));
```

우리 패널만 띄울 때는 접근성 검사를 **켠 채로** `harness.unnamed_widgets()`가 비었는지 확인한다
(`ui_smoke.rs`의 `wz_tree_panel_has_no_unnamed_inputs`).

### 라벨 표(실제 문자열)

| 어디 | 라벨 |
|---|---|
| 툴바 | `파일 열기…`, `폴더 열기…`, `열 파일 경로`(경로 칸), `열기`, `다시 열기`, `비교 실행`(🔁) |
| 트리 탭 | `WZ 트리`, `노드 이름 검색`(필터), `모두 펼치기`, `모두 접기`, 행 토글 `"<이름> 펼치기"` / `"<이름> 접기"`, 행 이름(중복은 `dup [0]`), 배지 `이미지`·`canvas`·`sound`·`uol`·`string` |
| 상태 줄·트리 위 | `행 N개 · 평탄화 M회`, `이미지 캐시 N개 / …`, `패키지 경고 N건` |
| 프로퍼티 | `프로퍼티`, `내부 노드 열기` |
| 뷰어 | `경로: …`, `값: …`, `캔버스 W × H · 표시 ×N`, `PNG로 저장`, `사운드 내보내기`, `재생`, `일시정지`, `정지`, `볼륨`, `UOL: "…"`, `해석: …`, `대상: …`, `대상 값: …`, `XML로 저장`(이미지 안 노드), `GIF로 저장`·`APNG로 저장`(프레임 2장 이상) |
| 검색 탭 | `검색 실행`, `취소`, `조건 저장`, `조건 불러오기`, `TXT 내보내기`, `JSON 내보내기`, `XML 내보내기`, `이전 페이지`, `다음 페이지`, 진행 줄 `완료: N건 · 노드 … · 이미지 … · Nms` |
| CharaSim 탭 | `CharaSim`, `스킬 레벨`(라벨)·`스킬 레벨 입력`(DragValue 접근성 이름, 역할 SpinButton), `이름: …`, `PNG로 저장`, `저장 폴더: …`, `카드 텍스트로 보기`, 미리보기 그림 `CharaSim 툴팁 미리보기 W×H`, 빈 화면 안내 `왼쪽 트리에서 장비(예: 01002000.img)나 아이템(예: 02000000.img)을 선택하세요.`, 사전 로딩 `문자열 사전(String.wz)을 읽는 중…`·`문자열 사전: <경로>` |
| CharaSim 카탈로그 | `이름으로 장비·아이템·스킬·몹·NPC를 찾는다(문자열 사전 기준).`, `종류`(라벨)·`카탈로그 종류`(ComboBox), `이름`(라벨)·`카탈로그 이름 필터`(TextInput), `문자열 사전을 읽는 중…`, `찾는 항목이 없다.`, 결과 행(선택하면 CharaSim 탭으로 이동) |
| EasyComparer | `A(구버전)를 고정한 뒤 다른 노드를 골라 B(신버전)로 고정하면 차이를 보여 준다.`, `A(구버전)로 고정`, `B(신버전)로 고정`, `A ↔ B`, `비교 비우기`, `비교 PNG 저장`, `A\|B 나란히 PNG 저장`, `차이 목록`, `A와 B를 모두 고정하면 차이가 나온다.`, `차이가 없다 — 완전히 같은 모델이다.` |
| 비교 탭(CMP) | `A(구버전)` 경로 칸·`A 열기`·`A 비우기`, `옵션`(PNG 비교 ComboBox·`PNG 링크(_inlink/_outlink) 해석`·`하위 .wz 파일 무시`·리포트 체크박스·`추가 CSS`·최상위 이름 체크), `차이 계산`, `경로 검색`, `변경`/`추가`/`제거` 체크박스, `HTML 리포트 내보내기`, `취소`, 진행 줄 `이미지 N/M`, `마지막 리포트: …` |
| Batch(일괄 내보내기) | `일괄 내보내기`, `내보내기 시작`, `취소`, `종류`(라벨)·`내보낼 종류`(ComboBox), `폴더(접두)`(라벨)·`내보낼 폴더 접두`(TextInput), `최대 카드 수`(라벨)·`최대 카드 수 입력`(SpinButton), `저장 폴더`, 진행 줄 `처리 N/M · 저장 N · 오류 N`, `마지막 작업: 처리 N/M · 저장 N · 오류 N`, 오류 줄 `오류 N건(최대 M건 표시)` + 오류 목록, 상태 문구 |
| MapRender 탭 | `MapRender`, `맞춤`, `확대`, `축소`, `옵션`, `단축키`, `채팅`, `PNG 저장`, `시간 초기화`, `해상도`(ComboBox), 레이어 체크박스 `배경`·`앞배경`·`오브젝트`·`타일`·`몹/NPC`·`몹`·`NPC`·`리액터`·`포탈 표시`·`발판 표시`·`사다리 표시`·`지도 경계`·`파티클 표시`·`조명 표시`·`미니맵`·`라이트맵`·`물 효과`, `시뮬레이션`·`AI 한 스텝`·`AI 초기화`·`몹 AI 표시`, `스파인`·`배경`(ComboBox)·`애니메이션`(ComboBox)·`선택 해제`, `캡처`·`현재 화면 PNG`·`전체 맵 PNG`, `미리보기`·`미리보기 스프라이트 키`(TextInput)·`미리보기 지우기`·`미리보기 모두 지우기`, 채팅 `채팅 입력`(TextInput)·`보내기`, 빈 화면 안내 `왼쪽 트리에서 맵 이미지(예: Map/Map1/100000000.img)를 선택하세요.` |
| 월드맵 탭 | `월드맵`(제목)·`월드맵`(ComboBox), 본체 그림 `월드맵 <이름> 미리보기`(Image — 스팟은 그림 위 좌표 클릭이라 위젯 라벨이 없다) |
| 시작 화면 | `최근: <경로>`, `최근 문서 비우기` |

---

## Evidence — 무엇을 남기면 증거인가

기본 위치: **`.verify-evidence/<YYYY-MM-DDTHHMMSSZ>/`**(저장소 루트, `.gitignore`에 있다).
`target/`·임시 폴더와 달리 **cleanup 뒤에도 남는다**.

남길 것:

1. `gate.log` — `cargo xtask gate` 전체 출력의 마지막 `== gate PASS ==`까지.
2. `<여정>.log` — 실행한 테스트의 `--nocapture` 출력(어떤 라벨을 눌렀고 무엇을 단언했는지).
3. **결과 파일** — 내보낸 산출물을 증거 폴더로 복사하고 지문을 남긴다.
   - PNG: `89 50 4E 47 0D 0A 1A 0A` + `IHDR` + 폭·높이(픽스처 아이콘은 8×8).
   - WAV: `RIFF`로 시작(`Sound_DX8` PCM은 44바이트 헤더를 합성).
   - 검색 내보내기: `.txt`/`.json`/`.xml` + 조건 파일 `.wq`(`key=value`, 예 `name_text=name`).
   - 지문: `sha256sum <파일>`(macOS `shasum -a 256`, Windows `certutil -hashfile <파일> SHA256`).
4. 상태 줄 문장 — 사용자가 보는 문장 그대로(`열림`, `선택: Mob.img/name`, `PNG를 저장했다: …`).

증거의 기준: **누른 동작 + 그 결과 화면/상태 + 부작용(파일)** 셋이 같이 있어야 한다.
내부 setter나 테스트 전용 지름길로 상태만 바꾼 것은 증거가 아니다. 마지막 화면만 찍는 것도 아니다.
옛 동작을 한 번 재현해 실패를 보였다면 그 로그도 같이 남긴다(무엇이 문제였는지가 증거다).

### 산출물까지 남기는 도우미(수동 실행)

`crates/wcr-app/tests/evidence_capture.rs`가 트리 펼치기 → 캔버스 선택 → `PNG로 저장` →
사운드 `사운드 내보내기`를 실제 위젯으로 누르고, 상태·행 목록·PNG/WAV·헤더 확인을 증거 폴더에 쓴다.
게이트에서는 `#[ignore]`라 돌지 않는다.

```bash
WCR_EVIDENCE_DIR=.verify-evidence/$(date -u +%Y%m%dT%H%M%SZ) \
  cargo test -p wcr-app --test evidence_capture -- --ignored --nocapture
```

상대 경로는 **저장소 루트** 기준이다(`cargo test`의 작업 폴더는 크레이트다).
남기는 파일: `state.txt`(상태 줄 문장 그대로), `tree_rows.txt`(평탄화된 행), `export/*.png`·`*.wav`,
`checks.txt`(PNG 시그니처·IHDR, WAV `RIFF`, 바이트 수). 실행 뒤 지문을 같이 적는다:
`sha256sum .verify-evidence/<ts>/export/*`(macOS `shasum -a 256`, Windows `certutil -hashfile <파일> SHA256`).

---

## Cleanup

```bash
# 1) 이 실행이 만든 임시 폴더만 지운다(테스트 픽스처 이름이 wcr-*로 고정되어 있다)
TMP="${TMPDIR:-/tmp}"
rm -rf "$TMP"/wcr-ui-* "$TMP"/wcr-stage2-* "$TMP"/wcr-formal-* \
       "$TMP"/wcr-testkit-* "$TMP"/wcr-evidence-* 2>/dev/null

# 2) GUI를 직접 띄웠으면 그 창을 닫는다(내가 시작한 PID만; 이름으로 kill 금지)
#    kill "$APP_PID"
```

PowerShell(Windows)에서는 같은 일을 한다:

```powershell
Remove-Item "$env:TEMP\wcr-ui-*","$env:TEMP\wcr-stage2-*","$env:TEMP\wcr-formal-*","$env:TEMP\wcr-evidence-*" -Recurse -ErrorAction SilentlyContinue
```

지우지 않는 것: `.verify-evidence/`(증거), `target/`(cargo 소유 — 지우면 다음 빌드가 몇 분 느려진다),
`WCR_REAL_WZ_DIR`의 실제 세트.
실패한 시도도 cleanup을 먼저 하고, 증거만 남긴다.

---

## 유지보수

앱이 바뀌어 이 지도가 낡으면 `/maintain-verification-skill`로 `features/`를 갱신한다.
여정이 실패하면 **여정을 약화시키지 말고** 그 이유를 해당 기능의 `Gotchas`에 적는다.

기능별 지도: [`features/README.md`](features/README.md)
