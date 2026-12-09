# ADR 0008 — 파일/폴더 대화상자·최근 문서·창/패널 상태 저장 (`APP-02`)

- 상태: 채택 (2026-12-03)
- 기능 ID: `APP-02`(옵션/설정 저장), 부수적으로 `APP-01`(셸)의 열기 동선
- 근거 원본: `MainForm.cs`(파일 열기/폴더 열기 메뉴, `HistoryList`), `Config/*`
  (`ConfigManager`, 섹션 속성), `WcR2Config.cs`

## 맥락

첫 슬라이스(ADR 0007)는 문서를 **경로 칸**으로만 열 수 있었다. 원본의 일상 동선은
`파일 → 열기`(파일 대화상자)와 `파일 → 폴더 열기`(폴더 브라우저), 그리고 **최근 문서 목록**이다.
또 원본은 창 크기·레이아웃·옵션을 .NET `System.Configuration` XML(`Setting.config`, 실행 파일 폴더, 섹션 `WcR2`·`WcR2.UIState`·`WcR2.ImageHandler`·`WcR2.CharaSim`·`WcR2.MapRender`·`WcR2.CustomCSS`)로 저장해 다음 실행에서 복원한다.

제약:

* `wcr-app`의 의존성은 `RULES`(xtask/src/arch.rs)의 허용 목록으로 고정되어 있다.
  `rfd`(파일 대화상자), `serde`/`serde_json`(설정 직렬화)는 목록 밖이고, 넣으려면 경계 변경
  커밋 + 리뷰가 필요하다.
* Linux에서 `rfd`는 GTK3(`libgtk-3-dev`, `pkg-config`)나 `xdg-desktop-portal`(D-Bus 세션)을
  요구한다. CI(`ubuntu-latest`)에는 GTK3가 없고, 헤드리스 테스트 세션에는 포털이 없다.
* `egui_kittest`로 **대화상자 클릭 흐름**(폴더 들어가기 → 파일 선택 → 열기)을 검증하고 싶다.
  네이티브 대화상자는 테스트에서 열리지 않는다.
* 설정 파일이 깨져도 앱이 죽으면 안 된다(사용자가 직접 고칠 수 있는 텍스트 파일이다).

## 결정

### D1. 파일/폴더 대화상자는 **앱 안에서** 그린다 (`crates/wcr-app/src/dialog.rs`)

```rust
enum DialogMode { OpenFile, OpenFolder }
struct FileDialog { open, mode, dir, entries: Vec<FileEntry>, selected, typed_path, show_all, error }
fn show(ui, &mut FileDialog) -> DialogAction   // None | Confirm | Cancel
```

* 목록은 `read_dir` 한 단계다. 폴더 먼저, 이름은 대소문자 무시 순.
* 파일 모드 필터: `.wz`/`.ms`(대소문자 무시). "모든 파일 보기"를 켜면 나머지도 보인다.
  폴더 모드: 디렉터리만.
* 클릭: 폴더 → 들어가기, 파일 → 선택(더블클릭은 확인). 확인 버튼은
  `FileDialog::confirm()`이 고른 경로를 돌려주고, 실제 열기는 `AppState::confirm_dialog`가 한다.
* 열기 실패는 **대화상자를 닫지 않고** 그 안에 이유를 보여 준다(경로 오타를 바로 고칠 수 있게).
* 기존 **경로 칸은 그대로 남긴다**(헤드리스 테스트·파워 유저·스크립트).
* `egui_kittest`가 이름으로 찾을 수 있도록 확인 버튼은 도구 모음의 "열기"와 다른
  "이 파일 열기"/"이 폴더 열기"다(접근성 이름 충돌 방지).

**버린 후보**: `rfd` + `xdg-portal`(순수 Rust지만 실행 시 D-Bus 포털 필요 → 헤드리스·CI에서
열리지 않고 테스트 불가), `rfd` + `gtk3`(시스템 라이브러리 추가 설치 필요 → CI 조건 위반).

### D2. 설정은 `key=value` 텍스트로 직접 쓴다 (`crates/wcr-app/src/settings.rs`)

```text
version=1
recent.0=/games/String.wz
layout_left=0.780          # 왼쪽 분할에서 "기존(가운데) 노드"가 차지하는 비율
layout_right=0.720
layout_bottom=0.700
window_width=1400
window_height=900
volume=0.800
only_changes=1
export_dir=/tmp/wcr-export
```

* 저장 위치: `WCR_CONFIG_DIR` > Windows `%APPDATA%\wcr` > macOS
  `~/Library/Application Support/wcr` > `$XDG_CONFIG_HOME/wcr` > `~/.config/wcr` >
  임시 폴더. 파일 이름 `settings.txt`.
* 읽기: 없는 파일·깨진 줄·범위 밖 숫자는 **그 항목만** 기본값으로 되돌린다(패닉 없음).
  비율은 0.15~0.85로 자르고, NaN은 0.5로 본다.
* 쓰기: `settings.txt.tmp`에 쓴 뒤 `rename`(중간에 죽어도 반쯤 쓰인 파일이 남지 않는다).
* 경로 값은 `%`·줄바꿈만 이스케이프한다(`=`는 첫 `=`에서만 나누므로 값에 있어도 된다).
* 최근 문서는 최대 10개, 같은 경로는 맨 앞으로 올린다(중복 없음). 없는 경로도 남겨 두고
  열 때 오류로 알린다(원본 `HistoryList`와 같은 태도 — 사용자가 지울 수 있다).

**버린 후보**: `serde` + RON/JSON(의존성 2개 추가, 사람이 읽기 어려움), 원본 설정 파일 호환
(우리 설정은 8개뿐이라 양방향 호환은 과하다).

> **정정(2026-12-09, seotbeo `d954b1e` 대조)**: 이 ADR의 처음 서술에는 두 가지 오류가 있었다.
> ① 원본 설정은 INI가 아니라 `ConfigManager`가 여는 **XML `Setting.config`**(실행 파일 폴더)이다.
> ② "원본 키가 WinForms 컨트롤 이름에 묶여 있다"는 **일부만 맞다**. `WcR2.UIState`의
> `ribbonExpanded`·`splitterPosition1`·`columnWidth3` 같은 키는 WinForms 레이아웃에 묶여 있어
> 옮길 수 없지만, `WcR2.ImageHandler`(`autoSavePictureFolder`·`gifEncoder`·`backgroundType` 등)·
> `WcR2.CharaSim`·`WcR2.MapRender`는 의미 있는 이름이라 대응시킬 수 있다.
> 그래서 "호환 안 함"이라는 **결정(자체 `key=value`)은 유지**하되, 근거는 "대응 불가"가 아니라
> "우리 설정이 적고 양방향 호환은 과하다"이다. 이관 가져오기는 이슈 #42 결정 1(b)로 별도 처리한다.

### D3. 창·패널 상태는 `DockState`를 직렬화하지 않고 **비율만** 읽어 복원한다

* `capture_layout(&DockState<Tab>)`이 분할 노드의 `fraction`을 읽는다. 노드 저장소는 이진 힙
  배열(`0` 루트, 자식 `2i+1`·`2i+2`)이므로, 각 분할의 하위 트리에 **어떤 탭이 있는지**로
  역할(왼쪽/오른쪽/아래)을 알아낸다. 탭을 드래그해 순서가 바뀌어도 같은 값을 읽는다.
* `default_layout_with(fractions)`가 그 값으로 같은 4분할을 다시 만든다(왕복 테스트 있음).
* 저장 시점: 문서 열기·최근 비우기·볼륨 변경·분할 바를 놓았을 때(포인터 릴리스)·종료
  (`App::on_exit`)·메뉴 종료. 매 프레임 쓰지 않는다.
* 창 크기는 `ViewportCommand::InnerSize`로 첫 프레임에 한 번 적용한다.

## 결과

* 구현: `crates/wcr-app/src/{dialog,settings}.rs`, `app.rs`(도구 모음·메뉴·최근 문서·대화상자·
  레이아웃 캡처·`on_exit`), `state.rs`(최근 문서·설정 저장·대화상자 확인), `tabs/wz_tree.rs`
  시작 화면의 최근 문서 목록.
* 테스트: `dialog` 단위 9건, `settings` 단위 7건, `app` 레이아웃 왕복 1건,
  `egui_kittest` 6건(대화상자로 파일/폴더 열기, 최근 문서 표시·열기·비우기, 설정 왕복,
  대화상자 접근성 이름).
* 남은 위험: 대화상자는 운영체제의 "최근 위치·즐겨찾기·드라이브 목록"을 제공하지 않는다
  (상위 폴더 이동과 경로 직접 입력으로 대신한다). 거대한 폴더(수만 항목)는 가상화 없이
  모두 그리므로 느릴 수 있다(트리 가상화와 같은 후속 과제).
* 다음 단계: 운영체제 대화상자가 필요해지면 `rfd` + `xdg-portal`을 **feature 뒤**에 두고
  기본은 내장 대화상자로 유지하는 방안을 검토한다(경계 변경 커밋 필요).
