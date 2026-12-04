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
- 골든: `golden/charasim/{skill,mob,npc,setitem}_card.txt`·`gear_potential_card.txt` 추가, `gear_blocks.txt`·`gear_card.txt` 갱신(`item_card.txt`는 Slice 1 출력 유지).
- 남은 것: 세트 부위 캐시 아이콘/`byGender`, 몹·NPC 일러스트 합성, 퀘스트/업적/리액터 렌더러,
  스킬 아이콘 줄·딜레이/범위·탈것 카드, `#[스킬ID]속성` 참조 해석.

## 교차 리뷰 뒤 정정 (2026-12-04, `/interrogate` 및 Issue #1)

Slice 2 머지 전·후 적대적 교차 리뷰에서 **실행으로 재현된** 결함을 고쳤다.

| 결함(재현) | 고친 것 | 회귀 테스트 |
|---|---|---|
| `substitute`가 `#c`·`#k`·`#fc…`를 **값 토큰으로 보고 지웠다.** | 마크업 태그(`#c`/`#k`/`#fc`/`#t`/`#@`/`#$`)와 닫는 `#` 뒤 ASCII 단어(`#c10%#HP`)를 보존하고 `c` 속성 충돌을 분리한다 | `summary::tests::*` |
| `#x2`처럼 **해석된 접두 뒤의 글자를 통째로 삼켰다** | 가장 긴 접두 길이만 소비한다 | `summary::tests::resolved_prefix_keeps_the_rest_of_the_token` |
| 식 끝의 짝 없는 `)`·깊은 중첩·`log1(x)`·`%`·`\\n` 처리 결함 | 끝 괄호 무시, 재귀 상한(128), 밑 ≤ 1·비유한·잘못된 `%` 거부, 홀수 `\`만 이스케이프 개행으로 판별 | `summary::tests::*` |
| 몹 카드 고정 데미지 값 누락·`!body_attack` 오역(`[바디어택]`) | `[{n}의 고정 데미지를 받음]` 및 `[바디어택 없음]`(원본 `无触碰伤害`) | `chara::tooltip::others::tests::*` |
| `wcr-render`의 크기 오버플로 패닉·이중 프리멀티플라이드 알파·`Row`/`Portrait` 테두리 침범·등급 테두리 미연결 | 크기 상한·포화 산술, 스트레이트 알파 Porter-Duff 합성, `Row` 양쪽 `Compact`·`Portrait` 클램프, `PaintOptions::for_card` 자동 연결, 1패스 줄 접기 캐시 | `wcr_render::tooltip::tests::*` |
| `wcr-app`의 `open_path` 낡은 카드 잔존·`String.wz/Mob.img` 오분류·로딩 재그리기 누락·`DragValue` `Role::Button` 덮어쓰기·0레벨 스냅백·`_outlink` 경로 미검증·`_inlink` 하위 루트 오류 | `open_path` 시 `charsim.clear()`, 비모델 패키지 우선 배제 및 `Item/Etc` 경로 구분, `request_repaint_after(50ms)`, `WidgetInfo::drag_value`(`Role::SpinButton`), `skill_id` 추적, `_outlink` 세그먼트 검증, 이미지 루트 기준 `_inlink` 연쇄 해석, `ScrollArea`+균일 줌 | `wcr_app::tests::charsim_slice2::*`, `charsim::*::tests::*` |

**확인했지만 고치지 않은 것(남은 위험)**

- 몹/NPC 그림은 원본처럼 `info/link` 대상 이미지를 따라가지 않는다(같은 패키지의 다른 이미지를
  열어야 한다). `Mob_00000.ms` 9,058몹에 `info/link`가 **0건**이라 실데이터 영향은 확인되지 않았다.
- `#[스킬ID]속성#` 참조는 여전히 원문 유지(이 ADR의 "남은 것" 그대로, Slice 3).
- 텍스트 마크업은 `#c` 중복 시 스택 top이 `c`이면 중복 push하지 않는다(`markup.rs` `ColorTag::DefaultHighlight` 분기).
- 세트 부위의 빈 `typeName`은 원본이 `()`로 감싸지만 우리는 빈 칸으로 둔다.
- `Item/ItemOption.img` 첫 열기는 UI 스레드에서 **약 78ms**(Item.wz 32ms + 이미지 46ms)다 —
  측정상 프레임이 멈출 수준이 아니라 워커로 옮기지 않았다.
