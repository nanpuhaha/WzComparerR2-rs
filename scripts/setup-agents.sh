#!/usr/bin/env bash
#
# 에이전트 도구(Claude Code · Codex · Antigravity) 공용 설정.
# - pstack 설치를 안내/실행한다.
# - 세 도구가 같은 규칙(AGENTS.md)을 읽는지 점검한다.
#
# 사용: ./scripts/setup-agents.sh [--install]
#   (인자 없이 실행하면 점검만 한다. --install 을 주면 npx 설치까지 실행한다.)

set -euo pipefail

cd "$(dirname "$0")/.."
ROOT="$(pwd)"
INSTALL=0

if [[ "${1:-}" == "--install" ]]; then
  INSTALL=1
fi

# Claude Code 전용 미러(.claude/skills)를 로컬에만 만든다(커밋하지 않는다 — .gitignore 참고).
if [[ "${1:-}" == "--mirror-skills" ]]; then
  mkdir -p .claude/skills
  for skill in verify-wzcomparerr2-rs formal-verify-wcr; do
    if [[ -L ".claude/skills/$skill" || -e ".claude/skills/$skill" ]]; then
      echo "  [skip] .claude/skills/$skill 이미 있음"
    else
      ln -s "../../.agents/skills/$skill" ".claude/skills/$skill"
      echo "  [link] .claude/skills/$skill -> ../../.agents/skills/$skill"
    fi
  done
  echo "Claude Code를 다시 시작하면 스킬이 목록에 나온다."
  exit 0
fi

echo "== WzComparerR2 Rust 스타터: 에이전트 설정 점검 =="
echo "   저장소: $ROOT"

fail=0
check() {
  local path="$1" desc="$2"
  if [[ -e "$path" ]]; then
    echo "  [ok]   $desc ($path)"
  else
    echo "  [miss] $desc ($path)"
    fail=1
  fi
}

check "AGENTS.md" "공용 규칙(정본)"
check "CLAUDE.md" "Claude Code 진입점"
check "docs/feature-map.md" "기능 지도"
check "docs/progress.md" "진행 상태"
check "xtask/Cargo.toml" "검증 CLI"
check ".agents/skills/verify-wzcomparerr2-rs/SKILL.md" "검증 스킬(앱을 사용자 경로로 구동)"
check ".agents/skills/formal-verify-wcr/SKILL.md" "정형 검증 스킬(문서 캐시·트리 상태 기계)"

# Claude Code는 .claude/skills/만 스캔한다. 로컬 미러가 있으면 알려 준다(커밋 금지).
if [[ -d .claude/skills ]]; then
  echo "  [ok]   .claude/skills 미러 있음 (Claude Code가 슬래시 명령으로 부를 수 있다)"
else
  echo "  [info] Claude Code에서 슬래시 명령으로 쓰려면: ./scripts/setup-agents.sh --mirror-skills"
fi

# CLAUDE.md가 AGENTS.md를 실제로 가져오는지
if grep -q "@AGENTS.md" CLAUDE.md 2>/dev/null; then
  echo "  [ok]   CLAUDE.md -> @AGENTS.md import"
else
  echo "  [warn] CLAUDE.md에 @AGENTS.md import가 없다. 규칙이 이중 관리될 수 있다."
fi

# 툴체인
if command -v cargo >/dev/null 2>&1; then
  echo "  [ok]   cargo $(cargo --version | awk '{print $2}')"
else
  echo "  [miss] cargo — https://rustup.rs 로 설치한다"
  fail=1
fi

if command -v npx >/dev/null 2>&1; then
  echo "  [ok]   npx 사용 가능 (Node $(node --version 2>/dev/null || echo '?'))"
else
  echo "  [miss] npx — Node.js 20+ 설치 필요 (open-pstack engines: node >=20)"
  fail=1
fi

# open-pstack은 각 하네스 CLI가 PATH에 있어야 그 하네스를 설치한다.
for tool in claude codex agy; do
  if command -v "$tool" >/dev/null 2>&1; then
    echo "  [ok]   $tool CLI 감지"
  else
    echo "  [warn] $tool CLI가 PATH에 없다 — 해당 하네스 설치는 실패한다"
  fi
done

echo
if [[ "$INSTALL" == "1" ]]; then
  if command -v npx >/dev/null 2>&1; then
    # Antigravity의 하네스 id는 `agy`다(`antigravity`를 쓰면 unknown harness id로 실패).
    echo "== pstack 설치 계획 확인 =="
    npx --yes open-pstack --only claude,codex,agy --dry-run
    echo
    echo "== pstack 설치: npx open-pstack --only claude,codex,agy =="
    npx --yes open-pstack --only claude,codex,agy
    echo
    echo "설치 후 각 도구에서 한 번씩 실행하세요: /setup-pstack"
  else
    echo "npx가 없어 설치를 건너뜁니다. Node.js를 설치한 뒤 다시 실행하세요." >&2
    exit 1
  fi
else
  echo "다음 단계:"
  echo "  1) ./scripts/setup-agents.sh --install     # pstack 설치"
  echo "  2) 각 도구에서 /setup-pstack 실행"
  echo "  3) 검증 스킬 읽기: .agents/skills/verify-wzcomparerr2-rs/SKILL.md"
  echo "  4) cargo xtask gate                        # 검증"
fi

if [[ "$fail" != "0" ]]; then
  echo
  echo "일부 항목이 빠져 있습니다(위 [miss] 참고)." >&2
  exit 1
fi

echo
echo "점검 완료."
