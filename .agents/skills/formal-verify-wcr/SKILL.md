---
name: formal-verify-wcr
description: "wcr-app의 문서 이미지 캐시(LRU·pin)와 트리 상태 기계(expanded/expanded_rev·점프)를 길이 k까지 전수 탐색해 불변식을 증명한다. 캐시·펼침·축출·선택·점프 코드(document.rs, state.rs, tree.rs)를 건드렸거나 '어떤 순서로 눌러도 안전한가'를 증명해야 할 때 읽는다."
---

# 정형 검증: 문서 캐시 + 트리 상태 기계

테스트는 **누가 생각해 낸 순서**만 본다. 이 저장소에서는 그 틈으로 실제 결함이 나왔다 —
2단계 적대적 리뷰에서 "접기(toggle)가 `expanded_rev`를 올리지 않아 캐시가 낡은 채로 남는" 버그가
실행으로 재현됐다(`docs/adr/0012`, 커밋 `7fc80a1`). 이 검증은 그 영역에서 **길이 k까지의 모든
명령 시퀀스**를 실제 코드로 실행해, 사람이 상상하지 못한 순서까지 본다.

## 무엇을 검증하나 (커버 기록)

| 코드 | 함수 | 모델에서 보는 것 |
|---|---|---|
| `crates/wcr-app/src/document.rs` | `Document::ensure_open` | 이미지 지연 열기, LRU 시계, 실패 기록, `revision` 증가 |
| `crates/wcr-app/src/document.rs` | `Document::evict_images` | 상한 초과 시 축출 순서, **pin 보호**, `keep` 예외 |
| `crates/wcr-app/src/document.rs` | `Document::set_pinned` / `release_images` / `set_image_budget` | 고정 집합, 고정되지 않은 것만 해제, 상한 변경 즉시 축출 |
| `crates/wcr-app/src/document.rs` | `Document::open_image_keys` / `pinned_keys` / `is_open` / `revision` | 상태를 밖에서 읽는 통로(검증용 접근자) |
| `crates/wcr-app/src/state.rs` | `AppState::toggle` / `expand_all` / `collapse_all` / `select` | 펼침 집합과 `expanded_rev`(세대)의 일치 |
| `crates/wcr-app/src/state.rs` | `AppState::jump_to` / `locate_jump` / `take_jump` | 점프가 행으로 도달하는가, 실패를 알리는가 |
| `crates/wcr-app/src/state.rs` | `AppState::ensure_expanded_images` / `ensure_tree_rows` | 프레임 동기화(pin 갱신, 한 프레임 8개 제한, 캐시 재계산) |
| `crates/wcr-app/src/state.rs` | `AppState::open_path` | 문서 교체의 원자성 — 펼침·검색어·선택·대기 점프·이미지 캐시·평탄화 캐시가 새 문서의 것으로 **전부** 바뀐다 |
| `crates/wcr-app/src/state.rs` | `AppState::filter`(검색어) | 검색어가 바뀌면 평탄화 캐시가 그 검색어로 다시 계산한 것과 같다(캐시 키에 검색어가 들어 있다) |
| `crates/wcr-app/src/document.rs` | `Document::set_pinned`의 축출 | 고정이 풀린 이미지가 남아 상한을 넘으면 그 자리에서 축출한다(모두 접기 직후) |
| `crates/wcr-app/src/tree.rs` | `VisibleTree::ensure` / `rebuild` / `index_of` | 캐시 키(검색어·세대·문서 revision), 평탄화 결과 |

**sync commit: `4f7bcbc`** — 이 커밋에서 위 코드와 모델(`crates/wcr-app/tests/formal_state_model.rs`)이
같이 있고, 깊이 4(`WCR_FORMAL_DEPTH=4`) 탐색(명령 11종 · 시퀀스 16,104 · 단계 62,810)이 PASS하는 것을
확인했다(2026-12-07 `4f7bcbc`, 이슈 #14~#20 전체 병합 및 #18 엄격 상한 검사 `check_budget_bound`·#19 문서 전환 리셋 통합 뒤).
그 뒤 커밋은 이 문서의 `sync commit` 기록만 갱신하며 커버 목록의 코드를 건드리지 않는다.

커버 목록의 파일이 바뀌면 아래 "코드가 바뀌면"을 따른다.

## 도구: 왜 이것인가

외부 도구 없이 **순수 Rust 유한 상태 전수 탐색기**(테스트 안의 DFS)를 썼다.

- 모든 OS에서 `cargo test` 하나로 돈다(개발자·CI 동일). 별도 툴체인·네트워크·라이선스가 없다.
- 결정적이다 — 알파벳 순서가 고정이라 **첫 반례가 항상 같은 시퀀스**로 나온다.
- 모델을 따로 쓰지 않고 **사용자가 누르는 그 함수**를 그대로 부른다. 모델과 코드가 어긋날 자리가 없다.
- TLA+ 같은 모델 검사기는 더 넓은 상태를 다루지만, 이 저장소에는 툴체인 설치·명세 유지 비용이
  더 크다. 여기서 필요한 것은 "이 작은 상태 기계의 인터리빙"이고, 그건 전수 탐색으로 충분히 덮인다.

## 실행

```bash
# 기본: 깊이 3 · 명령 11종 = 시퀀스 1,463개 · 디버그 빌드에서 약 10초
cargo test -p wcr-app --test formal_state_model -- --nocapture

# 더 깊게: 깊이 4 = 시퀀스 16,104개 · 단계 62,810 · 약 2분
WCR_FORMAL_DEPTH=4 cargo test -p wcr-app --test formal_state_model -- --nocapture
```

통과하면 이렇게 찍힌다:

```text
정형 검증 PASS: 깊이 3 · 시퀀스 1463 · 단계 4246 · 10.32s
```

`cargo xtask gate`의 `cargo test --workspace`에 포함되므로, 게이트가 곧 이 검증을 돌린다.
실패하면 `cargo test`가 **반례 시퀀스**를 출력한다(아래 "반례 읽는 법").

## 범위·바운드·가정

- **바운드**: 명령 시퀀스 길이 ≤ 3(기본) 또는 ≤ 4(`WCR_FORMAL_DEPTH`). 시퀀스 수는 `11^k`의 합.
- **명령 11종**: 이미지 0 펼치기/접기, 이미지 1 펼치기/접기, 이미지 2 안쪽 노드 선택,
  이미지 1 안쪽으로 검색 점프, 모두 펼치기, 모두 접기, 캐시 상한 1로 축출, 고정되지 않은 이미지 해제,
  **같은 파일 다시 열기**(`open_path`), **검색어 켜기/끄기**(`filter`), **바이트 상한 0으로 조이기**(`set_image_budget`).
- **픽스처**: `wcr_wz::testkit::many_images_wz_bytes(4)` — 이미지 4개(`dup.img`), 각 이미지에
  `dup`·`itemIcon`. 게임 자산을 쓰지 않는다.
- **프레임 모델**: 명령 하나 뒤에 트리 탭이 매 프레임 하는 일(`ensure_expanded_images` →
  `ensure_tree_rows`)을 한 번 돌린 상태에서 불변식을 본다. 원자 단계는 "사용자 클릭 1회"다.
  캐시 상한 검사는 **명령 직후와 프레임 동기화 뒤 모두** 한다(프레임이 이미지를 열어 상한을 넘길 수 있다).
- **가정**: 단일 스레드(검색 워커 스레드는 모델 밖), 기본 바이트 예산은 무제한(`usize::MAX`,
  `ByteBudget` 명령만 0으로 조인다), 이미지 열기는 성공한다(깨진 이미지는 `stage2`/`ui_smoke`
  테스트가 따로 본다), 실제 렌더·GPU 없음.

## 불변식과, 깨졌을 때 사용자가 보는 것

| # | 불변식 | 사용자가 보는 증상 |
|---|---|---|
| 1 | `set_pinned`가 고정한 이미지는 축출되지 않는다 | 펼쳐 둔 이미지가 접히고 자식 행이 사라진다 |
| 2 | 펼침 집합이 바뀌면 `expanded_rev`가 오르고, 캐시된 행은 같은 입력의 재계산과 같다 | 접은 노드의 자식 행이 화면에 남는다 |
| 3 | 상한을 넘으면 고정되지 않은 것부터 축출하고, 남는 수는 `max(상한, 고정 수)` 이하다 | 상한이 무의미해져 메모리가 터지거나, 고정된 화면이 밀려난다 |
| 4 | 점프는 대상을 행으로 보여 주거나, 못 찾았다고 상태 줄에 남긴다 | 결과를 눌러도 아무 일이 없거나 엉뚱한 행이 선택된다 |
| 5 | 캐시 내용이 바뀌면 `revision`이 오르고, 리비전은 줄지 않는다 | 트리·검색이 낡은 내용을 계속 보여 준다 |
| 6 | 문서를 다시 열면 이전 문서의 펼침·검색어·선택·대기 점프·이미지·행 캐시가 남지 않는다 | 새 문서 화면에 이전 문서의 행·카드·이미지가 남는다 |
| 7 | 캐시는 명령 직후와 프레임 뒤 모두 개수·바이트 상한을 지키고, 넘는 것은 고정된 이미지와 방금 연 하나뿐이다 | 메모리가 상한을 넘거나, 상한을 걸어도 아무것도 축출되지 않는다 |
| 8 | 검색어가 바뀌면 트리 캐시가 그 검색어로 다시 계산한 것과 같다 | 검색어를 바꿔도 예전 행이 그대로 남는다 |

평문으로 한 줄씩:

1. **"펼쳐 둔 이미지는 절대 밀려나지 않는다."** 메모리가 모자라도 화면이 접히면 안 된다.
2. **"접으면 그 자식 행은 즉시 사라진다."** 캐시는 펼침 세대를 보고 다시 만든다.
3. **"상한을 넘으면 안 쓰는 것부터 버린다."** 고정된 것만 남아 상한을 넘는 것은 허용한다.
4. **"검색 결과를 누르면 그 행이 보인다."** 못 보여 주면 그렇다고 말한다.
5. **"내용이 바뀌면 세대가 오른다."** 캐시가 낡은 내용을 붙들지 않는다.
6. **"다시 열면 이전 문서가 남지 않는다."** 펼침·검색어·선택·이미지·행이 한 번에 바뀐다.
7. **"상한은 어느 순간에도 지켜진다."** 프레임이 이미지를 열어도 고정된 것과 방금 연 하나만 넘는다.
8. **"검색어를 바꾸면 행도 바뀐다."** 평탄화 캐시 키에 검색어가 들어 있다.

## 반례 읽는 법

```text
불변식 'pinned 이미지는 축출되지 않는다' 위반 — 고정된 이미지 `dup.img#0`가 열린 채였다가 닫혔다(캐시 {"dup.img#1"})
  반례 시퀀스: [Toggle(0) → Toggle(1) → Budget(1)]
```

- `Toggle(i)` = 루트의 i번째 `dup.img` 행을 누른다(펼치기/접기).
- `Select(i)` = 이미지 i 안쪽 잎(`itemIcon`)을 누른다(조상 펼침 + 이미지 열기).
- `Jump(i)` = 이미지 i 안쪽으로 검색 결과 점프.
- `Budget(n)` = 이미지 캐시 상한을 n개로(축출 즉시).
- `Release` = 고정되지 않은 이미지 놓아주기(검색 워커가 부른다).
- `Reopen` = 같은 파일을 다시 연다(도구 모음 "다시 열기" — `AppState::open_path`).
- `Filter` = 검색어를 켜고 끈다(비었으면 `itemIcon`, 아니면 비운다).
- `ByteBudget` = 바이트 상한을 0으로 조인다(개수 상한은 그대로).

같은 시퀀스를 `stage2_regressions.rs`의 **손 테스트**로 옮기면 그 결함이 회귀로 잠긴다.
시퀀스가 길어 읽기 어려우면 앞에서부터 한 명령씩 재생하며 어느 단계에서 깨지는지 보면 된다
(`replay`가 그 순서로 검사한다).

## 실패를 본 기록 (Able to fail)

이 검사가 **실제로 실패하는지** 확인하려고 제품 코드에 임시 결함을 넣고 돌린 뒤 원복했다.
결함은 커밋하지 않았다.

| 주입한 결함 | 결과(반례) | 걸린 불변식 |
|---|---|---|
| `AppState::toggle` 접기 분기에서 `expanded_rev += 1` 제거 | `[Toggle(0) → Toggle(0)]` — 캐시 행이 `dup`·`itemIcon`을 그대로 보여 줌 | 2(캐시 일치) |
| `Document::evict_images`에서 `!self.pinned.contains(key)` 제거 | `[Toggle(0) → Toggle(1) → Budget(1)]` — 고정된 `dup.img#0`가 축출됨 | 1(pin 보호) |

두 결함 모두 **깊이 3에서** 잡힌다. 원복 뒤 같은 명령으로 `PASS`(깊이 3·4 모두)를 확인했다.

확장(2026-12-06, 이슈 #20)에서 **실제로 잡힌 결함 하나**도 기록한다. `set_pinned`가 고정을
바꾸기만 하고 축출하지 않아, 고정이 한꺼번에 풀린 뒤(모두 접기) 캐시가 상한을 넘긴 채로 남았다.

| 주입된 결함 | 결과(반례) | 걸린 불변식 |
|---|---|---|
| `Document::set_pinned`가 축출하지 않음(제품 코드의 실제 상태) | `[Toggle(0) → Toggle(1) → Budget(1) → CollapseAll]` — 상한 1개인데 2개가 열린 채(둘 다 고정 해제) | 7(상한) |

수정: `set_pinned` 끝에서 `evict_images(None)`을 부른다. 회귀 테스트는 `document.rs`의
`unpinning_evicts_back_to_the_budget`다. 수정 뒤 깊이 4 `PASS`(16,104 시퀀스).

## 코드가 바뀌면

1. 위 커버 표의 파일을 건드렸는가? 아니면 이 검증은 그대로 유효하다.
2. 건드렸다면 `cargo test -p wcr-app --test formal_state_model`(가능하면 `WCR_FORMAL_DEPTH=4`)를 돌린다.
3. **통과했고 모델이 새 코드를 여전히 설명하면** 이 파일의 `sync commit`을 새 커밋 해시로 옮긴다
   (확인한 커밋에서만).
4. **실패하면** 그것이 먼저다: 반례를 그대로 보고한다. 불변식을 약화시키거나 모델을 코드에 맞춰
   고쳐 통과시키지 않는다. 제품 코드를 고치는 것은 사용자/메인 에이전트의 결정이다.
5. 새 연산이 생기면 `ALPHABET`에 넣고, 새 불변식이 필요하면 `check_*` 함수를 하나 더한다.
   깊이를 늘리면 시간이 지수로 는다(깊이 4 ≈ 2분) — 게이트 기본값은 3으로 둔다.

## 커버하지 않는 것

- 검색 워커 스레드와 UI 사이의 경합(별도 `Document`를 여는 구조 — `tests/stage2_regressions.rs`가 다룬다).
- 실제 대용량 WZ의 메모리 사용량(추정 바이트 모델은 `Document` 단위 테스트가 본다).
- egui 렌더·입력 처리(픽셀·포커스). 그건 `verify-wzcomparerr2-rs`의 kittest 여정이 다룬다.
- 파일 I/O 오류·손상된 WZ(파서 테스트 `wcr-wz`가 다룬다).

유지보수: 코드가 바뀌어 이 검증을 다시 맞출 때는 `/maintain-formal-verification-skill`을 쓴다.
