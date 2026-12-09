# 진행 상태 (기능 ID 체크리스트)

기능 ID와 근거·난이도·함정은 `docs/feature-map.md` §5에 있습니다. 이 파일은 **상태만** 기록합니다.
기능을 마치면 해당 행을 갱신하고, 원본 근거가 달라졌으면 `feature-map.md`도 함께 고칩니다
(`AGENTS.md` §5).

상태 값: `TODO` · `부분` · `완료` · `보류`

| ID | 기능 | 크레이트 | 상태 | 메모 |
|---|---|---|---|---|
| WZ-01 | WZ 트리 열기(PKG1/PKG2), base.wz 병합 | wcr-wz::container + folder | 완료 | PKG1 트리·base.wz 병합·확장 WZ 자동탐지·KMST1125 분할 WZ 병합(키 판별·버전/오프셋 검증·파일별 이미지 색인·합성 골든). 분할 조각은 PKG1/PKG2 어느 쪽이든 병합하고, `.ini`의 `LastWzIndex`보다 뒤 조각이 있으면 경고를 남긴다. **폴더 레이아웃(`loadWzAsFolder`)** 도 완료: 최상위 빈 디렉터리를 같은 이름 하위 폴더 세트로 채우고(폴더마다 재귀), `Base.wz`는 부모 폴더의 형제 세트를 본다. 폴더 이름과 `.wz` 이름이 달라도 `.ini` 짝이 하나면 연다(ADR 0005). 실제 세트 7종 + `Quest`/`Morph`의 `_Canvas` 연결 검증. 교차 리뷰 보완(12-03): 분할 병합이 `use_split_wz` 대신 `auto_detect_ext_files`에 가려지던 옵션 처리 수정, 폴더 세트 파일 색인 u16 넘침 검사 |
| WZ-02 | 암호 해제(AES/BMS·KMS·GMS, List.wz) | wcr-wz::crypto | 부분 | AES-256 키 스트림·KMS/GMS IV·문자열 마스크·키 판별 구현. `List.wz` XOR 미구현 |
| WZ-03 | 신형 암호(Snow2, ChaCha20) | wcr-wz::crypto | 부분 | **Snow2·ChaCha20 구현 완료**(`crypto::{snow2,chacha20}`): Snow2는 원본 C# 테이블(`alpha`/`alphainv`/`T0~T3`)·32회 초기 클로킹·16워드 키 스트림을 그대로 옮겼고 4의 배수가 아닌 꼬리는 보존한다(원본 `CryptoStream`은 버린다). ChaCha20은 RFC7539 벡터로 검증했고 원본 `ChaCha20Reader`의 **레코드가 64바이트 경계에서 끝나면 카운터를 0으로 되돌리는** 규칙(`reset_counter`)을 제공한다. 남은 것: PKG2(KMST1201~1206) 디렉터리 문자열 키·`List.wz`(WZ-02) |
| WZ-04 | PKG2 헤더 해시·버전 프로파일 | wcr-wz::pkg2 + container | 완료 | **KMST1208 완료**: 383바이트 난수 헤더(위치별 마스크·Gather), 버전 문자열 이중 HMAC-SHA256(`hash_version` 0x62D35AC48C7A7391)·`ComputeHash2` 검증, 위치 의존 키로 엔트리 수/노드 타입/이름(UTF-16)/길이·체크섬/이미지 오프셋 복호, 오프셋 역순 짝맞춤. 실제 `String`·`Morph`·`_Canvas`(15파일) 세트 검증. KMST1201~1206은 `Unsupported`(진단만) |
| WZ-05 | img 해제(zlib), 체크섬, hashed offset | wcr-wz::image | 완료 | 태그 8종·값 타입 10종·문자열 참조(0x73/0x1B, 0x00/0x01/0x04)·체크섬·zlib(직접 인플레이터, 부분 해제)·청크 암호 폴백·소리/다각형/UOL/RawData/동영상 메타·`.lua` 본문. 실제 이미지 19,084개 파싱. 텍스트 img는 WZ-06 |
| WZ-06 | 텍스트 포맷 img(V1/V2) | wcr-wz::image | 완료 | **완료**: `image::text`가 `#Property`(V1: `키 = 값`, `{` 블록, `!l`/`!s`/`[UOL]`, 이스케이프, 주석 `#`·`'`·`/`), `Root <Property>`(V2: 탭 들여쓰기, `<I2/I4/I8/UI4/R4/R8/BOOL/String/Vector/Empty/Property>`, `<Multi-Line/>`, `[no_binary]`), `.txt` 원문을 판독한다. 판별 순서는 원본 `TryExtract`와 같고(`.txt`→V1→V2→바이너리), `<Canvas>`/`<Sound>`/`<UOL>`/`<Convex>`/`<RawData>`/`<Unknown>` 타입은 원본도 지원하지 않아 `Unsupported`. 합성 골든 2종, 실제 MS 안 텍스트 V2 4개(`Mob/BossPattern/*.img`) 검증 |
| WZ-07 | 텍스처 디코드(12포맷 + scale/form, 517) | wcr-wz::texture | 완료 | `Wz_TextureFormat` 코드표(1~4100)·비압축 크기 + **픽셀 디코드 → RGBA8**: ARGB4444/8888/1555, RGB565(+scale 16), DXT1/3/5, BC7(`BC7Decomp` 스칼라 이식, 4배수 폭 보폭 규칙), RGBA1010102, R16(상위 바이트), A8·DXT1·RGBA32Float(원본에 변환 분기가 없어 우리 정의 — ADR 0004), 다중 페이지. 골든 `golden/texture/decoded_report.txt`. 실제 세트 전량 디코드 34,482캔버스/2억 47만 픽셀 오류 0건(BC7 2,910·DXT3 56·ARGB4444 31,021·ARGB8888 495), BC7은 외부 디코더와 바이트 일치. 교차 리뷰 보완(12-03): 캔버스 `scale` 32 이상에서 `1 << scale` 시프트 패닉 제거, KMST1185 18바이트 MP3 헤더를 `Mp3`로 판정, 파일 끝을 넘는 이미지 크기를 할당 전에 거부 |
| WZ-08 | 사운드(MP3/PCM/Binary) | wcr-wz::sound | 완료 | **완료**: [`WzImage::extract_sound`]가 MP3는 원시 데이터, PCM은 44바이트 RIFF/WAV 헤더(`fmt ` 16바이트·`data`)를 합성해 돌려준다. 바이너리 예외(`ms==1000 && 주파수==길이`)는 원본이 `null`을 주지만 여기서는 **원시 바이트**로 준다(덤프용, 모듈 주석에 명시). `sound_bytes`에 256MB 상한. 실제 `Sound` 세트 1,808개(전부 MP3, 162,374,808B) 추출 오류 0건, 합성 골든에서 PCM/Binary 헤더·바이트 검증 |
| WZ-09 | MCV 비디오 파싱 | wcr-wz::video | TODO | 모듈 없음 |
| WZ-10 | MS v1/v2 컨테이너 | wcr-wz::ms | 완료 | **완료**: `MsFile`이 헤더(난수 건너뛰기→소금 복호→해시 검증, v2는 암호화된 버전 바이트도 해시에 포함)·엔트리 테이블(v1 Snow2 / v2 ChaCha20, 64바이트 블록·레코드 경계 카운터 초기화)·`GetDirTree`·이미지 복호(v1은 앞 1024바이트를 두 번, v2는 앞 1024바이트만 ChaCha20·나머지 평문)를 구현. 키는 파일명+소금 FNV-1a → 10진 자릿수 → 엔트리별 16바이트 키. 엔트리 체크섬(`flags+start+size+aligned+unk1+Σkey`) 검증. 트리 노드는 `WzValue::MsImage`(엔트리 색인). 실제 `Mob_00000~00002.ms` 엔트리 9,080개·이미지 9,080개·노드 3,611,549·캔버스 444,352·픽셀 53,614,730B **오류 0건**, 합성 v1/v2 골든 2종 |
| WZ-11 | 문자열 풀/UOL/노드 유틸 | wcr-wz::node | 완료 | **완료(요청 범위)**: 중복 이름 접근(`find_all`/`find_last`/`child_at`/`indices_of` — 원본 인덱서는 마지막 것을 준다), 부모 기준 상대경로 정규화(`..`/`.`/절대경로, 루트 위로 나가면 `Escaped`), UOL 사슬 해석(순환·상한 방어, `UolResolution::{Found,Missing,Escaped,Cycle}`), **이미지 경계를 넘는 해석**(`WzPackage::resolve_uol`: `*.img`를 만나면 열어 안쪽으로, `..`로 이미지 밖으로 나가면 컨테이너 트리로). 실제 세트 UOL 572개 전부 해석(누락·순환·오류 0). 남은 것: arena 전환·문자열 풀 intern은 `wcr-core`(StringLinker) 단계에서 |
| WZ-12 | 이미지 스캐너 폴백(seotbeo) | wcr-wz::scanner | TODO | |
| WZ-13 | 패처(증분 패치) | wcr-wz::patcher | TODO | |
| CHR-01 | 장비 모델 | wcr-core::chara::gear | 부분 | **Slice 1(12-04)**: `GearPropType` **194개를 값 그대로** 옮기고 `Gear::from_node`가 `info` 자식 이름을 대소문자 무시로 파싱한다(원본 `Enum.TryParse`, 숫자 이름 제외). `GearType` 160개 값은 `i32` 뉴타입+상수(`from_code`는 원본 `GetGearType`의 `code/10000` 규칙·135/119/179 특례, 아스트라 표는 Slice 2), `GearGrade`/`fixedGrade` 매핑, `has_tuc`·`can_potential`(subWeapon·SpecialCanPotential·tucIgnore)·기계/드래곤 예외, `reqJob`류 기본값 0, 악마방패 `incMMP→incMDF`, `GetGender`, `max_star`(starData)까지. 아이콘(`info/iconRaw`)은 앱이 디코드해 카드에 넣는다. 남은 것: 잠재(`Option`)/플레임(`addition`)/성장(`level`)/`limitedLabel` 외 세부, 아스트라·제네시스 표. **적대적 교차 리뷰 뒤(12-04, 실제 `Character/*` 6세트 8,934장비)**: `.NET Enum.TryParse`처럼 `info` 키의 앞뒤 공백을 무시해 `reqJob `·`reqLevel `(실데이터 100여 개)을 읽고, `GearType::TAMING3`(199)을 채웠다. 실데이터에서 `Gear::from_node` 오류 0·카드 panic 0, 라벨 없는 값(139 barehand·160/169 미정의·170 cashWeapon)은 원본도 라벨이 없어 그대로 둔다 **이슈 #31(12-08)**: 원본 `Gear`의 나머지를 채웠다 — `info/level/info/*`(성장 단계·`case` 확률·무작위/장비 스킬)·`info/sealed/info/*`(봉인)·`info/variableStat`·`info/abilityTimeLimited`(+`MakeTimeLimitedPropAvailable`)·`info/onlyUpgrade`·`info/epic/hs`·`info/specificTarget*/desc`, `Upgrade(infoNode, count)`(100 미만 속성만 합산·`tuc` 감소), `RestoreStandardProperties`, `Diff`, `GetMaxStar`의 제네시스(22/25)·데스티니·아스트라(15/20/30) 표, `GetGenesisSkillList`, `CombineProperties`/`V2`. `GearType::from_code`의 아스트라 표(0~54)도 옮겼다. **원본 대조로 고친 것**: `starData` 마지막 행은 seotbeo 원본이 `138 → (30, 15)`인데 Rust가 `138 → 25`·`160 → 30`(다른 계보 값)이었다 — 원본 표로 맞췄다. 값 읽기는 원본 `GetValueEx<int>`처럼 숫자 문자열도 받는다 |
| CHR-02 | 아이템/기타 | wcr-core::chara::item | 부분 | **Slice 1(12-04)**: `ItemPropType` 55·`ItemSpecType` 8·`ItemCoreSpecType` 17 값을 그대로 옮기고 `Item::from_node`가 `info`(lv·grade 숫자/문자·consumableFrom·endUseDate·samplePath·addTooltip·exp_*)와 `spec`(recipe 포함)·`corespec`(tradeBlock 제거)을 파싱한다. `ItemType`(2~5백만 대역)·캐시/코스메틱 판정. 툴팁 카드는 이름·분류·가격·교환 제한·설명 6줄까지(원본 `ItemTooltipRender2`의 기간·펫·마크업은 Slice 2). **적대적 교차 리뷰 뒤(12-04, 실제 `Item/{Etc,Pet,Special,Item}` 5,952개)**: `Item::from_node` 오류 0·카드 panic 0. 실제 `Item.wz`는 분류 이미지(`0200.img`) **안쪽 노드**가 아이템이라 앱이 그 노드를 선택받도록 고쳤다(예전에는 이미지 노드만 받아 아이템 카드가 나오지 않았다) |
| CHR-03 | 스킬 | wcr-core::chara::skill | 부분 | **Slice 2(12-04)**: `Skill::from_node`가 `common`(maxLevel 포함)·`level/<n>`·`PVPcommon`·`attackInfo/<직업>`·`lt`/`rb`·`req`(레벨·양·선행 스킬)·`action`·`hyper`(S/P/A)·`hyperStat`·`vSkill`·`origin`/`ascent`·`masterLevel`·`limited`/`relationSkill`/`addAttack`/`assistSkillLink`/`blockInBossFieldset`를 읽고, `PreBBSkill`·`max_level`·`level_cap`(컴뱃오더스/V스킬/에반 100)·`merged_common`·`property`(대소문자 무시)를 제공한다. `String.wz/Skill.img`의 `h`/`h1..`/`h_<레벨>`/`ph`/`hch`는 `StringLinker::skill_text`가 들고 있다. 카드는 이름·마스터 레벨·desc·현재/다음 레벨 요약·선행 스킬·속성 요약·연결 스킬을 보여 주고, 탭에서 레벨을 바꿀 수 있다. 실데이터: `Skill` WZ 세트가 로컬에 없어(`Packs/Skill_*.ms`만 존재) 합성 픽스처로만 검증. 남은 것: `#[스킬ID]속성#` 참조, 딜레이/범위/탈것 카드, 스킬 아이콘 줄 **이슈 #1 교차 리뷰 뒤(12-05)**: `property`가 `common/X`와 `level/1/x`를 함께 훑어 대문자 공통값이 이기던 것을 레벨 덮어쓰기 우선으로 고쳤고, `skill_card`가 요약문 없는 스킬에 `[다음레벨 1]` 머리글만 남기던 것을 없앴다. 레벨 입력은 `level_cap()`(컴뱃오더스·V스킬 100)을 쓰고 0레벨도 고를 수 있다. |
| CHR-04 | 몹/NPC | wcr-core::chara::{mob,npc} | 부분 | **Slice 2(12-04)**: `Mob::from_node`(레벨·HP/MP(`finalmaxHP` 우선)·공격/방어/방어율(-1 기본)·명중/회피/넉백/경험치·boss/undead/… 플래그·`elemAttr`(I/L/F/S/H/D/P)·link·revive)와 `MobElemAttr`(×△○◎ 두 줄), `Npc::from_node`(shop/link/component/illustration/default). 카드는 이름·ID·그림(`stand/0`→…→`info/default/0`)·플래그·스탯·속성·소환·등장 위치를 보여 준다. 등장 위치는 `DATA/Etc/Etc.wz`의 `MobLocation.img`/`NpcLocation.img`(지연 로드). **실데이터 `Mob_00000.ms` 9,059몹 중 3건 카드 확인**(WCR_REAL_WZ_DIR). 남은 것: 아바타 `avatarLook` 합성, NPC 일러스트 합성, 몬스터북/월드아카이브; **적대적 교차 리뷰 뒤(12-04)**: 고정 데미지 플래그가 값(`fixedDamage`)을 빠뜨린 것을 원본 `MobTooltipRenderer`처럼 `[{n}의 고정 데미지를 받음]`으로 고쳤다. **이슈 #1(12-05)**: `[바디어택]` 조건이 반전되어 `bodyAttack = 1`인 몹에서 사라지던 것을 바로잡았다(픽스처 `golden_charsim.rs`에 `bodyAttack = 1`을 더했고 `golden/charasim/mob_card.txt` 자체는 바뀌지 않았다). **Slice 3(12-05)**: `info/link` 그림 — 원본 `Mob.CreateFromNode`/`Npc.CreateFromNode`처럼 자기 그림이 없으면 연결된 몹/NPC 이미지(`Mob/0100200.img`)의 `stand/0`… 을 쓴다(`wcr-app::charsim::build::linked_portrait`). 합성 픽스처(`sample_mob_link_wz_bytes`)로 그림이 나오는 것을 검증. 남은 것: 아바타 `avatarLook`·NPC 일러스트 |
| CHR-05 | 세트/레시피/패밀리어 | wcr-core::chara::setitem | 부분 | **Slice 2(12-04)**: `SetItem::from_node`가 `setItemName`/`completeCount`/`parts`/`expandToolTip`/`ItemID`(값·`representName`/`typeName`/`byGender`)/`Effect`(`Option`·`OptionToMob`·`activeSkill`·`bonusByTime`·일반 속성·다중 값)/`Desc`(weapon·subweapon·pocket·emblem 부위 합치기)를 읽는다. 카드는 세트 이름·부위 목록(이름/분류 우측 정렬)·`n세트효과`·잠재 옵션(앱이 `ItemOption.img`로 해석)을 보여 준다. 레시피·패밀리어는 Slice 3(→ 이슈 #31에서 `Recipe`·`Familiar` 모델과 요약 카드를 넣었다) **이슈 #1(12-05)**: 부위 번호 `i32::MAX`에서 `+1`이 넘쳐 패닉하던 것과, `Desc/weapon`이 한 부위에 섞인 모자를 통째로 지우던 것을 고쳤다(맞는 ID만 덜어 낸다). |
| CHR-06 | 퀘스트/업적/리액터/모프/맵/월드아카이브 | wcr-core::chara | 완료 | **이슈 #31(12-08)**: 모델 12종+보조 4종을 `from_node`로 이식했다 — `Achievement`(점수·분류·선행·미션·보상·분류 한국어 표), `Quest`+`QuestReward`(QuestData 이미지와 QuestInfo 항목 두 모드, Check/Act는 `NodeLookup`), `Map`(info·miniMap·life·portal·illuminantCluster, 연결 맵), `Reactor`(link 순환 방지·클립), `Morph`(`_outlink` 그림), `Recipe`(+`RecipeItemInfo`/`RecipePropType`), `Familiar`, `CashPackage`/`Commodity`(+`CommodityPriceInfo` 정렬), `DamageSkin`, `ExclusiveEquip`/`AlienStone`/`AstraSubWeaponInfo`, `GearLevelInfo`/`GearSealedInfo`, `NpcQuote`(태그 치환), `WorldArchiveImageType`, `TooltipHelp`, `FormulaVersion`, `StringTagConverter`(`DateListWZ2`), `SummaryParams`. 다른 이미지 조회는 `chara::link::{NodeLookup, NodeBag, NoLookup}`(원본 `GlobalFindNodeFunction`)로 분리해 코어가 문서를 소유하지 않게 했다. 값 읽기는 원본 `GetValueEx<int>`처럼 **숫자 문자열도** 읽는다(`read_int_ex` — 실제 `Map/life/*/id`가 문자열). 앱 `CharaSimKind`도 10종 늘려 경로(`Achievement/AchievementData`, `QuestData`, `Recipe_*.img`, `Morph`, `Reactor`, `Familiar`, `DamageSkin.img`, `ExclusiveEquip.img`)를 해석하고 요약 카드(`tooltip::models`)를 만든다. 실데이터: `QuestData` 200장 파싱 오류 0, `Morph` 표본 10건, `Map` 표본 200건(링크 맵 16건 전부 미니맵 채움), `Character/Cap` 60건(최대 별·`Upgrade`) — 업적·리액터·패밀리어·캐시·데미지 스킨·전용 장비·상품·NPC 대사 세트는 이 데이터에 없어 합성 픽스처로만 검증했다(`crates/wcr-core/tests/real_charsim_models.rs`). 남은 것: 전용 툴팁 렌더러(후속 이슈), 캐시 패키지의 실제 배포 경로(`Item/Cash` 패키지 노드) 연결. **독립 교차 리뷰(12-08)**: 앱 맵 카드가 `info/link`만 있는 껍데기 맵(실데이터 링크 맵 4,198건 중 4,185건)을 판별하지 못해 "모델을 찾지 못했다" 오류가 났고, 판별을 통과해도 연결 맵의 미니맵·몹·NPC가 비어 있었다 — `matches_node(Map)`이 `info/link`를 받고, `build`가 같은 문서에서 연결 맵 이미지를 열어 `NodeBag`(`Map/Map/Map<구역>/<ID>.img`)으로 넘긴다(실데이터 표본 200건의 링크 맵 16건 전부 미니맵이 채워짐). 실데이터 맵 테스트의 `NodeBag` 키도 모델 경로로 고쳐 링크 처리를 실제로 증명한다. **2차 교차 리뷰(12-08, 사용자 직접 지적 5 Blocker·14 Major·12 Minor)**: `CombineProperties`가 `incAllStat`+`incMHP`+`incMMP`에서 HP·MP를 두 번 내던 것(원본 `goto case incMMP` 누락), 스칼라 `onlyUpgrade`/`abilityTimeLimited`, `NodeBag` 경로 정규화·중복 제거, `QuestReward::total_prob`·`gear` 산술 오버플로 패닉, `read_int_ex`의 `NaN`/`Inf` 포화, 리액터 링크 7자리 0패딩, `QuestItem` 기본 성별(2), 캐시 스킨 이외 `StringTag` 달력 검사, 이미지 루트 전용 모델 판별(리액터 하위 노드 `리액터 0` 카드), `DATA/` 폴더 레이아웃 판별·`MAPLE` 오판, `QuestData`에 `QuestInfo`가 없을 때 `Check`/`Act` 유실, `Recipe_<id/10000>.img`·7자리 패딩 카탈로그 경로를 고쳤다. 원본과 같은 동작이라 고치지 않은 지적(`achievement`의 `event` 소분류, `#k`/`#kk` 순서, 닫히지 않은 태그의 `#` 소비, `Compare` 가중치 센티널, `termEnd` 음수)은 근거를 PR 코멘트에 적었다. |
| CHR-07 | 문자열 결합(StringLinker) | wcr-core::string_linker | 완료 | **완료(12-04, Slice 1)**: 사전 15개를 `StringTable`로 고정하고 이미지별 순회 규칙(`Eqp.img` 3단, `Etc.img`/`Map.img` 2단, 나머지 1단), `name`/`desc`/`func`/`pdesc`/`streetName`+`mapName`, 자식 값 전부 `extra` 복사(`AddAllValue`), `Update` 병합(값이 없는 항목은 이전 값 유지), `MonsterBook`의 Mob 이름 복사, 항목 노드 UOL 추적(상한 16)을 옮겼다. 실제 `String.wz`(KMST1208) 26개 이미지 로드 검증. 남은 것: `find_node_from_source`(노드 소유 구조에서는 앱이 경로로 조회), Skill의 `SkillH`/`SkillExtraH` 목록(Slice 2). **적대적 교차 리뷰 뒤(12-04)**: 항목마다 `find_path`로 자식 목록을 선형 탐색하던 O(n²)를 없애(이미 순회 중인 노드를 그대로 쓰고 UOL만 경로로 따라감) 실제 `String.wz` 121,570개 로드가 **5.98s → 1.30s**(디버그)가 됐다 **이슈 #1(12-05)**: `update = true` 병합이 기존 `desc`/`h`를 지우던 것과, `h = ""`일 때 `h1`로 폴백하지 않던 것을 고쳤다. **Slice 3(12-05)**: 사전 순회(`iter_table`)를 더해 카탈로그가 ID 순서로 표를 읽는다(실제 `String.wz` 40,207개 장비 이름). |
| CHR-08 | 요약문 확장(SummaryParser) | wcr-core::summary | 부분 | **Slice 2(12-04)**: `substitute`가 `#속성`을 그 레벨의 값으로 바꾸고 `#c…#`로 감싼다(긴 이름 우선, `comboConAran` 전역 변수, `#[id]prop`은 원문 유지). `evaluate`가 `Calculator` 부분집합(x=레벨, `+ - * /`, 괄호, `u`/`d`/`min`/`logN`)을 계산하고 `cooltimeMS`→초(2자리)·`…PerM`→%(1자리) 변환을 옵션으로 켠다. 원본과 다른 점: 값 뒤 `%`를 유지한다(ADR 0014 D3). **Slice 3(12-05)**: `#[스킬ID]속성` 참조를 풀되, 다른 스킬은 원본 `SkillPropertyResolver`처럼 **참조 스킬의 마스터 레벨**(`GetCommon(MaxLevel)`)로 계산하고 자기 참조만 지금 레벨을 쓴다(교차 리뷰에서 지금 레벨로 계산하던 것을 고쳤다). 남은 것: `MarkExtraPropsToGreen`/비교 하이라이트; **적대적 교차 리뷰 뒤(12-04)**: `substitute`가 `#c`/`#k`/`#fc…`를 값 토큰으로 보고 지워 실제 스킬 문구 21,262개 중 `#c`를 쓰는 **5,333개 전부**의 색이 사라지고 뒤 문장까지 물들던 것을 원문 유지로 고쳤다. 같은 리뷰에서 해석된 접두 뒤 글자를 삼키던 것(`#x2` → `6`만), 끝의 짝 없는 `)`에서 NaN이던 것(원본은 80003671·2·7을 위해 무시), `log1`/`log0`이 `inf`/`-0`으로 찍히던 것, 끝의 이스케이프 개행(`\r\n`)이 빈 줄로 남던 것(실데이터 42건)을 원본 동작에 맞췄다. **이슈 #1(12-05)**: 20,000중첩 괄호의 스택 오버플로(SIGABRT, 깊이 64 상한), `log10(1000)`=2(부동소수 오차), `%`를 무시해 `10 % -3`=7, `log1e309`의 `inf` 밑, 닫는 `#` 뒤 영문(`#c10%#HP`)·`#t<id>#` 삭제, 속성 `c`가 `#c`를 덮던 것, `ignore_eval_error: false`에서 실패 토큰 삭제, `&Skill`의 `_level` 무시, `#cooltime`·`#cr%`가 `#c`로 쪼개져 열린 색을 넣던 것을 고쳤다. |
| CHR-09 | 텍스트 마크업 파서 | wcr-core::text::markup | 부분 | **Slice 2(12-04)**: `parse`/`parse_with`가 `#c`·`#$<key>`(`g`/`x`/`y`/`e`/`S`)·`#fc0xAARRGGBB#`·`#k`·`#`(스택 empty면 `#c`)·`#@id/w/h@`(자리 수집)·`#t<id>#`(이름 해석기)·`\n`·`\r`·`\c`·`\\`를 처리해 `RichText`(줄·색 조각)를 만든다. 폰트 스택(`#$^`/`#$$`)은 카드에 폰트가 하나라 무시. 퀘스트 인라인 이미지는 Slice 3 **이슈 #1(12-05)**: 폰트 태그 `#$^b`가 키 글자를 글자로 남기던 것, 잘못된 hex(`#fcZZZZZZZZ#`)가 9글자를 지우던 것, 닫히지 않은 `#@100원`이 가짜 인라인 이미지를 만들던 것을 고쳤다. |
| CHR-10 | 툴팁 레이아웃/페인트 | wcr-core::tooltip + wcr-render | 부분 | **현재 남은 것(2026-12-09, 이슈 #32 이후)**: `CharaSimResource` 프레임·아이콘·별(리소스 저장소), 클립보드 "툴팁 텍스트 복사", 캐시 패키지 실제 상품(`Commodity`) 로딩, 아바타 미리보기(`ToolTIpPreview`), 일괄 내보내기 필터 확장(`BatchFilter`는 전체·장비·아이템·스킬·몹·NPC뿐 — 맵·퀘스트·업적·월드아카이브 등 신규 렌더러 대상 없음). 아래 Slice 1·2 기록의 "남은 것"(23종 렌더러·`GetGearAttributeString`·마크업·잠재/플레임)은 #32에서 해소됐다. **Slice 2(12-04)**: `CardBlock`에 `Section`·`Row`·`Portrait`를 더하고 `wcr-render`가 등급별 `FrameStyle`(원본 `GearItemBorderPen*` 색)·모서리 강조·`enlarge_nearest`(2배)·초상 그림(비율 유지)·두 칸 줄을 그린다. 스킬·몹·NPC·세트 카드가 같은 IR을 쓴다. 아이콘은 `_outlink`(DATA 루트 기준 `_Canvas`)와 `_inlink`(이미지 안) 모두 해석. **Slice 1(12-04, ADR 0013)**: `TooltipCard`(별·이름·등급·라벨·구분선·아이콘+요구치 94px·직업·스탯·업그레이드 횟수·잠재 불가·가위)를 원본 `GearTooltipRender2.RenderBase` 순서로 만들고, `wcr-render::tooltip`이 **RGBA8 소프트웨어 페인터**로 261px 카드를 그린다(`ab_glyph` 글리프 주입, 테스트는 스텁). 앱 `CharaSim` 탭이 미리보기·PNG 저장(EXP-02 인코더). 골든 `golden/charasim/*.txt`. 남은 것: 23종 렌더러, `CharaSimResource` 프레임·아이콘 테두리, `GetGearAttributeString`·마크업(`#c`)·잠재/플레임 상세(Slice 2). **적대적 교차 리뷰 뒤(12-04)**: `String.wz`를 첫 선택 프레임에서 통째로 읽어 창이 ~6초 멈추던 것을 워커 스레드로 옮기고(탭에 "읽는 중"), 문자열 사전 탐색을 문서 위 3단계까지 넓혀(`Character/Cap/Cap.wz` → 루트 `String/String.wz`) 실제 분류 세트에서 이름이 나오게 했으며, **`_outlink` 아이콘**을 옆 `_Canvas` 세트에서 읽어(옆자리는 1×1 자리표시자) 실제 장비 카드에 아이콘이 그려지고, 긴 한글 낱말을 글자 단위로 접고(CJK), 같은 이름 PNG가 앞 파일을 덮어쓰지 않게(`-2`) 했다. 실제 `Cap` 카드(261×171)에서 이름 "갈색 항공 모자"·`_Canvas` 아이콘 확인; **적대적 교차 리뷰 뒤(12-04, Slice 2)**: 두 칸 줄(Row)의 긴 왼쪽 이름이 오른쪽 분류 칸과 겹쳐 둘 다 읽을 수 없던 것을, 오른쪽 폭을 먼저 재고 왼쪽을 `..`로 자르도록(원본 `Compact`) 고쳤다. **이슈 #1(12-05)**: 검사 없는 정수 연산(`enlarge_nearest(u32::MAX)`·`Portrait`·`Stars`) 패닉, `PaintOptions { width: 0 }`의 0×N 이미지, `available == 0`일 때 왼쪽 칸 `..`가 오른쪽과 겹치던 것, 넓은 초상의 테두리 침범, 프리멀티플라이드 알파 이중 적용(`from_rgba_unmultiplied`), `FrameStyle::for_grade`·`enlarge_nearest` 프로덕션 미연결을 고쳤다. 문자열 사전 로딩 중 재그리기 요청, 문서를 바꿀 때 charsim 캐시 초기화, `detect_area` 대소문자·분할 WZ·`String.wz` 오탐·`Item.wz` 픽스처 오분류, 오류 경로 매 프레임 재탐색, `_inlink` 루트/연쇄/`..` 차단, `Etc.wz` 없는 루트의 위치 표 잔존도 고쳤다. | **이슈 #32(12-08)**: 렌더러 23종을 전부 옮겼다 — 기존 6종(장비·아이템·스킬·몹·NPC·세트)에 **11종**(퀘스트·업적·맵·패밀리어·데미지 스킨·캐시 패키지·레시피·리액터·모프·도움말·월드 아카이브)과 전용 장비 안내를 더했고, 각 카드는 원본 렌더러의 줄 순서·조건 분기를 따른다(`wcr-core/src/chara/tooltip/models.rs`). `ItemStringHelper.cs`(1,924줄)의 static 26종을 `chara::item_string`으로 전부 옮겼다(22형 두 칸, diff, 공격속도, 아스트라 직업, 아이템/코어 prop, 스킬 요구량, 직업 300여 코드, 5차 직업, 한글·천 단위 표기, 몹 스킬/분류, 아이템 분류). 인라인 이미지(`#@id/w/h@`)는 `CardBlock::InlineLine`(글자+그림)으로 글자 사이에 놓이고 `wcr-render`가 그림을 끼워 그린다(퀘스트 `#i`/`#v`·보상 아이콘·`#p`/`#o`/`#m`/`#t`/`#q`/`#y`/`#a` 태그 해석 포함). 앱은 퀘스트 상태(시작/진행/완료) 선택, 맵 미니맵·리액터 썸네일·모프 기본 그림·패밀리어 커버를 카드에 넣는다. 골든: 평문 14종(`golden/charasim/*_card.txt`·`item_string_helper.txt`)과 픽셀 체크섬 14줄(`renderer_checksums.txt`). 실데이터: `QuestData` 300장×3상태·`Map` 300장·`Morph` 100장 카드 오류 0. **적대적 교차 리뷰 뒤(12-08)**: 퀘스트 `#p`/`#o`/`#m`/`#t` 이름이 모두 기본색이던 것을 원본 `ReplaceQuestString`처럼 제 태그 색(NPC 청록·몹 분홍·맵 연두·아이템 보라)으로 그리고, 연결(link) 맵 카드의 미니맵을 연결 이미지의 `miniMap/canvas`에서 읽게 했다(실데이터 맵 17,613건 중 링크 155건 전부 자기 캔버스가 없다). **남은 것**: `CharaSimResource` 프레임·아이콘·별(리소스 저장소), 클립보드 "툴팁 텍스트 복사", 캐시 패키지 실제 상품(`Commodity`) 로딩, 아바타 미리보기(`ToolTIpPreview`). **교차 리뷰 수정(12-08, Blocker 5·Major 6)**: (B1) `ColorScheme::Gear`에서 `#K`·`#n`·`#l`을 닫기 태그로 먹어 `#c10%#next`가 `10%ext`가 되던 회귀를 막고 퀘스트 전용 ID 태그를 `ColorScheme::Quest`로 한정했다(장비는 `#t`만, 닫기는 `#k`만 — 원본 `Parser.Parse`). (B2) 라이브러리 산술 오버플로 4곳(`prob.abs()`·`value - standard_value`·`lv_min + 4`·`index - 1`)을 부호 없는 크기·포화 연산으로 바꿨다. (B3) 퀘스트 문자열을 원본 `ReplaceQuestString`에 맞췄다 — `#a<퀘스트ID><번호>#`(실데이터 440건 중 411건), `#c<…>#`→`0`, `#eqp#` 제거, 쓰지 않는 태그(`#b`·`#r`·`#g`·`#e`·`#E`) 스택, `#K`·`#n`·`#l`은 색을 닫지 않는다. (B4) 월드 아카이브·도움말의 리터럴 `\n`·CRLF 이중 빈 줄·마크업(월드 아카이브 `#e`/`#n`/`#s#…#s#`/`#c`)을 고쳤다. (B5) `InlineLine`에서 새 span 첫 글자가 오른쪽 여백을 넘던 것, 인라인 그림 높이 무제한(수만 px 카드), 음수 앞진폭 후퇴를 막고 글자를 줄 세로 가운데에 놓았다. (M1–M6) 패밀리어 커버 `stand/0`→`info/portrait`, `i64::MIN` 수 표기, 캐시 패키지 `onlyCashTrade`를 구성품만 스캔, 골든 픽스처 스키마 3건(`NoCustom/customType`·`prior/values`·`QuestInfo/reward`), `verify-ui`의 `charsim_slice5` 등록과 `wcr-render` **라이브러리 소스**의 `wcr_wz` 금지 규칙, 리액터 썸네일 `1×1` 건너뛰기·`info/link` 해석. 골든 6종·픽셀 체크섬 갱신.
| CHR-11 | 비교 하이라이트 툴팁 | wcr-core::compare | 완료 | **Slice 3(2026-12-05)**: `wcr-core::compare::chara`가 `Gear`·`Item`·`Skill`(레벨)·`Mob`·`Npc` 두 벌 또는 임의 스냅샷(`Field` 목록)을 **필드 차이 목록**으로 바꾼다(`ChangeKind::{Added,Removed,Increased,Decreased,Changed}`, 숫자 델타, `summary_line`, 골든 평문). 속성 이름은 `ItemStringHelper.GetGearPropString` 문구에서 값을 뗀 한국어 라벨을 쓴다. `wcr-render::compare::paint_compare`가 원본 `GearGraphics` 색(증가 `ARGB(51,255,255)`=`SkillHighlightColor`, 감소 `ARGB(255,0,102)`=`BlockRedBrush`, 추가 `ARGB(204,255,0)`, 삭제 `ARGB(153,153,153)`, 변경 `ARGB(255,170,0)`)으로 차이 패널을 RGBA8로 그린다(결정적, `--no-default-features` 통과). 앱 `Tab::EasyCompare`는 현재 선택을 A/B **스냅샷**(모델 복사본)으로 고정해 비교하고, 패널 미리보기·차이 목록·PNG 저장을 제공한다. 골든 `golden/compare/{gear,item,skill,mob,npc}_diff.txt` 5종. 실데이터 `Character/Cap/Cap.wz`에서 서로 다른 Cap 두 개 비교(1000000 vs 1000005 — `reqLevel 0→10`) 확인. **원본과 다른 점**: 구·신 툴팁을 나란히 붙이는 대신 차이 한 장으로 그린다(같은 정보를 좁게, 픽셀 골든 가능). 세트 비교는 범위 밖. **교차 리뷰(PR #8)**: 한글 폰트가 없으면 카드·패널 글자가 네모가 되므로 비교·배치 탭이 경고한다 |
| CHR-12 | 장비 시뮬레이션(캐릭터/능력치) | wcr-core::chara::sim | TODO | |
| CMP-01 | WZ 트리 비교 엔진 | wcr-core::compare | 완료 | **이슈 #34(12-08)**: `compare::tree`가 원본 `WzFileComparer`를 옮겼다 — `StrCmpLogicalW` 자연 정렬 후 병합 비교(추가/제거/변경), **중복 이름은 나타난 순서대로 짝짓기**(원본은 정렬 순서에 기대며 TODO를 남겼다), 스킵 목록, `IgnoreWzFile`(폴더 레이아웃 하위 `.wz`), `ResolvePngLink`(1×1 자리표시자 + `_inlink`/`_outlink`를 따라 실제 그림 비교 — 링크 유무만 바뀌고 그림이 같으면 차이 없음), 값 비교 규칙(이미지 크기·체크섬, 소리 ms·길이, 볼록 점 목록, `NaN`==`NaN`). 원본과 다른 점: `byte[]`는 참조가 아니라 내용을 비교하고, 경로 구분자는 `/`다. 앱 비교 탭이 **실제 문서 두 벌**을 연다(예전 데모 픽스처 제거). 골든 `golden/compare/{tree_diff,inner_image_diff}.txt`, UI `tests/compare_export.rs` |
| CMP-02 | PNG 비교 | wcr-core::compare | 완료 | **이슈 #34**: `PngComparison` 3단계 — `SizeOnly`(폭·높이), `SizeAndDataLength`(+압축 길이, 원본 기본값), `Pixel`(폭·높이·포맷·배율 + **zlib 해제 원시 픽셀** 바이트). 원본처럼 페이지 수는 픽셀 비교에서 보지 않는다(KMST가 모든 PNG의 `pages`를 1로 쓴다). 픽셀은 `WzImage::canvas_pixels`(다중 페이지는 이어 붙인다)로 읽고, 읽지 못하면 그 노드를 Changed로 내고 오류 목록에 남긴다. **적대적 교차 리뷰 뒤(12-08)**: 픽셀 모드에서 `_outlink` **대상**의 픽셀을 읽지 않아(링크가 그림으로 바뀌었거나 두 링크의 대상만 다를 때) 같은 그림이 "PNG 비교 실패: 픽셀을 읽지 못했다"로 Changed가 되던 것을 고쳤다 — `DocumentResolver::outlink_canvas`가 `pixels`를 따르고, 회귀 테스트 `pixel_mode_follows_outlinks_instead_of_reporting_a_false_change` |
| CMP-03 | HTML 리포트 | wcr-core::compare | 완료 | **이슈 #34**: `compare::report`가 원본 `EasyComparer.OutputFile`·`CompareImg`·`OutputImg`·`OutputNodeValue`·`CreateStyleSheet`를 옮겼다 — `index.html`(파일별 변경/추가/제거 수) → `<종류>.html`(머리말·목차 `m_*`/`a_*` 앵커·이미지별 노드 표) → `style.css`(원본 `CustomCSSConfig.Default` 9색)와 `-OutputPng`면 `<종류>_files/*.png`·`*.mp3`(`_Canvas` 하위 폴더, `HashPngFileName`=MD5 32자, 255자 넘는 이름은 자동 해시). 앱이 **백그라운드 워커**로 만들어 진행률·취소를 보여 준다(이미지 수백 개에서 창이 멈추지 않게). **적대적 교차 리뷰 뒤(12-08)**: 실제 배포본처럼 아이콘이 `Set/분류/_Canvas/_Canvas.wz`로 떨어지고 장비·아이템 이미지에는 1×1 자리표시자 + `_outlink`만 있는 경우, 문서 루트 기준으로만 찾아 **리포트가 자리표시자(1×1)를 그리던** 것을 DATA 루트 기준 `_Canvas` 세트에서 풀도록 고쳤다(`ImageCache`가 `LinkedCanvasCache`를 들고 `(link)` 값과 PNG를 함께 준다 — Character/Cap 29×30·Item/Etc 26×27 실제 아이콘 확인, 회귀 테스트 `report_resolves_outlinks_from_the_sibling_canvas_set`). 원본과 다른 점: 파일을 직접 쓰지 않고 `ReportFile` 목록을 돌려주고(디스크는 앱), 한 번에 훑은 차이를 이미지별로 묶는다. 골든 `golden/compare/report_{index,page}.html`·`report_style.css`, UI 테스트가 실제 리포트 폴더의 `index.html`·`Cap.html`·PNG 시그니처를 확인 |
| CMP-04 | 노드별 출력 옵션 | wcr-core::compare | 완료 | **이슈 #34**: `ReportOptions`가 원본 `EasyComparer` 프로퍼티를 그대로 갖는다 — `OutputPng`(캔버스 PNG·사운드 MP3), `OutputAddedImg`/`OutputRemovedImg`(추가·제거 이미지의 전체 노드 표), `HashPngFileName`, `CustomCSS`(style.css 뒤에 덧붙임), 색상표, 머리말 "옵션" 줄에 적히는 `-PngComparison`/`-ResolvePngLink`. UI는 비교 탭 "옵션" 접이식에서 고른다 |
| SRCH-01 | 문자열/노드 검색 | wcr-core::query | 완료 | **완료(12-04, ADR 0012)**: `TextPattern`(비교 방식 6종 — 포함/시작/끝/같음/와일드카드/정규식 × 대소문자 구분) · `ValueKind` 8종(전체/숫자/문자열/벡터/캔버스/사운드/이미지/바이너리) · 숫자 범위 · 깊이 · `CompiledQuery`(한 번 컴파일해 수백만 노드에 반복 적용). 정규식은 새 크레이트 없이 **Pike VM**을 직접 구현했다(`query::regex`: 문자·`.`·`^$`·`*+?{n,m}`·문자 집합·`\d\w\s`·그룹·선택, 대소문자 접기, 프로그램 100k·반복 1,000 상한). 역참조·룩어라운드는 지원하지 않고 문법 오류로 알린다. 실데이터 `String.wz` 값 "달팽" 252건/이미지 26개 1,368ms·이름 "0" 5만 건 상한 도달 680ms. 2단계 적대적 리뷰 뒤(12-04): 대소문자 구분이 "바늘에 대문자가 있는가" 휴리스틱 때문에 무시되던 결함, `\1`·`\b`·`\x`·`a{2}{3}` 같은 미지원 문법의 조용한 리터럴 치환, 4,000중첩 괄호의 스택 abort(상한 128), `.wq` 값 앞뒤 공백 유실을 고쳤다 — 회귀 테스트 `query::tests`·`query::regex::tests`. `NodeQuery`(초기 슬라이스)는 호환용으로 남긴다 |
| SRCH-02 | WzQuery 질의 UI | wcr-core::query + wcr-app | 완료 | **완료(12-04, ADR 0012)**: 검색 탭(`tabs::search`)이 열지 않은 `.img` 내부까지 **백그라운드 스레드**로 훑는다(워커가 경로만 받아 자기 `Document`를 연다 — 진행률 Atomic·취소·512개 묶음·결과 상한 5만/잘림 표시·열지 못한 이미지 수). 값 종류·숫자 범위·깊이·이미지 내부 포함 토글, 결과 200개 페이지, 클릭 시 트리로 점프(조상 펼침 + **이미지 조상 먼저 열기** — 예전 `ensure_open`은 이미지 안쪽 경로를 찾지 못했다), 조건 `.wq`(key=value) 저장/불러오기, 결과 TXT/JSON/XML 내보내기(바이트 골든 `golden/search/hits.*`). 메모리: `Document` 이미지 LRU(기본 64개/256MiB, 펼친·선택 이미지는 pin) — 워커는 2개/32MB. 실데이터 `QuestData.wz` 19,076개 이미지 중 5초에 3,336개(**666개/s**, 노드 183,230, 결과 5,632건). 2단계 적대적 리뷰 뒤(12-04): 숫자 범위만 넣은 첫 검색이 거부되던 순서, "조건 저장"에서 화면의 숫자·깊이·상한이 사라지던 문제, 결과 수가 상한과 정확히 같을 때의 "잘림" 오표시, 트리 필터가 켜져 있을 때 점프가 버려지던 문제, 같은 초 두 번 내보내기의 덮어쓰기를 고쳤다(`tests/stage2_regressions.rs`). 남은 것: 루트 선택으로 범위 좁히기·조건 트리(필수/선택)·XML 덤프 연계 |
| EXP-01 | XML 덤프 | wcr-core::export | 완료 | **이슈 #34**: `export::xml::dump_as_xml`이 원본 `Wz_Node.DumpAsXml`을 옮겼다 — 태그는 값의 .NET 형식 이름 소문자(`dir`·`png`·`uol`·`vector`·`sound`·`convex`·`rawdata`·`video`·`int16`·`int32`·`uint32`·`int64`·`boolean`·`single`·`double`·`string`), `png`는 `width/height/format/scale/pages`와 페이지별 base64(`value`·`value2`…), `filterTags`는 태그 이름으로 거르고 걸린 노드는 자식까지 빠진다. 뷰어 `XML로 저장`이 선택한 이미지(또는 이미지 안 노드)를 내보낸다. 원본과 다른 점: 줄바꿈은 `\n` 고정, `byte[]`는 `byte_array`(원본은 XML 이름으로 쓸 수 없는 태그를 냈다), 소수는 .NET `ToString()`처럼 `Single` 7·`Double` 15자리. 골든 `golden/export/xml_dump.xml` |
| EXP-02 | PNG/사운드 출력 | wcr-core::export | 완료 | **완료(12-03)**: 사운드는 1차 슬라이스에서 WAV/MP3 저장 완료. PNG는 새 크레이트 없이 `wcr-core::export::png::encode_rgba8`이 직접 인코드한다(RGBA8·필터 0·zlib 저장 블록·CRC32 표를 `const fn`으로, adler32는 `wcr-wz` 것 재사용). 0 크기·길이 불일치·곱셈 넘침은 할당 전에 거부. 뷰어 "PNG로 저장" → `export_dir/<경로>.png`, 상태 줄에 크기·바이트. 바이트 골든 `golden/export/rgba8_4x4.png` + `inflate`로 픽셀 왕복 검증 + `egui_kittest` 1건(시그니처·IHDR 8×8). ADR 0009 |
| EXP-03 | GIF/APNG/MP4 인코더 | wcr-core::export | 완료 | **이슈 #34**: `export::gif`는 GIF89a를 직접 쓴다 — 화면 전체 256색 로컬 팔레트, NETSCAPE2.0 무한 반복, 프레임별 그래픽 제어(처분 2·1비트 알파·1/100초 지연), LZW(코드 폭 9→12)와 **중앙값 분할 양자화**(255색 이하면 원색 그대로, 결정적). `export::apng`는 IHDR·acTL·fcTL·IDAT·fdAT·IEND를 직접 쓰고 알파를 그대로 보존한다(전체 프레임, 지연 `ms/1000`). 뷰어 `GIF로 저장`/`APNG로 저장`이 선택한 프레임 디렉터리(`stand/0`,`stand/1`,… — `origin`·`delay`)를 공통 기준점에 합성해 내보낸다. 원본과 다른 점: GDI+·libapng·libgif 네이티브 대신 자체 인코더, MP4(FFmpeg) 경로는 없다. 검증: 우리 디코더 왕복(LZW·APNG 청크) + **PIL 13.0·ffmpeg**로 독립 확인(프레임 수·지연·픽셀). 골든은 없다(인코더 출력은 위 두 디코더로 검증). **적대적 교차 리뷰 뒤(12-08)**: `decode_apng`가 프레임 데이터를 청크마다 따로 풀어 1MiB를 넘는 프레임(여러 `IDAT`/`fdAT`)을 되읽지 못하던 것을 프레임 단위로 모아 풀도록 고쳤다(회귀 테스트 `round_trip_survives_frames_split_across_many_chunks`). 300×300 잡음 3프레임을 **PIL로 픽셀 완전 일치** 확인(GIF 양자화·LZW 사전 포화 경로 포함) |
| EXP-04 | 툴팁 PNG 대량 출력 | wcr-app::batch + wcr-core::export | 완료 | **Slice 3(2026-12-05)**: `wcr-app::batch`의 **백그라운드 워커**가 자기 `Document`를 열어 폴더 접두 아래 `.img`마다 카드를 만들어 `<출력>/<종류>/<이름>.png`로 저장한다. 종류 필터(전체/장비/아이템/스킬/몹/NPC), 카드 수 상한, 취소(`AtomicBool` — 이미지 수집 중에도 확인), 진행률(`AtomicUsize` 4개), 건너뜀/오류 구분(오류 50건까지 목록·총수), 이름 충돌 `-2`, 폴더 접두는 경로 마디 단위(`Cap`이 `Cape`를 잡지 않는다)·윈도 예약 이름 회피. 이미지 안쪽 노드가 모델인 배포 구조(`Item/…/0200.img/02000000`)를 후보로 훑는다. UI는 `Tab::Batch`(진행 바·취소·오류·저장 폴더, 모든 위젯 AccessKit 이름). 실데이터: `Character/Cap/Cap.wz` 120건 0오류(2.6s), `Item/Special/Special.wz` 120건 0오류(1.3s, 건너뜀 2), `Packs/Mob_00000.ms` 120건 0오류(2.8s) |
| EXP-05 | 스킬 툴팁 내보내기 | wcr-app::batch + wcr-core::export | 완료 | **Slice 3(2026-12-05)**: 같은 대량 내보내기의 `Skill` 필터로 스킬 카드도 PNG가 된다(카드 생성은 CHR-03 경로 그대로 — 교차 스킬 참조 포함). 실데이터 `Skill.wz`가 로컬에 없어(`Packs/Skill_*.ms` 부재) **합성 픽스처**(`Skill/100.img/skill/1001002·1001003`)로 카드·참조 해석을 검증했다. **적대적 교차 리뷰 뒤(2026-12-05)**: 스킬 모델은 이미지 안 2단계 `skill/<ID>`라 예전 후보 수집(1단계 숫자 자식)으로는 0장 저장했다 — `model_candidates`·`run_worker`가 다단계 경로를 따라가게 고쳤고 회귀 테스트 `batch_export_writes_pngs_for_every_skill`(저장 2건·오류 0)을 넣었다. 실제 세트가 생기면 `WCR_REAL_WZ_DIR` 실데이터 테스트에 스킬 항목을 추가한다 |
| MAP-01 | 씬 그래프/레이어 | wcr-render::scene + wcr-core::map | 부분 | **Slice 1(12-04)**: `MapScene` 컨테이너 순서를 그대로 옮겼다 — 뒤 배경 → 층 0..7(`obj` (z,index) → `tile` (frame z,index)) → 앞 배경 → 디버그 표식. `wcr-core::map`이 `MapData`(정보·배경·8개 층·발판·포탈·사다리·생명체·미니맵)를 읽고 `wcr-render::map::render_map`이 RGBA8 한 장으로 합성한다. **적대적 교차 리뷰 뒤(2026-12-05)**: `Front`/`Back`을 파일 순서가 아니라 `Index`(노드 이름) 순서로 그린다(실제 샘플 425장 중 211장이 두 순서가 다르다). **Slice 2(12-05)**: 원본 컨테이너 순서를 더 채웠다 — 층 안 `Obj` → `Reactor` → `Tile`, 층 다음 `Fly`(몹·NPC), 앞 배경 다음 `Effect`(파티클·조명 표식). 남음: 스파인 노드, `PatchVisibility`의 태그·퀘스트 조건 |
| MAP-02 | 맵 데이터 로딩 | wcr-core::map | 부분 | **Slice 1(12-04, ADR 0015)**: `MapData::from_node`/`from_image`가 `info`(VR·bgm·link·town/fly/swim·mapMark·returnMap·fieldLimit·fieldScript), `miniMap`(canvas `_outlink`·width/height/center/mag·`canvasN`), `back`(bS·ani·no·cx/cy·rx/ry·type→TileMode·front·f·a·screenMode·flowX/Y), 층 0..7(`info/tS`·tile u/no/x/y/zM·obj oS/l0..l2/z/f/hide/light), `foothold`(x1..y2·prev/next·piece, 수직/수평/뒤집힘/기울기), `life`(type m/n·id(문자열)·fh·f·hide·mobTime·rx0/1, `isCategory` 대응), `portal`(pn·pt→19종 표·tm·tn·script·image·impact), `ladderRope`, `info/link`(경로만 — 따라가는 일은 앱), VR 없으면 발판·사다리로 `CalcMapSize`. 참조 키는 모델이 만든다(`sprite_key`, 빈 이름이면 `None`). 실데이터 `wz-real/Map` 27,480 이미지에서 헤네시스 등 10개 그룹 확인. **적대적 교차 리뷰 뒤(2026-12-05)**: `info/link` 대상을 문서 배치별 후보(`MapData::linked_image_candidates` — 원본 `FindMapByID`의 `Map/Map/Map{d}`·`Map/Map{d}`·`Map{d}`·이름만)로 찾는다. 예전에는 `Map/Map{d}`·`Map{d}`만 봐서 맵 그룹 폴더를 문서 루트로 열면 링크를 못 따라갔다(실제 `100020501 → 100020500`). **Slice 2(12-05)**: `reactor`(id·x·y·f·name·reactorTime), `particle`(path·rx/ry·z·`0..` 배치의 좌표·startHidden), `light`(mode·ambient/directional/back 색·luminance_limit·`0..` 조명의 반경/각도), 그리고 그림 세트 쪽 `moveType`·`moveNode`·`moveW/H/P/R`를 `ObjMotion`으로 읽는다(원본 `GetMovingObjPos`의 이동식). `Graph.img`(포탈→건너가는 맵)·`AreaCode.img`(지역 이름) 파서를 `map::graph`에 두고 `MapData::reactors/particles/light`로 들고 다닌다. 남음: skyWhale/illuminantCluster/ToolTip/effect 파싱, 태그·퀘스트, NPC `info/hide` 필터(다른 WZ를 봐야 한다) |
| MAP-03 | 렌더 파이프라인 | wcr-render::map | 부분 | **Slice 1(12-04, ADR 0015)**: `render_map`이 배경(시차 `center*(100+rx)/100`·스크롤 `rx*기준*time/20000`, 타일 반복 cx/cy·`flip`·`a` 알파)·오브젝트·타일을 최근접 확대/축소로 RGBA8에 합성한다(투명 배경). 골든 프레임 체크섬 + UI 5건. **적대적 교차 리뷰 뒤(2026-12-05)**: `flip` 배경의 기준점을 원본 `MeshBatcher`처럼 `(Width - Origin.X, Origin.Y)`로 배치한다(실제 샘플에 `f=1` 배경 38개, 예전에는 `W-2·ox`만큼 밀렸다). **Slice 2(12-05)**: `SpriteSequence`가 프레임 목록과 `delay`를 들고 `time_ms % 전체길이`로 프레임을 고르며 `a0`→`a1`을 보간한다(원본 `FrameAnimator`). 프레임 `blend`는 목적지에 더하는 가산 혼합(`BlendState.Additive`)으로, 몹/NPC(`Mob|Npc/<id>.img/stand/0`)·반응기는 그림으로 그린다. 오브젝트는 `ObjMotion`만큼 위치·알파·뒤집기를 보정하고, `screenMode` 비트 2는 화면이 정확히 1024×768일 때만 그린다. 파티클·조명은 위치 표식(옵션)만 그린다. 남음: 물·빛 셰이더(MAP-05), 실제 파티클 시스템(MAP-06), 스파인(MAP-12), 아틀라스/배치(wgpu) |
| MAP-04 | 카메라/줌/해상도 | wcr-render::map | 부분 | **Slice 1(12-04)**: `MapCamera`(중심·배율·뷰포트 분리, `fit`/`fit_all`, `pan_screen`, `zoom_at`(커서 고정), `clamp_to_world`, `screen_to_world`/`world_to_screen`, `visible_world`). 앱 탭이 끌기·휠·맞춤/확대/축소 버튼. **적대적 교차 리뷰 뒤(2026-12-05)**: 배율 하한을 0.02로 낮춰 `fit_all`이 큰 맵(헤네시스 5830×1764)을 좁은 패널(400×240)에서도 다 보여 준다(예전 하한 0.1에서는 양옆이 잘렸다). **Slice 2(12-05)**: 해상도 프리셋(`MapViewOptions::screen` — 창 크기·800×600·1024×768)을 두고 `screenMode` 판정에 쓴다. 남음: 원본의 `1.1^ZoomLevel` 정수 단계 |
| MAP-05 | 조명/물 셰이더 | wcr-render::shader | 완료 | **Slice 4(12-05)**: 원본 DXBC 23종 이름을 등록하고 `light`·`waterBack`·`waterFront`의 파라미터 표(`shader_params`)와 WGSL 원문(`wgsl`)을 옮겼다(정본 `docs/shader-params.md`). 렌더에는 **CPU 폴백**을 연결했다 — `MapLight`→라이트맵(`PrepareLightMap`/`ApplyLightMap`처럼 곱셈 합성, `Light2D` 원형·부채꼴 감쇠, `light=1` 오브젝트 텍스처 가산), `WaterSettings` 물 띠·갓레이 오버레이. 결정적이라 골든이 된다. **PR #12 리뷰 수정(12-06)**: `waterBack` uniform을 WGSL 16바이트 스트라이드에 맞게 `vec4` 배열로 패킹, 플레이어 빛은 밝히고(`base+color*alpha*falloff`) 상하 그라데이션을 바로잡았으며(`top`→`bottom`), `spot_falloff`는 `inner_radius=0`·360° 부채·NaN 입력을 처리한다. CPU 폴백은 물 색을 행마다 한 번만 계산하고 화면 아래에서도 마지막 깊이 색으로 이어지며, 라이트맵 버퍼는 `checked_mul`·오브젝트 라이트 컬링·`motion`/`alpha` 반영·`flip` 경계 스미어 수정을 넣었다. 남음: wgpu 파이프라인 연결(WGSL 문자열은 있음), 나머지 20종 의미 재현, 플레이어 빛·굴절/색수차 |
| MAP-06 | 파티클 | wcr-render::map | 완료 | **Slice 2(12-05)**: `MapData::particles`가 `path`·`rx`/`ry`·`z`·배치(`x`,`y`,`startHidden`)를 읽고 위치 표식을 그렸다. **Slice 4(12-05)**: `wcr-core::map::particle`이 `Particles/*` 설명(data_type 0 고전, 1/2 모듈, 3 트랙 묶음)을 읽고 `ParticleParameter`(모드 0~7·3차 베지어) 표본으로 xorshift64\* 시드 결정적 시뮬레이션을 돌린다(발생률·수명·중력·방사 가속·회전·크기·색·알파 중간점·`startHidden`·프리웜). 앱이 맵의 `path/name`으로 설명을 찾아 `advance_animation`의 `dt`로 진행하고, `wcr-render::map`이 회전·배율·가산 혼합으로 그린다. **PR #12 리뷰 수정(12-06)**: 이미터당 `MAX_PARTICLES_PER_EMITTER`(4096) 상한과 `to_spawn` 상한 루프로 비유한/거대 `rate`(`totalParticle=2^31-1`, `Inf`)가 무한 루프·OOM이 되지 않게 했고, `startHidden` 모듈 배치·복수 배치·트랙 오프셋을 배치마다 반영(예전에는 첫 배치만·숨김 무시), 레거시 방사 가속을 이미터 원점 기준으로 계산, `shape_circle` 반지름 분포·`NextVar` 음수 분산·`move`/`rotation_over_lifetime` 난수 고정(떨림)을 고쳤다. 인라인 캔버스는 `Inlink("이미지 안 경로")`를 써 루트 노드를 열지 않는다. 실데이터 `993301050`: 10시스템 990개. 남음: compute 셰이더(`*_cs5_bin`) 연산, 트레일·리더 추적, texture sheet |
| MAP-07 | 지형/이동/충돌 | wcr-core::map | 부분 | **Slice 3(12-05)**: `wcr-core::map::foothold`가 발판 그래프(`FootholdGraph` — 그룹·`id` 색인·같은 층 우선 `prev`/`next` 해석·경사 높이·수직 투영·최근접 발판·그룹 후보·선분 교차/막는 접촉)를 만들고, `life_ai::LifeController`가 원본 `BehaviorController`의 결정적 부분(서기·걷기 2.5±2초 상태 결정, 경사 가속/드래그/급경사 미끄러짐, 발판 경계 `prev`/`next` 이동, 끝에서 점프·낙하·반전, 중력·착지·벽 충돌, 수동/랜덤 점프, x 이동 범위 `rx0`/`rx1`)을 xorshift64\* 시드로 재현한다. 사다리·줄은 `LadderRide`(탑승·상하 이동·끝 하차)와 `LadderExit`를 제공하고 탭이 사다리를 디버그 선으로 그린다. 실데이터 헤네시스: 그룹 20·발판 353·벽 58·next 연결 304·사다리 4, AI 90스텝 경계 밖 0건. 남음: 플레이어 아바타 물리, 추격·공격·비행 타겟(사용자 입력·데미지가 필요), 수영/`fly` 모션 판별(Mob WZ 애니메이션 목록 읽기) |
| MAP-08 | 포탈/월드맵 텔레포트 | wcr-render::ui | 완료 | **Slice 4(12-05)**: `wcr-core::map::worldmap`이 `WorldMap/*.img`(info·parentMap·BaseImg+origin·MapList 스팟/아이콘/mapNo·MapLink)를 읽고 `wcr-app::worldmap`이 본체 그림·스팟 클릭을 그린다. `Tab::WorldMap`(월드맵 선택·스팟 클릭)과 MapRender 포탈 버튼이 `AppState::teleport_to_map`으로 문서의 맵 이미지(`linked_image_candidates`)를 찾아 선택을 바꾸고 MapRender 탭을 활성화한다. 실데이터 월드맵 166개, 스팟→`402000000` 이동·렌더 확인. **PR #12 리뷰 수정(12-06)**: 본체 그림이 없는 월드맵이 둘 이상이어도 `refresh_worldmap`이 재귀하지 않고(항목 수만 반복, 실패 캐시), `texture_key`에서 뷰포트 크기를 빼 리사이즈마다 재디코드하지 않는다. 문서를 바꾸면 월드맵·맵렌더 상태를 비우고, `teleport_to_map`은 `select`를 거쳐 펼침·pin·오디오 정지를 지킨다. 포탈 `tm=999999999`는 목적지가 아니므로 `Graph.img` `targetMap`으로 물러난다. 실데이터 월드맵 166개(본체 없음 2개). 남음: `QuestLimit`·포탈 스크립트(`Graph.img` `script`) 조건, `canvasN`·포탈/NPC 미니맵 아이콘 |
| MAP-09 | 미니맵 | wcr-render::map + wcr-app | 부분 | **Slice 2(12-05)**: `render_minimap`이 `MiniMapInfo`(width/height/centerX/centerY)와 `miniMap/canvas`(`_outlink` 포함)를 한 장으로 합성하고, 지금 카메라의 월드 사각형을 노란 테두리로 얹는다(비율 유지, 영역이 비면 카메라 사각형 사용). 탭이 미리보기 왼쪽 아래에 1:1로 얹고 `미니맵` 토글을 둔다. 실데이터 헤네시스 364×73 캔버스 확인. 남음: `canvasN` 추가 그림·포탈/NPC 미니맵 아이콘·마스크 |
| MAP-10 | 인게임 UI(채팅/툴팁/옵션) | wcr-render::ui | 완료 | **Slice 4(12-05)**: MapRender 탭 위 egui 창으로 채팅(로그·입력, 명령 `/map`·`/minimap`·`/spine`·`/light`·`/water`·`/reset`·`/help`), 옵션(레이어·미니맵·라이트맵·물), 단축키 안내를 넣었다. 기존 포탈 툴팁·상태 줄과 함께 모든 위젯이 AccessKit 라벨을 갖는다(`egui_kittest` `unnamed_widgets` 0). 남음: 댄마쿠, 원본 채팅 명령 15종 전부(`/summon`·`/scene` 등), EmptyKeys 스타일 재현 |
| MAP-11 | 오디오/BGM | wcr-render::audio | 완료 | **완료(12-04, ADR 0011)**: 실제 스피커로 재생된다. `symphonia`(0.6, 순수 Rust)가 MP3를 f32 PCM으로 풀고(손상 패킷은 건너뛰고, 잘린 파일은 앞부분까지), `mix`가 채널·샘플레이트를 장치에 맞춘다(선형 보간; 8kHz 80프레임 ↔ 48kHz 480프레임, 1kHz 사인 주파수 유지 테스트). `cpal`(0.18) 백엔드는 스트림을 전용 스레드가 소유하고(`Stream`은 `Send`가 아님) 명령 채널로 재생/일시정지/정지/볼륨을 받으며, 스트림은 항상 `play` 상태로 `playing` 플래그로 소리를 낸다. 장치 없음·초기화 실패는 `None`→`NullBackend` 폴백(초기화 3초 타임아웃, 헤드리스 CI 안전). 엔진·`AudioBackend` 트레이트(0010)는 그대로, 트레이트에 `description()` 추가. 실제 `Sound.wz` 3건(44.1k 스테레오 2,403ms·44.1k 모노 444ms·22.05k 모노 3,291ms)에서 메타=디코드=변환 시간 일치·무음 아님 확인. `wcr-render` 단위 40건·`egui_kittest` 2건. 남은 것: 핫플러그 재열기·장치 클럭 위치 보정·샘플 캐시/크로스페이드 |
| MAP-12 | 스파인 오브젝트/선택기 | wcr-render::map | 완료 | **Slice 2(12-05, 부분)**: 포탈 안내(`Graph.img`·`AreaCode.img`·`String/Map.img`)는 **MAP-08**이다 — 이 행은 스파인을 다룬다. **Slice 4(12-05)**: `wcr-core::anim::spine`이 스파인 JSON(2.x/4.x)·바이너리(4.1, 빅엔디언·7비트 가변 정수)·애틀러스를 읽고 rotate/translate/scale/shear/attachment/color/drawOrder 타임라인을 평가한다. 앱이 `ani=2` 배경(`spine<no>`/`spine`)과 오브젝트(`ObjItem` 노드의 `spine`)의 스켈레톤을 찾아 포즈를 만들고(뒤집기 포함), 탭의 선택기(항목·애니메이션)로 바꾼다. 오브젝트는 배경 스파인과 같은 패스에서 그린다(정확한 층 순서는 남음). `wcr-render::map`이 리전 사각형을 텍스처로 그린다. 실데이터 `2024Winter` 7개(4.1.24) 포즈 24사각형. **적대적 교차 리뷰 뒤(2026-12-06)**: deform·IK·transform·path 타임라인의 바이트 순서(값 → 다음 키 시각 → 커브)와 변환 제약 정의(12 float)·이벤트 `intValue`(고정 4바이트)·오디오 이벤트 타임라인을 spine-ts 4.1 `SkeletonBinary.ts`에 맞췄다 — 예전에는 `Map/Back` 실데이터 1,485개 중 29개(모두 4.1.24, JSON 폴백 없음)가 끝까지 읽히지 않아 그 배경이 조용히 사라졌다. 수정 뒤 1,485/1,485 판독. **PR #12 리뷰 수정(12-06)**: ① 바이너리는 4.1만 읽고 4.0/4.2는 `UnsupportedVersion`(예전에는 major만 보고 4.0/4.2를 4.1로 읽었다), ② 스킨 키는 첨부 이름(플레이스홀더) 기준, ③ 슬롯 `ALPHA`는 A채널에 쓰고 `RGB`/`RGB2`는 알파를 덮지 않는다(NaN=유지), ④ `DrawOrder`는 (슬롯, 음수 가능 오프셋)으로 읽어 원본 `apply` 순서로 재배열, ⑤ 4.x JSON의 `rotate.value`·`translatex`/`scaley`·`rgba`/`rgb`/`alpha`·`drawOrder.slot`을 읽는다, ⑥ 베지어는 (시간, 값) 절대 좌표로 평가(3.x JSON은 파싱 때 절대값으로 변환), ⑦ 뼈 타임라인은 셋업 포즈에 상대 적용(`setup+delta`, `setup*factor`)하고 첫 키보다 이르면 건너뛴다, ⑧ `TransformMode`(onlyTranslation/noRotationOrReflection/noScale…)를 월드 변환에 적용, ⑨ 아틀라스 `xy:`·`bounds` 크기 폴백(현재 페이지 기준)·`rotate` UV, ⑩ `f=1` 스파인 뒤집기를 `spine_draws`에서 실제로 반전. 바이너리 `Vec::with_capacity`·정수 곱/덧셈은 남은 바이트·포화 연산으로 막았다. 남음: 2.x 바이너리(JSON만), IK/Transform/Path 제약 적용, deform·sequence 타임라인, 메시 정점 변형(바운딩 사각형으로 근사)|
| MAP-13 | 스킬 프리뷰/드래그 아이템 | wcr-render::map + wcr-app | 부분 | **Slice 3(12-05)**: `MapViewOptions::previews`(`PreviewPlacement` — 월드 좌표·키·뒤집기·알파)를 `render_map`이 맨 위에 결정적으로 합성하고 통계 `previews`로 센다. 탭은 키 입력(예: `Skill/50000.img/summon/0`) + `배치` 모드(지도 클릭으로 놓기) + 놓은 그림 끌기(지도 끌기와 구분) + 지우기를 제공한다. 남음: 스킬 ID→이펙트 경로 자동 해석(원본 `/skill` 명령), CharaSim 아바타 합성 미리보기 |
| MAP-14 | 캡처(스크린샷/녹화) | wcr-app::maprender | 완료 | **Slice 3(12-05)**: 현재 화면 PNG(`export_map_png` — 기존)와 **전체 맵 PNG**(`export_map_full_png`)를 둔다. 원본 `FrmMapRender2.Capture`처럼 화면 크기 블록(2048)으로 나누어 1:1로 그린 뒤 이어 붙이고, 픽셀이 `CAPTURE_MAX_PIXELS`(16M)를 넘으면 같은 비율로 줄여 한 장으로 그린다(배경은 원본 기본값인 불투명 검정). **교차 리뷰 뒤**: 블록 카메라마다 달라지던 시차 배경 기준을 `MapViewOptions::parallax_center` 하나로 고정해 이음매를 없앴다. 실데이터 헤네시스 5830×1764/41MB PNG 생성 확인. 남음: 녹화(APNG/GIF/MP4 — EXP-03), 캡처 사각형 직접 지정 |
| AVT-01 | 아바타 캔버스(부품/ZMap) | wcr-core::avatar | TODO | |
| AVT-02 | 본/스킨 리깅 | wcr-core::avatar | TODO | |
| AVT-03 | 프리즘 염색 | wcr-core::avatar | TODO | 16비트 판정 |
| AVT-04 | 의자/테이밍/반지 | wcr-core::avatar | TODO | |
| AVT-05 | 아바타 코드 입출력 | wcr-core::openapi | TODO | ver 32~44 |
| ANI-01 | 프레임 애니메이션 | wcr-core::anim | TODO | |
| ANI-02 | 멀티프레임 | wcr-core::anim | TODO | |
| ANI-03 | 스파인 v2/v4 | wcr-core::anim | 부분 | **Slice 4(12-05)**: `wcr-core::anim::spine` 자체 최소 런타임 — 애틀러스, JSON 2.x/4.x, 바이너리 4.1, 포즈(뼈 월드 변환·리전/메시 첨부·스킨·그리기 순서), 커브(선형·계단·3차 베지어). 남음: 2.x 바이너리, IK/Transform/Path 제약, deform/sequence, 이벤트 타임라인 적용(바이트는 건너뛴다) |
| ANI-04 | 애니메이션 컨트롤/캡처 | wcr-render::capture | TODO | |
| APP-01 | 데스크톱 셸(도킹/트리/탭) | wcr-app | 부분 | **첫 수직 슬라이스(12-03)**: `Document`가 단일 WZ·폴더 레이아웃·`.ms`를 한 경로로 열고, `NodePath`(이름+부모 색인)로 선택·펼침을 관리해 중복 이름도 구분한다. 트리 접기/펼치기·이름 검색·패키지 경고·항목별 이미지 오류, 프로퍼티 표(값·중복 이름·img/MS 메타), 캔버스 RGBA8 미리보기(치수·포맷·배율), 사운드 메타 표시와 WAV/MP3 저장, UOL 해석(`Escaped`는 "트리 밖 참조"), 시스템 한글 폰트 폴백(ADR 0007). 이어서 **2차 슬라이스(12-03)**: 앱 안 파일/폴더 대화상자·최근 문서·창/패널 상태 저장(APP-02, ADR 0008), 캔버스 PNG 내보내기(EXP-02, ADR 0009), 사운드 재생 엔진·백엔드 트레이트(MAP-11, ADR 0010)와 실제 장치 출력(`cpal`+`symphonia`, ADR 0011). `egui_kittest` 26건 + 단위 42건 + `wcr-wz` `fixtures` 합성 픽스처. 이어서 **3차 슬라이스(12-04)**: 거대 트리 **가상화**(`tree::VisibleTree` 평탄화 캐시 + `ScrollArea::show_rows`, 무효화는 펼침 세대·문서 revision·검색어, 형제 중복은 부모에서 1회 계산)와 이미지 LRU 캐시, 이미지 내부 검색 탭(SRCH-02). 실측 `Mob_00000.ms` 18,123행 평탄화 34.9ms(이전 구현 1.09s). `egui_kittest` 31건. 2단계 적대적 리뷰 뒤(12-04): 접기가 평탄화 캐시를 무효화하지 않아 접은 자식 행이 남던 결함, `모두 펼치기`가 `QuestData.wz`에서 이미지 1.9만 개를 한 프레임에 열어 **84.3초** 멈추던 문제를 고쳤다(컨테이너만 펼치고 이미지는 펼칠 때 연다 — 같은 클릭 프레임 **73.4ms**, 행 19,077). 남은 것: 툴팁·CharaSim 탭 중 CharaSim 탭은 12-04 Slice 1로 추가(`Tab::CharaSim` — 장비/아이템 `.img` 선택 시 카드, `String.wz` 자동 발견) |
| APP-02 | 옵션/설정 저장 | wcr-app::settings | 완료 | **완료(12-03)**: `settings.txt`(`key=value`, `%`·줄바꿈만 이스케이프)에 최근 문서(최대 10, 중복 제거)·창 크기·패널 비율·볼륨·내보내기 폴더·"바뀐 항목만"을 저장한다. 읽기 실패·깨진 줄·범위 밖 값은 그 항목만 기본값(비율은 0.15~0.85 클램프), 쓰기는 임시 파일→rename. 파일/폴더 열기는 **앱 안 대화상자**(`dialog.rs`, `.wz`/`.ms` 필터·폴더 모드·경로 직접 입력·모든 파일 보기, 열기 실패는 창 안에 표시)로 하고 경로 칸은 유지한다(`rfd` 미도입, ADR 0008). 패널 비율은 `DockState`를 직렬화하지 않고 분할 노드의 `fraction`을 하위 탭 구성으로 식별해 읽고(`capture_layout`) 같은 비율로 재구성한다(왕복 테스트). 시작 화면·파일 메뉴에 최근 문서, 비우기, 종료 시 `App::on_exit` 저장. 단위 16건·`egui_kittest` 6건 |
| APP-03 | 이미지 처리 옵션 | wcr-app | TODO | |
| APP-04 | 플러그인 호스트 | wcr-app::plugin | TODO | WASM/dylib 결정 필요 |
| APP-05 | Lua 콘솔 | wcr-app::lua | TODO | |
| APP-06 | 네트워크 채팅 | wcr-app::network | TODO | |
| APP-07 | 업데이터 | wcr-app::updater | TODO | |
| APP-08 | DB2 브라우저 | wcr-app::db2 | TODO | |
| APP-09 | 오버레이 창 | wcr-app::overlay | TODO | |
| APP-10 | World Archive 브라우저 | wcr-app | TODO | |
| APP-11 | CLI(헤드리스) | wcr-app::cli | TODO | 신규 기능 |

## PR #6 리뷰 반영 (2026-12-05)

MapRender Slice 2 PR(#6)의 리뷰 지적 23건(Blocker 1 + Major 12 + Minor 10)을 모두 고쳤다.
항목마다 회귀 테스트를 두었고 `cargo xtask gate`(fmt·clippy `-D warnings`·워크스페이스 테스트·골든)와
`cargo check -p wcr-render --no-default-features`, `WCR_REAL_WZ_DIR` 실데이터 테스트(헤네시스 등
맵 10개 그룹 + 연출·미니맵 검증)로 확인했다. 골든 변경은 의도된 1건(`golden/map/slice2_report.txt`의
포탈 안내에 `Graph:` 대상 맵 이름이 붙은 것).

* **wcr-render**: `render_minimap` 0 크기 `clamp(0,-1)` 패닉(프레임 크기로 통일), 카메라 사각형의
  레터박스 오프셋·지역 밖 카메라 미표시, 오브젝트·몹/NPC·리액터의 `sprite.alpha` 이중 곱셈(알파 제곱),
  가산 혼합을 스트레이트 알파로 합성(premultiplied 저장으로 어두워지던 것), `data.layers`에 없는
  층(희소·8 이상 층)의 발판 생명체·리액터 누락(층 번호 합집합 순회), `screenMode` 비트 2 판정을
  원본 `IsBackVisible` 그대로 문서화·고정, 표식 컬링 반경(±3), `SpriteSequence`의 `delay == 0`을
  120ms로·누적 끝값 `u64`.
* **wcr-core**: `argb_color`가 알파 `>= 0x80`인 `UInt`/`Long`/문자열 색을 버리던 것(`u32` 직접 파싱),
  `float_of`의 소수 문자열(`"0.75"`), `ObjMotion::offset`의 `NaN`(half 0)과 다중 `moveNode`의
  `start_time`/`start_pos`, `moveNode` 숫자 정렬, `Particle`/`MapLight`의 비연속·1부터 시작하는 번호,
  `Graph.img` 테스트가 기본 경로를 실제로 타도록(자리 `"10"`), 음수 ID 거르기.
* **wcr-app**: `String/Map.img` 2단계 구조(`<지역>/<맵ID>/mapName`), 애니메이션 `Uol` 프레임과
  `_inlink` 백슬래시 정규화(전체 애니메이션이 `missing`이 되던 것), `loaded_key`에서 `document.revision()`
  제거(무관한 이미지 펼침·LRU 축출로 캐시·카메라·재생이 초기화되던 것), `base_image`를 이름 경로로·`info/link`
  대상 맵으로 갱신, 프레임별 `.img` 중복 파싱 제거(`ImageOpener` 캐시), `tm = 999999999`를 목적지 없음
  센티널로(마을 귀환 표기 삭제), 포탈 히트 테스트를 화면 픽셀로, 미니맵 재합성 게이팅·재생 시 `repaint`
  요청, 툴팁 클램프·같은 프레임 포탈 문구·미니맵 위 포탈 호버 차단, `map_names`/`areas`를 실제로 표시.

## CharaSim Slice 3 (2026-12-05) — EasyComparer·일괄 내보내기·카탈로그

이슈 #5. Slice 1~2(카드·문자열·마크업)와 이슈 #1 보완 위에 세 가지를 얹었다.
근거는 `upstream/WzComparerR2/Comparer/EasyComparer.cs`, `CharaSimControl/GearTooltipRender2.cs`
(`DrawPropDiffEx`, `CompareMode`), `SkillTooltipRender2.cs`(`DiffSkillTags`·`#$g`),
`CharaSim/CharaSimLoader.cs`다.

* **CHR-11 차이 모델·하이라이트** — `wcr-core::compare::chara`(렌더 비의존 IR) +
  `wcr-render::compare`(RGBA8 패널) + `wcr-app::easycompare`/`Tab::EasyCompare`(A/B 스냅샷).
  수치델타·변경 없음 판정·골든 5종은 위 CHR-11 행에 적었다.
* **EXP-04/05 대량 내보내기** — `wcr-app::batch`(워커·진행률·취소·오류) + `Tab::Batch`.
  실데이터 3세트에서 360장 0오류.
* **카탈로그** — `wcr-app::catalog` + `Tab::Catalog`. `StringLinker::iter_table`로 표를 ID 순서로
  읽고, 이름 부분 일치로 거른다. 고른 항목은 `catalog::locate`가 트리 경로를 찾아
  `AppState::catalog_jump`로 선택한다(장비 `01002000.img`, 몹 `0100000.img`,
  아이템 `0200.img/02000000`, 스킬 `100.img/skill/1001002`).
* **Slice 2 후속** — `#[스킬ID]속성` 교차 참조(CHR-08)와 `info/link` 몹/NPC 그림(CHR-04).

검증: `cargo xtask gate`(fmt·clippy -D warnings·워크스페이스 테스트·verify-arch·verify-golden 42),
`cargo check -p wcr-render --no-default-features`, `WCR_FORMAL_DEPTH=4 cargo test -p wcr-app
--test formal_state_model`, `WCR_REAL_WZ_DIR=/workspace/wz-real cargo test -p wcr-app
--test real_wz_slice3 -- --ignored`. 새 kittest: `tests/charsim_slice3.rs`(9건 — 차이 패널·버튼·카탈로그·카탈로그 경로(아이템·스킬)·PNG 저장·
배치 2건·교차 참조·link 그림·배치 탭 접근성).

## MapRender Slice 3 (2026-12-05) — 발판 충돌·몹 AI·사다리·미리보기·캡처

이슈 #9. Slice 1~2(배경·타일·오브젝트·애니메이션·몹/NPC/리액터·가산 혼합·미니맵) 위에
MAP-07/MAP-13/MAP-14를 얹었다. 근거는 `upstream/WzComparerR2.MapRender/FootholdManager.cs`,
`Patches2/FootholdItem.cs`, `Patches2/LadderRopeItem.cs`, `BehaviorController.cs`,
`FrmMapRender2.cs`(`Capture`), `MobBehaviorBinding.cs`(상태→애니메이션)다.

* **발판 그래프(순수)** — `wcr-core::map::foothold`: `FootholdGraph::build`가 층 사전→전체 사전 순으로
  `prev`/`next`를 풀고(원본 `FootholdGroup.Build`), `y_on`·`try_get_y`·`nearest_foothold`·`raycast`/
  `raycast_in_group`·`candidate_*`·`intersection_time`·`blocking_contact`·`segments_intersect`를 옮겼다.
* **몹/NPC AI(결정적)** — `wcr-core::map::life_ai`: `LifeController`(서기·걷기·점프·낙하, 발판 경계
  반전, 중력·착지, 벽 충돌, 랜덤 점프, x 범위) + `LifeSimulation`(맵 전체). 난수는 xorshift64\*로
  시드가 같으면 궤적이 같다. 상태→그림은 원본 `MobBehaviorBinding`의 우선순위(`stand`/`move`/`jump`→
  `fly`→…)를 `Life::sprite_keys_for`로 둔다.
* **사다리·줄** — `LadderRide::mount`/`climb`/`exit_position`, `LadderExit::{Riding,Top,Bottom}`.
* **미리보기(스킬·아바타)** — `PreviewPlacement`를 `render_map`이 가장 위에 합성, 앱 탭이 입력·배치·끌기.
* **캡처** — 현재 화면 PNG + 전체 맵 PNG(2048 블록 이어 붙이기, 16M 픽셀 상한).
* **UI/AccessKit** — `AI 재생/일시정지/한 스텝/초기화`, `몹 AI 표시`, `사다리 표시`, `현재 화면 PNG`,
  `전체 맵 PNG`, 미리보기 키 입력(라벨 `미리보기 스프라이트 키`)·`배치`/`취소`/`지우기`.

검증: `cargo xtask gate`(fmt·clippy `-D warnings`·워크스페이스 테스트·verify-arch·verify-golden),
`cargo check -p wcr-render --no-default-features`, `WCR_FORMAL_DEPTH=4 cargo test -p wcr-app
--test formal_state_model`, `WCR_REAL_WZ_DIR=/workspace/wz-real cargo test -p wcr-app --test
real_wz_map -- --ignored`. 새 테스트: `wcr-core` 발판 그래프 7건·AI 8건, `wcr-render` 포즈/미리보기 2건,
`tests/maprender_slice3.rs` 6건(결정성·재생/사다리·전체 캡처·미리보기 배치/끌기·UI 접근성·골든),
실데이터 `real_map_slice3_foothold_ai_and_full_capture`. 골든 `golden/map/slice3_report.txt`(AI
궤적·포즈·프레임/전체 캡처 체크섬).

**의도된 골든 변경**: `golden/map/slice2_report.txt`의 `frame_fnv1a64` 1건 — 몹이 이제 발판 위
(`y=35`)에 서고 `stand` 그림을 쓰기 때문이다(예전에는 맵 데이터의 `y=20`에 떠 있었다).

**남은 위험**: `life/cy`가 0인 데이터는 `y`로 대체한다(원본은 0을 그대로 써서 발판을 못 찾는다).
몹의 `move`/`jump` 그림 유무를 읽지 않으므로 그림이 `stand`뿐인 몹도 걷는 상태로 표시된다
(그림은 `stand`로 물러난다). 플레이어 아바타·추격/공격·비행은 범위 밖이다.

**독립 적대적 교차 리뷰(`/interrogate`) 뒤 수정(2026-12-05)**:

* **전체 맵 캡처의 시차 배경 이음매(Major)** — 캡처가 2048px 블록마다 새 카메라를 만들어
  `draw_back`의 시차 기준(`camera.center()`)이 블록마다 달라졌다. 화면 고정 배경(`rx=0`)은
  블록마다 한 번씩(4200폭 맵에서 3중), 다른 `rx`는 위치가 어긋나 **PNG 한가운데 세로 이음매**가
  생겼다. 원본 `FrmMapRender2.Capture`처럼 `MapViewOptions::parallax_center`를 한 번(캡처 중심)만
  정해 모든 블록이 같은 기준을 쓰게 고쳤다. 회귀 테스트: `tests/maprender_slice3.rs::
  full_map_capture_draws_parallax_back_once`(수정 전 192px → 64px로 실패), `wcr-render`
  `parallax_center_keeps_back_fixed_across_tiled_cameras`.
* **미리보기 끌기 히트 판정(Minor)** — 기준점 반경 14px만 보아, 기준점(origin)이 아래·가운데인
  40px 이상 그림은 보이는 부분을 눌러도 잡히지 않았다. 렌더가 실제로 그린 화면 사각형
  (`MapViewStats::preview_rects`)으로 판정하고, 없으면 기준점 반경으로 물러난다.
* **사다리 `climb(NaN)`(Minor)** — 유한하지 않은 이동량이 `y`를 NaN으로 오염시켜 이후 비교가
  모두 거짓이 됐다(영영 하차 불가). 유한하지 않으면 상태를 바꾸지 않는다.
* **`MapRect::intersects`(Minor)** — 원본 `Rectangle.Intersects`는 엄격한 부등호(경계만 닿으면
  거짓)인데 `<=`로 넓게 판정하고 주석도 반대로 적혀 있었다. 원본과 같게 고쳤다(여백 20을 두는
  호출부라 궤적·골든은 불변).

**2차 교차 리뷰(`head 24b0e04`, 2026-12-05) 뒤 수정**:

* **축소 전체 맵 캡처의 카메라 중심(Major)** — 16M 픽셀을 넘는 맵은 `zoom < 1.0`으로 한 장에
  줄여 그리는데, 블록 카메라 중심을 `world.left + left + width/2`(출력 픽셀)로 계산해 월드 중심이
  아니게 됐다(8000×3000에서 중심이 `(4000,1500)` 대신 `(3344,1254)`, 오른쪽·아래가 잘리고
  왼쪽·위에 검은 여백). 화면 픽셀을 배율로 나눈 `(left + width/2) / zoom`으로 환산해 고쳤다
  (`zoom == 1.0`이면 이전과 같은 값 — 골든 불변). 회귀 테스트: `tests/maprender_slice3.rs::
  downscaled_full_map_capture_keeps_the_world_center`(8000×3000 합성 맵, 수정 전 왼쪽 위 마커가
  `(548,205)`로 밀리고 오른쪽 아래 마커가 그림 밖으로 사라져 실패).
* **`init_move_x_limit`의 뒤집힌 이동 범위(Major)** — `else if`로 묶여 있어 `rx0 > rx1`(경사 발판)이나
  `rx1 < available.left` 데이터에서 `min_x > max_x`가 남았고, 궤적 판정의 `f32::clamp(min_x, max_x)`가
  `min <= max` 단언으로 패닉했다. 두 한계를 **각각** 기준 위치를 포함하게 넓히고(`min_x.min(base.0)`,
  `max_x.max(base.0)`), `has_possible_foothold`의 `clamp`도 넘친 경우 순서를 바로잡아 라이브러리가
  어떤 데이터에서도 패닉하지 않게 했다. 회귀 테스트: `wcr-core` `sloped_foothold_with_inverted_rx_…`,
  `rx_below_map_bounds_…`, `jump_trajectory_with_inverted_limits_does_not_panic`(수정 전 각각
  `60.0..50.0`, `0.0..-50.0`으로 범위가 뒤집히고 `min > max, or either was NaN`으로 패닉).
* **점프·낙하 보조 상태 미초기화(Minor)** — `pos_guard`/NaN 복구로 시작 위치에 돌아갈 때
  `down_jump_start_y`·`down_jump_foothold`·`fall_start_foothold`·`last_vertical_wall`·`jump_start_index`가
  남았다. 특히 `down_jump_start_y`가 `Some`이면 `move_on_ground`가 매 프레임 조기 반환해 영구 정지
  한다. `reset_auxiliary_state()`로 두 경로 모두 비운다(테스트 2건).
* **맵 전환·미리보기 삭제의 잔류 상태(Minor)** — 같은 문서에서 맵을 바꿀 때는 `load_map`이
  `MapRenderState::clear`를 먼저 부르므로 미리보기·끌기·시뮬레이션 시간이 함께 비워진다(그 동작을
  `switching_maps_clears_preview_and_simulation_state`로 고정). `preview_at_screen`은 지난 합성의
  `preview_rects` 인덱스가 지금 목록 밖이면 무시하고, `미리보기 모두 지우기`는
  `MapRenderState::clear_previews`로 끌기·사각형까지 함께 비운다. `clear()`의 중복 대입
  (`sim_accumulator_ms = 0.0` 두 번)도 제거.
* **`FootholdGraph` 개체별 복제(Minor)** — NPC까지 컨트롤러마다 그래프를 통째로 `clone()`했다.
  `LifeController::new`가 `Arc<FootholdGraph>`를 받고 `LifeSimulation::from_map`이 맵당 하나를
  만들어 공유한다(`simulation_shares_one_foothold_graph`).

## MapRender Slice 4 (2026-12-05) — 물·빛·파티클·스파인·월드맵·인게임 UI

이슈 #11. 근거: `Particles/*`, `LightRenderer.cs`·`Effects/ShaderMaterials.cs`,
`WzComparerR2.Common/Animation/Spine*`·`SpineLoader.cs`, `UI/UIWorldMap2.cs`,
`FrmMapRender2.cs`(채팅 명령), `Patches2/ParticleItem.cs`.

* **MAP-05** — `wcr-render::shader`: 23종 이름, `light`/`waterBack`/`waterFront` 파라미터 표,
  WGSL 원문, CPU 라이트맵·물 오버레이. 표는 `docs/shader-params.md`.
* **MAP-06** — `wcr-core::map::particle`: 설명 판독(0/1/2/3)·파라미터 표본·결정적 시뮬레이션.
  앱이 `path/name`으로 로드하고 `MapViewOptions::particles`로 그린다.
* **MAP-12/ANI-03** — `wcr-core::anim::spine`: JSON 2.x/4.x·바이너리 4.x·애틀러스·포즈.
  `MapRenderState::spine_items`(배경·오브젝트)·선택기 UI. 실데이터 4.1.24 7개.
* **MAP-08** — `wcr-core::map::worldmap`·`wcr-app::worldmap`·`Tab::WorldMap`·`teleport_to_map`.
* **MAP-10** — 채팅·옵션·단축키 창(egui), AccessKit 유지.
* 검증: `tests/maprender_slice4.rs` 8건(골든 `golden/map/slice4_report.txt`, 프레임 FNV-1a),
  `tests/real_wz_slice4.rs`(파티클 977·스파인 24사각형·월드맵 166·텔레포트), ADR 0016.

## 2026-12-09 PR #45 교차 리뷰 수정 (Blocker 4 · Major 8 · Minor 9)

* **Blocker** — B1 `decode_apng` 짧은 청크 `get()` 검증·`checked_add`·`unfilter` 상한(`MAX_FRAME_BYTES`).
  B2 `page_name` 파일명 살균·`write_report` 세그먼트 `Component::Normal` 검증·XML 덤프 `sanitize_file_stem`.
  B3 `media_export::compose`를 `i64`·상한(`Rgba8Image::MAX_PIXELS`)으로. B4 비교 탭 `옵션`의 ComboBox·추가 CSS 라벨.
* **Major** — M1 목차 앵커는 본문에 표가 나오는 이미지 행만 센다. M2 `Difference.indices`(중복 이름 발생 순번)와
  `NodeAddress`로 N번째 형제 값을 읽는다(골든 `report_page.html`의 `dup` 1→2). M3 에셋 이름에 이미지 경로 포함·
  `_Canvas` 분기 복원·URL 퍼센트 인코딩. M4 `<dir>`·`<null>` 이스케이프. M5 픽셀 모드에서만 `canvas_pixels`,
  오류 중복 제거. M6 이미지 내부 비교에 컨테이너 스킵 미적용·`resolve_links = false` 반영. M7 XML 1.0 금지
  제어 문자 치환. M8 `drafts/pr-issue34.md` 제거.
* **Minor** — 문서 전환 시 비교 결과·스킵 초기화, `EasyCompareState::set`의 카드 초기화, 좌우 합성 투명 배경과
  알파 블렌딩, `Uol`/`_inlink` 애니메이션 프레임 해석, 리포트 진행률에 추가·제거 이미지 포함, 골든 스킵 테스트가
  실제 스킵 분기, `format_general` .NET G7 지수 임계·APNG `delay_den = 0` = 100, `LinkedCanvasCache::resolved`가
  이미지 키만 보유, `timestamp_now` 주석(UTC).

## 설계 결정 (feature-map §10, 이슈 #42 — 2026-12-09 확정)

모두 이슈 #42의 권고안으로 정했다. 범위는 아래 결정이 걸린 이슈에서 적용한다.

* [x] 설정 파일 — **(b) 1회 이관**: 원본 `Setting.config`(.NET XML, 실행 파일 폴더)를 읽어 `settings.txt`로 옮기는 가져오기만 둔다(`WcR2.UIState`의 WinForms 레이아웃 키는 제외). 양방향 호환은 하지 않는다. → APP-02/03
* [x] 플러그인 — **(a) WASM + 1차는 내장**: 플러그인 호스트는 WASM(wasmtime)으로, 1차 릴리스는 기능을 내장한다. Lua 콘솔은 플러그인과 별개로 `mlua` 샌드박스. → APP-04/05, 이슈 #40
* [x] DB2·네트워크·업데이터 — **DB2는 1차 범위, 업데이터는 배포 단계에서, 네트워크는 프로토콜 조사 뒤 별도 결정**. → APP-06~08, 이슈 #40
* [x] UI 언어 — **(c) 메시지 카탈로그**: 기본은 한국어, 새 UI 문자열은 카탈로그를 거쳐 쓴다(나중에 언어 추가가 쉽도록). → 모든 새 UI
* [x] 아바타 OpenAPI — **(a) 오프라인 코드 입출력 먼저**: Nexon OpenAPI 조회는 별도 이슈로 분리한다. → AVT-05, 이슈 #35
