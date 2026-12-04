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
