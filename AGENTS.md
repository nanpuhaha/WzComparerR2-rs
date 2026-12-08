# AGENTS.md — 공용 에이전트 규칙 (Claude Code · Codex · Antigravity)

> **이 파일이 정본이다.** `CLAUDE.md`는 `@AGENTS.md`로 이 파일을 가져오고 Claude Code 전용
> 내용만 덧붙인다. 규칙을 고칠 때는 이 파일만 고치면 세 도구에 모두 반영된다.

---

## 1. 프로젝트 한눈에

`WzComparerR2`(C# WinForms, MIT)를 Rust로 크로스플랫폼 포팅하는 워크스페이스다.
GUI는 **`egui` + `eframe` + `egui_dock`**, 렌더는 **`wgpu`** 를 쓴다.

| 크레이트 | 역할 | 의존해도 되는 것 |
|---|---|---|
| `crates/wcr-wz` | WZ / `.ms` / `.img` 파서·디코더 (순수) | **없음** |
| `crates/wcr-core` | CharaSim 모델, 툴팁 IR, 비교, 검색, StringLinker | `wcr-wz` |
| `crates/wcr-render` | 페인터·씬 그래프·wgpu 렌더러·오디오·툴팁 CPU 페인터(헤드리스 가능) | `wcr-wz`, `wcr-core`, `wgpu`, `pollster`, `symphonia`, `cpal`(`audio-cpal` 기능), `ab_glyph`(툴팁 글자) |
| `crates/wcr-app` | 데스크톱 셸(도킹 UI)·설정·플러그인 | 위 전부 + `egui`, `eframe`, `egui_dock`, `egui_kittest` |
| `xtask` | 고정 검증 CLI | 없음 |

기능 ID·원본 C# 파일·난이도·함정은 **`docs/feature-map.md`** 에 있다. 작업을 시작하기 전에
해당 행을 읽는다. 진행 상태는 **`docs/progress.md`** 에 기록한다.

---

## 2. 절대 규칙 (위반하면 리뷰에서 반려)

1. **코드를 작성한 에이전트/모델이 단독으로 머지 판정을 내리지 않는다.**
   작성자와 판정자는 반드시 다르다(다른 에이전트, 다른 모델, 또는 사람). 판정자는 근거로
   `cargo xtask gate` 출력과 골든 diff를 PR에 붙인다.
2. **크레이트 경계를 넘지 않는다.** `wcr-wz`는 `egui`/`wgpu`/`wcr-app`을 모른다.
   `wcr-core`는 GPU를 모른다. 경계는 문서가 아니라 `cargo xtask verify-arch`가 강제한다.
3. **모든 인터랙티브 위젯에 AccessKit 라벨이 있어야 한다.** 아이콘 전용 버튼은
   `crate::access::icon_button(ui, "📂", "폴더 열기")`처럼 한국어 라벨을 붙인다.
   `egui_kittest`의 접근성 검사(`with_accessibility_check(false)`)를 우리 위젯에서 끄지 않는다.
4. **완료의 정의는 `cargo xtask gate` 통과다.** fmt·clippy(`-D warnings`)·test·arch·golden
   전부. "내 환경에서는 됐다"는 완료가 아니다.
5. **게임 자산(WZ/MS)과 원본 C# 소스를 커밋하지 않는다.** 코드는 MIT지만 WZ 자산은 Nexon
   소유이고, `CharaSimResource`는 별도 저장소다.

---

## 3. pstack 워크플로 (`/poteto-mode`, `/architect`, `/arena`, `/interrogate`)

`npx open-pstack --only claude,codex,agy` 로 설치하고, 각 도구에서 `/setup-pstack`을
한 번 실행한다(`scripts/setup-agents.sh`가 이 과정을 안내한다). `setup-pstack`은 자동 라우팅·
모델·추론 강도 설정도 맡는다(open-pstack 0.9.175, 2026-12-04 확인).

* 설치 전에 `claude`, `codex`, `agy`(Antigravity CLI)가 PATH에 있어야 한다. 하나라도 없으면
  open-pstack이 그 하네스에서 실패한다. `npx open-pstack --list`와 `--dry-run`으로 먼저 확인한다.
* Antigravity의 하네스 id는 `antigravity`가 아니라 **`agy`** 다(open-pstack 0.9.163에서 확인,
  0.9.175에서도 같다).
* 이 설치는 **사용자 PC의 각 도구(플러그인/스킬)**에 들어가며, 저장소에 커밋할 파일을 만들지 않는다.
  Claude Code·Codex는 네이티브 플러그인으로도 설치할 수 있고(`/plugin marketplace add michael-denyer/pstack-claude`,
  `codex plugin add pstack@pstack-claude`), `pi`·`copilot`·`muse`·`kimi`·`grok`·`opencode`·`vibe` 하네스도 있다.
* 공유 `~/.agents/skills`(id `skills`)는 기본 선택이 아니다(Codex·OpenCode가 두 번 읽는 것을 피하려고).
  이 저장소의 **프로젝트 로컬** `.agents/skills/`와는 다른 위치다.

| 명령 | 역할 | 입력 | 산출물 | 하지 않는 것 |
|---|---|---|---|---|
| `/architect` | 설계 확정 | 기능 ID, 원본 C# 파일, 제약 | ADR(`docs/adr/NNNN-*.md`), 모듈 경계, 타입 스케치 | 코드 작성·머지 판정 |
| `/poteto-mode` | 구현 루프 | ADR, 골든, 기능 ID | 작은 커밋 + 테스트 | 경계 변경, 골든 임의 갱신 |
| `/arena` | 접근 비교 | 하나의 문제, 후보 2~3개 | 비교표(정확성·복잡도·의존성·테스트 용이성) + 채택 근거 | 후보를 섞어 한 구현으로 만들기 |
| `/interrogate` | 자기 반박 | 완료 직전 변경 | 엣지케이스 목록, 반증 시도 결과, 남은 위험 | 코드 수정 없이 "문제 없음" 선언 |

**역할 분담 규칙**

* 설계는 `/architect`, 구현은 `/poteto-mode`, 판정은 **작성자와 다른** 에이전트/사람이 한다.
* `/arena`의 결과는 표로 남긴다. 채택하지 않은 후보도 왜 버렸는지 한 줄씩 적는다.
* `/interrogate`에서 나온 엣지케이스는 **테스트로 바꾼 뒤** 완료를 선언한다.
  테스트로 못 만드는 것은 PR 본문 "남은 위험"에 적는다.

### 프로젝트 로컬 스킬 (`.agents/skills/`)

이 저장소는 검증 절차를 **프로젝트 로컬 스킬**로 들고 있다. 정본 위치는 `.agents/skills/`다.

| 스킬 | 언제 읽나 |
|---|---|
| `.agents/skills/verify-wzcomparerr2-rs/SKILL.md` | UI·파서·내보내기를 건드려 **화면에서 실제로 되는지** 증명해야 할 때. Launch → Doctor → Drive → Evidence → Cleanup 순서와 `features/` 지도(문서 열기·트리·검색·뷰어/내보내기·오디오)가 있다. |
| `.agents/skills/formal-verify-wcr/SKILL.md` | `document.rs`·`state.rs`·`tree.rs`(이미지 LRU·pin·펼침 세대·점프)를 건드렸거나 "어떤 순서로 눌러도 안전한가"를 증명해야 할 때. 길이 k까지 전수 탐색하는 `cargo test -p wcr-app --test formal_state_model`. |

도구별 발견 위치(2026-12 확인):

* **Codex · Cursor · Antigravity · Gemini CLI 등**: `.agents/skills/`를 그대로 읽는다(Agent Skills 표준).
* **Claude Code**: 프로젝트 스킬은 `.claude/skills/`만 읽는다. 저장소에는 `.agents/skills/`만 두고,
  Claude Code에서는 아래처럼 SKILL.md 경로를 직접 읽히거나(권장), 로컬에만 미러를 만든다
  (미러는 커밋하지 않는다 — Windows 체크아웃에서 심볼릭 링크가 깨진다).

  ```bash
  # Claude Code에서 /verify-... 로 부르고 싶을 때, 로컬에만(커밋 금지)
  mkdir -p .claude/skills
  ln -s ../../.agents/skills/verify-wzcomparerr2-rs .claude/skills/verify-wzcomparerr2-rs
  ln -s ../../.agents/skills/formal-verify-wcr .claude/skills/formal-verify-wcr
  ```

스킬을 고치면 그 변경도 한 커밋으로 남기고, 검증 절차가 바뀌었으면 실제로 한 번 돌려 본다
(`verify-wzcomparerr2-rs`는 자기 Launch→Cleanup을 한 번 돌린 뒤에만 완성이고,
`formal-verify-wcr`는 `sync commit`을 확인한 커밋으로 옮긴다).

---

## 4. 크레이트 경계 불변식 (encode lessons in structure)

경계는 세 곳에 새겨져 있고, 셋 다 기계가 본다.

1. **매니페스트** — `[workspace.dependencies]`의 경로 의존성만 쓴다.
2. **검사기** — `xtask/src/arch.rs`의 `RULES`가 허용 의존성과 금지 식별자를 갖는다.
3. **테스트** — `cargo xtask gate`가 **항상** `cargo clippy/test -p wcr-render --no-default-features`를
   돌려 GPU 없이 컴파일·테스트되는지 확인한다(이 불변식이 게이트 밖에 있던 사각지대를 이슈 #20에서 없앴다).

오디오 출력(`cpal`)은 Linux에서 ALSA 개발 패키지(`libasound2-dev`·`pkg-config`)를 요구한다.
`wcr-render`의 `audio-cpal`은 기본 기능이 아니고 `wcr-app`이 자기 기본 기능으로 켠다. ALSA가 없는
헤드리스 Linux에서는 `gate`가 `--no-default-features`(GPU는 되살림)로 돌고, 그 사실을 출력에 남긴다.
`WCR_AUDIO=0|1`로 판정을 덮어쓸 수 있다.

경계를 넓혀야 한다면 `RULES`를 고치는 **별도 커밋**을 만들고, PR 본문에 이유를 적는다.
"일단 되게 하려고" 경계를 넘는 커밋은 반려 대상이다.

---

## 5. 기능 작업 절차 (표준 7단계)

1. `docs/feature-map.md`에서 기능 ID를 고른다(예: `WZ-05`).
2. "근거" 열의 C# 파일을 `upstream/`(로컬 전용, 커밋 금지)에서 **끝까지** 읽는다.
   필요한 값·분기를 표로 메모한다.
3. **골든을 먼저 만든다.** 기대 문자열/이미지/리포트를 `golden/`에 넣고
   `cargo xtask verify-golden --update` 로 체크섬을 기록한다.
4. 해당 크레이트에 구현하고 단위 테스트를 붙인다. 실패는 `Result`로 돌려준다
   (`unwrap`/`expect`/`panic!` 금지 — 워크스페이스 린트로 막혀 있다).
5. `docs/progress.md`의 해당 ID 행을 갱신하고, `docs/feature-map.md`의 해당 행(근거·난이도·주의)이
   실제 코드와 달라졌으면 같이 고친다. `feature-map.md`는 조사 스냅샷이라 상태 열이 없으므로
   **체크는 `progress.md`, 갱신은 두 파일 모두**가 규칙이다(`docs/progress.md` 머리말 참고).
6. `/interrogate`로 반증을 시도하고, 나온 엣지케이스를 테스트로 만든다.
7. `cargo xtask gate` 통과 → **다른 에이전트/사람**의 판정 → 머지.

---

## 6. UI 규칙 (egui)

* **이름이 곧 접근성이다.** 화면에 보이는 글자가 없는 위젯은 `access` 헬퍼로 이름을 붙인다.
* 상태는 UI 함수 밖(`AppState`)에 둔다. 그래야 `egui_kittest`로 클릭→상태 변화를 검증할 수 있다.
* 새 탭/패널은 `crates/wcr-app/src/tabs/`에 파일을 만들고 `Tab` enum에 추가한다.
* UI 테스트는 `crates/wcr-app/tests/ui_smoke.rs`에 이름으로 찾아 클릭하는 형태로 추가한다.

```rust
// 좋은 예: 아이콘만 보이지만 이름이 있다
let _ = access::icon_button(ui, "🔁", "비교 실행");

// 나쁜 예: 이름이 없다 (kittest 접근성 검사가 잡는다)
let _ = ui.button("🔁");
```

---

## 7. 검증 명령

| 명령 | 보는 것 | 언제 |
|---|---|---|
| `cargo xtask gate` | 전체(arch·fmt·clippy·test·`--no-default-features` 빌드·doc·golden) | 커밋 전, PR 전 |
| `cargo doc --workspace --no-deps` | 깨진 인트라독 링크·코드블록(`gate`는 `RUSTDOCFLAGS=-D warnings`로 돌린다) | 문서·public 항목 수정 시 |
| `cargo clippy/test -p wcr-render --no-default-features` | GPU 비의존 빌드(§4.3 불변식) | `wcr-render` 수정 시 |
| `cargo xtask verify-arch` | 크레이트 경계 | 매니페스트/`use` 수정 시 |
| `cargo xtask verify-ui` | 카드·UI 대상을 `egui` 컨텍스트로 도는 테스트 전부(`ui_smoke`·`charsim_ui`·`charsim_slice2/3/4`·`maprender_slice1~4`·`stage2_regressions` — `charsim_slice4`는 `egui_kittest` 없이 `egui::Context`를 직접 돌린다) | 위젯 추가·변경 시 |
| `cargo test -p wcr-app --test formal_state_model` | 문서 캐시·pin·트리 세대·점프 불변식(길이 k 전수) | `document.rs`·`state.rs`·`tree.rs` 수정 시 |
| `cargo test -p wcr-app --test stage2_regressions` | 2단계 리뷰에서 실제로 났던 결함 9건 | 트리·검색·점프·내보내기 수정 시 |
| `cargo xtask verify-golden` | 골든 체크섬 | 파서/렌더 출력 변경 시 |
| `cargo test -p wcr-wz` | 파서 단위 테스트만 | 빠른 반복 |
| `cargo build -p wcr-app` | 실제 앱 빌드 | UI 수동 확인 전 |

---

## 8. 커밋과 PR

* 커밋 제목: `<크레이트>: <기능ID> <동사> <대상>` 예) `wcr-wz: WZ-05 img zlib 해제 구현`
* 한 커밋 = 한 가지 이유. 포맷·린트 수정은 별도 커밋.
* PR 본문 필수 항목: 기능 ID, 근거 C# 파일, 골든 diff, `cargo xtask gate` 출력, 남은 위험,
  **판정자(작성자와 다른 사람/에이전트)**.

**리뷰 체크리스트**

- [ ] 경계를 넘지 않았는가(`verify-arch` 통과)
- [ ] `unwrap`/`expect`/`panic!`이 라이브러리 코드에 없는가
- [ ] 새 위젯에 이름이 있는가(`verify-ui`)
- [ ] 골든이 의도대로 갱신되었는가(체크섬만 몰래 바뀌지 않았는가)
- [ ] `docs/progress.md`가 갱신되었는가
- [ ] 판정자가 작성자와 다른가

---

## 9. 자주 하는 실수

| 증상 | 원인 | 해결 |
|---|---|---|
| `verify-arch` 실패: `wcr-core: 허용되지 않은 의존성` | 편의를 위해 `egui`를 끌어옴 | IR/트레이트로 경계를 넘긴다(`tooltip::layout`) |
| `clippy -D warnings` 실패: `unwrap_used` | 테스트가 아닌 코드에서 `unwrap` | `?` + `Result`로 바꾼다 |
| kittest `get_by_label` 패닉 | 라벨이 이모지이거나 없음 | `access::icon_button` 사용 |
| `verify-ui`가 egui_dock 내부에서 패닉 | 우리 코드가 아닌 위젯에 이름이 없음 | 해당 테스트만 `with_accessibility_check(false)`, 우리 위젯 테스트는 유지 |
| 골든 불일치 | 출력이 실제로 바뀜 | `--update` 후 diff를 PR에 첨부하고 리뷰 |
