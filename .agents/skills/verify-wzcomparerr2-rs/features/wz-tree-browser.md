# WZ 트리 브라우저

거대한 WZ 트리를 평탄화 캐시 + 가상화로 그린다. 실측 `Mob_00000.ms` 3,611,549노드,
`QuestData.wz` 이미지 1.9만 개에서도 스크롤이 버틴다.

## Sub-features

- **펼치기/접기** — 행의 `▶`/`▼` 토글. 이미지 행을 펼치면 그 `.img`를 연다(지연 열기).
- **이름 검색(필터)** — `노드 이름 검색` 칸, 대소문자 무시, 이름과 **문자열 값**을 함께 본다.
- **모두 펼치기 / 모두 접기** — 컨테이너(디렉터리)만 펼친다. 이미지는 펼칠 때 연다(ADR 0012).
- **중복 이름 구분** — 같은 이름 형제는 `dup [0]`, `dup [3]`처럼 색인을 붙이고 경로로 구분한다.
- **가상화** — 뷰포트에 걸친 행만 접근성 트리에 올라간다.
- **패키지 경고·항목별 오류** — 깨진 이미지는 그 행에만 `⚠ 이미지 오류`(빨강)가 붙는다.

## How to get to it (user POV)

1. 문서를 연다(트리 루트가 선택되고 최상위 항목이 바로 보인다).
2. `Mob.img` 옆 `▶`(라벨 `Mob.img 펼치기`)를 누르면 안쪽 노드(`name`, `icon`, `dup [0]`, `dup [3]` …)가 나온다.
3. 같은 버튼(`Mob.img 접기`)을 다시 누르면 자식 행이 사라진다.
4. 트리 위 `모두 펼치기`를 누르면 디렉터리가 전부 펼쳐지고, 상태 줄에
   `트리를 모두 펼쳤다(컨테이너 N개 — 이미지는 펼칠 때 연다)`가 뜬다.
5. `노드 이름 검색`에 `달팽`을 넣으면 일치하는 하위 트리만 남는다.

## Driving it with egui_kittest

```bash
cargo test -p wcr-app --test ui_smoke expanding_image_node_reveals_inner_nodes -- --nocapture
cargo test -p wcr-app --test ui_smoke duplicate_names_are_selectable_separately -- --nocapture
cargo test -p wcr-app --test ui_smoke filter_hides_nodes_that_do_not_match -- --nocapture

# 2단계 리뷰 회귀: 접기가 캐시를 무효화하는가 / 모두 펼치기가 이미지를 열지 않는가
cargo test -p wcr-app --test stage2_regressions collapsing_through_the_tree_tab_hides_child_rows -- --nocapture
cargo test -p wcr-app --test stage2_regressions expand_all_expands_containers_without_opening_images -- --nocapture

# 실데이터(있을 때만): QuestData.wz 이미지 1.9만 개에서 '모두 펼치기' 프레임
WCR_REAL_WZ_DIR=/workspace/wz-real cargo test -p wcr-app --test real_wz_ui real_quest_data_expand_all_keeps_frames_short -- --nocapture
```

```rust
harness.get_by_label("Mob.img 펼치기").click();
harness.run();
assert!(harness.query_by_label("name").is_some());          // 자식 행이 보인다
harness.get_by_label("Mob.img 접기").click();
harness.run();
assert!(harness.query_by_label("name").is_none());          // 접으면 사라진다
assert!(harness.state().tree.len() < expanded_rows);        // 캐시도 줄었다
```

`모두 펼치기`는 `harness.get_by_label("모두 펼치기").click()` 뒤
`harness.state().image_cache_stats() == Some((0, 0))`(이미지를 열지 않았다)를 함께 본다.

## Gotchas

- **`모두 펼치기`는 이미지를 열지 않는다.** `QuestData.wz`에서 이미지 1.9만 개를 한 프레임에 열어
  **84.3초** 멈췄던 결함의 수정이다(같은 클릭 프레임 73.4ms). 이미지 안쪽을 보고 싶으면 그 행을
  펼치거나(`toggle`) 안쪽 노드를 선택한다. 테스트에서 예전 화면이 필요하면
  `ui_smoke::expand_everything`처럼 이미지 행을 하나씩 펼친다.
- **접기도 캐시를 무효화한다.** `AppState::toggle`은 펼칠 때와 접을 때 모두 `expanded_rev`를 올린다.
  이걸 빼면 접은 뒤에도 자식 행이 남는다(실제로 났던 결함). 회귀는 `stage2_regressions`에 있다.
- **화면 밖 행은 접근성 트리에 없다.** `query_by_label_absent` 대신 `query_by_label(...).is_none()`으로
  확인하고, "가상화가 됐다"는 `query_all_by_label_contains("group0").count() < 50`처럼 **개수**로 단언한다.
- **중복 이름의 라벨은 `이름 [색인]`**이다. 색인은 **부모의 children 안 위치**이고 경로의 `key()`와 같다.
  `get_by_label("dup")`로는 못 찾는다.
- 필터가 켜져 있으면 디렉터리는 자동으로 열린다(검색 결과가 보이도록). 필터 때문에 점프가
  가려지는 문제는 `AppState::locate_jump`가 필터를 푼다.
