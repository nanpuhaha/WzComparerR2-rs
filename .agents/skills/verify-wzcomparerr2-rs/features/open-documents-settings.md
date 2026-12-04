# 문서 열기와 설정

WZ 파일 하나, 폴더 레이아웃(`loadWzAsFolder`), `.ms` 컨테이너를 한 화면에서 열고,
최근 문서와 창·패널·볼륨 설정을 다음 실행에 되살린다.

## Sub-features

- **단일 `.wz` 열기** — PKG1/BMS·KMS·GMS 키 판별, PKG2 KMST1208.
- **폴더 레이아웃 열기** — 최상위 빈 디렉터리를 같은 이름 하위 폴더 세트로 채운다(`Data/Quest` 같은 배포본).
- **`.ms` 컨테이너 열기** — MS v1/v2.
- **최근 문서** — 최대 10개, 중복 제거, 시작 화면 버튼과 파일 메뉴, 비우기.
- **설정 저장/복원** — 최근 문서·창 크기·패널 비율·볼륨·내보내기 폴더·"바뀐 항목만".
- **패키지 경고** — 하위 세트·확장 WZ를 건너뛸 때 트리 위 접이식 항목(`패키지 경고 N건`).

## How to get to it (user POV)

1. 앱을 연다(문서 없음 → 시작 화면 `문서를 열지 않았습니다.`).
2. 툴바에서 `파일 열기…` 또는 `폴더 열기…`를 누르고 대화상자에서 고른 뒤 `이 파일 열기`/`이 폴더 열기`.
   경로를 직접 넣을 때는 `경로` 칸(`열 파일 경로`)에 넣고 `열기`.
3. 열리면 상태 줄이 `String.wz 열림 — WZ 파일 · 트리 노드 N개`가 되고 트리 루트가 선택된다.
4. 최근 문서는 시작 화면의 `최근: <경로>` 버튼이나 `파일 → 최근 문서 (N)`에서 다시 연다.

## Driving it with egui_kittest

```bash
# 전체 스모크(31건 · 수십 초) — 먼저 한 번 돌려 기준선을 잡는다
cargo test -p wcr-app --test ui_smoke -- --nocapture

# 여정 하나만
cargo test -p wcr-app --test ui_smoke opening_document_from_path_field_replaces_start_screen -- --nocapture
cargo test -p wcr-app --test ui_smoke file_dialog_opens_a_wz_from_the_toolbar -- --nocapture
cargo test -p wcr-app --test ui_smoke folder_dialog_opens_a_folder_layout_document -- --nocapture
cargo test -p wcr-app --test ui_smoke settings_are_saved_and_restored_across_restarts -- --nocapture
```

경로 칸으로 여는 흐름(사용자와 같은 순서):

```rust
harness.state_mut().state_mut().open_path_input = path.display().to_string();
harness.get_by_label("열기").click();
harness.run();
assert!(harness.state().status().contains("열림"));
```

대화상자 흐름: `harness.get_by_label("파일 열기…").click()` → `harness.get_by_label("String.wz").click()`
→ `harness.get_by_label("이 파일 열기").click()`.

단언할 것: `harness.state().state().document().is_some()`, `status()`가 `열림`,
`recent()`에 그 경로, 루트 이름이 트리·프로퍼티에 보임.

## Gotchas

- **픽스처 폴더는 그 자체가 폴더 레이아웃이다.** `Fixture::wz()`가 만든 임시 폴더를 폴더로 열면
  `DocumentKind::Folder`가 되고, 그 안의 빈 디렉터리(`Empty`)에 깨진 세트를 넣어야 경고가 생긴다.
- **설정 파일 경로를 주지 않으면 디스크를 안 건드린다.** `WcrApp::demo()`는 `settings_path: None`이다.
  설정 왕복을 검증할 때만 `WcrApp::with_settings_path(&임시경로)`를 쓴다. 실제 사용자 설정
  (`Settings::default_path()`)을 읽거나 쓰지 않는다.
- **열기 실패는 기존 문서를 유지한다.** 없는 경로를 열면 상태 줄만 `열기 실패: …`가 되고 화면은 그대로다.
  "실패했는데 이전 문서가 사라졌다"가 보이면 결함이다.
- **`--test ui_smoke`는 테스트 파일 이름이다.** 여정 하나만 볼 때는 그 뒤에 테스트 이름을 준다
  (`cargo test -p wcr-app --test ui_smoke <테스트 이름> -- --nocapture`).
- 한글 글리프가 없는 환경이라 `allow_missing_glyphs()`가 필요하다. 이걸 빼면 렌더 단계에서 실패한다.
