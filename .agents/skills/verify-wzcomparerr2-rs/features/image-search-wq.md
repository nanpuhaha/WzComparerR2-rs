# 이미지 내부 검색(SRCH-02)과 `.wq` 조건

열지 않은 `.img` 안쪽까지 **백그라운드 스레드**로 훑어 이름·값·숫자 범위·깊이로 찾고,
결과를 누르면 트리로 점프한다. 조건과 결과를 파일로 남긴다.

## Sub-features

- **조건 6종** — 포함/시작/끝/같음/와일드카드/정규식(Pike VM, 역참조·룩어라운드는 문법 오류).
- **값 종류 필터**(8종)·**숫자 범위**·**최대 깊이**·**결과 상한**(기본 50,000)·**이미지 내부 포함**.
- **진행률·취소** — `검색 중 N/M`, `취소` 버튼.
- **결과 점프** — 결과 행을 누르면 조상을 펼치고 이미지를 먼저 연다.
- **내보내기** — `TXT 내보내기`/`JSON 내보내기`/`XML 내보내기`(같은 초에 두 번 해도 덮어쓰지 않는다).
- **조건 저장/불러오기** — `.wq`(`key=value`, 예 `name_text=name`, `number_min=3`, `max_depth=4`, `limit=1234`).

## How to get to it (user POV)

1. 문서를 연다(검색 탭은 왼쪽 트리 아래 `검색` 탭).
2. `이름`에 `name`을 넣고 `이미지 내부 포함`을 켠 뒤 `검색 실행`을 누른다.
3. 진행 줄이 `검색 중 12/48` → `완료: 3건 · 노드 210개 · 이미지 48개 · 12ms`로 바뀐다.
4. 결과 행(`Mob.img/name`)을 누르면 트리에서 그 노드가 선택되고 조상이 펼쳐진다.
5. `조건 파일` 칸에 경로를 넣고 `조건 저장`/`조건 불러오기`, `TXT 내보내기`로 결과를 남긴다.

## Driving it with egui_kittest

```bash
cargo test -p wcr-app --test ui_smoke search_tab_finds_nodes_inside_unopened_images -- --nocapture
cargo test -p wcr-app --test ui_smoke clicking_a_search_result_jumps_and_expands_the_tree -- --nocapture
cargo test -p wcr-app --test ui_smoke search_tab_exports_results_and_saves_conditions -- --nocapture

# 숫자 범위만으로 시작, 상한/잘림, 필터 뒤 점프, 같은 초 내보내기
cargo test -p wcr-app --test stage2_regressions -- --nocapture

# 실데이터(있을 때만): String.wz 1,368ms · QuestData.wz 처리량
WCR_REAL_WZ_DIR=/workspace/wz-real cargo test -p wcr-app --test real_wz_ui real_search -- --nocapture
```

```rust
let mut harness = Harness::builder()
    .with_size(egui::vec2(1000.0, 900.0))
    .allow_missing_glyphs()
    .build_ui_state(|ui, state: &mut AppState| wcr_app::tabs::search::show(ui, state), state);

harness.get_by_label("검색 실행").click();
harness.run();
while harness.state().search.is_running() {          // 워커 스레드가 끝날 때까지
    std::thread::sleep(std::time::Duration::from_millis(10));
    harness.run();
}
assert!(harness.state().search.results.iter().any(|hit| hit.name_path == "Mob.img/name"));
```

## Gotchas

- **검색은 워커 스레드다.** 클릭 직후 결과를 읽으면 비어 있다. `search.is_running()`이 false가 될 때까지
  `poll()`(테스트에서는 `harness.run()`)을 돌린다. 상한(20~30초)을 두고, 넘으면 `cancel()`.
- **결과 행 라벨은 `name_path`**다(`Mob.img/name`). 중복 이름은 `[색인]`이 아니라 경로로 구분된다.
- **조건이 하나도 없으면 거부한다**(모든 노드가 결과가 되는 사고 방지). 숫자 범위만 있어도 시작한다.
- **결과 수가 상한과 정확히 같으면 "잘림"이 아니다** — 실제로 버린 항목이 있을 때만 표시한다.
- **점프는 트리 필터를 푼다.** 필터가 대상을 가리고 있으면 `locate_jump`가 필터를 비우고 상태 줄에
  `검색 결과로 이동 — 트리 필터를 풀었다: …`를 남긴다. 못 찾으면 `찾지 못했다`를 남기고 대기를 비운다.
- **내보내기 파일 이름은 같은 초에 두 번 해도 겹치지 않는다**(접미사가 붙는다). 파일 수로 단언한다.
- 실데이터 테스트는 `WCR_REAL_WZ_DIR`가 없으면 **아무 것도 하지 않고 반환**한다. 초록불을 "실데이터 확인"으로
  읽지 않는다.
