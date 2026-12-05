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

이 둘은 **프로덕션 경로**에 연결되어 있다 — 앱이 장비 카드를 그릴 때 `FrameStyle::for_grade`로
테두리를 정하고, 캔버스를 디코드할 때 배율이 2 이상이면 `Rgba8Image::enlarge_nearest`로 미리
늘린다(예전에는 단위 테스트에서만 호출됐다).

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
- 골든: `golden/charasim/{skill,mob,npc,setitem}_card.txt` 추가, `gear_*` 갱신(`item_card`는 문구가
  바뀌지 않았다).
- 남은 것: 세트 부위 캐시 아이콘/`byGender`, 몹·NPC 일러스트 합성, 퀘스트/업적/리액터 렌더러,
  스킬 아이콘 줄·딜레이/범위·탈것 카드, `#[스킬ID]속성` 참조 해석.

## 교차 리뷰 뒤 정정 (2026-12-04, `/interrogate`)

Slice 2 머지 전 적대적 교차 리뷰에서 **실행으로 재현된** 결함을 고쳤다. 수치는 실제
`/workspace/wz-real`(String.wz 34,508 문구, Character/Item 280장 카드)에서 측정했다.

| 결함(재현) | 고친 것 | 회귀 테스트 |
|---|---|---|
| `substitute`가 `#c`·`#k`·`#fc…`를 **값 토큰으로 보고 지웠다.** String.wz 스킬 문구 21,262개 중 `#c`를 쓰는 **5,333개 전부** 색이 사라지고, 남은 `#`이 마크업에서 색을 밀어 넣어 뒤 문장까지 물들었다 | 해석에 실패한 토큰이 마크업 태그면 원문을 남긴다(원본 `SummaryParser`의 `#c`/`#$`/`#fc`/`#k` 분기) | `summary::tests::markup_color_tag_survives_substitution`·`fixed_color_tag_survives_substitution` |
| `#x2`처럼 **해석된 접두 뒤의 글자를 통째로 삼켰다**(`#x2` → `6`, 원본은 `6`+`2`) | 가장 긴 접두 길이만 소비한다 | `resolved_prefix_keeps_the_rest_of_the_token` |
| 식 끝의 짝 없는 `)`에서 NaN(원본 `Calculator`는 스킬 80003671·2·7을 위해 무시한다) | 끝의 닫는 괄호를 무시한다(안쪽 불일치는 그대로 실패) | `trailing_closing_bracket_is_ignored_but_inner_ones_are_not` |
| `log1(x)`가 `inf`, `log0(x)`가 `-0`으로 **카드에 글자로 찍혔다**(원본은 decimal 캐스팅 예외 → NaN) | 밑이 1 이하면 NaN | `logarithm_with_base_one_is_nan` |
| 문구 끝의 이스케이프 개행(`\r\n`)이 남아 카드 아래 빈 줄(실데이터 42건) | 원본 정규식처럼 끝의 이스케이프 개행을 지운다(실제 개행은 남긴다) | `trailing_escaped_newlines_are_trimmed` |
| 몹 카드가 고정 데미지 **값**을 빼고 `[고정 데미지를 받음]`만 보였다 | `[{n}의 고정 데미지를 받음]`(원본 `MobTooltipRenderer` 126) | `chara::tooltip::others::tests::fixed_damage_flag_shows_the_amount` |
| 세트 부위 줄에서 긴 이름이 오른쪽 분류 칸과 **겹쳐** 둘 다 읽을 수 없었다 | 오른쪽 칸 폭을 먼저 재고 왼쪽을 `..`로 자른다(원본 `Compact`) | `tooltip::tests::two_column_row_truncates_the_left_name_instead_of_overlapping` |

검증: `cargo xtask gate` PASS(fmt·clippy·워크스페이스 테스트 400+·arch·golden 35),
`formal_state_model` PASS(깊이 3 · 584 시퀀스), 실제 데이터 카드 280장 실패 0,
`Mob_00000.ms` 몹 카드 3건·`Cap` 3건·`Item/Etc` 1건 통과.

**확인했지만 고치지 않은 것(남은 위험)**

- 몹/NPC 그림은 원본처럼 `info/link` 대상 이미지를 따라가지 않는다(같은 패키지의 다른 이미지를
  열어야 한다). `Mob_00000.ms` 9,058몹에 `info/link`가 **0건**이라 실데이터 영향은 확인되지 않았다.
- `#[스킬ID]속성#` 참조는 여전히 원문 유지(이 ADR의 "남은 것" 그대로, Slice 3).
- 텍스트 마크업은 `#c`를 겹치면 매번 push한다(원본은 top이 `c`면 push하지 않는다). 값 치환이
  `#c…#`를 겹쳐 만들 수 있지만(`substitute`의 `#c#x%#` 테스트) 색 결과는 같고, 실제 데이터에
  리터럴 `#c#c`가 **0건**이라 그대로 뒀다.
- 세트 부위의 빈 `typeName`은 원본이 `()`로 감싸지만 우리는 빈 칸으로 둔다.
- `Item/ItemOption.img` 첫 열기는 UI 스레드에서 **약 78ms**(Item.wz 32ms + 이미지 46ms)다 —
  측정상 프레임이 멈출 수준이 아니라 워커로 옮기지 않았다.

## 이슈 #1 (2차 교차 리뷰) 뒤 정정 (2026-12-05)

Slice 2 머지 뒤 `489dd22` 기준 2차 교차 리뷰([이슈 #1](https://github.com/nanpuhaha/WzComparerR2-rs/issues/1))가
**실행으로 재현한** 결함을 모두 고쳤다. 커밋은 `fix/issue-1-charsim-slice2-review` 가지 위에 있다.

| 결함(재현) | 고친 것 | 회귀 테스트 |
|---|---|---|
| 20,000중첩 괄호가 스택 오버플로(`SIGABRT`) | 재귀 깊이 64 상한(넘으면 `None` → `NaN`/원문) | `summary::tests::deeply_nested_expression_is_rejected_instead_of_overflowing` |
| `log10(1000)` → 2(부동소수 오차 뒤 `floor`) | 정수에 붙는 오차를 보정해 3.0 | `logarithm_rounds_away_float_error` |
| `10 % -3` → 7(`%`를 공백처럼 무시) | `%`를 나머지 연산자로 읽는다 | `percent_is_a_remainder_operator` |
| `log1e309(8)`의 `inf` 밑 통과 | `!base.is_finite()` \|\| `base <= 1.0` | `logarithm_with_infinite_base_is_nan` |
| 닫는 `#` 뒤 영문(`#c10%#HP`)·`#t<id>#`이 지워짐 | 색 열림 상태를 추적해 닫는 `#`을 지킨다, `#t`·`#$…`·`#fc…` 태그는 원문 유지 | `closing_tag_before_english_text_is_kept`·`item_name_tag_survives_substitution` |
| 속성 `c`가 `#c` 마크업보다 먼저 치환 | 마크업 태그를 속성보다 먼저 본다(단 `#cooltime`처럼 소문자로 이어지는 토큰은 태그가 아니다) | `skill_property_c_does_not_override_color_markup`·`unresolved_c_prefixed_token_does_not_open_a_color` |
| `ignore_eval_error: false`에서 실패 토큰 삭제, `&Skill`의 `_level` 무시 | 실패 토큰 원문 유지, `SkillPropertySource::resolve(level, name)` | `eval_error_keeps_the_token_when_not_ignored`·`skill_source_uses_the_requested_level` |
| `#$^b`의 키 글자(`b`)가 글자로 남음, `#fcZZZZZZZZ#`가 9글자 삭제, 닫히지 않은 `#@100원`이 가짜 이미지 | 폰트 키까지 소비, 잘못된 hex는 태그가 아님, 닫는 `@`·정수 ID 필요 | `font_tag_consumes_its_key`·`invalid_fixed_color_keeps_the_text`·`unclosed_inline_image_is_text` |
| `enlarge_nearest(u32::MAX)`·`Portrait`·`Stars`의 곱셈/덧셈 오버플로 패닉, `width: 0`의 0×N 이미지 | 검사 연산·픽셀 상한(16M)·최소 1px, 별 120개 상한 | `huge_enlargement_factor_falls_back_to_the_original`·`zero_width_option_still_yields_an_encodable_image`·`huge_star_count_does_not_overflow` |
| `available == 0`일 때 왼쪽 칸 `..`가 오른쪽과 겹침, 넓은 초상이 테두리를 덮음 | 자리가 없으면 왼쪽 칸을 그리지 않는다, 초상을 안쪽 폭으로 줄인다 | `left_column_is_skipped_when_the_right_column_fills_the_row`·`wide_portrait_is_clamped_inside_the_card` |
| 프리멀티플라이드 버퍼를 `from_rgba_unmultiplied`로 올려 알파 이중 적용 | `from_rgba_premultiplied` | (화면 확인은 앱 실행 몫) |
| 문서를 바꿔도 이전 CharaSim 카드가 남음 | `open_path`가 `CharaSimState`를 새로 만든다 | `charsim_slice2`(문서 전환) |
| 문자열 사전 로딩 중 재그리기 미요청 | 탭이 `request_repaint_after(100ms)` | `charsim_ui` |
| 레벨 0 불가·`level_cap()` 무시·`DragValue` 역할 덮어쓰기 | 0 허용, `level_cap()`, `Role::SpinButton` 유지 | `charsim_ui::choosing_level_zero_is_kept…` |
| `[바디어택]` 조건 반전 | `body_attack`일 때 표시(픽스처 `golden_charsim.rs`에 `bodyAttack = 1` 추가, `golden/charasim/mob_card.txt` 자체는 미변경) | `mob_card.txt` |
| `Item.wz/Commodity.img`가 빈 아이템 카드로, `01002000.img/info` 선택이 아이템으로 오분류 | 모델 이름으로 종류 확정, `Item`은 `info`/아이콘 필요, `Gear`는 `info` 필수 | `charsim::tests::commodity_entry_is_not_an_item`·`fixture_child_node_is_classified_by_the_model_name` |
| `String.wz`가 `Some(Mob)`(빨간 배너), `CAP.WZ`·`Cap_000.wz` 미인식, 오류 경로 매 프레임 재탐색 | `String.wz` 카드 없음, 대소문자·분할 접미사 처리, 오류 시 `cache_key` 기록 | `string_dictionary_has_no_card`·`document_names_are_case_and_split_insensitive` |
| `_inlink`를 모델 루트에서 찾음, `_inlink`→`_outlink` 미추적, `_outlink`의 `..` | 이미지 루트 기준, 연쇄 추적, `..` 차단 | `inlink_icon_resolves_inside_the_same_image` |
| `Etc.wz` 없는 루트에서 이전 위치 표가 남음 | `LocationTables::ensure`가 표를 비운다 | (실데이터 경로) |
| `setitem::combine_part`의 `i32::MAX` 오버플로·`Desc/weapon`이 섞인 모자 삭제 | 포화 덧셈, 맞는 ID만 덜어 냄 | `combine_part_does_not_overflow_the_part_number`·`combine_part_keeps_non_matching_ids_in_a_mixed_part` |
| `fixedGrade=2`+`fixedPotential=0`에서 "잠재능력 재설정 불가" 누락, `notExtend` 중복, `hideDesc = 0`을 숨김으로 | 값 우선순위·중복 제거·값 확인 | `golden/charasim/gear_card.txt` |
| `Potential`이 `level` 없이도 `Some`, `Addition`의 `mpRatioProp`·면책 문구·`job`+`level` 혼재 | `None`, `mpRatioProp`, 줄바꿈, 조건 값 초기화 | 각 모듈 단위 테스트 |
| `Skill.img` `update` 병합이 `desc`/`h` 삭제, `h = ""`가 `h1`을 가림 | 비어 있지 않은 항목만 덮어쓰기, `h1` 폴백 | `string_linker` 단위 테스트 |
| `common/X`가 `level/1/x`를 가림, 요약문 없는 스킬의 `[다음레벨 1]` 머리글 | 레벨 덮어쓰기 우선, 요약문 있을 때만 머리글 | `skill_card.txt` 골든(레벨 0·1·2, `%`, `#c`) |

구조 정리: `state.rs`의 카드 조합 250줄을 `charsim/build.rs`로 옮기고, `wcr-render`의 `block_lines`를
블록당 한 번만 계산하며, `CharaSimArea`(=`CharaSimKind`와 1:1)를 없애고 `detect_area`가 종류를
돌려준다. `wcr-wz::testkit`의 `Box::leak`은 `Spec<'_>`가 페이로드를 빌리도록 바꿔 없앴다.

## PR #2 리뷰(사용자 교차 리뷰 + CodeRabbit) 뒤 정정 (2026-12-05)

[PR #2](https://github.com/nanpuhaha/WzComparerR2-rs/pull/2)의 리뷰(사용자 9항목 + CodeRabbit 16항목)가
지적한 것을 모두 고쳤다. 판정 기준은 `cargo xtask gate`와 3 OS CI다.

| 지적(재현) | 고친 것 | 회귀 테스트 |
|---|---|---|
| `Rgba8Image::new`가 상한 초과 시 폭·높이만 남기고 버퍼를 비워 `from_rgba_premultiplied`가 패닉 | 상한 초과면 `(0, 0)`, `paint_card`는 높이를 `MAX_PIXELS / width`로 줄여 유효한 이미지를 낸다. 미리보기에서도 길이를 확인 | `oversized_card_is_clamped_to_a_consistent_image` |
| `substitute`의 색 상태가 `bool` — 중첩 색에서 `#HP` 유실, `#$g`/`#$^b` 미구분, `#cfoo#bar` 삭제 | 열린 색 **개수**(`usize`)로 바꾸고 태그를 `Open`/`Close`/`Keep`으로 나눈다. 소문자 구간이 닫는 `#`으로 끝나면 색 구간으로 본다 | `nested_colors_keep_the_outer_state`·`dollar_color_tags_open_and_font_tags_keep_the_state`·`lowercase_color_span_is_not_a_property_token` |
| `format_float`의 `i64::MAX as f64`(=`2^63`)가 정수 경로로 들어와 1 포화 | 상한을 strict `<`로 | `huge_integral_floats_are_not_saturated` |
| `log`의 상향 epsilon이 `log2(2^40 - 1)`을 40으로 올림 | 정확한 거듭제곱일 때만 반올림값, 아니면 `floor` | `logarithm_rounds_away_float_error` |
| `SkillText::merge`가 `Some("")`로 기존 문구를 지움 | 비어 있지 않은 값만 덮어쓴다(`h`는 전부 빈 줄이면 유지) | `string_linker` 단위 테스트 |
| `compact_spans`가 `..` 폭 검사를 먼저 해 좁은 정상 텍스트를 비움, `wide_portrait` 테스트가 픽셀 3개만 채움 | 폭 안에 들어가면 그대로, 초상은 `250×250` 전부 채움 | `left_column_is_skipped_when_the_right_column_fills_the_row`·`wide_portrait_is_clamped_inside_the_card` |
| 미리보기 `zoom`에 상한이 없어 넓은 패널에서 확대 | `.clamp(0.5, 1.0)` | (UI 육안) |
| `combine_part`가 살아남은 `i32::MAX` 부위와 같은 번호를 새 부위에 줌 | 남은 부위가 쓰지 않는 가장 작은 번호 | `combine_part_avoids_a_max_index_that_survives`·`max_index_part_keeps_its_description` |
| 모델 분류가 가장 깊은 숫자(`info/option/0`의 `0`)에서 실패해 장비 픽스처가 아이템 카드로 | `resolve_model_root`가 고른 모델 루트의 실제 이름으로 다시 분류 | `deep_selection_inside_a_gear_fixture_classifies_as_gear` |
| `SetItemInfo.img/1000/Effect/2`를 세트 루트(ID 2)로 받음 | 세트 필드(`setItemName`·`ItemID`·`Effect` …)를 가진 노드만 루트 | `set_item_numeric_descendants_are_not_set_roots` |
| `_outlink`의 `..`를 `/`로만 나눠 Windows `..\..\` 우회 | `/`·`\` 둘 다로 나누고 드라이브 성분도 막는다 | `outlink_rejects_backslash_parent_traversal` |
| 잘못된 hex(`#fcZZZZZZZZ#`)의 닫는 `#`이 다음 글자 색을 열음 | 형식이 아니면 닫는 `#`까지 글자로 남긴다 | `invalid_fixed_color_keeps_the_text` |
| 0레벨 테스트가 상태를 직접 바꿔 입력→상태 경로를 건너뜀 | `"스킬 레벨 입력"` 위젯(AccessKit `SetValue`)으로 바꾼다 | `charsim_ui::choosing_level_zero_is_kept_and_shows_the_next_level_card` |
| `docs/progress.md` 표의 행 안에 든 세로줄, 이 ADR 표의 논리합 기호 미이스케이프, 검증 스킬의 실데이터 명령에 `--ignored` 누락 | 표 정리, 기호 이스케이프, `--ignored` 추가 | (문서) |
