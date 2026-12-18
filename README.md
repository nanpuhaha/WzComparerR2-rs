# WzComparerR2 → Rust (egui) 스타터

`WzComparerR2`(C# WinForms, MIT)를 **Rust 크로스플랫폼**으로 옮기기 위한 초기 레포지토리 템플릿입니다.
GUI는 **`egui` + `eframe` + `egui_dock`**, 렌더러는 **`wgpu`** 입니다.

이 저장소는 "빈 상자"가 아니라 **경계가 코드로 강제되는 뼈대**입니다. 첫 커밋부터 다음이 자동으로 검사됩니다.

* 크레이트 의존성 방향 (`cargo xtask verify-arch`)
* 모든 UI 위젯의 접근성 이름 (`egui_kittest`, `cargo xtask verify-ui`)
* 경고 0개 정책 + `unwrap`/`expect`/`panic!` 금지 (`cargo xtask gate`)
* 골든 산출물 회귀 (`cargo xtask verify-golden`)

---

## 1. 무엇이 들어 있나

```
.
├─ Cargo.toml                  # 워크스페이스 + [workspace.lints]
├─ .cargo/config.toml          # `cargo xtask ...` 별칭
├─ CLAUDE.md / AGENTS.md       # Claude Code · Codex · Antigravity 공용 규칙
├─ .agents/skills/             # 프로젝트 로컬 스킬(검증·정형 검증)
│  ├─ verify-wzcomparerr2-rs/  #   앱을 사용자 경로로 구동하고 증거를 남기는 절차 + features/ 지도
│  └─ formal-verify-wcr/       #   문서 캐시·pin·트리 상태 기계 길이 k 전수 탐색
├─ docs/
│  ├─ feature-map.md           # 원본 조사(계보·크레이트 설계·기능 ID·함정) — v0.1 스냅샷
│  └─ progress.md              # 기능 ID별 진행 상태(체크리스트)
├─ golden/                     # 골든 산출물 자리(코퍼스는 아직 없음 → verify-golden은 SKIP)
├─ scripts/setup-agents.sh     # pstack 설치 + 에이전트 파일 점검
├─ crates/
│  ├─ wcr-wz/                  # WZ/.ms/.img 파서 (의존성 0)
│  ├─ wcr-core/                # CharaSim·툴팁 IR·비교·검색·StringLinker
│  ├─ wcr-render/              # 페인터·씬 그래프·wgpu(헤드리스)
│  └─ wcr-app/                 # eframe+egui 도킹 셸 + kittest UI 테스트
└─ xtask/                      # gate / verify-arch / verify-ui / verify-golden
```

### 크레이트 경계

| 크레이트 | 역할 | 의존 가능 |
|---|---|---|
| `wcr-wz` | WZ/`.ms`/`.img` 파싱·복호·텍스처 디코드. **GUI/렌더를 모른다** | 없음 |
| `wcr-core` | CharaSim 모델, 툴팁 문서 IR, 비교(diff), 검색, `StringLinker` | `wcr-wz` |
| `wcr-render` | 픽셀 버퍼·페인터·씬 그래프·wgpu 디바이스 | `wcr-wz`, `wcr-core`, `wgpu`, `pollster` |
| `wcr-app` | 데스크톱 셸(도킹 레이아웃), 설정, 플러그인 | 전부 + `egui`, `eframe`, `egui_dock` |
| `xtask` | 검증 CLI | 없음 |

경계는 `xtask/src/arch.rs`의 `RULES`에 적혀 있고, 매니페스트와 `use` 경로를 **둘 다** 스캔합니다.

---

## 2. 빠른 시작

```bash
# 1) 툴체인 (rust-toolchain.toml이 stable + rustfmt + clippy를 고정)
rustup show

# 2) 검증 한 번에
cargo xtask gate

# 3) 앱 실행
cargo run -p wcr-app
```

`main`에 push하거나 PR을 열면 `.github/workflows/ci.yml`이 **Ubuntu·Windows·macOS**에서 같은 `cargo xtask gate`를 돌립니다.

`cargo xtask gate`는 순서대로 다음을 돌립니다.

1. `verify-arch` — 크레이트 경계
2. `cargo fmt --all --check`
3. `cargo clippy --workspace --all-targets -- -D warnings`
4. `cargo test --workspace`
5. `verify-golden` — `golden/checksums.txt`가 없으면 SKIP

---

## 3. 에이전트(pstack) 설치

세 도구(Claude Code / Codex / Antigravity)가 **같은 규칙**을 읽도록 `AGENTS.md`를 정본으로 두고
`CLAUDE.md`가 이를 import합니다.

```bash
# (a) 스크립트로 한 번에
./scripts/setup-agents.sh            # 점검만
./scripts/setup-agents.sh --install  # npx 설치까지

# (b) 또는 직접 (claude/codex/agy CLI가 PATH에 있어야 한다)
npx open-pstack --list                              # 하네스 id와 감지 여부
npx open-pstack --only claude,codex,agy --dry-run   # 계획 확인
npx open-pstack --only claude,codex,agy
```

> Antigravity의 하네스 id는 `antigravity`가 아니라 **`agy`** 입니다(open-pstack 0.9.163에서 확인,
> 0.9.175(2026-12-04)에서도 같습니다). 설치는 저장소가 아니라 사용자 PC의 각 도구(플러그인/스킬)에 들어갑니다.
> Claude Code·Codex는 네이티브 플러그인으로도 설치할 수 있고(`/plugin marketplace add michael-denyer/pstack-claude`,
> `codex plugin add pstack@pstack-claude`), open-pstack은 `pi`·`copilot`·`muse`·`kimi`·`grok`·`opencode`·`vibe`
> 같은 하네스도 압니다(`--list`). 공유 `~/.agents/skills`(id `skills`)는 기본 선택이 아니며, 이 저장소의
> 프로젝트 로컬 `.agents/skills/`와는 다른 것입니다(우리 스킬은 저장소 안에 있어 중복 로드가 없습니다).

설치 후 각 도구에서 `/setup-pstack`을 한 번 실행합니다(자동 라우팅·모델·추론 강도 설정도 여기서 합니다).
그다음부터는 `/architect` → `/poteto-mode` → `/interrogate` 순서로 씁니다.
| 명령 | 역할 |
|---|---|
| `/architect` | 설계·ADR·경계 확정 (코드 금지) |
| `/poteto-mode` | 작은 단위 구현 + 테스트 |
| `/arena` | 같은 문제를 후보 2~3개로 비교 |
| `/interrogate` | 완료 전 자기 반박(엣지케이스 → 테스트) |

### 프로젝트 로컬 스킬

검증 절차는 저장소 안에 스킬로 들어 있습니다(정본: `.agents/skills/`, Codex·Cursor·Antigravity가
그대로 읽고, Claude Code는 `.claude/skills/`만 스캔하므로 경로를 직접 읽거나 로컬 미러를 만듭니다).

* `verify-wzcomparerr2-rs` — 앱을 사용자가 하는 그대로 구동(Launch → Doctor → Drive → Evidence → Cleanup),
  기능별 지도 `features/`(문서 열기, 트리, 이미지 내부 검색, 뷰어/내보내기, 오디오).
* `formal-verify-wcr` — `Document` 이미지 LRU·pin과 `TreeState`(펼침 세대)를 길이 k까지 전수 탐색해
  불변식을 증명(`cargo test -p wcr-app --test formal_state_model`).

**머지 규칙**: 코드를 작성한 에이전트/모델은 단독으로 머지 판정을 내리지 않습니다.
`AGENTS.md` §2와 §8을 참고하세요.

---

## 4. 지금 상태 (어디까지 동작하나)

정직하게 적습니다. 아래는 **실제로 구현되어 테스트가 붙은 것**입니다.

| 영역 | 상태 |
|---|---|
| WZ 머리말 파싱(PKG1/PKG2, encver 추정) | 구현 + 단위 테스트 |
| **WZ-01 PKG1 디렉터리 트리** (키 판별 BMS/KMS/GMS, 버전·오프셋 검증, 이미지 참조) | 구현 + 단위 테스트 + 합성 골든 |
| **base.wz 병합·확장 WZ 자동탐지** (`Map2.wz`, `Map001.wz`…) · **분할 WZ**(`X.ini`+`X_000.wz`) | 구현 + 단위 테스트 + 실제 세트 검증 |
| **폴더 레이아웃**(`loadWzAsFolder`: 빈 `_Canvas` → 하위 세트, `Base.wz` 형제 폴더) | 구현 + 단위 테스트 + 실제 세트 검증 |
| **WZ-04 PKG2 KMST1208** 디렉터리 복호(난수 헤더·위치 의존 키) | 구현 + 단위 테스트 + 실제 세트 검증 |
| **WZ-05 img 해제**(태그별 트리·zlib·체크섬·사운드/다각형 메타) | 구현 + 단위 테스트 + 실제 이미지 19,084개 검증 |
| **WZ-07 텍스처 픽셀 디코드**(ARGB1555/4444/8888·RGB565+scale·DXT1/3/5·BC7·RGBA1010102·R16·A8·RGBA32Float → RGBA8) | 구현 + 단위 테스트 + 골든 + 실제 캔버스 34,482개 전량 디코드 |
| 노드 모델(`WzNode`/`WzValue`, 경로 탐색, 순회) | 구현 + 단위 테스트 |
| 텍스처 비압축 크기 계산(12포맷, 4x4 블록 올림, BC7 꼬리 행) | 구현 + 단위 테스트 |
| 트리 diff(추가/삭제/변경) | 구현 + 단위 테스트 |
| `StringLinker`(테이블 병합) | 구현 + 단위 테스트 |
| 노드 검색: 비교 6종(포함/시작/끝/같음/와일드카드/정규식)·대소문자·값 종류·숫자 범위·깊이 | 구현 + 단위 테스트 (정규식은 자체 Pike VM — ADR 0012) |
| 툴팁 문서 IR + 공백 줄바꿈 | 구현 + 단위 테스트 |
| CPU 페인터(사각형·알파 합성) | 구현 + 단위 테스트 |
| 씬 그래프 z 정렬 | 구현 + 단위 테스트 |
| wgpu 헤드리스 디바이스 | 구현(어댑터 없으면 오류 반환) |
| 도킹 UI(4패널) + 메뉴 + 상태줄 | 구현 |
| **APP-01 1차**: 문서 열기(단일 WZ·폴더 레이아웃·`.ms`) · 경로 기반 트리(중복 이름 구분·검색·경고·항목별 오류) · 프로퍼티 · 캔버스 미리보기 · 사운드 저장 · UOL 해석 · 한글 폰트 폴백 | 구현 + 실제 세트 확인 |
| **APP-01 2차 / APP-02**: 앱 안 파일·폴더 대화상자, 최근 문서(최대 10), 창 크기·패널 비율·볼륨 저장/복원(`settings.txt`), 레이아웃 왕복 | 구현 + 단위 16건 + `egui_kittest` 6건 |
| **EXP-02 PNG 내보내기**: RGBA8 → PNG(자체 인코더, 새 크레이트 없음), 뷰어 "PNG로 저장" | 구현 + 바이트 골든 + 픽셀 왕복 + `egui_kittest` 1건 |
| **MAP-11 재생 엔진**: WAV(PCM)→f32 디코드, MP3 재생 시간, 재생/일시정지/정지·볼륨·위치, `AudioBackend` 트레이트 + 무음 폴백 | 구현 + 단위 14건 + `egui_kittest` 2건 (실제 장치 출력은 미구현) |
| **SRCH-02 이미지 내부 검색**: 백그라운드 순회(진행률·취소·상한)·결과 점프·TXT/JSON/XML 내보내기·조건 저장 | 구현 + 실제 `String.wz`/`QuestData.wz` 확인 |
| **APP-01 3차: 거대 트리 가상화**: 평탄화 캐시 + `show_rows`, 이미지 LRU 캐시 | 구현 + 실측(`Mob_00000.ms` 18,123행 34.9ms) |
| `egui_kittest` UI 스모크 테스트 | 구현 (31건) |
| **정형 검증**: 문서 이미지 캐시·`pin`·트리 펼침 세대·점프 불변식 | 구현 + `tests/formal_state_model.rs`(명령 8종 · 깊이 3 전수 = 584 시퀀스, 약 3초) |
| 프로젝트 로컬 검증 스킬 | 구현 (`.agents/skills/verify-wzcomparerr2-rs`, `.agents/skills/formal-verify-wcr`) |
| List.wz(WZ-02 일부)·비디오 디코드(WZ-09, 헤더 판독은 됨), 이미지 스캐너 폴백(WZ-12), 요약문, 툴팁 렌더, 맵/아바타 | **미구현** — `docs/progress.md`의 TODO |
| 툴팁 렌더·CharaSim 탭, 맵/아바타 렌더, WzQuery 조건 트리(필수/선택) | **미구현** — `docs/progress.md`의 TODO |

미구현 지점은 조용한 스텁 대신 `WzError::Unsupported`/`CoreError::Unsupported`를 돌려줍니다.
"동작하는 것처럼 보이는 가짜 값"을 만들지 않는 것이 이 템플릿의 규칙입니다.

---

## 5. 의존성 버전 정책

| 크레이트 | 버전 | 이유 |
|---|---|---|
| `egui`, `eframe`, `egui_kittest` | `0.37` | **`egui_dock` 0.22가 `egui` 0.37을 요구한다.** egui 0.38이 나와 있지만 도킹 크레이트가 아직 올라가지 않아 0.37에 맞췄다. 올릴 때는 `egui_dock` 릴리스 노트를 먼저 확인한다. |
| `egui_dock` | `0.22` | 2026-12 기준 최신. `TabViewer::id` 필수, `DockArea::show_inside`만 제공. |
| `wgpu` | `30` | `egui-wgpu` 0.37이 `wgpu ^30`을 쓴다. 버전을 어긋내면 `wcr-render`와 eframe이 디바이스를 공유할 수 없다. |

버전은 **`[workspace.dependencies]`에서만** 올린다. 크레이트별 `Cargo.toml`은 `.workspace = true`만 쓴다.

### egui 0.37에서 달라진 점(이 템플릿이 이미 반영한 것)

* `eframe::App`의 `update(ctx, frame)` → **`ui(&mut Ui, frame)`**
* `TopBottomPanel` → **`egui::Panel::top/bottom(id).show(ui, ..)`** (패널도 `&mut Ui`를 받는다)
* `Id::new` → `Id::unique` (deprecated 경고)

---

## 6. 알려진 제약 (스타터 기준)

* **GPU 테스트**: `wcr-render::gpu::GpuContext::headless()`는 어댑터가 없으면 오류를 돌려준다. CI에는 GPU가 없으므로 "패닉하지 않음"만 검증한다.
* **폰트**: `egui` 번들 폰트에는 한글 글리프가 없다. 앱은 시작할 때 OS별 표준 경로에서 한글 폰트를
  찾아 폴백으로 붙이고(`wcr-app::fonts`, 환경 변수 `WCR_KOREAN_FONT` 우선), 못 찾으면 상태 줄에
  남기고 계속 뜬다(한글만 네모). 폰트 파일은 저장소에 넣지 않는다. `egui_kittest`는
  `allow_missing_glyphs()`로 렌더를 건너뛰고 **라벨만** 검증한다.
* **앱 열기 경로**: 네이티브 파일 대화상자 대신 도구 모음의 **경로 칸**으로 연다(의존성 목록을
  늘리지 않으려는 결정 — ADR 0007). `.wz`·`.ms`·폴더 경로를 넣고 `열기`.
* **수동 실행 확인**: 이 디스크립션을 만든 환경에는 디스플레이가 없어 창을 띄우는 것까지는 확인하지 못했다
  (`winit`: "neither WAYLAND_DISPLAY nor WAYLAND_SOCKET nor DISPLAY is set" — 링크·기동까지는 정상).

---

## 7. 다음 작업 시작하기

1. `docs/feature-map.md` §5에서 기능 ID를 고릅니다(예: `WZ-05` img zlib 해제).
2. `docs/progress.md`에서 같은 ID의 상태를 확인합니다.
3. `AGENTS.md` §5의 7단계를 그대로 따릅니다(골든 먼저 → 구현 → gate).

권장 순서는 `docs/feature-map.md` §8의 M0→M2(데이터 정합)이고, **M3 이전에 UI를 확장하지 않는 것**이
원칙입니다(툴팁 IR이 UI보다 먼저).

---

## 8. 라이선스와 자산

* 코드: MIT (`LICENSE`). 원본 `Kagamia/WzComparerR2`(© 2015 Kagamia Studio)와 기여자 고지 포함.
* `CharaSimResource`: 별도 저장소·별도 라이선스. 이 저장소에 포함하지 않습니다.
* **WZ 게임 자산은 Nexon 소유**입니다. 이 저장소는 자산을 포함하지 않으며, 사용자가 보유한
  파일을 읽는 구조만 유지합니다. 배포 범위는 `docs/feature-map.md` §10을 따로 검토하세요.
