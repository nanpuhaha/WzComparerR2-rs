# CLAUDE.md — Claude Code 진입점

@AGENTS.md

이 저장소의 규칙 정본은 `AGENTS.md`다(Codex·Antigravity와 공용). 위 import로 전체 규칙을
가져온다. 아래는 Claude Code에서만 해당하는 내용이다.

## Claude Code 전용

* **머지 판정 금지**: 이 대화에서 코드를 작성했다면, 같은 대화에서 "머지해도 된다"고
  판정하지 않는다. 판정은 다른 에이전트(`/interrogate` → 별도 세션)나 사람이 한다.
* **서브에이전트 역할 고정**: 설계는 `architect` 서브에이전트, 구현은 메인, 판정은
  `interrogate` 서브에이전트로 나눈다. 한 서브에이전트가 설계·구현·판정을 모두 하지 않는다.
* **계획 모드는 읽기 전용으로**: 계획 단계에서 파일을 고치지 않는다. `docs/feature-map.md`의
  해당 행과 원본 C# 파일을 읽고 계획만 세운다.
* **`/poteto-mode` 반복 단위**: "테스트 1개 추가 → 구현 → `cargo test -p <crate>`"를 한 단위로
  삼고, 단위마다 커밋한다. `cargo xtask gate`는 PR 직전에 한 번 돌린다.
* **금지된 지름길**: `#[allow(clippy::unwrap_used)]`를 라이브러리 코드에 붙이는 것,
  `with_accessibility_check(false)`를 우리 위젯 테스트에 붙이는 것, `RULES`를 고쳐 경계를
  넓히는 것. 셋 다 리뷰에서 반려된다.

## 자주 쓰는 명령

```bash
cargo xtask gate                 # 머지 전 전체 검증
cargo xtask verify-arch          # 경계 위반만
cargo xtask verify-ui            # UI(kittest) 테스트만
cargo test -p wcr-app --test formal_state_model   # 정형 검증(문서 캐시·pin·트리 세대)
cargo test -p wcr-wz             # 파서 단위 테스트
cargo build -p wcr-app           # 앱 빌드(수동 확인)
```

## 프로젝트 로컬 스킬 (`.agents/skills/`)

이 저장소의 검증 절차는 표준 위치인 **`.agents/skills/`**에 있고(Codex·Cursor·Antigravity가
그대로 읽는다), Claude Code는 `.claude/skills/`만 스캔하므로 **경로를 직접 읽는다**.

| 스킬 | 언제 |
|---|---|
| `.agents/skills/verify-wzcomparerr2-rs/SKILL.md` | UI/앱 동작을 실제 사용자 경로로 증명할 때(+`features/`) |
| `.agents/skills/formal-verify-wcr/SKILL.md` | `document.rs`·`state.rs`·`tree.rs`를 고쳤을 때, 캐시/펼침/축출/점프 불변식 증명 |

`/verify-wzcomparerr2-rs`처럼 슬래시 명령으로 부르고 싶으면 로컬에만 미러를 만든다(커밋 금지):

```bash
mkdir -p .claude/skills
ln -s ../../.agents/skills/verify-wzcomparerr2-rs .claude/skills/verify-wzcomparerr2-rs
ln -s ../../.agents/skills/formal-verify-wcr .claude/skills/formal-verify-wcr
```
