# ADR 0013 — CharaSim Slice 1: 모델·문구·툴팁 카드는 `wcr-core`, 픽셀은 `wcr-render` (`CHR-01/02/07/10`)

- 상태: 채택 (2026-12-04)
- 기능 ID: `CHR-01`(장비), `CHR-02`(아이템), `CHR-07`(StringLinker), `CHR-10`(툴팁 레이아웃/페인트, 1차)
- 관련: `docs/charasim-arch.md`, 선행 ADR 0009(PNG 인코더), 0012(트리·검색)

## 맥락

원본 CharaSim은 `WzComparerR2.Common/CharaSim/*`(모델 40여 개)와 `WzComparerR2/CharaSimControl/*`
(툴팁 렌더러 23개)로 나뉘고, 툴팁 렌더러는 GDI+ `Bitmap`에 직접 글자·이미지를 그린다
(`GearTooltipRender2.Render`, 2,024줄). 그대로 옮기면 (1) 픽셀 비교만 가능하고, (2) `wcr-core`가
GPU·폰트에 묶이며, (3) 3 OS CI에서 같은 결과를 얻기 어렵다.

## 결정

### D1. 3단 분리: 모델/문구 → 카드(IR) → 픽셀

* `wcr-core::chara::{gear,item,text}` — `WzNode` → 모델, 모델 → 한국어 문구
  (`ItemStringHelper.GetGearPropString`/`GetGearGradeString`/`GetGearTypeString` 이식).
* `wcr-core::tooltip::card` — 줄·색·요구치 표·아이콘 자리만 있는 `TooltipCard`.
  원본 `RenderBase`의 **줄 순서**를 그대로 따른다.
* `wcr-render::tooltip` — `TooltipCard` → RGBA8. 그리기만 한다.
* `wcr-app` — 미리보기 텍스처 + `wcr_core::export::encode_rgba8`로 PNG 저장.

### D2. `StringLinker`는 15개 표를 고정한다

원본 `StringLinker`의 사전 15개(`StringEqp`, `StringItem`, `StringMob`, `StringNpc`, `StringSkill`,
`StringSkill2`, `StringMap`, `StringSetItem`, `StringQuest`, `StringReactor`, `StringFamiliarSkill`,
`StringAchievement`, `StringWorldArchiveMob/Npc`, `StringMonsterBook`)를 `StringTable` enum으로
고정한다. `Load`는 표를 비우고, `Update`는 **기존 값을 남기고 새 값만 덮는다**(원본과 같은 병합).
`FindNodeFromSource`는 `_update` 노드를 먼저 본다.

### D3. 폰트는 `ab_glyph` 하나 (경계 변경, 별도 커밋)

* `ab_glyph` 0.2는 epaint 0.37이 이미 쓰는 순수 Rust 래스터라이저다(`Cargo.lock`에 존재).
  `unsafe_code = "forbid"`와 충돌하지 않고, Windows/macOS/Linux에서 같은 힌팅 결과를 낸다.
* `wcr-render`의 `allowed_deps`에 추가하고 `wcr-core`는 그대로 둔다(측정은 트레이트).
* 테스트는 `ab_glyph` 없이 **스텁 글리프 소스**로 픽셀을 검사한다(폰트 파일을 저장소에 넣지 않음).
* 실제 폰트 파일은 앱이 시스템에서 찾는다(`wcr-app::fonts`, 기존 규칙). 없으면 미리보기는
  "한글 폰트 없음" 상태를 보여 주고 PNG 저장을 막는다.

### D4. `GearType`/`GearPropType`은 숫자 값을 보존한다

`Gear.GetGearType`은 `(GearType)(code / 10000)`처럼 **enum 숫자 값으로 분류**한다. 그래서 Rust
enum도 `#[repr(i32)]`로 같은 값을 갖고, 이름도 C#과 동일하게 둔다(리뷰·diff 대조가 쉽다).
`GearPropType`은 `from_name(&str)`(대소문자 무시)으로 `info` 자식 이름을 파싱한다. 이는 원본
`Enum.TryParse(text, true, out type)`과 같고, 숫자 이름은 제외한다.

### D5. 카드 폭·줄 높이는 원본 상수를 쓴다

폭 261px, 이름 23px, 일반 줄 15px, 구분선 7+1px, 아이콘 영역 94px, 좌우 여백 13px
(`GearTooltipRender2.RenderBase`). 프레임 텍스처(`CharaSimResource`)는 Slice 1에서 단색
배경(`ARGB 204,0,51,85`)·구분선으로 근사한다.

## 결과·비용

* 툴팁 1장이 **결정적 RGBA8**이 되어 골든·PNG 내보내기(EXP-02/04/05)가 같은 경로를 쓴다.
* `wcr-core`는 폰트·GPU를 모른 채로 유지된다(`verify-arch`로 강제).
* 비용: `ab_glyph` 의존성 1개, 카드 스타일 상수 중복(원본 `GearGraphics` 값).
* 되돌리기: D3은 기능 플래그 없이 `wcr-render` 의존성 하나만 빼면 되고, 카드 IR은 그대로 쓴다.

## 남은 위험

* 원본은 GDI+ `TextRenderer`(ClearType·안티에일리어싱)로 글자를 그린다. `ab_glyph`는 회색조
  알파 블렌딩이라 **픽셀이 1:1로 같지 않다**. Slice 1의 골든은 "같은 줄·색·위치"를 고정하고,
  픽셀 동일성은 요구하지 않는다.
* `Gear.ScrollUp`/`Star`/`Hammer`는 원본에서 로더·UI가 채운다(`CharaSimLoader`). Slice 1은
  `info`에서 읽히는 값만 채우고 나머지는 0으로 두며, 카드에 "+n"을 붙이지 않는다.
* `Gear.Option`(잠재)은 `Item/ItemOption.img` 조회가 필요하다. Slice 2로 미룬다.

## 교차 리뷰 뒤 정정 (2026-12-04, `/interrogate`)

Slice 1 머지 전 적대적 교차 리뷰에서 **실행으로 재현된** 결함을 고쳤다. 회귀 테스트는
`crates/wcr-app/tests/charsim_regressions.rs`와 각 모듈 테스트에 있다.

| 결함(재현) | 고친 것 |
|---|---|
| 실제 `String.wz` 121,570개 로드가 **5.98초**(디버그) 걸려 첫 장비 선택 프레임이 멈췄다 | 항목마다 `find_path`로 자식을 선형 탐색하던 O(n²) 제거(`resolved_child`) → **1.30초**, 그리고 로드 자체를 워커 스레드로 옮겨 첫 프레임 **0.25ms** |
| 실제 `Item.wz`는 `0200.img` **안쪽 노드**가 아이템인데 탭이 이미지 노드만 받아 아이템 카드가 절대 나오지 않았다 | 선택 노드 기준으로 모델 루트를 잡고 이미지 안쪽 경로도 받는다 |
| 실제 장비 아이콘은 `_outlink`(옆 `_Canvas` 세트) + 1×1 자리표시자라 카드에 아이콘이 없었다 | `LinkedCanvasCache`가 옆 `_Canvas/_Canvas.wz`에서 실제 캔버스를 읽는다(실제 `Cap`·`Weapon`·`Coat`·`Cape` 각 200개, 100% 해석) |
| `info` 키 `reqJob `·`reqLevel `(끝 공백)이 수백 개인데 `.NET Enum.TryParse`와 달리 공백을 지우지 않아 요구 직업·레벨이 0이 됐다 | `from_name`이 앞뒤 공백을 무시한다 |
| 카드 폭을 넘는 긴 한글 낱말이 줄 끝에서 잘렸다 | 글자 단위 줄바꿈(CJK) 추가 |
| 이름이 같은 두 카드의 PNG가 같은 파일을 덮어썼다 | `-2`, `-3` … 접미사 |
| `GearType` 199(`taming3`)이 없어 `장비분류` 줄이 빠졌다 | 상수·원본 이름·한국어 라벨 추가 |
| `iconRaw`가 없으면 `icon`을 쓰지 않았다 | `info/iconRaw` → `info/icon` 대체 |

**의도적으로 그대로 둔 것**: 139(`barehand`)·160/169(원본에 없는 값)·170(`cashWeapon`)은 원본
`GetGearTypeString`도 라벨이 없어 비워 둔다. 아이콘을 원본처럼 2배로 늘리는 것(`EnlargeBitmap`)과
`CharaSimResource` 아이콘 테두리는 Slice 2의 프레임 작업에 함께 넣는다. `_inlink`(같은 파일 안
캔버스 참조)는 실데이터에 없어(0건) 아직 해석하지 않는다.
