# ADR 0014 — CharaSim Slice 2 (스킬·몹·NPC·세트, 마크업, 잠재/플레임)

- 상태: 채택 (2026-12-04)
- 관련: `docs/charasim-arch.md` §1.5·§2·§4, ADR 0013, `docs/feature-map.md` CHR-03~05·08~10

## 맥락

Slice 1은 장비·아이템 카드와 `StringLinker`까지였다. Slice 2는

1. `Skill`·`Mob`·`Npc`·`SetItem` 모델과 그 툴팁,
2. `SummaryParser`/텍스트 마크업(`#c`·`#fc`·`#i`에 해당하는 `#@`·`#t`),
3. 장비 확장(잠재 `info/option`, 플레임 `info/addition`, 스크롤 `+n`, `_inlink`),
4. `CharaSimResource` 프레임·아이콘 스케일

을 요구한다. 원본은 GDI+ `Bitmap`에 직접 그리고, 잠재 문구는 `Item/ItemOption.img`를, 세트는
`Etc/Etc.wz`를, 이름은 `String.wz`를 **여러 WZ에 걸쳐** 읽는다.

## 결정

### D1. 마크업 파서는 하나만 둔다 (`wcr-core::text::markup`)

`SummaryParser`(값 치환)와 `Text.Parser`(색 스택)는 원본에서도 두 파일이지만, 우리 IR은 하나다.
`text::markup`이 문자열 → `RichText`(줄·색 조각·인라인 이미지 자리)를 만들고, `summary`는
값을 치환한 **마크업 문자열**을 넘긴다. 파서를 두 벌 두면 색 규칙이 갈라진다.

- `#c`(255,204,0), `#$g`(51,255,255), `#$x`(221,254,1), `#$y`, `#$e`, `#$S` 색 표를 원본 값으로 둔다.
- 인라인 이미지(`#@id/w/h@`)는 자리만 모은다(퀘스트 렌더러는 Slice 3).

### D2. 값 계산은 `Calculator`의 부분집합

스킬 설명의 `#x`는 `x * 2` 같은 식이다. `+ - * /`, 괄호, 단항 부호, `x`(레벨), `u`(올림),
`d`(내림), `min`, `logN`만 옮겼다. 그 밖의 함수·`.` 멤버 접근은 `None`(원본은 예외)이며,
옵션에 따라 `NaN` 또는 원문 유지로 처리한다.

### D3. `%`는 지우지 않는다 (원본과 다른 점)

원본 `SummaryParser`는 `#x%`의 `%`를 강조 모드에서만 다시 붙이고 평소에는 버린다. 그러면
"데미지 5의"처럼 읽힌다. 우리는 값을 치환한 뒤 `%`를 그대로 남긴다. 이 차이는 골든에 드러난다.

### D4. 잠재 옵션은 **노드를 받아** 해석한다 (`Potential::from_node`)

`wcr-core`는 다른 WZ를 열지 않는다(경계). 앱이 `DATA/Item/Item.wz`의 `ItemOption.img`를 한 번 열어
`option` 코드·`level`로 `Potential`을 만들고, `GearCardSources`/세트 콜백으로 카드에 넘긴다.
`Gear`는 `info/option`의 `(option, level)`만 들고 있다.

### D5. 플레임은 카드에 이어 붙인다 (원본은 오른쪽 별도 카드)

원본 `RenderAddition`은 오른쪽에 261px 카드를 하나 더 그린다. 우리 IR은 카드 한 장이므로
"추가 옵션" 구역으로 이어 붙인다. 세트도 원본의 좌우 2단을 **한 장**으로 합친다(부위는 `Row`).

### D6. 프레임은 절차적으로, 등급 색은 원본 펜 값

`CharaSimResource`는 별도 저장소(Nexon 자산)라 저장소에 넣을 수 없다. `FrameStyle`이 바깥 테두리·
안쪽 밝은 테두리·모서리 강조를 그리고, 장비 등급 색은 원본 `GearItemBorderPen*` 값(C 빨강,
B 청록, A 보라, S 금색, SS 초록)을 쓴다. 아이콘 2배 확대는 `EnlargeBitmap`과 같은 최근접 복제다.

### D7. 경로는 `DATA` 루트를 찾아 해석한다

사용자가 공유한 실제 트리(2026-12-04)에 따라:

- `find_data_root`: `String/String.wz` 또는 `Character/`+`Item/`+`Mob/` 폴더가 있는 상위 폴더.
- `_outlink`의 `Set/분류` 접두 → `DATA/<Set>/<분류>/_Canvas/_Canvas.wz` (문서 옆은 마지막 후보).
- `String.wz`는 문서에서 위로 3단계.
- `ItemOption.img`는 `DATA/Item/Item.wz`, 세트/등장 위치는 `DATA/Etc/Etc.wz`.
- `.ms` 배포본(`Packs/Mob_*.ms`, `Packs/Skill_*.ms`)은 루트 폴더 이름(`Mob`/`Skill`)으로 종류를 정한다.

### D8. 종류 판별은 ID가 아니라 세트로

ID 대역만 보면 `Item.wz` 안의 1xxxxxx를 장비로 잘못 읽는다. `detect_area`가 문서 이름·첫 폴더·
이미지 이름(`SetItemInfo.img`)으로 세트를 정하고, 모델 루트는 선택 노드에서 위로 올라가
모양(`info`/`common`/`setItemName`)으로 찾는다. `Item` 세트 안의 1xxxxxx만 옛 규칙(테스트 픽스처)을
허용한다.

## 결과

- `cargo xtask gate` 통과(3 OS CI는 커밋 뒤 확인).
- 골든: `golden/charasim/{skill,mob,npc,setitem}_card.txt` 추가, `gear_*`·`item_card` 갱신.
- 남은 것: 세트 부위 캐시 아이콘/`byGender`, 몹·NPC 일러스트 합성, 퀘스트/업적/리액터 렌더러,
  스킬 아이콘 줄·딜레이/범위·탈것 카드, `#[스킬ID]속성` 참조 해석.
