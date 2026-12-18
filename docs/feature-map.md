# WzComparerR2 → Rust 크로스플랫폼 포팅 Feature Map

> 대상: `Kagamia/WzComparerR2`(원본) · `seotbeo/WzComparerR2`(포크) → Rust 워크스페이스 `wcr-wz` / `wcr-core` / `wcr-render` / `wcr-app`
> 문서 버전: v0.1 (2026-12-02 조사 스냅샷)
> 용도: Claude Code / Codex / Antigravity 등 에이전트가 포팅 작업을 시작할 때 "무엇이 있고, 어디에 있으며, 어떤 크레이트로 옮기고, 무엇을 조심해야 하는지"를 바로 참조하는 1차 지도.

---

## 0. 3분 요약

- 두 저장소는 **부모-자식 관계가 아니라 3단 계보**다. `Kagamia/WzComparerR2`(원본) ← `KENNYSOFT/WzComparerR2`(`kms` 브랜치, 한국어 i18n 계보) ← `seotbeo/WzComparerR2`(`seotbeo_main`). GitHub API상 seotbeo의 `parent`가 KENNYSOFT로 확인된다.
- **`seotbeo_main`은 2026-11-13 기준 Kagamia `master`(=`8385e19`)를 포함한다**(compare 결과 behind 0, merge-base가 Kagamia HEAD). 즉 기능 기준으로 seotbeo가 상위집합이며, 한국어 UI + 자체 기능 15종 이상이 얹혀 있다.
- 규모: Kagamia 463개 C# 파일 / 93,460 LOC → seotbeo 566개 / 153,723 LOC(순증 103파일 / +60,263 LOC). 늘어난 분량의 대부분이 CharaSim 툴팁 렌더러·모델, MapRender(몹 AI·파티클·UI), Avatar(프리즘·의자·API 코드)이다.
- 포팅 난이도는 **C# 코드 자체보다 플랫폼 결합도**에 있다: WinForms + DevComponents.DotNetBar(상용 리본), MonoGame/SharpDX(D3D11), Direct2D/DirectWrite, EmptyKeys UI, 프리컴파일 DXBC 셰이더 23종, Bass, Spine 런타임, libvpx/libyuv, TSF/IMEHelper, GDI+ 픽셀 연산.
- 권고 베이스라인: **`seotbeo/WzComparerR2@seotbeo_main`(d954b1e, 2026-11-30)** 을 기능 원본으로 삼고, Kagamia `master`는 참조/업스트림으로 병행 추적. 단 Avatar 코어는 seotbeo에서 메인 앱 `AvatarCommon/`으로 이동해 있으므로 "seotbeo 기준"으로 읽어야 한다.
- 라이선스: MIT (Copyright © 2015 Kagamia Studio, `LICENSE`). 단 `CharaSimResource`는 별도 서브모듈 저장소이고, 게임 자산(WZ) 자체는 Nexon 소유이므로 포팅 결과물의 배포 범위는 별도 검토가 필요하다.

---

## 1. 조사 방법과 스냅샷

| 항목 | 값 | 비고 |
|---|---|---|
| 기준 시각 | 2026-12-02 (KST) | 사용자 컨텍스트 기준 |
| Kagamia 스냅샷 | `master` @ `8385e193` "WzLib: Support KMST1208", 2026-11-13T16:29Z | repo pushed 2026-11-13T16:57Z |
| seotbeo 스냅샷 | `seotbeo_main` @ `d954b1e5` "MapRender: cache sound effects and improve mob sound playback", 2026-11-30T14:49Z | repo pushed 2026-12-02T04:31Z |
| KENNYSOFT 스냅샷 | `kms` @ `e592cd79`, 2024-06-09 | 계보 확인용 |
| 수집 수단 | `api.github.com`(공개 REST), `codeload.github.com`(브랜치 tarball), 로컬 트리 diff | 작업 환경의 `gh`/`git`은 GitHub 미연결 상태여서 공개 HTTPS 경로로 우회 |
| 검증 방식 | 파일 트리 전수 diff, 프로젝트별 LOC 집계, 커밋 400건(seotbeo 작성분) + 100건(전체 최근) 열람, 주요 소스 헤더 직접 확인 | 추측으로 채운 항목은 본문에서 "(추정)"으로 표기 |
| UpdateLogs | 두 저장소 모두 `UpdateLogs/dev.md` 마지막 항목이 **2018-07-05** | 문서화된 변경 이력은 사실상 중단. 기능 변화는 **커밋 로그**로만 추적 가능(본 문서의 근거도 커밋/파일) |

재현 명령(예):

```bash
curl -s https://api.github.com/repos/seotbeo/WzComparerR2 | jq '{default_branch,pushed_at,parent:.parent.full_name}'
curl -s "https://api.github.com/repos/Kagamia/WzComparerR2/compare/master...seotbeo:seotbeo_main" | jq '{status,ahead_by,behind_by,merge_base_commit:.merge_base_commit.sha}'
curl -sL -o seotbeo.tar.gz https://codeload.github.com/seotbeo/WzComparerR2/tar.gz/refs/heads/seotbeo_main
```

조사 중 남긴 로컬 산출물(후속 작업에서 재사용 가능):

| 경로 | 내용 |
|---|---|
| `work/wzcmp/kagamia/` | Kagamia master tarball 압축 해제본 |
| `work/wzcmp/seotbeo/` | seotbeo_main tarball 압축 해제본 |
| `work/wzcmp/kennysoft/` | KENNYSOFT kms tarball 압축 해제본 |
| `work/wzcmp/treediff.txt` | 두 트리 전체 `diff -rq` 결과(537줄) |
| `work/wzcmp/api/seotbeo_commits.txt` | seotbeo 작성 커밋 400건(날짜·SHA·제목) |
| `work/wzcmp/api/*.json` | compare/브랜치/커밋 원본 응답 |

> 참고: compare API의 변경 파일 목록은 **300개에서 잘린다**(실제 차이는 537개 트리 항목). 그래서 파일 단위 차이는 tarball 트리 diff로 산출했다.

---

## 2. 저장소 계보와 포크 비교

### 2.1 계보도

```mermaid
graph LR
  A[Kagamia/WzComparerR2<br/>master @8385e19<br/>2026-11-13] -->|fork| B[KENNYSOFT/WzComparerR2<br/>kms @e592cd79<br/>2024-06-09]
  B -->|fork| C[seotbeo/WzComparerR2<br/>seotbeo_main @d954b1e<br/>2026-11-30]
  A -.->|"Merge upstream2/master"<br/>정기 병합| C
```

- Kagamia README에 **"deep maintenance status"** 명시: 신규 기능은 사실상 받지 않고 치명 버그/포맷 변경만 반영. 즉 업스트림 기능 개발은 사실상 seotbeo(+소수 기여자)가 이어가는 구조다.
- seotbeo 커밋 로그에 `Merge remote-tracking branch 'upstream2/master' into seotbeo_main`이 반복 등장(작성 커밋 400건 중 24건이 업스트림 병합 커밋). 이 병합으로 Kagamia 쪽 커밋이 유입된다.

### 2.2 정량 비교

| 항목 | Kagamia | seotbeo | 비고 |
|---|---|---|---|
| 기본 브랜치 | `master` | `seotbeo_main` | |
| HEAD | `8385e193` (2026-11-13) | `d954b1e5` (2026-11-30) | |
| 브랜치 수 | 6 | 30 | seotbeo에 기능/버전별 브랜치 다수 |
| C# 파일 / LOC | 463 / 93,460 | 566 / 153,723 | +103 파일 / +60,263 LOC |
| 솔루션 프로젝트 | 11 | 12 (+`WzComparerR2.DB2`) | |
| 저장소 크기 | 14,098 KB | 18,653 KB | |
| 스타 / 포크 | 632 / 204 | 30 / 9 | |
| 앱 타이틀 | `WzComparerR2` | `WzComparerR2-KMS` | seotbeo `MainForm.Designer.cs` |
| UI 언어 | 영어 | 한국어 | 한국어화는 KENNYSOFT `kms` 계보에서 유래 |
| 파일 트리 diff | — | 추가 296 / 삭제 16 / 변경 225 | tarball 기준, PNG 리소스 포함 |

프로젝트별 규모(파일 수 / LOC):

| 프로젝트 | Kagamia | seotbeo | 역할 |
|---|---|---|---|
| `WzComparerR2` (메인 앱) | 106 / 32,288 | 150 / 61,382 | WinForms 셸, CharaSim UI, 비교/내보내기, 패처 |
| `WzComparerR2.Common` | 122 / 15,653 | 147 / 24,231 | 모델·문자열·렌더 유틸·인코더·Spine |
| `WzComparerR2.WzLib` | 53 / 13,036 | 54 / 13,558 | WZ/MS 컨테이너·암호·텍스처 |
| `WzComparerR2.MapRender` | 114 / 23,250 | 139 / 36,553 | MonoGame 기반 맵 시뮬레이터 |
| `WzComparerR2.Avatar` | 17 / 4,972 | 13 / 7,340 | 아바타(종이인형) 플러그인 |
| `WzComparerR2.DB2` | — | 12 / 6,290 | **seotbeo 전용** DB2 브라우저 플러그인 |
| `WzComparerR2.LuaConsole` | 10 / 1,448 | 10 / 1,448 | Lua 콘솔 플러그인 |
| `WzComparerR2.Network` | 28 / 1,953 | 28 / 1,953 | 채팅 클라이언트 플러그인 |
| `WzComparerR2.Updater` | 3 / 218 | 3 / 275 | 자동 업데이터 |
| `WzComparerR2.PluginBase` | 10 / 642 | 10 / 693 | 플러그인 호스트 |
| `CharaSimResource` | 서브모듈(이미지) | 동일 | 장비 시뮬 UI 리소스 |

### 2.3 seotbeo 델타 카탈로그 (Kagamia 대비 추가·변경)

아래는 파일 트리 diff + 커밋 근거로 확인된 실제 기능이다. "근거"는 seotbeo_main의 커밋 SHA(앞 8자) 또는 파일 경로.

| # | 기능 | 근거 | 요약 |
|---|---|---|---|
| 1 | **한국어 UI / `WzComparerR2-KMS`** | KENNYSOFT `kms` 계보, 커밋 `4646eeb3`·`1aa4d098` | 메뉴·폼 전체 한국어, 옵션 i18n. KENNYSOFT 저장소 `MainForm.Designer.cs`에 이미 한국어 문자열 존재 |
| 2 | **툴팁 비교(EasyComparer 확장)** | `Comparer/EasyComparer.cs` `OutputGearTooltip`~`OutputWorldArchives`, `SaveTooltip()` | 장비/아이템/맵/몹/NPC/퀘스트/업적/스킬/월드아카이브 툴팁을 신·구 버전으로 렌더해 좌우 합성 PNG 생성, 변경 속성 하이라이트 |
| 3 | **스킬 툴팁 대량 내보내기** | `FrmSkillTooltipExport.cs`, 메뉴 "스킬 툴팁 내보내기" | 직업 코드 선택 → 전 스킬 툴팁 PNG 일괄 출력 |
| 4 | **신규 툴팁 렌더러** | `CharaSimControl/{Quest,Achievement,Map,Reactor,Morph,WorldArchive}TooltipRender*.cs`, `HelpTooltipRender.cs`, `CashPackageRender.cs` + 모델 `Quest/QuestReward/Achievement/Map/Reactor/Morph/WorldArchiveImageType/TooltipHelp/NpcQuote/CashPackage/Commodity` | 퀘스트·업적·맵·리액터·모프·월드아카이브·도움말 툴팁, 캐시 패키지 |
| 5 | **WzQuery(검색 질의 UI)** | `WzQueryControl.cs`, 커밋 `d6143337`(2026-09-13)~`74f4f0ae` | 조건 트리(대상/제외/값), 정규식·인용 패턴, 하위 노드 검색, 필수/선택 값 조건, TXT/JSON/XML 내보내기, 페이지네이션 |
| 6 | **오버레이 창** | `FrmOverlay{Rect,Polygon,Spine,Ani}Options`, `Common/Controls/OverlayOptions.cs`, 커밋 `f5994486`·`d3b7ec0a`·`2207aa5d` | 애니메이션/스파인/도형(사각·다각형) 오버레이, 틴트·알파 그라데이션·플립·회전·히트박스 표시, 속도/이동 |
| 7 | **멀티프레임 애니메이션 + 캡처** | `Common/Animation/MultiFrameAnimationData.cs`, `MultiFrameAnimator.cs`, `FrmCaptureAniOptions.cs`, 커밋 `ff66372c` | 여러 애니메이션을 합성/중첩 재생, 캡처 옵션 |
| 8 | **Avatar 프리즘(염색)** | `AvatarCommon/Prism.cs`, `PrismData*.cs`, 커밋 `07c9d63b`·`3f09ea64`·`24505f87` | 헤어/렌즈/무기 이펙트 색조(Hue/Sat/Bright) 재계산, 16비트 판정, 순흑 변환 옵션 |
| 9 | **Avatar 확장** | `ChairPart.cs`, `Ring1~4`, `HideBody`, `sitRight`, 커스텀 오리진, 무기 이펙트 토글 | 의자·반지 4슬롯·몸 숨김·앉기 방향·커스텀 기준점 |
| 10 | **Avatar API/코드** | `WzComparerR2.Avatar/UI/AvatarAPIForm.cs`, `Common/OpenAPI/*` | Nexon OpenAPI 아바타 코드(ver 32~44) 조회·적용, TMS 지원 |
| 11 | **MapRender 몹 AI/전투** | `BehaviorController.cs`(2,191줄), `MobBehaviorBinding.cs`, `FootholdManager.cs`, `MobProjectileItem.cs`, `SkillItem.cs`, `SummonPreset.cs` | 몹 이동·점프·비행·충돌, 공격/투사체, 소환 프리셋, 스킬 범위 프리뷰 |
| 12 | **MapRender UI 3종** | `UI/UIMiniMap3.cs`(765줄), `UI/UIWorldMap2.cs`(1,723줄), `UI/UISpineSelector.cs` | 신 미니맵·월드맵·스파인 선택기, `UI/Styles/*` 테마 분리 |
| 13 | **파티클 시스템 리팩터** | `MapRender/Particles/*`(14파일) | 기존 `ParticleSystem`을 모듈러/컴퓨트 기반으로 확장(`ModularParticleEffect`, `ParticleComputeEmitter`, `ParticleMaterialRenderer`, `ParticleProgramInfo`) |
| 14 | **DB2 플러그인(NTMS)** | `WzComparerR2.DB2/*` | WzComparerR2-Plus에서 이식. DB2 스타일 데이터 그리드·아이콘 뷰어·이미지 뷰어·맵렌더 런처(리플렉션) |
| 15 | **WZ 이미지 스캐너** | `WzLib/WzImageScanner.cs`, 커밋 `17f8f448` | 미지원 WZ 포맷 대비 시그니처 패턴 스캔 폴백 |
| 16 | **패처/기타 개선** | `235aeda2`(체크섬 병렬화), `897afc5b`, `b64c4258` | 사전 패치, 단일 WZ 열기 크래시 수정 등 |

부수 변경(포팅 시 파일 위치 주의):

- Avatar 코어(`Action`, `ActionFrame`, `AvatarCanvas`, `AvatarPart`, `Bone`, `Skin`)가 `WzComparerR2.Avatar/` → **메인 앱 `WzComparerR2/AvatarCommon/`** 으로 이동(+`AvatarCanvasManager`, `ChairPart`, `Prism*` 추가).
- `CharaSimControl/DamageSkinTooltipRender.cs` → `DamageSkinTooltipRenderer.cs`(개명).
- `MapRender/Particle*.cs`(7파일) → `MapRender/Particles/`로 이동, `UI/MapRenderButtonStyle.cs`·`MessageBoxStyle.cs` → `UI/Styles/`.
- `UIWorldMap`(구)와 `UIMiniMap`/`UIMinimap2`(구)는 남아 있고 신 버전이 병존.

### 2.4 미병합·실험 브랜치 (설계 참고용)

`seotbeo` 저장소의 브랜치 30개 중 main에 없는 것들(compare 결과 기준):

| 브랜치 | 상태 | 내용 |
|---|---|---|
| `translator` | diverged, +3 | JMS 포크에서 가져온 번역 기능(미병합) |
| `codex/unitywzjs` | diverged, +13 | `UnityLib: support loading MapleStory Classic files`(2026-11-24) — Classic(구형) 파일 로딩 실험 |
| `roguelike` | +1 (2024-07) | 로그라이크 스킬 1커밋, 미병합 |
| `skill_compare` | +2 (2024-01) | "Comparer: Output Skill Tooltip" 최초 구현 — 기능 자체는 main에 반영됨 |
| `1201`/`1202`/`1204`/`1205` | diverged | 버전별 임시 작업 브랜치 |
| `gms_gear`, `kms`, `kms-hair`, `kms-MixEff`, `map_tooltip`, `map_zoom`, `overlay`, `overlaynew`, `chair`, `preflan`, `multiple_animations`, `spine_selector`, `WzQuery`, `bc7`, `fixEmptyTexture`, `LoadTextureSplited`, `feature/compare-info-all` | 대부분 흡수/실험 | 이름이 곧 기능 이력. `overlaynew`·`feature/compare-info-all`은 각각 0 ahead(완전 병합) |

Kagamia 쪽 브랜치: `master`, `maprender2`, `sdk-proj`, `Kagamia/20240208-issue-template`, `Kagamia/20260328-wzlib-refactor`, `Kagamia/20260924-common-avatar`. 마지막 둘은 **업스트림이 준비 중인 WzLib 리팩터 / Avatar 공통화**로, Rust 설계 시 참고 가치가 있다(직접 diff는 API 404로 확인 실패 — 브랜치명에 `/` 포함 이슈).

### 2.5 포팅 베이스라인 권고

1. **기능 원본은 `seotbeo_main`** — Kagamia master + 한국어 UI + 위 16종 기능. Kagamia만 포팅하면 사용자가 실제로 쓰는 화면(한국어 툴팁 비교·WzQuery·몹 AI)이 빠진다.
2. **Kagamia master는 업스트림 참조** — WzLib 포맷 대응(예: KMST1208)이 계속 여기서 나온다. seotbeo가 병합하지 않은 Kagamia 신커밋이 생기면 diff로 따라간다.
3. **KENNYSOFT `kms`는 i18n 원천** — 한국어 문자열 리소스/`[KMS]` 스타일 조정의 출처. 단 2024-06 이후 정지.
4. 라이선스 표기: MIT(2015 Kagamia Studio) + seotbeo/KENNYSOFT 기여분 고지.

---

## 3. 원본 아키텍처

### 3.1 프로젝트 그래프

```mermaid
graph TD
  WzLib[WzLib<br/>컨테이너·암호·텍스처] --> Common[Common<br/>모델·문자열·렌더유틸]
  PluginBase[PluginBase<br/>플러그인 호스트] --> Common
  Common --> App[WzComparerR2<br/>메인 앱]
  WzLib --> App
  PluginBase --> App
  App --> MapRender[MapRender]
  App --> Avatar[Avatar]
  App --> LuaConsole[LuaConsole]
  App --> Network[Network]
  App --> DB2[DB2 · seotbeo only]
  Updater[Updater] --> App
```

- `Entry : PluginEntry` 패턴이 플러그인 공통 진입점(`PluginContext.AddTab(...)`).
- 메인 앱이 사실상 라이브러리 역할도 한다(`WzComparerR2.csproj`를 플러그인들이 `ProjectReference`로 참조).

### 3.2 런타임 스택(플랫폼 결합 지점)

| 계층 | 사용 기술 | 근거 |
|---|---|---|
| UI 셸 | WinForms + **DevComponents.DotNetBar2**(Ribbon, DockContainerItem, AdvTree, SuperTabControl, Office2007Form) | `References/DevComponents.DotNetBar2.dll`, `MainForm.Designer.cs` |
| 맵 UI 엔진 | **EmptyKeys.UserInterface** + MonoGame (XAML 없이 코드로 UI 구성) | `MapRender/UI/WcR2Engine.cs`, `WcR2Renderer.cs` |
| 그래픽 | **MonoGame.Framework.WindowsDX** 3.8.x, **SharpDX**(D3D11/D2D1/DirectWrite/XAudio2/RawInput) | `Build/Common.props`, `Common/Rendering/*` |
| 셰이더 | HLSL → **프리컴파일 DXBC**(`Effects/Resources/Native` 23종), `PngEffect.fx`(.mgfxo 3버전), 자체 DXBC 파서(`Common/Rendering/EffectCompiler`) | 파일 트리 |
| 텍스트 | GDI+(`System.Drawing`), DirectWrite(`D2DFont`), MonoGame `SpriteFont`(`XnaFont`) 3중 | `Common/Rendering/{D2DFont,XnaFont,XnaFontRenderer,TextUtils}.cs` |
| 오디오 | **ManagedBass** + `bass.dll`(x86/x64/ARM64) | `SoundPlayer/BassSoundPlayer.cs`, `MapRender/Music.cs` |
| 영상 | **libvpx + libyuv** (MCV 컨테이너) | `Common/VpxVideoDecoder.cs`, `WzLib/Wz_Video.cs`, `References/{x64,x86,ARM64}/libvpx.dll` |
| 스파인 | **spine-monogame.dll**(Spine v2/v4) + WZ 텍스처 로더 | `Common/Animation/SpineAnimationDataV2/V4`, `WzSpineTextureLoader.cs` |
| 이미지 인코더 | GIF(GDI+ GIF 인코더 + `OctreeQuantizer`), APNG(`libapng` P/Invoke), `libgif` P/Invoke, FFmpeg 외부 프로세스 | `Common/Encoders/*` |
| 스크립트 | **NLua/KeraLua** + ICSharpCode.TextEditor | `WzComparerR2.LuaConsole` |
| IME | **IMEHelper.dll + TSF.dll** | `References/`, MapRender 채팅 입력 |
| 네이티브 | `ImageManipulation.dll`, `libapng`, `libgif` | `References/*` |

### 3.3 데이터 흐름

```
WZ/MS 파일 → WzLib 파싱(암호·압축 해제) → Wz_Node 트리
   → StringLinker(string.wz/Etc.wz/Quest.wz…) 로 이름·설명 결합
   → CharaSim 모델(Gear/Item/Skill/Mob/Npc/Quest…) 생성
   → SummaryParser(#c, #fc, #i 등 확장) → TooltipRender 레이아웃 → Bitmap
   → (a) 화면 표시(WinForms/EmptyKeys) (b) 비교(HTML+PNG) (c) 내보내기(XML/PNG/GIF/APNG)
```

---

## 4. Rust 워크스페이스 설계

### 4.1 크레이트 경계

```
wcr/
├─ crates/
│  ├─ wcr-wz/        # 의존성 없음(순수 파싱/암호). no_std 지향은 아님
│  ├─ wcr-core/      # wcr-wz 의존. 도메인 모델/툴팁 레이아웃/비교/내보내기
│  ├─ wcr-render/    # 페인터·씬 그래프·wgpu 렌더러·오디오·툴팁 CPU 페인터(헤드리스 가능)
│  └─ wcr-app/       # wcr-core+wcr-render. egui/eframe/egui_dock 데스크톱 셸·설정
├─ xtask/            # 고정 검증 CLI(gate·verify-arch·verify-ui·verify-golden)
```

> **구현 메모(2026-12-09)**: `wcr-media`는 만들지 않았다(오디오는 `wcr-render::audio`, 비디오는 미착수). `xtask`는 `crates/` 밖 최상위다. 경계 정본은 `AGENTS.md` §1·§4와 `xtask/src/arch.rs`의 `RULES`다.

의존 규칙:
- `wcr-wz`는 렌더/이미지 크레이트에 의존하지 않는다(텍스처는 "디코드된 픽셀 버퍼"까지만).
- `wcr-core`는 GPU를 모른다. 툴팁은 **레이아웃(IR)** 과 **페인터 트레이트**로 분리해, `wcr-render`가 GPU/CPU 백엔드를 제공한다. → 골든 테스트는 CPU 래스터라이저로, 앱은 GPU로.
- `wcr-app`이 유일하게 창/이벤트/설정/플러그인을 안다.

### 4.2 크레이트별 모듈 트리(제안 — 실제 트리는 `crates/*/src`가 정본이며 파일 이름이 다르다)

```
wcr-wz/src/
  container.rs     # Wz_Structure, Wz_File, Wz_Directory, base.wz 병합, ext wz 자동탐지
  header.rs        # PKG1/PKG2/PKG2-64, EncverMissing, version
  crypto/{keys.rs,aes.rs,snow2.rs,chacha20.rs,listwz.rs}
  node.rs          # Wz_Node, 값 타입(Vector/Convex/RawData/UOL), 정렬·순회
  image.rs         # Wz_Image(zlib), 체크섬, hashed offset, TextImageReader V1/V2
  texture.rs       # ARGB4444/8888/1555, RGB565, DXT3/5, RGBA1010102, BC7, R16, scale/form, 517 pages
  sound.rs         # MP3/PCM/Binary 판별, wavefmt 합성
  video.rs         # MCV 헤더/프레임(알파맵, per-frame delay)
  ms/{v1.rs,v2.rs} # Ms_File(V2), Ms_Entry, Ms_Image(Snow2/ChaCha20)
  profile.rs       # KMST1205/1208 해시, 버전 검증·프로파일 캐시
  encoding.rs      # CP949/936/950/Shift-JIS
  patcher.rs       # WzPatcher/ReversePatcherBuilder (또는 별도 크레이트)
  scanner.rs       # (seotbeo) 시그니처 스캔 폴백

wcr-core/src/
  chara/{gear,item,skill,mob,npc,quest,achievement,setitem,recipe,familiar,map,reactor,morph,cashpackage,worldarchive}.rs
  string_linker.rs # StringLinker(사전 14종)
  summary.rs       # SummaryParser + ItemStringHelper(# 태그 확장)
  text/{parser.rs,doc.rs,layout.rs}
  tooltip/{gear,item,skill,mob,npc,quest,achievement,setitem,recipe,familiar,map,reactor,morph,worldarchive,help}.rs
  compare/{tree_diff.rs,png_diff.rs,tooltip_diff.rs,report_html.rs}
  export/{xml.rs,png.rs,gif.rs,apng.rs,index_html.rs}
  anim/{frame.rs,multi.rs,state_machine.rs,spine.rs}
  avatar/{canvas.rs,bone.rs,part.rs,skin.rs,prism.rs,chair.rs}
  openapi.rs       # (seotbeo) 아바타 코드 파서
  config.rs

wcr-render/src/
  gpu.rs texture.rs sprite.rs mesh.rs text.rs
  shader/{mod.rs,registry.rs,water.rs,light.rs,png_effect.rs,...}
  map/{scene.rs,patches.rs,foothold.rs,camera.rs,light.rs,particle.rs,mob_ai.rs,spine.rs}
  ui/{minimap.rs,worldmap.rs,tooltip.rs,chat.rs,options.rs,spine_selector.rs,topbar.rs}
  paint/tooltip_painter.rs   # GDI+ 툴팁 렌더 대응
  audio.rs video.rs capture.rs

wcr-app/src/
  shell.rs tree.rs preview.rs settings.rs
  forms/{options,about,gif_maker,gif_clip,quickview,patcher,updater,overlay,capture,skill_export,world_archive}.rs
  avatar_ui.rs lua_console.rs network.rs db2.rs
  cli.rs plugin.rs updater.rs
```

### 4.3 타입 대응 규칙

| C# | Rust |
|---|---|
| `Bitmap`(System.Drawing) / `BitmapOrigin` | `RasterImage { w,h, Vec<u8> /*BGRA premultiplied?*/ , origin:(i32,i32) }` |
| `Wz_Node`(트리, `Value: object`) | `enum WzValue` + `Node { name: String, value: WzValue, children: Vec<Node> }` (arena/`slotmap` 고려) |
| `Encoding`/`TextEncoding` | `encoding_rs::Encoding` |
| `Point`, `Vector2` | `glam` |
| `Graphics`(GDI+) | `Painter` 트레이트(블릿/텍스트/사각/클립) |
| `Effect`(DXBC) | `<X>Material` 구조체 + WGSL (바인딩 수동 선언) |
| `Task`/`async void` | `tokio` + `cancellation`(검색/비교 취소) |

> **구현 메모(2026-12-09)**: 위 표는 설계 시점의 제안이고, 실제로는 **외부 크레이트를 최소화**했다. `encoding_rs`·`glam`·`tokio`·`swash`·`regex`·`image`는 쓰지 않는다. 정규식은 Pike VM(ADR 0012), PNG는 직접 인코딩(ADR 0009), 비동기는 `std::thread` 워커+취소 플래그, 글자는 `ab_glyph`다. 워크스페이스 의존성: `wcr-wz` 없음, `wcr-core`→`wcr-wz`뿐, `wcr-render`→`wgpu`·`pollster`·`symphonia`·`ab_glyph`·`cpal`(선택 포함), `wcr-app`→`egui` 계열.

### 4.4 에이전트 작업 절차(권장)

1. §5 표에서 기능 ID를 하나 고른다(예: `CHR-03`).
2. "근거" 열의 C# 파일을 `upstream/`(로컬 전용, 커밋 금지)에서 끝까지 읽고, 필요한 값/분기를 표로 메모한다.
3. **골든 테스트를 먼저** 만든다(원본 C# 출력물 또는 기대 문자열/이미지 해시).
4. `wcr-*` 해당 모듈에 구현하고, §9의 L1/L2 기준을 통과시킨다. (정본 절차는 `AGENTS.md` §5의 7단계다.)
5. 주의 열의 함정을 체크리스트로 바꿔 PR 설명에 남긴다(플랫폼 대체가 필요한 경우 §7 표 참조).

---

## 5. Feature Map (핵심 표)

난이도: S(1~3일) / M(1~2주) / L(2~6주) / XL(6주+). "근거"는 원본 C# 경로.

### A. 코어 컨테이너 (wcr-wz)

| ID | 기능 | 근거 | Rust | 난이도 | 주의 |
|---|---|---|---|---|---|
| WZ-01 | WZ 트리 열기(PKG1/PKG2), base.wz 병합, ext wz 자동탐지, **분할 WZ**(`X.ini`+`X_000.wz`) 병합, **폴더 레이아웃**(`loadWzAsFolder`: 빈 디렉터리 → 하위 폴더 세트) | `WzLib/Wz_Structure.cs`(`LoadWzFolder`), `Wz_File.cs`(`MergeWzFile`/`GetDirTree(loadWzAsFolder)`), `Wz_Directory.cs`, `Wz_Crypto.cs`, `Utilities/WzBinaryReader.cs`, `Utilities/PartialStream.cs`, `Compatibility/{WzOffsetCalc,WzVersionVerifier}.cs` | `wcr-wz::{container,folder}` | M | 스트림 추상화(부분 읽기), encver 추정, PKG2 디렉터리는 WZ-04(KMST1208 구현), 병합 시 노드 소유권 → **파일별 `file_index` 필수**(이미지 오프셋은 파일 상대값), 분할 판단은 `IsKMST1125WzFormat`(엔트리에 이미지 없음 + `.ini`), 조각은 PKG1/PKG2 혼재 가능, `.ini`의 `LastWzIndex`가 실제 조각보다 작으면 경고만 |
| WZ-02 | 암호 해제(AES/BMS·KMS·GMS, List.wz) | `Wz_Crypto.cs`, `Wz_CryptoKey` | `crypto::{aes,keys,listwz}` | M | IV/키 종류 판별 로직, List.wz XOR |
| WZ-03 | 신형 암호(Snow2, ChaCha20) | `Cryptography/Snow2CryptoTransform.cs`, `ChaCha20CryptoTransform.cs` | `crypto::{snow2,chacha20}` | M | Snow2는 국산 암호(테이블 2개), ChaCha20은 RFC7539 |
| WZ-04 | PKG2 헤더 해시/버전 프로파일(KMST1198/1199/1205/1208) | `Compatibility/Pkg2Kmst1208Hash.cs`, `WzVersionHasher.cs`(`ComputePkg2HashVersion1208`), `WzVersionProfile.cs`(`Pkg2Profile64`), `WzOffsetCalc.cs`(`Pkg2OffsetCalc64V3`), `WzFileReadContext.cs`(`Pkg2DirTreeReadRule1208`), `WzDirStringReader.cs`(`Pkg2MixedKeyDirStringReader64`), `Wz_Crypto.cs`(`Pkg2DirStringKeyV7`), `WzPreReadProvider.cs`(`Pkg2PreReaderKMST1208`), `Wz_File.cs`(`TryReadPkg2KMST1208Header`) | `wcr-wz::pkg2` + `container` | L | KMST1208만 구현: 383바이트 헤더의 `dataSize`/`hash1`/`hash2`는 위치별 마스크(`0x61*(off>>2) ^ (0xF0-0x0B*off)`)로 가려져 있고, `hash2`는 버전 문자열(`v410_260106_1_A1F3C9E2`)의 **이중 HMAC-SHA256**에서 나온다(의존성 0 규칙 때문에 SHA-256을 직접 구현). 디렉터리는 엔트리 수(64비트 압축 정수, `>>20`)·노드 타입 1바이트·체크섬/길이·이름(16비트 길이 UTF-16, 위치별 이름 키)·오프셋 필드가 모두 **필드 위치 의존 키**로 암호화되어 있고, 오프셋은 엔트리와 **거꾸로** 짝지어진다. 이미지 본문 키는 헤더에 없어 BMS→KMS→GMS 순으로 판별한다. KMST1201~1206은 `Unsupported` |
| WZ-05 | img 해제(zlib), 체크섬, hashed offset | `Wz_Image.cs`, `Utilities/WzBinaryReader.cs`(`ReadImageObjectTypeName`/`ReadImageString`), `Wz_Png.cs`, `Wz_Sound.cs`, `Wz_Uol.cs`, `Wz_Convex.cs`, `Wz_RawData.cs`, `Wz_Video.cs`, `Utilities/ChunkedEncryptedInputStream.cs` | `wcr-wz::image` (+ `inflate.rs`) | M | 체크섬은 바이트 합 래핑 i32. 태그 문자열 `0x73`/`0x1B`, 노드 이름 `0x00`/`0x01`/`0x04`. **실제 캔버스에는 마지막 블록·adler가 생략된 zlib이 흔하다**(1x1 투명) → 부분 해제 + 기대 크기 검증. 픽셀·사운드는 지연 추출 |
| WZ-06 | 텍스트 포맷 img(XML 유사) | `Wz_Image.cs` `TextImageReaderV1/V2`, `RawTextReader`, `Utilities/WzStreamReader.cs` | `image::text` | M | 완료 — V1은 `#Property` 시그니처 + `키 = 값` 줄·`{` 블록·`!l`/`!s`/`[UOL]` 표시·`\` 이스케이프, V2는 `Root <Property>` + 탭 들여쓰기 + `<I2/I4/I8/UI4/R4/R8/BOOL/String/Vector/Empty/Property>`·`<Multi-Line/>`·`[no_binary]`. 판별 순서는 `.txt`→V1→V2. `<Canvas>`/`<Sound>`/`<UOL>`/`<Convex>`/`<RawData>` 타입은 원본도 `NotSupported`다. V1의 값 판정은 `!l`→`!s`→`[UOL]`→i32→f32→문자열 순서이고 **쉼표가 든 "3,4"는 문자열**이 된다(`float.TryParse(Float)`에 천 단위 구분 없음) |
| WZ-07 | 텍스처 디코드(12종 + scale/form, 517 페이지) | `Wz_Png.cs`, `Utilities/ImageCodec.cs`(`BC7Decomp` 포함) | `texture::{decode,bc7}` | L | 완료 — 출력은 RGBA8 하나(`DecodedPixels`). `ARGB8888`은 실제 BGRA 바이트 순서, `ARGB4444`는 16비트 워드가 두 바이트에 `GGBB AARR`로 나뉜다. BC7은 폭·높이를 4의 배수로 자르고 블록 행 보폭이 `width*4`다(꼬리 열 블록은 버린다). `A8`·`DXT1`·`RGBA32Float`은 원본 `ExtractPng`에 변환 분기가 없어 **우리 정의**(ADR 0004), `R16`은 상위 바이트만 남긴다. scale은 `RGB565`만 1/16 허용. DXT 가장자리는 출력 범위에서 자른다 |
| WZ-08 | 사운드(MP3/PCM/Binary) | `Wz_Sound.cs` | `sound.rs` | S | 완료 — 종류 판정은 WZ-05(`major==MEDIATYPE_Stream` + subtype/MPEGLAYER3/PCM, 바이너리 예외 `ms==1000 && 주파수==길이`). PCM은 44바이트 정규 WAV 헤더(`RIFF`+`chunkSize=data+36`+`fmt `16+`data`)를 합성한다. 원본 `ExtractSound`는 Binary에 `null`을 주지만 여기서는 원시 바이트를 준다(덤프용). 상한 256MB |
| WZ-09 | MCV 비디오 파싱 | `Wz_Video.cs`, `Mcv_Types.cs` | `video.rs` | M | 알파 플레인, per-frame delay(ns) |
| WZ-10 | MS v1/v2 컨테이너 | `Ms_File.cs`, `Ms_FileV2.cs`, `Ms_Image.cs`, `Ms_ImageV2.cs`, `Ms_Entry.cs`, `Ms_Header.cs` | `ms.rs` | L | 완료 — 파일명(소문자) 합으로 난수 길이(`%312+30`)와 엔트리 시작 여백(`%212+33`/`+64`)이 정해진다. 소금은 난수와 XOR로 감춰지고(v2는 `((a\|0x4B)<<1)-a-75` 변환), 키는 `파일명+소금` FNV-1a → 10진 자릿수 → 엔트리 16바이트 키. **v2 헤더 해시에는 암호화된 버전 바이트도 포함**된다. 엔트리 테이블 v2는 64바이트 ChaCha 블록인데 **레코드가 블록 경계에서 끝나면 카운터를 0으로 되돌린다**(원본 `ChaCha20Reader`). 이미지 v1은 앞 1024바이트를 두 번 복호하고, v2는 앞 1024바이트만 ChaCha20이며 나머지는 **평문**이다. 체크섬은 바이트 합이 아니라 `flags+start+size+aligned+unk1+Σkey` |
| WZ-11 | 문자열 풀/UOL/노드 유틸 | `Wz_Uol.cs`, `Wz_Node.cs`(`WzNodeCollection`·`FindNodeByPath`), `Utilities/IWzStringPool.cs`, `SimpleWzStringPool.cs`, `Common/Wz_NodeExtension2.cs` | `node.rs` (+ `image.rs`의 `WzPackage::resolve_uol`) | M | 완료(요청 범위) — 원본 `Nodes[name]`은 **마지막** 일치를 주고(목록을 뒤에서 훑거나 이름 사전의 마지막 값) `FindNodeByPath`는 첫 일치가 아니라 인덱서를 쓴다. UOL은 **부모 노드** 기준 상대경로이고, `..`가 이미지 루트를 넘으면 `Wz_Image.OwnerNode.ParentNode`로 나가 컨테이너 트리에서 이어진다(이후 조각이 없으면 `dir + ".img"`도 시도). 여기서는 이미지 노드를 디렉터리처럼 다뤄 같은 규칙을 구현했다. 남은 것: arena 전환·문자열 풀 intern(StringLinker 단계) |
| WZ-12 | 이미지 스캐너 폴백(seotbeo) | `WzImageScanner.cs` | `scanner.rs` | M | 시그니처 패턴 `73 F8 FA D9 C3` |
| WZ-13 | 패처(증분 패치 생성/적용) | `WzComparerR2/Patcher/*` | `patcher.rs` | L | 체크섬/인플레이트, 병렬 검증(seotbeo) |

### B. CharaSim 모델·툴팁 (wcr-core)

| ID | 기능 | 근거 | Rust | 난이도 | 주의 |
|---|---|---|---|---|---|
| CHR-01 | 장비 모델 | `Common/CharaSim/Gear.cs`(1,551), `GearPropType.cs`, `GearGrade/State/Type/LevelInfo/SealedInfo` | `chara::gear` | XL | Slice 1(12-04): `GearPropType` 194개·`GearType` 160값을 값 그대로 이식, `info` 이름 파싱·등급·잠재 가능·`max_star`·성별. 잠재(`Info/Option`)·플레임·성장(`level`)·`CharaSimLoader` 보정은 Slice 2. **속성 이름은 버전별로 늘어나므로 `from_name`(대소문자 무시)으로만 읽는다** |
| CHR-02 | 아이템/기타 | `Item.cs`, `ItemBase.cs`, `ItemPropType/SpecType`, `ItemCoreSpecType`(seotbeo) | `chara::item` | L | Slice 1: `info`·`spec`·`corespec` 파싱. 30xx/04xx 분할·툴팁 상세 문구는 Slice 2. **파일 이름이 장비와 같은 8자리(0 채움)라서 ID 대역(1xxxxxx vs 2~5xxxxxx)으로 구분한다** |
| CHR-03 | 스킬 | `Skill.cs`, `SkillPropertyResolver.cs`, `HyperSkillType.cs` | `chara::skill` | L | ref/linked skill, 레벨 한계, job별 값. **Slice 2**: `common`/`level`/`attackInfo`/`lt`/`rb`/`req`/`hyper`/`level_cap`/`merged_common`. `Skill`은 `Packs/Skill_*.ms`로만 배포되기도 한다 |
| CHR-04 | 몹/NPC | `Mob.cs`, `Npc.cs`, `MobElemAttr.cs`, `NpcQuote.cs`(seotbeo) | `chara::mob,npc` | M | 반감/속성, illust. **Slice 2**: `info` 전 필드·`elemAttr`(I/L/F/S/H/D/P ×△○◎)·revive·`stand/0` 그림 순서·`Etc`의 Mob/NpcLocation.img. `Mob_*.ms` 배포본은 루트 `Mob/` 폴더 |
| CHR-05 | 세트/레시피/패밀리어 | `SetItem*.cs`, `Recipe*.cs`, `Familiar.cs` | `chara::setitem,recipe,familiar` | M | 세트 조합 규칙. **Slice 2**: `Etc.wz/SetItemInfo.img`(ItemID/Effect/Desc 합치기). 레시피·패밀리어는 이슈 #31에서 `chara::{recipe,familiar}`로 이식했다 |
| CHR-06 | 퀘스트/업적/리액터/모프/맵/월드아카이브(seotbeo) | `Quest.cs`, `QuestReward.cs`, `Achievement.cs`, `Reactor.cs`, `Morph.cs`, `Map.cs`, `WorldArchiveImageType.cs`, `CashPackage.cs`, `Commodity.cs` | `chara::*` | L | 신규 6종은 seotbeo 전용. **이슈 #31에서 모델 12종 이식**. 단 `Commodity`(캐시 패키지 실제 상품) 로딩은 아직 없다 |
| CHR-07 | 문자열 결합 | `StringLinker.cs`(886) | `string_linker.rs` | M | Slice 1 완료: 사전 15개·이미지별 순회·`Update` 병합·UOL 추적. **`Load`는 표를 비우고 `Update`만 병합한다**, `MonsterBook`은 `Mob.img` 다음에 와야 한다(로드 순서 의존) |
| CHR-08 | 요약문 확장 | `SummaryParser.cs`(507), `Calculator.cs`, `ItemStringHelper.cs`(1,924) | `summary.rs` | L | `#c/#fc/#i/#t/#DL/#R/#k` 등. **Slice 2**: 값 치환·계산 부분집합·`cooltimeMS`/`PerM`. `%` 유지(원본과 다름, ADR 0014) |
| CHR-09 | 텍스트 마크업 파서 | `Common/Text/Parser.cs`, `DocumentElements.cs` | `text::markup` | M | 색/이미지 스택. **Slice 2**: `#c`/`#$key`/`#fc`/`#k`/`#@`/`#t`/줄바꿈. 폰트 스택은 카드가 폰트 하나라 무시 |
| CHR-10 | 툴팁 레이아웃/페인트 | `CharaSimControl/*` — 툴팁 렌더 23파일(장비/아이템/스킬/몹/NPC/레시피/세트/패밀리어/데미지스킨/맵/퀘스트/업적/리액터/모프/월드아카이브/도움말 + 캐시패키지), 최대 `GearTooltipRender2` 2,024줄 | `tooltip/*` + `paint/tooltip_painter` | XL | Slice 1: `TooltipCard` + CPU RGBA8 페인터(261px, 15px 줄, 94px 아이콘 영역). Slice 2: 스킬/몹/NPC/세트 카드, `Section`/`Row`/`Portrait`, 등급 프레임(절차적 — `CharaSimResource`는 별도 자산이라 저장소에 못 넣는다), 2배 확대. GDI+ `TextRenderer`와 픽셀 1:1은 아니다(`ab_glyph` 회색조). **이슈 #32에서 23종 전부 이식**(`ItemStringHelper` static 26종·인라인 이미지 포함). 남은 것: `CharaSimResource` 프레임·아이콘·별(별도 리소스 저장소), 클립보드 텍스트 복사, `Commodity` 로딩, 아바타 미리보기 |
| CHR-11 | 비교 하이라이트 툴팁 | `EasyComparer.SaveTooltip`, `Render(true)` | `compare::chara`(IR) + `wcr-render::compare`(패널) + `wcr-app::easycompare` | L | 신·구 렌더를 나란히 + 변경 속성 색. **이식은 차이 패널 한 장**(구·신을 붙이지 않는다) · 세트 비교 범위 밖 |
| CHR-12 | 장비 시뮬레이션(캐릭터/능력치) | `CharaSim/{Character,CharacterStatus,CharaEquip,CharaProp,CharaSimLoader}.cs`, `CharaSimControl/{AfrmEquip,AfrmItem,AfrmStat,GearGraphics}.cs` | `chara::sim` | XL | 장비창/능력치 합산, 스킬·세트·잠재 반영, 한글 폰트 |

### C. 비교·검색·내보내기

| ID | 기능 | 근거 | Rust | 난이도 | 주의 |
|---|---|---|---|---|---|
| CMP-01 | WZ 트리 비교 엔진 | `Comparer/WzFileComparer.cs`, `CompareDifference.cs`, `DifferenceType.cs`, `WzVirtualNode.cs` | `compare::tree::diff` | L | 정렬(`StrCmpLogicalW` 자연 정렬)/다중값(나타난 순서 짝짓기)/스킵 노드/`IgnoreWzFile`, UOL·PNG 링크 |
| CMP-02 | PNG 비교(크기/데이터길이/픽셀) | `WzPngComparison.cs` | `compare::tree::PngComparison` | M | 픽셀은 zlib 해제 원시 바이트 비교(페이지 수 무시 — KMST가 1로 쓴다) |
| CMP-03 | HTML 리포트 | `EasyComparer.cs`(2,100+줄), `CreateStyleSheet` | `compare::report::build_report` | L | CSS·인덱스·파일명 해시(MD5), 앵커 `m_*`/`a_*` |
| CMP-04 | 노드별 출력 옵션(신·구/추가/삭제) | `EasyComparer` 프로퍼티 | `compare::report::ReportOptions` | S | 옵션 매트릭스 |
| SRCH-01 | 문자열/노드 검색 | `GlobalFindNodeFunction.cs`, `MainForm` 검색, `SearchString`/`SearchWzNode` | `wcr-core::query` | M | 정규식, 대소문자, 전체 경로 복사. **구현(12-04)**: 비교 6종(포함/시작/끝/같음/와일드카드/정규식)·대소문자·값 종류·숫자 범위·깊이. 정규식은 새 크레이트 없이 Pike VM(`query::regex`) — 역참조·룩어라운드 미지원(ADR 0012) |
| SRCH-02 | WzQuery 질의 UI(seotbeo) | `WzQueryControl.cs` | `wcr-core::query` + `wcr-app::{search,tabs::search}` | L | 조건 트리, JSON 저장, 페이지네이션, TXT/JSON/XML. **구현(12-04)**: 백그라운드 이미지 내부 검색·진행률/취소/상한·점프·조건 `key=value` 저장·TXT/JSON/XML(골든). 원본의 조건 트리(필수/선택)·루트 선택 UI는 아직 없다(ADR 0012) |
| EXP-01 | XML 덤프 | `MainForm` `DumpAsXml`, `WzQueryControl` | `export::xml::dump_as_xml` | S | 노드 순서/타입 표기(.NET 형식 이름 소문자) |
| EXP-02 | PNG/사운드 출력 | `MainForm` "PNG, 오디오 파일 출력" | `wcr-core::export::png` | S | 새 크레이트 없이 직접 인코드(필터 0·zlib 저장 블록·CRC32 `const fn`, ADR 0009). 출력은 RGBA8뿐(인터레이스·16비트·팔레트 없음). 파일 이름은 노드 경로를 안전 글자로 바꾼 `<경로>.png`. 바이트 골든 `golden/export/rgba8_4x4.png` |
| EXP-03 | GIF/APNG 인코더(MP4 제외) | `Encoders/BuildInGifEncoder.cs`(GDI+ 저장 + `OctreeQuantizer`), `BuildInApngEncoder.cs`(`libapng.dll` P/Invoke), `IndexGifEncoder.cs`(`libgif.dll`), `FFmpegEncoder.cs`(외부 `ffmpeg` 프로세스) | `export::gif::encode_gif`, `export::apng::encode_apng`, `wcr-app::media_export`(프레임 합성·뷰어 버튼) | L | 원본: GIF는 GDI+ GIF 인코더 + `OctreeQuantizer(255, 8)`, APNG는 `libapng`. **구현은 둘 다 자체 인코더**(GIF는 중앙값 분할 양자화, `FFmpegEncoder`(MP4)는 이식하지 않음). 결과 바이트가 아니라 **팔레트/프레임 지연/루프 플래그**를 기준으로 검증 |
| EXP-04 | 툴팁 PNG 대량 출력 | `MainForm`의 비교 출력 옵션 체크박스 `chkOutput{Gear,Item,Skill,Map,Mob,Npc,Quest,Achv}Tooltip`·`chkOutputAll`(EasyComparer 출력 옵션이지 독립 일괄 저장 메뉴가 아니다), `FrmQuickViewSetting` | `wcr-app::batch`(워커·진행률·취소) + `Tab::Batch` | M | 대상 ID 범위, 저장 폴더 규칙 — **문서/폴더 단위**로 좁힌다(두 WZ 동시 비교는 Slice 4). 독립 일괄 탭은 우리 설계다. `BatchFilter`는 전체·장비·아이템·스킬·몹·NPC뿐이라 맵·퀘스트·업적 등 #31·#32 렌더러는 아직 연결되지 않았다 |
| EXP-05 | 스킬 툴팁 내보내기(seotbeo) | `FrmSkillTooltipExport.cs` | `wcr-app::batch`(Skill 필터) | M | 직업 코드 매핑 — 지금은 **카드 전체**(기준 직업 행 포함)를 저장한다 |

### D. MapRender (wcr-render)

| ID | 기능 | 근거 | Rust | 난이도 | 주의 |
|---|---|---|---|---|---|
| MAP-01 | 씬 그래프/레이어 | `MapScene.cs`, `SceneNode.cs`, `Patches2/*` | `wcr-render::map` + `wcr-core::map` | L | back/layer0-7/fly/top/front/effect. **구현(12-04)**: 컨테이너 순서(뒤 배경 → 층별 obj→tile → 앞 배경)를 그대로. 남음: fly/top/effect 노드. **Slice 2~4(12-05)**: 층 안 `Obj→Reactor→Tile`, `Fly`·`Effect`, 배경 스파인(`ani=2`)을 같은 패스에서 그린다. |
| MAP-02 | 맵 데이터 로딩 | `MapData.cs`(1,780) | `wcr-core::map` | XL | obj/tile/back/foothold/portal/reactor/life. **구현(12-04, ADR 0015)**: info·miniMap·back·8개 층·foothold·life·portal·ladderRope. `no`(정수/문자열)·`life/id`(문자열) 혼재 처리. 남음: reactor/particle/light/effect. **Slice 2~4(12-05)**: reactor·particle·light 판독, `ObjMotion`(moveType/moveNode), `Graph.img`·`AreaCode.img`(`map::graph`), `info/link` 후보 4종. |
| MAP-03 | 렌더 파이프라인 | `FrmMapRender2.SceneRendering.cs`, `MsSpriteRenderer.cs`, `MeshBatcher.cs` | `wcr-render::map` | XL | 배치/아틀라스/정렬. **구현(12-04)**: CPU RGBA8 합성(시차·스크롤·타일·알파), `GetMeshBack` 식 그대로. 남음: wgpu 배치·아틀라스·가산 혼합·애니메이션. **Slice 2~4(12-05)**: `SpriteSequence`(delay·a0→a1 보간)·가산 혼합·`ObjMotion` 보정·`screenMode`(1024×768)·CPU 라이트맵/물 오버레이. wgpu 배치·아틀라스는 남음. |
| MAP-04 | 카메라/줌/해상도 | `Camera.cs`, `MapRenderTimer.cs` | `wcr-render::map` | M | 정수 스케일. **구현(12-04)**: 중심·배율·뷰포트 분리, 커서 고정 줌, 월드 경계 고정, `fit_all`. 남음: `1.1^ZoomLevel` 단계·screenMode 적응. **Slice 2(12-05)**: 해상도 프리셋(창 크기·800×600·1024×768)을 `screenMode` 판정에 쓴다. |
| MAP-05 | 조명/물 셰이더 | `LightRenderer.cs`, `Effects/ShaderMaterials.cs`, `Native/*` | `map::light` + `shader::*` | XL | DXBC 23종 재작성. **구현(12-05)**: 23종 이름·`light`/`waterBack`/`waterFront` 파라미터 표·WGSL 원문·CPU 라이트맵/물. 정본 `docs/shader-params.md` |
| MAP-06 | 파티클 | `Particles/*`(14) | `map::particle` | L | desc1/3, 블렌드, 컴퓨트. **구현(12-05)**: data_type 0/1/2/3 판독·파라미터 표본·결정적 CPU 시뮬레이션·회전/가산 그리기. compute 연산·트레일은 남음. **Slice 4(12-05)**: `Particles/*` data_type 0~3 판독·`ParticleParameter` 표본·xorshift64 시드 결정적 시뮬레이션(상한 4096/이미터). PR #12에서 비유한 rate·복수 배치·`startHidden`·분산 고정. |
| MAP-07 | 지형/이동/충돌 | `FootholdManager.cs`, seotbeo `BehaviorController.cs` | `map::foothold, mob_ai` | XL | 발판 그룹, 점프/비행. **Slice 3(12-05)**: `FootholdGraph`(그룹·prev/next·경사·투영)와 `LifeController`(걷기 2.5±2초·경계 이동·중력·착지·점프·`rx0/rx1`), `LadderRide`. 플레이어 아바타 물리·추격/비행 타겟은 남음. |
| MAP-08 | 포탈/웨이월드맵 텔레포트 | `UI/UITeleport.cs`, `UI/UIWorldMap*.cs` | `ui::worldmap` | L | Graph.img 스크립트 연동. **구현(12-05)**: `WorldMap/*.img` 판독·월드맵 탭·스팟 클릭 텔레포트·포탈 버튼. QuestLimit/스크립트 조건은 남음 |
| MAP-09 | 미니맵 | `UI/UIMiniMap.cs`, `UIMinimap2.cs`, `UIMiniMap3.cs` | `ui::minimap` | L | 축척/마스크. **Slice 2(12-05)**: `render_minimap`(width/height/center·`_outlink` 캔버스 합성 + 카메라 사각형 오버레이), 탭 토글. `canvasN`·포탈/NPC 아이콘·마스크는 남음. |
| MAP-10 | 인게임 UI(채팅/툴팁/옵션/댄마쿠) | `UI/UIChatBox.cs`, `Tooltip2.cs`, `UIOptions.cs`, `UIDanmaku.cs`; 채팅 명령은 `FrmMapRender2.cs` 스위치(`/summon`, `/spine`, `/skill`, `/minimap`, `/map`, `/scene`, `/back`, `/date`, `/history`, `/home`, `/multibgm`, `/quest`, `/questex`, `/ani`, `/help`) + `CommandParser.cs`(옵션) | `ui::*` (egui) | XL | EmptyKeys 대체, 명령어는 기능 ID와 1:1 매핑. **구현(12-05)**: egui 채팅·옵션·단축키(명령 7종)·포탈 툴팁. 댄마쿠·명령 15종 전부는 남음 |
| MAP-11 | 오디오/BGM/효과음 | `Music.cs`, `FrmMapRender2` 사운드 캐시 | `wcr-render::audio` | M | Bass 대체 **완료**(ADR 0011): `symphonia`(순수 Rust)로 MP3→f32 PCM, `cpal`로 장치 출력. 채널·샘플레이트는 선형 보간으로 장치에 맞추고, 희소하게 추가한 의존성 경계는 `xtask verify-arch`가 강제. 장치가 없으면 `NullBackend` 무음 폴백. 샘플 캐시·BGM 크로스페이드·핫플러그 재열기는 다음 단계 |
| MAP-12 | 스파인 오브젝트/선택기 | `Animation/*`, `UI/UISpineSelector.cs` | `map::spine` | L | v2/v4. **구현(12-05)**: JSON 2.x/4.x·바이너리 4.x·애틀러스·타임라인 포즈·선택기. 2.x 바이너리·IK/deform은 남음. **Slice 2~4(12-05)**: `anim::spine` 런타임(JSON 2.x/4.x·바이너리 4.1·애틀러스·rotate/attachment/color/drawOrder)과 탭 선택기. PR #12에서 4.0/4.2 거부·스킨 키·ALPHA/RGB·drawOrder·TransformMode를 고쳤다. IK/deform/2.x 바이너리는 남음(2.x 바이너리는 12-09 `anim::spine::binary_v2`가 Spine 2.1 레이아웃으로 읽는다). |
| MAP-13 | 스킬 프리뷰/드래그 아이템 | `Patches2/SkillItem.cs`, `Draggable*.cs` | `map::patches` | M | 가이드/스냅. **Slice 3(12-05)**: `MapViewOptions::previews`(월드 좌표 배치·끌기·지우기·통계). 스킬 ID→이펙트 경로 자동 해석은 남음. |
| MAP-14 | 캡처(스크린샷/녹화) | `Patches2/CaptureRectItem.cs`, `FrmCaptureAniOptions` | `capture.rs` | M | GIF/APNG 연동. **Slice 3(12-05)**: 전체 맵 PNG(2048 블록 합성, 16M 픽셀 초과 시 비율 축소, 불투명 검정 배경), `parallax_center` 고정으로 이음매 제거. 맵 녹화는 아직 연결되지 않았다(인코더는 EXP-03에서 완료, MP4 제외). |

### E. Avatar·애니메이션

| ID | 기능 | 근거 | Rust | 난이도 | 주의 |
|---|---|---|---|---|---|
| AVT-01 | 아바타 캔버스(부품/ZMap) | `AvatarCommon/AvatarCanvas.cs`, `AvatarPart.cs` | `avatar::canvas` | L | 18부품, ZMap 순서 |
| AVT-02 | 본/스킨 리깅 | `Bone.cs`, `Skin.cs`, `ActionFrame.cs` | `avatar::{bone,skin}` | L | 좌표 변환, 얼굴/무기 |
| AVT-03 | 프리즘 염색 | `Prism.cs`, `PrismDataCollection.cs` | `avatar::prism` | M | 16비트 판정, 순흑 |
| AVT-04 | 의자/테이밍/반지 | `ChairPart.cs`, `AvatarCanvas` Ring1~4 | `avatar::chair` | M | 스케일/오프셋 |
| AVT-05 | 코드 입출력(아바타 코드) | `UI/AvatarCodeForm.cs`, `AvatarAPIForm.cs`, `OpenAPI/*` | `openapi.rs` | L | ver 32~44 포맷. **오프라인 코드 입출력 먼저**, Nexon OpenAPI 조회는 별도 이슈(이슈 #42 결정 5) |
| ANI-01 | 프레임 애니메이션 | `Common/Animation/FrameAnimationData.cs`, `FrameAnimator.cs` | `anim::frame` | M | delay/absolute delay. 구현 위치는 `anim::frames`(원본 `Frame.CreateFromNode`의 delay 절댓값·0→120ms, UOL·`_inlink`/`_outlink`, 부위 한 겹(`stand1/0/cape`)) |
| ANI-02 | 멀티프레임(seotbeo) | `MultiFrameAnimationData.cs`, `MultiFrameAnimator.cs` | `anim::multi` | M | 합성/중첩. `anim::multi`(행 지연 공유·부위 이름) + `anim::overlay`(합성 계획 — 픽셀은 `render::capture`) |
| ANI-03 | 스파인 v2/v4 | `SpineAnimationDataV2/V4.cs`, `SpineAnimator*`, `SpineLoader.cs` | `anim::spine` | XL | 런타임 직접 구현 |
| ANI-04 | 애니메이션 컨트롤/캡처 | `Controls/AnimationControl.cs`, `AnimationRecoder.cs`, `OverlayOptions.cs` | `render::capture` | L | 오버레이 창. GPU 없이 RGBA8 합성(`capture` 모듈) — GIF/APNG/PNG 시퀀스. MP4는 없다 |

### F. 주변 기능

| ID | 기능 | 근거 | Rust | 난이도 | 주의 |
|---|---|---|---|---|---|
| APP-01 | 데스크톱 셸(트리/탭/미리보기/상태바) | `MainForm*.cs`(수천 줄), `PictureBoxEx.cs`, `HistoryList.cs` | `wcr-app::{document,path,tabs,app}` | XL | DotNetBar → `egui_dock`. 1차 슬라이스(12-03): 문서 열기(WZ·폴더·MS)·경로 기반 트리·캔버스/사운드/UOL 미리보기(ADR 0007). 2차 슬라이스(12-03): 파일/폴더 대화상자·최근 문서·창/패널 상태 저장(ADR 0008), PNG 내보내기(ADR 0009), 사운드 재생 엔진(ADR 0010). 3차(12-04): 거대 트리 가상화(`tree::VisibleTree`+`show_rows`)·이미지 LRU·이미지 내부 검색 탭(SRCH-02). 이어서 MapRender·CharaSim·EasyComparer·Catalog·Batch·WorldMap 탭, `open_path` 원자 교체(이전 문서 상태·캐시 전부 초기화, 고정 해제 시 상한까지 축출). 남은 것: 뷰어 애니메이션 재생·`_outlink` 해석·트리 작업(이슈 #36·#41). 원본 `Tooltip2.cs`는 MapRender 인게임 툴팁이다(MAP-10, 이슈 #38). |
| APP-02 | 옵션/설정 저장 | `Config/*`(ConfigManager, 섹션 속성), `WcR2Config.cs` | `wcr-app::settings` + `dialog` | M | 원본은 .NET `System.Configuration` XML(`Setting.config`, 실행 파일 폴더, 섹션 `WcR2.*`, 키는 `[ConfigurationProperty]` 이름)이다. `WcR2.UIState`는 WinForms 레이아웃 키(리본·스플리터·열 너비)라 옮길 수 없지만 `ImageHandler`·`CharaSim`·`MapRender` 섹션은 의미 있는 이름이라 **1회 이관 가져오기**가 가능하다(이슈 #42 결정 1). 저장은 `key=value` 텍스트로 자체 구현(ADR 0008). `rfd` 대신 **앱 안 대화상자**(.wz/.ms 필터·폴더 모드·경로 입력)로 CI/헤드리스에서 클릭 검증. 패널 비율은 `DockState` 직렬화 대신 분할 `fraction`을 읽어 복원. 저장은 임시 파일→rename, 깨진 줄은 항목별 기본값 |
| APP-03 | 이미지 처리 옵션(배경/알파/모자이크) | `Config/ImageHandlerConfig.cs`, `MosaicInfo.cs`, `FrmQuickViewSetting` | `render::paint` | M | |
| APP-04 | 플러그인 호스트 | `PluginBase/*`, `PluginLoadContext.cs` | `app::plugin` | M | **WASM(wasmtime), 1차는 내장**(이슈 #42 결정 2) |
| APP-05 | Lua 콘솔 | `LuaConsole/*`, `LuaSandbox.cs` | `app::lua` (mlua) | M | 샌드박스 API |
| APP-06 | 네트워크 채팅 | `Network/WcClient.cs`, `RC4CryptoServiceProvider.cs` | `app::network` | M | 서버 비공개 → 클라이언트만. 프로토콜 조사 뒤 별도 결정(이슈 #42 결정 3) |
| APP-07 | 업데이터 | `Updater.cs`, `WzComparerR2.Updater/*` | `app::updater` | M | 자기교체, 서명. 배포 단계에서(이슈 #42 결정 3) |
| APP-08 | DB2 브라우저(seotbeo) | `WzComparerR2.DB2/*` | `app::db2` | L | 표 뷰/아이콘/이미지. **1차 범위에 포함**(이슈 #42 결정 3) |
| APP-09 | 오버레이 창(seotbeo) | `FrmOverlay*Options`, `OverlayOptions.cs` | `app::overlay` | L | 투명/클릭통과 |
| APP-10 | World Archive 브라우저(seotbeo) | `FrmWorldArchiveBrowser.cs`, `WorldArchiveTooltipRender.cs` | `app::world_archive` | M | illust 마스크/스트라이크 |
| APP-11 | CLI(헤드리스) | (없음 — 신규) | `app::cli` | M | 비교/내보내기 자동화 |

---

## 6. 영역별 상세 노트

### 6.1 WzLib (wcr-wz)

**구조**: `Wz_Structure`가 `List<Wz_File>` + `List<IMapleStoryFile>`(MS) 를 들고, `Wz_Crypto`로 복호화 컨텍스트를 공유한다. 파일 → `Wz_Directory`(디렉터리) → `Wz_Image`(img) → `Wz_Node` 트리.

**핵심 사실(코드 확인)**:
- 키 종류: `Wz_CryptoKeyType { Unknown, BMS, KMS, GMS, KMST1198, KMST1199 }` — Pkg1은 AES + IV, KMST1198/1199은 `Pkg2DirStringKey(0xDEADBEEF)` 계열.
- `Wz_Header`에 `WzPkg1Header(EncryptedVersion, EncverMissing)`, `WzPkg2Header(uint hash1/2)`, `WzPkg2Header64(ulong hash1/2, Capabilities.Pkg2RandomHeader64)` 존재.
- 텍스처 포맷: `ARGB4444, ARGB8888, ARGB1555, RGB565, DXT3, DXT5, RGBA1010102, BC7, R16` + `Scale`(1/16/32). `Form => (int)Format + Scale` 이므로 **form 번호와 scale을 분리해 해석**해야 한다.
- `Wz_Sound`: `Mp3`(MPEGLAYER3WAVEFORMAT) / `Pcm`(WAVEFORMATEX) / `Binary`(Ms==1000 && Frequency==len) 판별.
- `Wz_Video`: `McvHeader { Signature, FourCC, Width, Height, FrameCount, DataFlag, Frames[] }`, `McvDataFlags { AlphaMap=1, PerFrameDelay=2, PerFrameTimeline=4 }`, 프레임 지연은 나노초.
- `Wz_Image` 내부에 `TextImageReaderV1/V2`가 있어 **텍스트(XML 유사) img**도 읽는다(`<imgdir>`, `<vector>`, `<canvas>`, `<R4>` 등).

**Rust 구현 지침**:
1. `Read + Seek` 트레이트로 파일/부분스트림(`PartialStream`, `ConcatenatedStream`, `ChunkedEncryptedInputStream` 대응)을 통일.
2. 복호화는 스트림 래퍼(`Read` 어댑터)로 구현해 img 단위 병렬 해제가 가능하게 한다.
3. 노드는 `Vec<Node>` + `Vec<u32>` 인덱스(arena)로. C#은 참조 트리지만 Rust에선 소유권 문제가 크다.
4. `Wz_Image` 해제 결과는 `(Node, Vec<u8> texture cache)` 형태로 캐시.
5. BC7/DXT 디코더는 검증된 크레이트 사용 후 **C# 결과와 픽셀 단위 비교**(골든 테스트).

**함정**: 2GB 초과 파일 offset(`long`), img 체크섬 실패, `base.wz` 병합 시 중복 노드, `List.wz` 모드, 손상 img에서 예외 대신 빈 노드 반환하는 동작.

### 6.2 CharaSim (wcr-core)

**구조**: `Gear/Item/Skill/Mob/...` 모델이 `Wz_Node`를 받아 `CreateFromNode(node, findNode, wzFile)`로 생성되고, `StringLinker`가 이름/설명을 붙인다. 툴팁은 `SummaryParser`로 문자열을 확장한 뒤 `TooltipRender`가 `Bitmap`으로 그린다.

**확인된 규모**: `Gear.cs` 1,551줄, `ItemStringHelper.cs` 1,924줄, `GearTooltipRender2.cs` 2,024줄, `ItemTooltipRender2.cs` 1,565줄, `SkillTooltipRender2.cs` 785줄.

**Rust 구현 지침**:
1. 모델 → **툴팁 문서 IR**(`Vec<Block>{ Text(Span[]), Image, Table, Spacer }`) → 페인터. 이렇게 해야 픽셀 정합 테스트와 다른 백엔드(HTML/PDF) 확장이 쉽다.
2. `SummaryParser`는 정규식 의존이 크므로 `regex` 크레이트로 1:1 이식하고, 케이스별 단위 테스트를 원본 문자열로 고정.
3. 속성 enum은 원본 `GearPropType`/`ItemPropType`을 **문자열 키 테이블**로 옮겨 버전별 변형을 흡수.
4. 폰트: 원본은 굴림/MS Gothic 계열 + Tahoma. Rust는 `swash`로 글리프 캐시 + 폭 측정. **폭 측정 결과가 다르면 줄바꿈이 달라져 전체 레이아웃이 틀어지므로** 폰트 파일을 고정(번들)하고 측정치를 골든으로 잡는다.

**함정**: 버전별 프로퍼티 이름(KMS/KMST/GMS/JMS/TMS), `FormulaVersion`, 링크/참조 스킬, `noPrism`, 세트 조합, 잠재등급, 부가옵션, 성별/직업 코드.

### 6.3 비교 엔진 (CMP)

**확인된 동작**:
- `WzFileComparer.Compare(new, old)` → `CompareDifference` 스트림. 옵션: `PngComparison`, `IgnoreWzFile`, `ResolvePngLink`, `SelectedNodes`(스킵 노드).
- `EasyComparer`는 HTML 리포트 + PNG/툴팁 이미지 출력. 툴팁 옵션: `OutputGearTooltip, OutputItemTooltip, OutputMapTooltip, OutputMobTooltip, OutputNpcTooltip, OutputQuestTooltip, OutputAchvTooltip, OutputSkillTooltip, OutputWorldArchives`(seotbeo).
- `SaveTooltip(newRender, oldRender, nullIdx, ...)`는 변경 시 **신·구 이미지를 좌우로 합성**, 삭제/추가 시 단일 이미지. 몹은 상대 속성(`ElemAttr`)을 넘겨 반감 표시까지 비교한다.
- `WzPngComparison { SizeOnly, SizeAndDataLength, Pixel }`.

**Rust 지침**: 트리 diff는 `(path, kind, old, new)` 레코드 스트림으로 만들고, 리포트/툴팁/CLI가 같은 스트림을 소비하게 한다. PNG는 `image` 크레이트로 디코드 후 픽셀 비교(알파 프리멀티플라이 주의).

### 6.4 MapRender (MAP)

**구조**: `FrmMapRender2`(WinForms 호스트) + `MapScene`(씬 그래프) + `MapData`(WZ→아이템) + `Patches2`(back/obj/tile/foothold/portal/reactor/life) + `UI/*`(EmptyKeys) + `Music`(Bass).

**확인된 사실**:
- `MapScene` 노드: `Back, Layers(0..7), Fly, TopObj, Front, Effect`. `LayerNode`: `Obj, Reactor, Tile, Foothold`.
- 셰이더: `Effects/Resources/Native` **23개 파일** — `default, alpha, alphaMap, alphaMaps, blurRadial, blurX, blurY, colorModulate, glitch, grayScale, grayTintWorldMask, lens, light, overlayBlend, pointLight, refract, rope, textureMask, textureBinaryMask, vs_position_color_texture, waterBack, waterFront, wave` + `PngEffect.fx`.
- `NativeShaderDesc { Name, OriginFileName, FileLength, Version, Stage, ConstantBuffers, Samplers }` — **상수 버퍼 레이아웃을 DXBC에서 파싱**해 바인딩한다. Rust에서는 WGSL 바인딩 그룹을 수동 선언해야 한다.
- seotbeo 추가: `BehaviorController`(몹 AI 2,191줄), `FootholdManager`, `CommandParser`(옵션 파싱 — `-f/-r`, `Count/Range/xRange/Regen/Flip/Pos`), `SummonPreset`, `MobProjectileItem`, `SkillItem`, `DraggableItem`, `CaptureRectItem`, `UIMiniMap3`, `UIWorldMap2`, `UISpineSelector`. 채팅 명령(`/summon` 등 15종)은 `FrmMapRender2.cs`의 스위치가 담당.

**Rust 지침**: ① 씬 그래프는 ECS까지 갈 필요 없고 `Vec<Node>` + z-order 정렬로 충분. ② 텍스처 아틀라스(`TextureAtlas.cs` 참고)와 배치 렌더러를 먼저 만들고 그 위에 레이어를 얹는다. ③ 물/빛은 원본 클라이언트 셰이더의 "의미"만 재현하고, 파라미터 이름/범위는 `ShaderMaterials.cs`를 정본으로 삼는다. ④ 몹 AI는 `BehaviorController` 상태 머신을 그대로 옮기는 게 가장 빠르다(발판 그래프 API만 먼저 확정).

**구현 메모(12-04, Slice 1)**: 그리기는 `wcr-render::map::render_map`이 **CPU RGBA8**로 한다(결정적·헤드리스). 참조 키는 `wcr-core::map`의 `sprite_key`가 만들고, 앱이 `_outlink`/`_inlink`를 따라 캔버스를 연다. 실제 배포본은 `Map/Back/<세트>.img/back/<no>`가 1×1 자리표식 + `Map/Back/_Canvas/...` 링크이고 `origin`/`z`는 자리표식에서 읽는다. 문서 배치(`DATA/Map` vs `DATA/Map/Map/Map1`)에 따라 키 앞부분을 떼어 보고 찾는다.

### 6.5 Avatar (AVT)

**확인된 사실**: `AvatarCanvas`는 `ZMap`, `Actions`, `Emotions`, `TamingActions`, `EffectActions[LayerSlotLength]`, `Parts[PartLength]`, `Ring1~4`, `Chair`, `HideBody`, `ShowWeaponEffect`, `ApplyBRM` 등을 가진다. `Prism.Apply(src, type, hue, saturation, brightness, isEffect, convertPureBlack)`가 픽셀 단위 색 변환을 수행하며 **16비트 색상 검사** 분기가 있다.

**Rust 지침**: 부품 합성은 "ZMap 순서 + 본 변환 + 스킨 오프셋"의 단순 파이프라인. 프리즘은 원본과 동일한 정수 연산(부동소수 반올림 차이 주의)으로 구현하고, 대표 색상 세트로 픽셀 비교.

### 6.6 애니메이션·Spine

- `FrameAnimationData`/`FrameAnimator`: 프레임 지연(절대/상대), 반복, 상태 머신(`StateMachineAnimator`, MapRender), 반복 프레임(`RepeatableFrame*`).
- Spine: `ISpineAnimationData`, `ISpineAnimator`, `SpineAnimationDataV2/V4`, `SpineLoader`, `WzSpineTextureLoader` — **Spine v2와 v4를 동시에** 지원. Rust 공식 런타임이 없으므로 (a) `spine-rs` 계열 크레이트 검증 또는 (b) JSON/바이너리 로더 + 타임라인 보간 직접 구현. 후자를 권장(의존성/라이선스 명확).
  **구현(12-05)**: `wcr-core::anim::spine`이 (b)를 택했다 — 애틀러스, JSON 2.x/4.x, 바이너리 4.1(공식 spine-ts `SkeletonBinary` 4.1 형식: 2×int32 해시, 빅엔디언 float, 7비트 varint, 문자열 `길이+1`. 4.0/4.2는 JSON 경로), rotate/translate/scale/shear/attachment/color/drawOrder 포즈. 로컬 실데이터 `2024Winter`가 4.1.24다.

---

## 7. 플랫폼 종속 & 엣지케이스 카탈로그

### 7.1 UI/그래픽 스택

| # | 원본 | 문제 | 대응 |
|---|---|---|---|
| P-01 | DevComponents.DotNetBar2 (상용) | 리본·도킹·AdvTree·SuperTabControl 재구현 불가 | `egui`/`iced` + 자체 트리 위젯. 레이아웃은 "정보 구조"만 이식 |
| P-02 | WinForms `.Designer.cs` 32개 + `.resx` | 디자이너 파일은 이식 대상 아님 | 화면 단위로 기능 목록화 후 재설계 |
| P-03 | MonoGame WindowsDX + SharpDX | Windows 전용(D3D11/D2D1/DirectWrite/XAudio2/RawInput/MediaFoundation) | `wgpu` + `winit` + `cpal`; 2D는 자체 배치 렌더러 |
| P-04 | EmptyKeys.UserInterface (코드로 UI 구성) | XAML 없음, MonoGame 전용 렌더러 | 인게임 UI는 `egui` 즉시모드로 재작성(툴팁/미니맵/월드맵/채팅) |
| P-05 | GDI+(`System.Drawing`) 렌더 | 툴팁/아바타 전부 GDI+ 의존, 16비트 색/알파 규칙 | CPU 래스터(`tiny-skia`/자체) + GPU 백엔드 2개, 골든 픽셀 비교 |
| P-06 | 3중 텍스트 스택(GDI+/DirectWrite/SpriteFont) | 폰트 메트릭·줄바꿈 불일치 | `swash`+`fontdb`, 폰트 번들 고정, 측정치 골든화 |
| P-07 | DPI/다중 모니터/정수 배율 | MapRender는 정수 스케일 전제 | `winit` scale factor + 픽셀 스냅 |
| P-08 | IMEHelper.dll + TSF.dll | 한국어 조합 입력(채팅/검색) | Windows는 `imm32`/TSF, macOS는 `NSTextInputClient`, Linux는 fcitx/ibus. winit IME API 사용 |

### 7.2 셰이더/렌더

| # | 항목 | 내용 | 대응 |
|---|---|---|---|
| P-10 | `Effects/Resources/Native` 23종 | **프리컴파일 DXBC** — 소스 없음 | 의미 재현 + WGSL 작성. `ShaderMaterials.cs`의 파라미터/블렌드가 정본 |
| P-11 | `PngEffect.fx` + `.mgfxo` 3버전 | MonoGame MGFX 포맷 | WGSL 재작성(알파/PMA/색상보정) |
| P-12 | `EffectCompiler`(DXBC 파서) | 상수버퍼 레이아웃 추출 | Rust에선 불필요(바인딩 수동) |
| P-13 | BC7/DXT 디코드 | GPU 포맷, C#은 소프트웨어 디코드 | `intel_tex_2`/`texpresso` + 픽셀 검증 |
| P-14 | 16비트 텍스처(ARGB1555/4444/RGB565) | 반올림 규칙 | 정수 비트 연산으로 1:1 이식 |
| P-15 | scale/form(1/16/32), 517 다중 페이지 | 크기 계산식 | `GetUncompressedDataSize` 그대로 이식 |

### 7.3 미디어/네이티브

| # | 항목 | 내용 | 대응 |
|---|---|---|---|
| P-20 | Bass(`bass.dll` x86/x64/ARM64) | MP3 스트림/샘플, 동시 재생 | `kira`(cpal+symphonia) 또는 `rodio`. 샘플 캐시 동작 확인 |
| P-21 | libvpx + libyuv (MCV) | VP8/VP9 + 알파 플레인 | `libvpx` 바인딩 또는 `ffmpeg-next`; 알파 합성 직접 |
| P-22 | `libapng.dll` / `libgif.dll` (P/Invoke) + `ImageManipulation.dll` `OctreeQuantizer` | APNG/GIF 인코드가 네이티브·GDI+ 의존 | `apng`/`gif` 크레이트 + 옥트리/뉴퀀트 양자화기 구현, 팔레트 차이 허용 |
| P-23 | FFmpeg 경유 인코드 | 외부 프로세스 | 선택 기능으로 유지 |
| P-24 | spine-monogame.dll | Spine v2/v4 | 자체 로더/애니메이터 또는 검증된 크레이트 |
| P-25 | NLua/KeraLua + ICSharpCode.TextEditor | Lua 5.1 문법/에디터 | `mlua`(lua54/51 feature) + `egui` 코드 에디터 |
| P-26 | RC4 + 커스텀 패킷(Network) | 서버 비공개 | 클라이언트 프로토콜만 이식, 서버는 범위 밖 |

### 7.4 데이터/인코딩/파일

| # | 항목 | 내용 | 대응 |
|---|---|---|---|
| P-30 | 텍스트 인코딩 | `Encoding.Default`(시스템) — KMS CP949, CMS CP936, TMS CP950, JMS Shift-JIS | `encoding_rs` + 설정값. **자동 감지 없음**(설정 의존) |
| P-31 | 2GB+ WZ / 64bit offset | `long` 기반 | `u64` offset, `FileExt::read_at` |
| P-32 | `List.wz`, `base.wz`, ext wz 자동탐지 | 병합 트리 | 로더 정책으로 이식 |
| P-33 | 손상/미지원 WZ | 예외 vs 폴백 | seotbeo `WzImageScanner` 폴백 유지 |
| P-34 | 텍스트 img(V1/V2) | XML 유사 포맷 | 자체 파서(빠른 SAX 스타일) |
| P-35 | 설정(ConfigManager) | `System.Configuration` XML(`Setting.config`) 섹션/속성 리플렉션 | 자체 `key=value`(ADR 0008) + 원본 XML 1회 이관(이슈 #42 결정 1) |
| P-36 | 업데이터 자기교체 | Windows 배치/스크립트 | 플랫폼별 교체 전략(별도 프로세스) |

### 7.5 기능별 의미 엣지케이스

- **WZ**: `EncverMissing`(버전 미기록 구버전), Pkg2 64bit 랜덤 헤더, hashed offset, img 체크섬 불일치, UOL 순환, `Vector/Convex/RawData` 값 타입.
- **CharaSim**: 버전별 프로퍼티명, `FormulaVersion`, 링크 스킬, 성별/직업 코드(`112xx`, `8xxxx` 얼굴 등), 세트 조합, 잠재/부가옵션, `noPrism`, 리미티드 라벨.
- **비교**: 노드 정렬/중복 이름, PNG 링크 해석, 파일명 해시, 스킵 노드, 예외 처리(툴팁 렌더 실패 시 ID 기록).
- **맵**: 8레이어, back 타일 모드/시차, 발판(사다리/로프), 포탈 타입(스프링/스크립트), 리액터, 스파인 백아이템, 조명(전역/포인트), 날씨, 미니맵 축척, 월드맵 Graph.img.
- **아바타**: ZMap, 18부품, 반지 4, 무기 이펙트(점프/공격), 헤어 커버, 귀/모자 타입, 테이밍 스케일, 의자.
- **툴팁**: 다단 레이아웃, 스킬 레벨 비교, 쿨다운/소환수, 몹 반감 표기, 세트 효과 접기.

---

## 8. 마일스톤 로드맵

| M | 목표 | 범위 | 완료 조건(수용 기준) |
|---|---|---|---|
| M0 | 뼈대 + WZ 리더 | wcr-wz 컨테이너/암호/img/텍스처, CLI `dump` | 실제 WZ 세트를 열고 XML 덤프가 C# 결과와 노드/값 동일 |
| M1 | 문자열·버전 | 인코딩, StringLinker, 프로파일 감지, MS v1/v2 | 문자열 조회 결과 동일, MS 파일 노드 동일 |
| M2 | 모델 + 요약문 | CharaSim 모델, SummaryParser, ItemStringHelper | 툴팁 "텍스트 문서 IR"이 C# 문자열과 일치(문자열 단위 골든) |
| M3 | 툴팁 렌더 | wcr-render 텍스트/스프라이트 + CPU 페인터, 툴팁 16종(우선 장비·아이템·스킬·몹) | 툴팁 PNG가 허용 오차 내 일치(장비/아이템/스킬 우선) |
| M4 | 비교 | 트리 diff, PNG diff, 툴팁 비교, HTML 리포트 | 동일 입력에 대해 차이 목록·리포트 구조 동일 |
| M5 | 내보내기·검색 | XML/PNG/GIF/APNG, WzQuery, 스킬 툴팁 대량 | 산출물 파일 수/이름/내용 검증 |
| M6 | Avatar | 리그/프리즘/의자/코드/OpenAPI | 아바타 PNG·코드 왕복 일치 |
| M7 | MapRender 코어 | 씬·레이어·발판·카메라·미니맵·BGM | 맵 1장 렌더 결과 비교(정적 프레임) |
| M8 | MapRender 고급 | 파티클·조명/물·스파인·몹 AI·인게임 UI | 애니메이션 프레임 비교, 몹 이동 시나리오 통과 |
| M9 | 주변 기능 | 오디오/비디오, Lua, Network, DB2, Overlay, Patcher/Updater | 각 플러그인 기본 시나리오 |
| M10 | 앱 완성 | 셸/설정/플러그인/배포 | macOS·Windows·Linux 빌드, 사용자 워크플로 시연 |

권장 순서는 M0→M2를 먼저 "데이터 정합"으로 끝내고, 렌더는 M3에서 시작. **M3 이전에 UI를 만들지 않는다**(툴팁 IR이 UI보다 먼저).

---

## 9. 검증 전략

1. **골든 코퍼스**: KMS 최신 WZ 세트 1벌(사용자 보유) + 소형 테스트 WZ. C# 원본으로 ① 노드 XML 덤프 ② 대표 툴팁 PNG ③ 대표 맵 스크린샷 ④ 비교 리포트 HTML을 생성해 커밋. **(2026-12-09 현재 아직 없다 — 지금 골든은 Rust가 만든 합성/체크섬이며 이슈 #28 "검증 공백" 참고)**
2. **정합 등급**: L1 노드/문자열 완전 일치 → L2 이미지 해시 일치(무손실 경로) → L3 픽셀 diff ≤ 허용치(텍스트 안티에일리어싱) → L4 주관 판정.
3. **자동화**: `cargo xtask gate`(`verify-golden` 포함)로 L1/L2를 CI에서 차단, L3는 리포트만.
4. **회귀 방지**: 인코딩/암호/텍스처는 단위 테스트로 고정(특히 BC7·16bit·Snow2·ChaCha20).

---

## 10. 리스크 & 결정 필요 항목

| 구분 | 내용 | 영향 | 제안 |
|---|---|---|---|
| 법/라이선스 | 코드는 MIT, `CharaSimResource`는 별도 저장소, WZ 게임자산은 Nexon 소유 | 배포 범위 | 코드/리소스 분리 배포, 사용자 보유 WZ만 읽는 구조 유지 |
| 업스트림 | Kagamia "deep maintenance", seotbeo 단일 메인테이너 | 포맷 변경 추적 | seotbeo 추적 + WzLib 단위 테스트로 자체 검증 |
| UI 재구현 | DotNetBar/EmptyKeys 대체는 "포팅"이 아니라 "재설계" | 일정 리스크 최대 | 화면 목록을 기능 단위로 축약, 1차는 CLI+핵심 뷰어만 |
| 셰이더 | DXBC 23종 소스 없음 | 맵 비주얼 재현 한계 | 파라미터 표를 문서화(`docs/shader-params.md`)하고 단계적 재현. `light`·`waterBack`·`waterFront`는 CPU로 완료, 나머지 20종은 이름만(이슈 #38) |
| Spine | 공식 Rust 런타임 부재 | 아바타/맵 스파인 | **자체 런타임 구현**(JSON 2.x/4.x·바이너리 4.1). 2.x 바이너리·IK·deform은 남음(이슈 #36) |
| 폰트 | 한국어 메트릭 의존 | 툴팁 레이아웃 | 폰트 번들 고정 + 측정 골든 |
| 오디오/비디오 | Bass/libvpx 대체 | 기능 축소 가능 | **오디오는 완료**(`symphonia`+`cpal`, ADR 0011). 비디오(MCV)는 헤더 판독(이슈 #29)과 VPX 디코더 결정 뒤 |
| 결정(2026-12-09 확정, 이슈 #42) | ① 설정: 원본 `Setting.config`(XML)를 **1회 이관만**(양방향 호환 없음) ② 플러그인: **WASM, 1차는 내장**(Lua는 `mlua` 샌드박스로 별개) ③ **DB2 포함**, 업데이터는 배포 단계, 네트워크는 프로토콜 조사 뒤 결정 ④ UI: **한국어 기본 + 메시지 카탈로그** ⑤ 아바타 OpenAPI: **오프라인 코드 입출력 먼저**, API는 별도 이슈 | 설계 분기 해소 | `docs/progress.md` "설계 결정" 참고 |

---

## 부록 A. 프로젝트별 핵심 파일 인덱스

**WzLib**: `Wz_Structure.cs`, `Wz_File.cs`, `Wz_Header.cs`, `Wz_Directory.cs`, `Wz_Image.cs`, `Wz_Node.cs`, `Wz_Png.cs`, `Wz_Sound.cs`, `Wz_Video.cs`, `Wz_Crypto.cs`, `Cryptography/{Snow2,ChaCha20}CryptoTransform.cs`, `Ms_File(V2).cs`, `Ms_Image(V2).cs`, `Compatibility/*`, `Utilities/*`, `WzImageScanner.cs`(seotbeo)

**Common**: `CharaSim/*`(모델 40+), `StringLinker.cs`, `Text/{Parser,DocumentElements,TextRenderer}.cs`, `Rendering/*`(D2D, XnaFont, SpriteBatchEx, Texture2DEx, EffectCompiler), `Animation/*`(Frame/Spine/MultiFrame), `Encoders/*`, `Controls/*`, `OpenAPI/*`(seotbeo), `Config/*`

**메인 앱**: `MainForm*.cs`, `Comparer/*`, `CharaSimControl/*`, `CharaSim/{Character,CharaEquip,CharacterStatus}.cs`, `Config/*`, `Patcher/*`, `SoundPlayer/*`, `Frm*`(옵션/도구), `AvatarCommon/*`(seotbeo), `WzQueryControl.cs`(seotbeo), `FrmOverlay*`(seotbeo)

**MapRender**: `FrmMapRender2*.cs`, `MapScene.cs`, `MapData.cs`, `Patches/*`, `Patches2/*`, `Particles/*`(seotbeo), `BehaviorController.cs`(seotbeo), `FootholdManager.cs`(seotbeo), `UI/*`, `Effects/*`, `Music.cs`, `ResourceLoader.cs`, `TextureAtlas.cs`

**Avatar**: `Entry.cs`, `UI/AvatarForm.cs`, `UI/AvatarCodeForm.cs`, `UI/AvatarAPIForm.cs`(seotbeo) / `AvatarCommon/*`(seotbeo 메인 앱)

**기타**: `LuaConsole/{Entry,FrmConsole,FrmLuaEditor,LuaSandbox}.cs`, `Network/{WcClient,RC4CryptoServiceProvider}.cs`, `Updater.cs`, `WzComparerR2.DB2/*`(seotbeo)

## 부록 B. seotbeo 주요 커밋 인덱스(기능별 대표 1건)

| 날짜 | SHA | 메시지 |
|---|---|---|
| 2026-11-30 | `d954b1e5` | MapRender: cache sound effects and improve mob sound playback |
| 2026-11-29 | `56d8f3c5` | MapRender: implement UIMiniMap3 |
| 2026-11-28 | `6115757d` | MapRender: implement UIWorldMap2 |
| 2026-11-18 | `c9ffaa5d` | MapRender: add mob projectile attacks |
| 2026-11-14 | `5326615f` | MapRender: support new particle systems |
| 2026-11-13 | `2634152f` | Avatar: add hair/face export option |
| 2026-10-23 | `2207aa5d` | Overlay: support custom Spine duration and flipping |
| 2026-09-14 | `50ed22a8` | WzQuery: support required and optional value conditions |
| 2026-09-13 | `d6143337` | MainForm: add wz query |
| 2026-09-09 | `7003fba2` | CharaSim: add reactor tooltip |
| 2026-08-14 | `54281c33` | CharaSim: [Achievement] init |
| 2026-07-23 | `93bd842e` | Avatar: support custom origin rendering |
| 2026-03-15 | `aacf2012` | CharaSim: add morph tooltip |
| 2026-01-08 | `cea59db1` | MapRender: add spine selector |
| 2025-12-24 | `3f68ab72` | CharaSim: add copy text feature |
| 2025-12-15 | `29428e59` | CharaSim: Support nickWithQRex (KMST 1196) |
| 2025-10-18 | `d757e87c` | Comparer: support detecting skill delay changes |
| 2025-10-11 | `599e7d4f` | Avatar: support white mix color (#19) |
| 2025-10-01 | `ff66372c` | feat: animation capture |
| 2025-08-18 | `adda3c89` | Avatar: add weapon effects toggle (KMST 1192) |

## 부록 C. 브랜치 목록

- Kagamia(6): `master`, `maprender2`, `sdk-proj`, `Kagamia/20240208-issue-template`, `Kagamia/20260328-wzlib-refactor`, `Kagamia/20260924-common-avatar`
- seotbeo(30): `seotbeo_main`, `master`, `kms`, `kms-hair`, `kms-MixEff`, `skill`, `skill_compare`, `maprender2`, `map_tooltip`, `map_zoom`, `overlay`, `overlaynew`, `multiple_animations`, `spine_selector`, `WzQuery`, `translator`, `roguelike`, `chair`, `preflan`, `gms_gear`, `bc7`, `fixEmptyTexture`, `LoadTextureSplited`, `feature/compare-info-all`, `codex/particles`, `codex/unitywzjs`, `1201`, `1202`, `1204`, `1205`

## 부록 D. 참고 링크

- https://github.com/Kagamia/WzComparerR2 (master `8385e193`, MIT)
- https://github.com/seotbeo/WzComparerR2 (seotbeo_main `d954b1e5`)
- https://github.com/KENNYSOFT/WzComparerR2 (kms `e592cd79`, 한국어 i18n 원천)
- https://github.com/Kagamia/CharaSimResource (서브모듈, CharaSim UI 리소스)
