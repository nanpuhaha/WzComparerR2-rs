# ADR 0017 — MapRender 조건부 표시·특수 데이터 판독 (이슈 #38 S1)

- 상태: 제안(2026-12-18)
- 맥락: 이슈 #38 `[커버리지 P1] MapRender 표현`의 1단계(S1) — **판독만** 한다. 가시성 판정·이벤트 렌더 적용은 S2다.
- 관련: ADR 0015(D4 경로 후보), ADR 0016. 원본 `Patches2/{BackItem,ObjItem,ParticleItem,LifeItem,QuestInfo,SkyWhaleItem,IlluminantClusterItem,TooltipItem}.cs`, `MapEvent.cs`, `MapData.cs`(`LoadSkyWhale`·`LoadIlluminantCluster`·`LoadTooltip`·`LoadMapEvents`·`LoadBgmRegions`).

## 결정

### D1. 맵 이미지 안의 값은 `MapData::from_node`가 읽고, 다른 이미지는 노드를 받는 함수가 읽는다

- **맵 이미지**: `back/backTags`, `obj/{tags,quest,questex,event}`, `particle/{tags,quest}`(배치 포함), `skyWhale`, `illuminantCluster`, `ToolTip`, `effect`.
- **다른 이미지**: `wcr-core`는 WZ 경로를 열지 않으므로(`ObjMotion`과 같은 방식) 앱이 노드를 찾아 넘긴다.
  - `String/ToolTipHelp.img/Mapobject/<맵ID>` → `MapData::attach_tooltip_texts`
  - `Etc/MinigameClient.img/{DimensionTower,reverseDimensionTower}/fieldList/<맵ID>/bgmRegions` → `MapData::attach_bgm_regions`(맵 `id/100 == 9932670`일 때만, `MapData::bgm_region_paths`)
  - `Npc/<id:07>.img` → `NpcDisplayInfo::from_npc_image`, link 대상 이미지 → `npc_conditions`
- 툴팁 설명과 지역 BGM은 **링크 전 원래 맵 ID**로 찾는다. 원본 `LoadIDOrName`·`LoadBgmRegions`가 `info/link`를 따라가기 전에 돌기 때문이다.

### D2. 항목의 태그·퀘스트·퀘스트 확장 조건은 `DisplayCondition` 한 묶음이다

원본은 `SceneItem.Tags`·`Quest`·`Questex`를 따로 든다. 하지만 S2의 판정은 셋을 함께 보므로 `Back`·`Obj`·`Particle`·`ParticlePlacement`에 `condition: DisplayCondition` 필드 하나로 둔다.

- 원본의 `Tags == null`과 빈 배열은 렌더(`Any`)에서도 이벤트 대상(`Contains`)에서도 같으므로 빈 `Vec`로 통일한다.
- 유일한 차이인 파티클 배치 상속은 파싱할 때 해결한다. `tags` 노드가 없으면 부모 태그를 쓰고, `""`이면 빈 목록이다.
- 분할 규칙은 원본대로 두 가지다.
  - Back·Obj: `,`로 나눠 trim만 한다(빈 항목 보존).
  - Particle: 빈 항목을 버리고 중복을 지운다.
- `MapEvent.tags`는 나누지 않은 단일 문자열이다. `None`은 "보낸 오브젝트 자신"을 뜻해 `Some("")`과 다르므로 `Option<String>`으로 둔다.

### D3. 퀘스트 조건 규칙은 원본 그대로 옮기고, 예외가 나는 항목만 건너뛴다

- **Back**: `backTags` **전체**가 `int.TryParse`에 성공할 때만 `(id, 1)`이다. `q` 접두어는 모른다.
- **Obj**: 태그마다 정수이거나 `q<정수>`이면 `(id, 1)`이고, 그 뒤에 `quest/<id>`가 온다.
  `questex/<id>/{key,value}`는 `key`와 `value`가 둘 다 있을 때만 읽고, `value` 기본값은 -1이다.
- **`Convert.ToInt32(value)`**: 디렉터리는 0, 숫자 문자열은 허용, 실수는 짝수 반올림한다.
  원본이 예외를 던져 **맵 로드 전체를 실패시키는** 값(숫자 아닌 문자열)은 그 항목만 버린다.
- 정수 파싱은 .NET `int.TryParse`와 같은 `trim().parse::<i32>()`다(부호 허용, ASCII 숫자만).

### D4. `MapEventKind`는 `Enum.TryParse`의 부분 집합이다

- 대소문자를 구분하고 앞뒤 공백은 무시한다.
- 숫자 문자열도 받는다. 1이면 `SetAnimationOnceAndReturn`, 그 밖의 값은 `Unknown`이다.
- `,`로 이은 이름은 `Unknown`이다(실데이터에 없음). 원문은 `raw_type`에 남긴다.

### D5. ToolTip은 0부터 연속 번호로 읽고, 처음 빈 번호에서 멈춘다

툴팁 번호는 `String`의 설명 키와 짝이므로 원본 순회를 그대로 따른다. `<i>char`는 `<i>`가 있을 때만 본다.
좌표는 `MapRect::new(x1, y1, x2, y2)`로 두고, `x2 < x1`이면 폭이 0이다(원본 `Rectangle`의 음수 폭 `Contains`도 항상 false).

### D6. NPC 조건은 S1에 넣되 `Life`에 붙이지 않는다

조건은 배치가 아니라 NPC ID의 속성이고 맵 이미지 밖에 있다. 그래서 `NpcDisplayInfo`(`hide`·`hideName`·`link`·`condition*`)를 ID별로 앱이 캐시한다(S2).

- 원본처럼 `hide`는 원래 ID 이미지에서 읽고, 조건은 link를 한 번 따라간 이미지에서 읽는다.
- `dateStart`/`dateEnd`(`yyyyMMddHHmm`)는 i32를 넘으므로 i64다.

### D7. 이름 조회는 마지막 자식, 정수는 실수도 받는다

원본 `Nodes[name]`은 이름이 같은 자식 중 **마지막**을 돌려주고, `GetValueEx<int>`는 실수를 `Convert`로 바꾼다(짝수 반올림). S1의 새 판독은 `find_last`와 `read_int_ex`를 쓴다. 기존 판독(`find`)은 이 ADR 범위 밖이다.

### D8. `seat`·`rectInfo`는 범위에서 뺀다

seotbeo 원본 어디에서도 읽지 않는다. `map/mod.rs`의 "아직 없는 것" 목록에서 지운다.

## 결과

- **단위 테스트**: 태그 분할 두 규칙, `q<int>`·공백·부호, backTags 전체 정수 규칙, questex 누락, ToolTip 빈 번호, `Enum.TryParse` 표, NPC 조건 순서·i64 날짜, BGM 대상 ID 경계, 파티클 태그 상속.
- **요약 줄**: `summary_lines`는 새 데이터가 있을 때만 `specials:` 줄을 덧붙인다. 기존 맵 요약 골든은 바뀌지 않는다.
- **실데이터**(로컬 클라이언트 `Data`, `real_wz_map_conditions`, ignored):
  - 맵 이미지 17,916장을 실패 없이 읽었다.
  - 조건이 붙은 항목: 배경 13,163 · 오브젝트 24,334 · 파티클 5,843.
  - 퀘스트 조건 4,339 · 퀘스트 확장 조건 461 · 오브젝트 이벤트 2,658.
  - 하늘 고래 145 · 조명 군집 18 · 툴팁 1,022.
  - 맵 이벤트 2,080개는 전부 알려진 종류였다.
  - 툴팁 설명: 툴팁 맵 344개 중 335개에 설명 노드가 있었고, 설명이 붙은 툴팁은 988개다.
  - 지역 BGM: 맵 4개 · 영역 166개.
  - NPC 이미지 12,385장을 실패 없이 읽었다: hide 1,682 · 조건 있음 2,839 · 기간 조건 77.
- **버린 대안**:
  - (a) 태그를 `Option<Vec>`로 두어 원본 `null`을 보존한다 — 동작 차이가 없고 읽는 쪽 분기만 는다.
  - (b) 설계 초안처럼 `tags`·`quests`를 항목마다 평평한 필드로 둔다 — 판정이 세 필드를 매번 따로 받아야 한다.
  - (c) `MapData::from_node`에 조회 클로저를 넘겨 다른 이미지까지 읽는다 — `wcr-core`가 WZ 경로 해석을 떠안고 ADR 0015 D4 후보 규칙과 중복된다.
