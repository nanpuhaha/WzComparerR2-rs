# CharaSim 아키텍처 (`/architect` 산출물 — 2026-12-04)

이 문서는 원본 `WzComparerR2`의 CharaSim(장비·아이템 시뮬레이션과 툴팁)을 Rust 워크스페이스의
**단방향 크레이트 그래프**(`wcr-wz` → `wcr-core` → `wcr-render` → `wcr-app`)에 배치하는 설계다.
근거는 모두 로컬 `upstream/`(`seotbeo_main`)의 실제 파일·심볼이며, 추측한 이름은 없다.

관련 문서: ADR 0013(결정 요약), `docs/feature-map.md` §5-B(CHR-01~12), `docs/progress.md`.

---

## 1. 원본 구조 (근거)

| 층 | 원본 파일·심볼 | 하는 일 |
|---|---|---|
| 모델 | `WzComparerR2.Common/CharaSim/Gear.cs` — `Gear.CreateFromNode`(1126), `GetGearType`(618), `GetMaxStar`(152), `CombineProperties`(878) | `.img` 노드 → 장비 모델. `info/*` 자식 이름을 `GearPropType`으로 파싱 |
| | `GearPropType.cs`(약 190개), `GearType.cs`(159개 값), `GearGrade.cs`, `GearState.cs`, `GearLimitedLabel.cs`, `GearLevelInfo.cs`, `GearSealedInfo.cs` | 속성·분류·등급 enum |
| | `Item.cs` — `Item.CreateFromNode`(82), `GetItemType`(74); `ItemBase.cs`, `ItemPropType.cs`, `ItemSpecType.cs`, `ItemCoreSpecType.cs` | 소비/설치/기타/캐시 아이템 모델 |
| | `StringLinker.cs` — `Load`(60), `Update`, 사전 15개(781~851), `GetDefaultString`(758), `AddAllValue`(766), `FindNodeFromSource`(866) | `String.wz`·`Item.wz`·`Etc.wz`·`Quest.wz`·`Reactor.wz`를 ID → `StringResult(name/desc/…)`로 |
| 텍스트 | `ItemStringHelper.cs` — `GetGearPropString`(44), `GetGearGradeString`(542), `GetGearTypeString`(561), `GetAttackSpeedString`(749), `GetExtraJobReqString`(781/922/961), `ToCJKNumberExpr`(1650) | 속성 → 한국어 문구. **문자열 정본** |
| | `SummaryParser.cs`(CHR-08), `Common/Text/{Parser,DocumentElements}.cs`(CHR-09) | `#c/#fc/#i/#t/#DL/#R` 마크업 → 문서 IR |
| 툴팁 | `WzComparerR2/CharaSimControl/GearTooltipRender2.cs` — `Render`(65), `RenderBase`(169), `DrawGearReq`(1670), `DrawPropDiffEx`(1738), `DrawJobReq`(1767), `DrawStar2`(1875) | 261px 카드 1장을 GDI+ `Bitmap`에 직접 그림 |
| | `ItemTooltipRender2.cs`, `TooltipRender.cs`(공통 `StringLinker`/`SourceWzFile`/`ShowObjectID`), `GearGraphics.cs`(색·폰트·별·요구치 숫자), `CharaSimResource`(프레임 텍스처) | 나머지 22종 렌더러와 공용 리소스 |
| 앱 | `CharaSim/{Character,CharacterStatus,CharaEquip,CharaSimLoader}.cs`(CHR-12), `CharaSimControl/{AfrmEquip,AfrmItem,AfrmStat}.cs` | 장비창·능력치 합산 UI |

핵심 관찰:

* **툴팁은 모델에서 직접 그린다.** `GearTooltipRender2.Render`는 `Gear` + `StringLinker` +
  `CharaSimResource` 텍스처만 있으면 그려진다(캐릭터 없이도 `charStat == null` 분기가 있다).
* **문구는 `ItemStringHelper`가 정본**이고, 레이아웃은 `picH += 15` 같은 상수 진행이다
  (`RenderBase`: 이름 23px, 등급 15px, 구분선 7+1px, 아이콘 94px, 요구치 15px×2줄 …).
* 색은 `GearGraphics`의 상수다(예: 배경 `ARGB(204,0,51,85)`, 이름 흰색/주황, 요구 미충족은
  `BlockRedBrush ARGB(255,0,102)`, 스탯 변화 청록 `ARGB(102,255,255)`).
* `Gear`의 `Props`는 **enum 이름 기반**이다: `Enum.TryParse(subNode.Text, true, out GearPropType)`
  (Gear.cs 1411 부근 `default`). 숫자 이름은 제외한다.

---

## 1.5 실제 배포 폴더 구조 (`C:\NEXON\MAPLE\DATA`, 2026-12-04 사용자 제공)

Slice 2의 경로 규칙은 사용자가 공유한 실제 `DATA` 트리를 기준으로 한다. 이 구조를 모르면
`_outlink`·`String.wz`·`ItemOption.img`를 찾지 못한다.

```text
DATA/Base/Base.wz, Base_000.wz, Base.ini
DATA/Character/Character.wz, Character_000.wz      (루트 세트, 분류 폴더가 따로 있다)
DATA/Character/<분류>/<분류>.wz, <분류>_000.wz, <분류>.ini, _Canvas/_Canvas.wz …
      분류: Accessory Afterimage Android ArcaneForce AuthenticForce Bits Cap Cape Coat
            Dragon EquipBag Face Glove Hair Longcoat Mechanic Pants PetEquip Ring Shield
            Shoes TamingMob Weapon
DATA/Effect/Effect.wz (+ Particles, _Canvas 0~56)
DATA/Etc/Etc.wz, Etc_000~003.wz                    ← SetItemInfo.img, MobLocation.img, NpcLocation.img
DATA/Etc/Achievement/AchievementData … / Android/_Canvas …
DATA/Item/Item.wz, Item_000.wz                     ← ItemOption.img (잠재 옵션 정본)
DATA/Item/<분류>/<분류>.wz + _Canvas/                분류: Cash Consume Etc Install Pet Special
DATA/Map/Map.wz (+ Map/Map0~Map9, Back, Obj, Particle, Tile, WorldMap, _Canvas)
DATA/Mob/Mob.wz, Mob.ini (+ BossPattern, QuestCountGroup, _Canvas 0~113)
DATA/Morph/Morph.wz (+ _Canvas)
DATA/Npc/Npc.wz, Npc_000.wz (+ _Canvas 0~36)
DATA/Packs/Mob_00000~00002.ms, Skill_00000~00007.ms, digest.md5   ← `.ms` 배포본
DATA/Quest/Quest.wz (+ QuestData, _Canvas)
DATA/Reactor/Reactor.wz (+ _Canvas)
DATA/Skill/Skill.wz, Skill.ini (+ Dragon, MobSkill, _Canvas 0~123)
DATA/Sound/Sound.wz, Sound_000~054.wz
DATA/String/String.wz, String_000.wz               ← 루트에 하나뿐(분류 폴더 없음)
DATA/TamingMob/TamingMob.wz (+ _Canvas)
DATA/UI/UI.wz, UI_000.wz (+ _Canvas 0~21…)
```

관찰과 그에 따른 규칙:

1. **`String.wz`는 `DATA/String/` 한 곳**이다. 분류 세트(`Character/Cap/Cap.wz`)나 `Packs/*.ms`에서
   위로 올라가 찾아야 한다(현재 최대 3단계, `DATA/Packs/Mob_00000.ms` → `DATA/String/String.wz`).
2. **`_Canvas`는 분류 폴더마다** 있고 파일이 여러 개로 쪼개진다(`_Canvas_000.wz` …). `_outlink`의
   `Set/분류` 접두를 `DATA` 루트에 붙여 `DATA/<Set>/<분류>/_Canvas/_Canvas.wz`를 연다(여러 조각은
   `use_split_wz`가 병합). 문서 폴더 기준만 보면 `Character/Character.wz`를 열었을 때 실패한다.
3. **`ItemOption.img`는 `Item/Item.wz`(루트)** 안의 이미지다. 잠재 옵션 문구를 만들려면 이 이미지를
   한 번 열어 두고 `option`/`level`로 조회한다(앱이 캐시, `wcr-core`는 노드만 받는다).
4. **세트·등장 위치는 `Etc/Etc.wz`** 안의 `SetItemInfo.img`·`MobLocation.img`·`NpcLocation.img`다.
   `Item/Etc/Etc.wz`(아이템 기타 분류)와 이름이 같으므로 **폴더로 구분**해야 한다.
5. **몹·스킬은 `Packs/*.ms`로도 배포된다**. `.ms` 루트는 `Mob/`·`Skill/` 폴더를 갖고 그 안에
   `NNNNNNN.img`가 있다(`Mob_00000.ms` → `Mob/0100000.img`). 문서 이름이 `Mob_*`/`Skill_*`이면
   트리 첫 폴더로 종류를 정한다.
6. `TamingMob`은 `DATA/TamingMob`과 `DATA/Character/TamingMob` 양쪽에 있다. 스킬 툴팁의 탈것
   카드는 원본이 `Character/TamingMob/{id}.img`를 본다(우리는 Slice 3).

## 2. 크레이트 배치

```
wcr-wz        .img 노드·캔버스 픽셀·문자열 img (이미 있음)
   │
wcr-core      CharaSim 모델 + 문구 + 툴팁 IR + 레이아웃(측정 트레이트) + PNG 인코더
   │
wcr-render    소프트웨어 텍스처 페인터(글리프 래스터라이저 주입) → RGBA8 카드
   │
wcr-app       CharaSim 탭·String.wz 발견·미리보기 텍스처·PNG 저장
```

| 모듈 | 위치 | 내용 | 원본 근거 |
|---|---|---|---|
| `string_linker` | `wcr-core` | `StringTable` 15종, `StringResult`, `load/update`, `_update` 우선 조회 | `StringLinker.cs` |
| `chara::gear` | `wcr-core` | `GearPropType`, `GearType`, `GearGrade`, `Gear`, `from_node` | `Gear.cs` |
| `chara::item` | `wcr-core` | `ItemPropType`, `ItemSpecType`, `ItemType`, `Item` | `Item.cs` |
| `chara::text` | `wcr-core` | `ItemStringHelper` 이식: `gear_prop_string`, `gear_grade_string`, `gear_type_string`, `attack_speed_string`, `extra_job_req_string`, `job_name` | `ItemStringHelper.cs` |
| `chara::skill` | `wcr-core` | `Skill`(common/level/PVP/attackInfo/lt/rb/req/action/flags)·`HyperSkillType`·`merged_common`·`level_cap` | `Skill.cs`, `SkillPropertyResolver.cs` |
| `chara::mob` | `wcr-core` | `Mob`·`MobElemAttr`·`ElemResistance`·콤마 서식 | `Mob.cs`, `MobElemAttr.cs` |
| `chara::npc` | `wcr-core` | `Npc`(shop/link/component/illustration) | `Npc.cs` |
| `chara::setitem` | `wcr-core` | `SetItem`·`SetItemPart`·`SetItemEffectProp`·`OptionRef`·`Desc` 부위 합치기 | `SetItem*.cs` |
| `chara::potential` | `wcr-core` | `Potential`(info/string/level)·`OptionRef`·`applies_to`·`level_for_req_level` | `Potential.cs` |
| `chara::addition` | `wcr-core` | `Addition`·`AdditionType`·발동 조건/효과 문구 | `Addition.cs`, `AdditionType.cs` |
| `chara::tooltip::others` | `wcr-core` | 스킬·몹·NPC·세트 카드 | `SkillTooltipRender2`, `MobTooltipRenderer`, `NpcTooltipRenderer`, `SetItemTooltipRender` |
| `chara::link` | `wcr-core` | `NodeLookup`/`NodeBag`/`NoLookup` — 원본 `GlobalFindNodeFunction` | `WzComparerR2.WzLib` `GlobalFindNodeFunction` |
| `chara::{achievement,quest,map,reactor,morph,recipe,familiar,cashpackage,damageskin,equip,gear_level,npc_quote,world_archive,tooltip_help,string_tag}` | `wcr-core` | CHR-06 모델 12종+보조 4종(이슈 #31) | `Common/CharaSim/*.cs` — `Achievement.cs`·`Quest.cs`·`QuestReward.cs`·`Map.cs`·`Reactor.cs`·`Morph.cs`·`Recipe*.cs`·`Familiar.cs`·`CashPackage.cs`·`Commodity.cs`·`DamageSkin.cs`·`ExclusiveEquip.cs`·`AlienStone*.cs`·`AstraSubWeaponInfo.cs`·`GearLevelInfo.cs`·`GearSealedInfo.cs`·`NpcQuote.cs`·`WorldArchiveImageType.cs`·`TooltipHelp.cs`·`FormulaVersion.cs`·`StringTagConverter.cs`·`SummaryParams.cs` |
| `chara::tooltip::models` | `wcr-core` | CHR-06 모델의 **요약 카드**(전용 렌더러는 후속) | 위 모델 + `TooltipCard` IR |
| `summary` | `wcr-core` | 값 치환(`#x`·`#cooltimeMS`·`%`), `Calculator` 부분집합, `SummaryOptions` | `SummaryParser.cs`, `Calculator.cs` |
| `text::markup` | `wcr-core` | 색 스택·`#fc`·`#@`·`#t`·줄바꿈 → `RichText` | `Common/Text/Parser.cs` |
| `tooltip::card` | `wcr-core` | `TooltipCard`(줄·색 역할·아이콘·구분선·요구치 표) — **렌더 비의존 뷰모델** | `GearTooltipRender2.RenderBase`의 줄 순서 |
| `tooltip::layout` | `wcr-core` | `TextMeasure`로 줄 폭·줄바꿈·카드 높이 계산(결정적) | `TextRenderer.MeasureText` 대응 |
| `tooltip` (paint) | `wcr-render` | `GlyphSource` 트레이트(`measure`/`draw`) + `paint_card(&TooltipCard) -> Rgba8Image` + `FrameStyle`(등급 테두리) + `enlarge_nearest`(2배 픽셀) | GDI+ 그리기 + `GearGraphics.EnlargeBitmap`/`GearItemBorderPen*` 대응 |
| `tooltip_font` | `wcr-render` | `ab_glyph` 기반 `GlyphSource`(한글 포함, 순수 Rust) | `GearGraphics.ItemNameFont2` 등 |
| `compare::chara` | `wcr-core` | 두 모델/스냅샷 → `CharaDiff`(필드 차이·델타·`ChangeKind`) | `EasyComparer.Get*ID` + 렌더러의 diff 태그 |
| `compare` (paint) | `wcr-render` | `CharaDiff` → RGBA8 차이 패널(증가/감소/추가/삭제/변경 색) | `SkillTooltipRender2` `#$g`·`GearGraphics` 색 |
| `easycompare` 탭 | `wcr-app` | A/B 스냅샷·차이 미리보기·PNG 저장 | `EasyComparer.SaveTooltip` |
| `batch` | `wcr-app` | 백그라운드 PNG 대량 내보내기(진행률·취소·오류) | `EasyComparer`의 카테고리별 툴팁 저장 |
| `catalog` | `wcr-app` | `StringLinker` 표 → 이름 목록·트리 점프 | `CharaSimLoader` |
| `chara` 탭 | `wcr-app` | `Tab::CharaSim`, 미리보기·PNG 저장·StringLinker 연결 | `AfrmItem`/`AfrmTooltip` |

### 경계 규칙

* `wcr-core`는 **GPU·egui·폰트 파일을 모른다.** 폰트 메트릭은 `tooltip::layout::TextMeasure`
  트레이트로 주입하고, 카드의 위치 계산까지만 한다(골든이 결정적).
* `wcr-core`는 색을 **데이터**로만 갖는다(`Color` 상수, `GearGraphics` 값). 그리기는 모른다.
* `wcr-render`는 `wcr-core`의 `TooltipCard`/`TooltipLayout`만 받아 픽셀을 만든다. `Document`(WZ)를
  직접 읽지 않는다 — 앱이 모델을 만들어 넘긴다.
* **아이콘은 `_outlink`일 수 있다.** 최신 `Character.wz`는 캔버스를 `_Canvas` 세트로 분리하고
  제자리에는 1×1 자리표시자 + `_outlink = "Character/Cap/_Canvas/01000000.img/info/iconRaw"`만 둔다.
  앱의 `LinkedCanvasCache`가 문서 옆 `_Canvas/_Canvas.wz`를 한 번 열어 실제 캔버스를 디코드한다.
* **`String.wz` 탐색은 위로 3단계**다(`Character/Cap/Cap.wz` → 루트 `String/String.wz`).
* **사전 로드는 워커 스레드**다(실제 121,570개, 디버그 1.3초). 탭은 그동안 "읽는 중"을 보여 준다.
* `wcr-app`은 `Gear::from_node` → `GearTooltip::card(&gear, &linker)` → `paint_card` →
  `encode_rgba8` 순서만 안다. 파일 저장은 EXP-02 인코더를 그대로 쓴다(새 크레이트 없음).

### 왜 화면(egui)이 아니라 RGBA8인가

1. 툴팁은 **내보내기 대상**이다(EXP-02/04/05). 화면과 PNG가 같은 픽셀이어야 골든이 의미 있다.
2. `egui` 위젯으로 그리면 `egui_kittest` 스냅샷(창·GPU)에 의존한다. CPU 래스터는 3 OS CI에서
   픽셀 단위로 같다.
3. 화면에는 이미 만든 RGBA8을 텍스처로 올리기만 하므로 미리보기·저장이 같은 경로다.

---

## 3. 타입 스케치

```rust
// wcr-core::string_linker
pub enum StringTable { Eqp, Item, Mob, Npc, Skill, Skill2, Map, SetItem, Quest, Reactor,
                       FamiliarSkill, Achievement, WorldArchiveMob, WorldArchiveNpc, MonsterBook }
pub struct StringResult { pub name: String, pub desc: Option<String>, pub extra: BTreeMap<String, String> }
pub struct StringSources<'a> { pub string: Option<&'a WzNode>, pub item: …, pub etc: …, pub quest: …, pub reactor: … }
impl StringLinker {
    pub fn load(&mut self, sources: StringSources<'_>) -> usize;      // StringLinker.Load
    pub fn update(&mut self, sources: StringSources<'_>) -> usize;    // StringLinker.Update (덮어쓰기 병합)
    pub fn find_node_from_source(&self, path: &str, wz: SourceKind) -> Option<&WzNode>; // _update 우선
    pub fn eqp(&self, id: i32) -> Option<&StringResult>; /* … 표별 접근자 */
}

// wcr-core::chara::gear
pub struct Gear {
    pub id: i32,
    pub gear_type: GearType,
    pub props: BTreeMap<GearPropType, i32>,   // Gear.Props
    pub standard_props: BTreeMap<GearPropType, i32>,
    pub grade: GearGrade,
    pub has_tuc: bool, pub can_potential: bool, pub fix_level: bool,
    pub req_spec_jobs: Vec<i32>,
    pub limited_label: GearLimitedLabel,
}
impl Gear {
    pub fn from_node(id: i32, node: &WzNode) -> Result<Self>;   // Gear.CreateFromNode(정보 파싱 부분)
    pub fn value(&self, prop: GearPropType) -> i32;
    pub fn flag(&self, prop: GearPropType) -> bool;             // GetBooleanValue
    pub fn max_star(&self) -> i32;                              // GetMaxStar(starData)
}

// wcr-core::tooltip::card
pub struct TooltipCard { pub width: u32, pub icon: Option<IconRef>, pub blocks: Vec<CardBlock> }
pub enum CardBlock {
    Title { text: String, color: Color },          // 이름·등급·라벨
    Stars { count: i32 },
    Divider,
    Icon { width: u32, height: u32, scale: u32, rgba: Option<Vec<u8>>, alt: String },
    Req { level: i32, pop: i32, str: i32, dex: i32, int: i32, luk: i32, reduce: i32 },
    Line { spans: Vec<(String, Color)> },          // 요구·스탯·플래그 문구
    Job { text: String },
}
```

---

## 4. 수직 슬라이스

| 슬라이스 | 범위 | 완료 기준 |
|---|---|---|
| **Slice 1 (이번)** | `StringLinker` 15표·`_update` / `Gear`·`Item` `info` 파싱·`ItemStringHelper` 핵심 문구 / 장비·아이템 `TooltipCard`(이름·별·등급·요구치·스탯·플래그·직업) / CPU 페인터(RGBA8) / `Tab::CharaSim` 미리보기·PNG 저장 / `String.wz` 자동 발견 | `cargo xtask gate` + kittest + 실데이터 `String.wz` |
| Slice 2 | `Skill`/`Mob`/`Npc`/`SetItem` 모델·툴팁, `SummaryParser`·텍스트 마크업(`#c/#i/#DL/#R`), `CharaSimResource` 프레임 텍스처·아이콘, 잠재/에디셔널/플레임/스타포스 상세 | 골든 카드 4종 이상 |
| Slice 3 (완료, 2026-12-05) | `EasyComparer` 차이 하이라이트(CHR-11), `EXP-04` 대량 PNG, `EXP-05` 스킬 툴팁 일괄, `CharaSimLoader` 카탈로그 | 실데이터 3세트(Cap·Special·Mob .ms) 120장씩 0오류 |
| Slice 4 | 장비 시뮬레이션(CHR-12): `CharacterStatus` 합산·세트·스킬·잠재, 장비창 UI | 능력치 표 골든 |

### Slice 3에서 정한 것 (원본과 다르거나 새로 정한 것)

* **차이는 패널 한 장으로 그린다.** 원본은 구·신 툴팁 비트맵을 옆으로 붙이고(`SaveTooltip`),
  바뀐 줄을 렌더러가 `#$g`로 칠한다. 이식에서는 `CharaDiff`(IR) → `paint_compare` 한 장이라
  같은 정보를 좁게 보여 주고 **픽셀 골든**이 색·줄 순서를 고정한다. 스킬 카드 안의 초록 강조
  (`MarkExtraPropsToGreen`)는 하지 않는다 — 차이 목록이 그 역할을 한다.
* **비교 대상은 두 개의 살아 있는 문서가 아니라 A/B 스냅샷이다.** 창 하나에서 "A로 고정"하면
  모델(`Gear`/`Item`/`Skill`/`Mob`/`Npc`)을 **복사**해 두므로, 트리를 옮겨 다녀도 A가 바뀌지 않는다.
  두 WZ 파일을 동시에 여는 원본 흐름은 문서 두 개를 띄우는 Slice 4 이후로 미룬다.
* **카탈로그는 트리 경로를 계산해 선택한다.** 사전 항목은 ID만 있으므로 `catalog::locate`가
  배포 구조(이미지 이름/안쪽 노드/`skill/<id>`)를 차례로 시도한다. 없는 세트의 ID는 "그 세트를
  열어야 한다"는 메시지로 끝난다(넘겨짚지 않는다).
* **대량 내보내기는 이미지 수를 진행률의 분모로 센다.** 이미지 하나가 여러 카드를 낼 수 있는
  배포 구조(분류 이미지 안 아이템)가 있어 분모와 저장 수가 다를 수 있다(문서화한 의도).
* `#[스킬ID]속성` 참조는 **참조 스킬의 속성 식**만 모아 두고, 다른 스킬은 원본
  `SkillPropertyResolver`처럼 **참조 스킬의 마스터 레벨**로 계산한다(자기 참조만 지금 레벨).
  `summary::referenced_skills` + `wcr-app::charsim::build::cross_skills`. `wcr-core`는 다른
  WZ를 열지 않는다는 경계를 지킨다.

Slice 1에서 **의도적으로 미룬 것**: 잠재능력/에디셔널/플레임/스타포스 시뮬레이션, 세트·제네시스·
레벨/봉인 사이드 패널, `GearIcon` 외곽 텍스처(`CharaSimResource`), `ItemStringHelper`의
`GetGearPropString22`(22주년 스타일)·`ToCJKNumberExpr` 전량, 아이템 상세 툴팁의 30xx/04xx 분기.

---

## 4.5 렌더러 23종과 인라인 이미지 (2026-12-08, 이슈 #32)

원본 툴팁 렌더러 23종을 모두 옮겼다. 렌더러마다 **줄 순서·조건 분기**를 그대로 따르되, GDI+가
리소스 비트맵으로 그리는 장식(프레임·등급 보석·별·숫자 그림)은 카드 IR로 옮기지 않았다 — 그
자리는 카드 테두리(등급별 `FrameStyle`)와 글자로 대신하고, 그림이 **내용**인 곳(미니맵·썸네일·
모프 기본 그림·패밀리어 커버·퀘스트 보상 아이콘)만 [`IconImage`]를 받아 그린다.

| 무엇 | 어디 |
|---|---|
| 카드 조립(11종 + 전용 장비) | `wcr-core/src/chara/tooltip/models.rs` |
| 문구 표(`ItemStringHelper` 26종) | `wcr-core/src/chara/item_string.rs` |
| 마크업·퀘스트 태그(`#p`·`#o`·`#m`·`#t`·`#q`·`#y`·`#i`·`#v`·`#a`) | `wcr-core/src/text/markup.rs` |
| 인라인 줄(글자+그림) 배치·그리기 | `wcr-core::tooltip::{TooltipSpan, CardBlock::InlineLine}` · `wcr-render::tooltip::layout_inline` |

**인라인 이미지 설계**: `#@id/w/h@`는 파서가 [`InlineImage`] 자리로 남기고(글자 사이 순서 유지),
`push_inline`이 이미지 표(앱·테스트가 넘기는 `InlineImageLookup`)에서 그림을 찾아
`CardBlock::InlineLine`을 만든다. 표에 없는 그림은 원본처럼 **그리지 않는다**(글자는 그대로).
그림은 원본 크기 이하로만 그린다(원본 GDI+도 `#@w/h@`를 확대하지 않는다) — 32px 아이콘이 든
줄은 15px보다 높아진다.

**원본과 다른 점(의도)**: `CharaSimResource`(별도 저장소) 텍스처가 없어 프레임·등급 보석·별
그림·데미지 스킨 숫자 그림을 글자/색으로 대신한다. 데미지 스킨 카드는 어떤 숫자 표기로 그리는지를
보여 준다(`GetCustomSample`의 `numberStr` 분기 그대로). 캐시 패키지의 구성품은 앱이
`Commodity`를 넘겨 줄 때만 채워진다(현재 앱은 상품 표를 로드하지 않는다).

---

## 5. 검증 전략

| 층 | 방법 |
|---|---|
| 모델 | 합성 `WzNode` 픽스처로 `Gear::from_node`/`Item::from_node` 단위 테스트(속성 이름 → enum, 등급·tuc·잠재 플래그) |
| 문구 | `ItemStringHelper` 표를 골든 텍스트로(`golden/charasim/*.txt`), `verify-golden`으로 바이트 고정 |
| 레이아웃 | `FixedWidthMeasure`로 줄 폭·높이·카드 크기 결정적 검증 |
| 페인트 | 스텁 `GlyphSource`(글자당 사각형)로 픽셀 검사 — 폰트 파일 없이 CI에서 동작 |
| 폰트 | `ab_glyph`(epaint가 이미 쓰는 크레이트, 순수 Rust). 실폰트는 `WCR_KOREAN_FONT`/시스템 폰트 |
| UI | `egui_kittest`: 장비 노드 선택 → 탭 표시 → "PNG로 저장" → 파일 생성 |
| 실데이터 | `/workspace/wz-real/String/String.wz`(KMST1208)·`Character/{Cap,Weapon,Coat,Cape,Face,Hair,…}`·`Item/{Etc,Pet,Special}`로 15표 로드·`Gear`/`Item` 파싱·카드 페인트. 2026-12-04: 장비 8,934 + 아이템 5,952 오류 0, `_outlink` 아이콘 100% 해석 |

`String.wz`는 게임 자산이므로 **커밋하지 않는다**(AGENTS §2.5). 실데이터 검증은 수동 스크립트로
하고 결과 수치만 보고서·`progress.md`에 남긴다.

---

## 6. 열린 결정

1. `ab_glyph`를 `wcr-render` 의존성으로 넣는다(ADR 0013 D3). `RULES`의 `allowed_deps`에 추가하는
   **별도 커밋**이 필요하다.
2. `GearPropType`은 C# enum 값을 그대로 옮긴다. `GearType`은 C#이 `(GearType)(code / 10000)`처럼
   **정의되지 않은 값도 캐스팅**하므로 Rust enum 대신 `i32` 뉴타입 + 상수로 둔다(같은 숫자·이름).
3. 문자열은 한국어 정본만 옮긴다(원본도 한국어/중국어 혼재). 다국어는 미정(`progress.md` 미해결).
4. `CharaSimResource` 텍스처(프레임·아이콘 테두리)는 Slice 2에서 `UI.wz`로부터 읽는다. Slice 1은
   단색 배경·구분선으로 근사하고 그 사실을 카드 스타일 주석에 적는다.
