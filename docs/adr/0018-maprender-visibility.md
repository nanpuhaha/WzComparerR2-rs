# ADR 0018 — MapRender 조건부 표시 적용 (이슈 #38 S2a)

- 상태: 제안(2026-12-18)
- 맥락: ADR 0017이 읽어 둔 `DisplayCondition`을 렌더에 적용한다. 맵 이벤트(마우스 → 스파인 애니메이션 전환)는 S2b로 미룬다.
- 관련: 원본 `Patches2/PatchVisibility.cs`, `MapRender/MapData.cs`(NPC `info/hide`), `Patches2/{BackItem,ObjItem,ParticleItem}.cs`.

## 결정

### D1. 판정 상태는 `wcr_core::map::PatchVisibility` 하나이고 `MapViewOptions`가 든다
- 태그: 표에 없으면 `default_tag_visible`(true). 항목은 태그 하나라도 숨김이면 숨는다.
- 퀘스트: 표에 없으면 보임. 고른 값이 `-1`(`ANY_QUEST_STATE`)이면 어떤 상태든 보이고, 아니면 상태가 같아야 한다. `questex`는 `(id, key)` 쌍으로 같은 규칙.
- 파티클 배치는 부모 조건(`quest`)과 배치 자신의 조건을 함께 본다(`allows_particle`).
- `startHidden` 배치는 시뮬레이션은 늘 돌리고, 배치 태그 하나가 표에서 **명시적으로 켜졌을 때만** 그린다(`hides_start_hidden`, 원본 `GetMeshParticle` — 기본값 `default_tag_visible`은 드러내지 않는다).
- NPC `condition*` 선택(`select_npc_condition`)은 함수만 둔다. 애니메이션 적용은 후속 슬라이스다.

### D2. 필터는 렌더러(`wcr-render`)와 앱 런타임 두 곳에 있다
CPU 합성(배경·오브젝트·파티클 표식)은 `render_map`이, 스파인·파티클 시스템은 앱이 만드는 런타임 목록(`SpineRuntime`·`ParticleRuntime`)이 같은 `options.visibility`로 거른다. 조건을 런타임에 복사해 두므로 토글은 다시 읽기 없이 바로 반영된다.

### D3. 숨김 NPC는 로드 때 life에서 뺀다
`Npc/<id:07>.img/info/hide != 0`이면 건너뛴다(원본은 링크를 따르기 전 자기 ID로 판정). 이미지를 못 찾으면 남긴다. 상태는 맵 안에서 ID별로 한 번만 판정한다.

### D4. 조작면
- 채팅: `/tag [이름 on|off|reset]`, `/quest <ID> <상태|-1>`, `/questex <ID> <키|-> <상태>`.
- 옵션 창: 맵에 쓰인 태그(`MapData::condition_tags`)마다 체크박스 "태그 <이름>"와 "태그 초기화" 버튼(모두 접근성 이름 있음).

## 남은 위험
- 원본 NPC 애니메이터는 숫자 이름 자식을 디렉터리까지 세지만 `npc_conditions`는 디렉터리를 건너뛴다(S1에서 기록).
- NPC `condition*`에 따른 애니메이션 전환, 맵 이벤트(S2b)는 아직 적용하지 않는다.
