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
| CHR-01 | 장비 모델 | wcr-core::chara::gear | 부분 | **Slice 1(12-04)**: `GearPropType` **194개를 값 그대로** 옮기고 `Gear::from_node`가 `info` 자식 이름을 대소문자 무시로 파싱한다(원본 `Enum.TryParse`, 숫자 이름 제외). `GearType` 160개 값은 `i32` 뉴타입+상수(`from_code`는 원본 `GetGearType`의 `code/10000` 규칙·135/119/179 특례, 아스트라 표는 Slice 2), `GearGrade`/`fixedGrade` 매핑, `has_tuc`·`can_potential`(subWeapon·SpecialCanPotential·tucIgnore)·기계/드래곤 예외, `reqJob`류 기본값 0, 악마방패 `incMMP→incMDF`, `GetGender`, `max_star`(starData)까지. 아이콘(`info/iconRaw`)은 앱이 디코드해 카드에 넣는다. 남은 것: 잠재(`Option`)/플레임(`addition`)/성장(`level`)/`limitedLabel` 외 세부, 아스트라·제네시스 표. **적대적 교차 리뷰 뒤(12-04, 실제 `Character/*` 6세트 8,934장비)**: `.NET Enum.TryParse`처럼 `info` 키의 앞뒤 공백을 무시해 `reqJob `·`reqLevel `(실데이터 100여 개)을 읽고, `GearType::TAMING3`(199)을 채웠다. 실데이터에서 `Gear::from_node` 오류 0·카드 panic 0, 라벨 없는 값(139 barehand·160/169 미정의·170 cashWeapon)은 원본도 라벨이 없어 그대로 둔다 |
| CHR-02 | 아이템/기타 | wcr-core::chara::item | 부분 | **Slice 1(12-04)**: `ItemPropType` 55·`ItemSpecType` 8·`ItemCoreSpecType` 17 값을 그대로 옮기고 `Item::from_node`가 `info`(lv·grade 숫자/문자·consumableFrom·endUseDate·samplePath·addTooltip·exp_*)와 `spec`(recipe 포함)·`corespec`(tradeBlock 제거)을 파싱한다. `ItemType`(2~5백만 대역)·캐시/코스메틱 판정. 툴팁 카드는 이름·분류·가격·교환 제한·설명 6줄까지(원본 `ItemTooltipRender2`의 기간·펫·마크업은 Slice 2). **적대적 교차 리뷰 뒤(12-04, 실제 `Item/{Etc,Pet,Special,Item}` 5,952개)**: `Item::from_node` 오류 0·카드 panic 0. 실제 `Item.wz`는 분류 이미지(`0200.img`) **안쪽 노드**가 아이템이라 앱이 그 노드를 선택받도록 고쳤다(예전에는 이미지 노드만 받아 아이템 카드가 나오지 않았다) |
| CHR-03 | 스킬 | wcr-core::chara::skill | 부분 | **Slice 2(12-04)**: `Skill::from_node`가 `common`(maxLevel 포함)·`level/<n>`·`PVPcommon`·`attackInfo/<직업>`·`lt`/`rb`·`req`(레벨·양·선행 스킬)·`action`·`hyper`(S/P/A)·`hyperStat`·`vSkill`·`origin`/`ascent`·`masterLevel`·`limited`/`relationSkill`/`addAttack`/`assistSkillLink`/`blockInBossFieldset`를 읽고, `PreBBSkill`·`max_level`·`level_cap`(컴뱃오더스/V스킬/에반 100)·`merged_common`·`property`(대소문자 무시)를 제공한다. `String.wz/Skill.img`의 `h`/`h1..`/`h_<레벨>`/`ph`/`hch`는 `StringLinker::skill_text`가 들고 있다. 카드는 이름·마스터 레벨·desc·현재/다음 레벨 요약·선행 스킬·속성 요약·연결 스킬을 보여 주고, 탭에서 레벨을 바꿀 수 있다. 실데이터: `Skill` WZ 세트가 로컬에 없어(`Packs/Skill_*.ms`만 존재) 합성 픽스처로만 검증. 남은 것: `#[스킬ID]속성#` 참조, 딜레이/범위/탈것 카드, 스킬 아이콘 줄 |
| CHR-04 | 몹/NPC | wcr-core::chara::{mob,npc} | 부분 | **Slice 2(12-04)**: `Mob::from_node`(레벨·HP/MP(`finalmaxHP` 우선)·공격/방어/방어율(-1 기본)·명중/회피/넉백/경험치·boss/undead/… 플래그·`elemAttr`(I/L/F/S/H/D/P)·link·revive)와 `MobElemAttr`(×△○◎ 두 줄), `Npc::from_node`(shop/link/component/illustration/default). 카드는 이름·ID·그림(`stand/0`→…→`info/default/0`)·플래그·스탯·속성·소환·등장 위치를 보여 준다. 등장 위치는 `DATA/Etc/Etc.wz`의 `MobLocation.img`/`NpcLocation.img`(지연 로드). **실데이터 `Mob_00000.ms` 9,059몹 중 3건 카드 확인**(WCR_REAL_WZ_DIR). 남은 것: 아바타 `avatarLook` 합성, NPC 일러스트 합성, 몬스터북/월드아카이브 | **적대적 교차 리뷰 뒤(12-04)**: 고정 데미지 플래그가 값(`fixedDamage`)을 빠뜨린 것을 원본 `MobTooltipRenderer`처럼 `[{n}의 고정 데미지를 받음]`으로 고쳤다.
| CHR-05 | 세트/레시피/패밀리어 | wcr-core::chara::setitem | 부분 | **Slice 2(12-04)**: `SetItem::from_node`가 `setItemName`/`completeCount`/`parts`/`expandToolTip`/`ItemID`(값·`representName`/`typeName`/`byGender`)/`Effect`(`Option`·`OptionToMob`·`activeSkill`·`bonusByTime`·일반 속성·다중 값)/`Desc`(weapon·subweapon·pocket·emblem 부위 합치기)를 읽는다. 카드는 세트 이름·부위 목록(이름/분류 우측 정렬)·`n세트효과`·잠재 옵션(앱이 `ItemOption.img`로 해석)을 보여 준다. 레시피·패밀리어는 Slice 3 |
| CHR-06 | 퀘스트/업적/리액터/모프/맵/월드아카이브 | wcr-core::chara | TODO | |
| CHR-07 | 문자열 결합(StringLinker) | wcr-core::string_linker | 완료 | **완료(12-04, Slice 1)**: 사전 15개를 `StringTable`로 고정하고 이미지별 순회 규칙(`Eqp.img` 3단, `Etc.img`/`Map.img` 2단, 나머지 1단), `name`/`desc`/`func`/`pdesc`/`streetName`+`mapName`, 자식 값 전부 `extra` 복사(`AddAllValue`), `Update` 병합(값이 없는 항목은 이전 값 유지), `MonsterBook`의 Mob 이름 복사, 항목 노드 UOL 추적(상한 16)을 옮겼다. 실제 `String.wz`(KMST1208) 26개 이미지 로드 검증. 남은 것: `find_node_from_source`(노드 소유 구조에서는 앱이 경로로 조회), Skill의 `SkillH`/`SkillExtraH` 목록(Slice 2). **적대적 교차 리뷰 뒤(12-04)**: 항목마다 `find_path`로 자식 목록을 선형 탐색하던 O(n²)를 없애(이미 순회 중인 노드를 그대로 쓰고 UOL만 경로로 따라감) 실제 `String.wz` 121,570개 로드가 **5.98s → 1.30s**(디버그)가 됐다 |
| CHR-08 | 요약문 확장(SummaryParser) | wcr-core::summary | 부분 | **Slice 2(12-04)**: `substitute`가 `#속성`을 그 레벨의 값으로 바꾸고 `#c…#`로 감싼다(긴 이름 우선, `comboConAran` 전역 변수, `#[id]prop`은 원문 유지). `evaluate`가 `Calculator` 부분집합(x=레벨, `+ - * /`, 괄호, `u`/`d`/`min`/`logN`)을 계산하고 `cooltimeMS`→초(2자리)·`…PerM`→%(1자리) 변환을 옵션으로 켠다. 원본과 다른 점: 값 뒤 `%`를 유지한다(ADR 0014 D3). 남은 것: `#[스킬ID]속성#` 참조 해석, `MarkExtraPropsToGreen`/비교 하이라이트 | **적대적 교차 리뷰 뒤(12-04)**: `substitute`가 `#c`/`#k`/`#fc…`를 값 토큰으로 보고 지워 실제 스킬 문구 21,262개 중 `#c`를 쓰는 **5,333개 전부**의 색이 사라지고 뒤 문장까지 물들던 것을 원문 유지로 고쳤다. 같은 리뷰에서 해석된 접두 뒤 글자를 삼키던 것(`#x2` → `6`만), 끝의 짝 없는 `)`에서 NaN이던 것(원본은 80003671·2·7을 위해 무시), `log1`/`log0`이 `inf`/`-0`으로 찍히던 것, 끝의 이스케이프 개행(`\r\n`)이 빈 줄로 남던 것(실데이터 42건)을 원본 동작에 맞췄다.
| CHR-09 | 텍스트 마크업 파서 | wcr-core::text::markup | 부분 | **Slice 2(12-04)**: `parse`/`parse_with`가 `#c`·`#$<key>`(`g`/`x`/`y`/`e`/`S`)·`#fc0xAARRGGBB#`·`#k`·`#`(스택 empty면 `#c`)·`#@id/w/h@`(자리 수집)·`#t<id>#`(이름 해석기)·`\n`·`\r`·`\c`·`\\`를 처리해 `RichText`(줄·색 조각)를 만든다. 폰트 스택(`#$^`/`#$$`)은 카드에 폰트가 하나라 무시. 퀘스트 인라인 이미지는 Slice 3 |
| CHR-10 | 툴팁 레이아웃/페인트 | wcr-core::tooltip + wcr-render | 부분 | **Slice 2(12-04)**: `CardBlock`에 `Section`·`Row`·`Portrait`를 더하고 `wcr-render`가 등급별 `FrameStyle`(원본 `GearItemBorderPen*` 색)·모서리 강조·`enlarge_nearest`(2배)·초상 그림(비율 유지)·두 칸 줄을 그린다. 스킬·몹·NPC·세트 카드가 같은 IR을 쓴다. 아이콘은 `_outlink`(DATA 루트 기준 `_Canvas`)와 `_inlink`(이미지 안) 모두 해석. **Slice 1(12-04, ADR 0013)**: `TooltipCard`(별·이름·등급·라벨·구분선·아이콘+요구치 94px·직업·스탯·업그레이드 횟수·잠재 불가·가위)를 원본 `GearTooltipRender2.RenderBase` 순서로 만들고, `wcr-render::tooltip`이 **RGBA8 소프트웨어 페인터**로 261px 카드를 그린다(`ab_glyph` 글리프 주입, 테스트는 스텁). 앱 `CharaSim` 탭이 미리보기·PNG 저장(EXP-02 인코더). 골든 `golden/charasim/*.txt`. 남은 것: 23종 렌더러, `CharaSimResource` 프레임·아이콘 테두리, `GetGearAttributeString`·마크업(`#c`)·잠재/플레임 상세(Slice 2). **적대적 교차 리뷰 뒤(12-04)**: `String.wz`를 첫 선택 프레임에서 통째로 읽어 창이 ~6초 멈추던 것을 워커 스레드로 옮기고(탭에 "읽는 중"), 문자열 사전 탐색을 문서 위 3단계까지 넓혀(`Character/Cap/Cap.wz` → 루트 `String/String.wz`) 실제 분류 세트에서 이름이 나오게 했으며, **`_outlink` 아이콘**을 옆 `_Canvas` 세트에서 읽어(옆자리는 1×1 자리표시자) 실제 장비 카드에 아이콘이 그려지고, 긴 한글 낱말을 글자 단위로 접고(CJK), 같은 이름 PNG가 앞 파일을 덮어쓰지 않게(`-2`) 했다. 실제 `Cap` 카드(261×171)에서 이름 "갈색 항공 모자"·`_Canvas` 아이콘 확인 | **적대적 교차 리뷰 뒤(12-04, Slice 2)**: 두 칸 줄(Row)의 긴 왼쪽 이름이 오른쪽 분류 칸과 겹쳐 둘 다 읽을 수 없던 것을, 오른쪽 폭을 먼저 재고 왼쪽을 `..`로 자르도록(원본 `Compact`) 고쳤다.
| CHR-11 | 비교 하이라이트 툴팁 | wcr-core::compare | TODO | |
| CHR-12 | 장비 시뮬레이션(캐릭터/능력치) | wcr-core::chara::sim | TODO | |
| CMP-01 | WZ 트리 비교 엔진 | wcr-core::compare | 부분 | 이름 기준 diff(추가/삭제/변경). 중복 이름·스킵 노드 미지원 |
| CMP-02 | PNG 비교 | wcr-core::compare | TODO | |
| CMP-03 | HTML 리포트 | wcr-core::compare | TODO | |
| CMP-04 | 노드별 출력 옵션 | wcr-core::compare | TODO | |
| SRCH-01 | 문자열/노드 검색 | wcr-core::query | 완료 | **완료(12-04, ADR 0012)**: `TextPattern`(비교 방식 6종 — 포함/시작/끝/같음/와일드카드/정규식 × 대소문자 구분) · `ValueKind` 8종(전체/숫자/문자열/벡터/캔버스/사운드/이미지/바이너리) · 숫자 범위 · 깊이 · `CompiledQuery`(한 번 컴파일해 수백만 노드에 반복 적용). 정규식은 새 크레이트 없이 **Pike VM**을 직접 구현했다(`query::regex`: 문자·`.`·`^$`·`*+?{n,m}`·문자 집합·`\d\w\s`·그룹·선택, 대소문자 접기, 프로그램 100k·반복 1,000 상한). 역참조·룩어라운드는 지원하지 않고 문법 오류로 알린다. 실데이터 `String.wz` 값 "달팽" 252건/이미지 26개 1,368ms·이름 "0" 5만 건 상한 도달 680ms. 2단계 적대적 리뷰 뒤(12-04): 대소문자 구분이 "바늘에 대문자가 있는가" 휴리스틱 때문에 무시되던 결함, `\1`·`\b`·`\x`·`a{2}{3}` 같은 미지원 문법의 조용한 리터럴 치환, 4,000중첩 괄호의 스택 abort(상한 128), `.wq` 값 앞뒤 공백 유실을 고쳤다 — 회귀 테스트 `query::tests`·`query::regex::tests`. `NodeQuery`(초기 슬라이스)는 호환용으로 남긴다 |
| SRCH-02 | WzQuery 질의 UI | wcr-core::query + wcr-app | 완료 | **완료(12-04, ADR 0012)**: 검색 탭(`tabs::search`)이 열지 않은 `.img` 내부까지 **백그라운드 스레드**로 훑는다(워커가 경로만 받아 자기 `Document`를 연다 — 진행률 Atomic·취소·512개 묶음·결과 상한 5만/잘림 표시·열지 못한 이미지 수). 값 종류·숫자 범위·깊이·이미지 내부 포함 토글, 결과 200개 페이지, 클릭 시 트리로 점프(조상 펼침 + **이미지 조상 먼저 열기** — 예전 `ensure_open`은 이미지 안쪽 경로를 찾지 못했다), 조건 `.wq`(key=value) 저장/불러오기, 결과 TXT/JSON/XML 내보내기(바이트 골든 `golden/search/hits.*`). 메모리: `Document` 이미지 LRU(기본 64개/256MiB, 펼친·선택 이미지는 pin) — 워커는 2개/32MB. 실데이터 `QuestData.wz` 19,076개 이미지 중 5초에 3,336개(**666개/s**, 노드 183,230, 결과 5,632건). 2단계 적대적 리뷰 뒤(12-04): 숫자 범위만 넣은 첫 검색이 거부되던 순서, "조건 저장"에서 화면의 숫자·깊이·상한이 사라지던 문제, 결과 수가 상한과 정확히 같을 때의 "잘림" 오표시, 트리 필터가 켜져 있을 때 점프가 버려지던 문제, 같은 초 두 번 내보내기의 덮어쓰기를 고쳤다(`tests/stage2_regressions.rs`). 남은 것: 루트 선택으로 범위 좁히기·조건 트리(필수/선택)·XML 덤프 연계 |
| EXP-01 | XML 덤프 | wcr-core::export | TODO | |
| EXP-02 | PNG/사운드 출력 | wcr-core::export | 완료 | **완료(12-03)**: 사운드는 1차 슬라이스에서 WAV/MP3 저장 완료. PNG는 새 크레이트 없이 `wcr-core::export::png::encode_rgba8`이 직접 인코드한다(RGBA8·필터 0·zlib 저장 블록·CRC32 표를 `const fn`으로, adler32는 `wcr-wz` 것 재사용). 0 크기·길이 불일치·곱셈 넘침은 할당 전에 거부. 뷰어 "PNG로 저장" → `export_dir/<경로>.png`, 상태 줄에 크기·바이트. 바이트 골든 `golden/export/rgba8_4x4.png` + `inflate`로 픽셀 왕복 검증 + `egui_kittest` 1건(시그니처·IHDR 8×8). ADR 0009 |
| EXP-03 | GIF/APNG/MP4 인코더 | wcr-core::export | TODO | |
| EXP-04 | 툴팁 PNG 대량 출력 | wcr-core::export | TODO | |
| EXP-05 | 스킬 툴팁 내보내기 | wcr-core::export | TODO | |
| MAP-01 | 씬 그래프/레이어 | wcr-render::scene | 부분 | z 정렬 레이어만 |
| MAP-02 | 맵 데이터 로딩 | wcr-render::map | TODO | |
| MAP-03 | 렌더 파이프라인 | wcr-render | TODO | |
| MAP-04 | 카메라/줌/해상도 | wcr-render::map | TODO | |
| MAP-05 | 조명/물 셰이더 | wcr-render::shader | TODO | DXBC 23종 재작성 필요 |
| MAP-06 | 파티클 | wcr-render::map | TODO | |
| MAP-07 | 지형/이동/충돌 | wcr-render::map | TODO | |
| MAP-08 | 포탈/월드맵 텔레포트 | wcr-render::ui | TODO | |
| MAP-09 | 미니맵 | wcr-render::ui | TODO | |
| MAP-10 | 인게임 UI(채팅/툴팁/옵션) | wcr-render::ui | TODO | egui로 재작성 |
| MAP-11 | 오디오/BGM | wcr-render::audio | 완료 | **완료(12-04, ADR 0011)**: 실제 스피커로 재생된다. `symphonia`(0.6, 순수 Rust)가 MP3를 f32 PCM으로 풀고(손상 패킷은 건너뛰고, 잘린 파일은 앞부분까지), `mix`가 채널·샘플레이트를 장치에 맞춘다(선형 보간; 8kHz 80프레임 ↔ 48kHz 480프레임, 1kHz 사인 주파수 유지 테스트). `cpal`(0.18) 백엔드는 스트림을 전용 스레드가 소유하고(`Stream`은 `Send`가 아님) 명령 채널로 재생/일시정지/정지/볼륨을 받으며, 스트림은 항상 `play` 상태로 `playing` 플래그로 소리를 낸다. 장치 없음·초기화 실패는 `None`→`NullBackend` 폴백(초기화 3초 타임아웃, 헤드리스 CI 안전). 엔진·`AudioBackend` 트레이트(0010)는 그대로, 트레이트에 `description()` 추가. 실제 `Sound.wz` 3건(44.1k 스테레오 2,403ms·44.1k 모노 444ms·22.05k 모노 3,291ms)에서 메타=디코드=변환 시간 일치·무음 아님 확인. `wcr-render` 단위 40건·`egui_kittest` 2건. 남은 것: 핫플러그 재열기·장치 클럭 위치 보정·샘플 캐시/크로스페이드 |
| MAP-12 | 스파인 오브젝트/선택기 | wcr-render::map | TODO | |
| MAP-13 | 스킬 프리뷰/드래그 아이템 | wcr-render::map | TODO | |
| MAP-14 | 캡처(스크린샷/녹화) | wcr-render::capture | TODO | |
| AVT-01 | 아바타 캔버스(부품/ZMap) | wcr-core::avatar | TODO | |
| AVT-02 | 본/스킨 리깅 | wcr-core::avatar | TODO | |
| AVT-03 | 프리즘 염색 | wcr-core::avatar | TODO | 16비트 판정 |
| AVT-04 | 의자/테이밍/반지 | wcr-core::avatar | TODO | |
| AVT-05 | 아바타 코드 입출력 | wcr-core::openapi | TODO | ver 32~44 |
| ANI-01 | 프레임 애니메이션 | wcr-core::anim | TODO | |
| ANI-02 | 멀티프레임 | wcr-core::anim | TODO | |
| ANI-03 | 스파인 v2/v4 | wcr-core::anim | TODO | 런타임 직접 구현 |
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

## 미해결 결정 (feature-map §10)

* [ ] 설정 파일을 기존 INI와 호환할 것인가
* [ ] 플러그인을 WASM으로 갈 것인가
* [ ] DB2/네트워크/업데이터를 1차 범위에 넣을 것인가
* [ ] 한국어 UI만? 다국어?
