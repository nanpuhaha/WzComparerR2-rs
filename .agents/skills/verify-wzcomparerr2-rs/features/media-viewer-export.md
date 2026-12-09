# 뷰어·프로퍼티·내보내기

선택한 노드의 값·메타데이터를 보여 주고, 캔버스는 RGBA8로 디코드해 미리보기와 PNG로,
사운드는 WAV/MP3로, UOL은 대상 경로와 값으로 보여 준다.

## Sub-features

- **프로퍼티 표** — 경로·이름·타입·값 요약·자식 수, img/MS 메타(오프셋·압축 크기·체크섬),
  캔버스(크기·포맷·배율·페이지·픽셀 블록), 사운드(종류·바이트·재생 시간·채널), 중복 이름 위치.
- **캔버스 미리보기** — `캔버스 W × H · 표시 ×N`, 디코드 실패는 그 캔버스만 `이 캔버스만 미리보기에 실패했다: …`.
- **PNG 내보내기(EXP-02)** — `PNG로 저장` → `export_dir/<경로>.png`(자체 인코더, 새 크레이트 없음).
- **UOL 해석(WZ-11)** — `UOL: "../Item.img/dup"`, `해석: 해석됨`, `대상: …`, `대상 값: 9`;
  트리 밖은 `트리 밖 참조 — 이미지·패키지 경계를 벗어나 이 문서에서는 더 따라가지 않는다`.
- **내부 노드 열기** — 이미지 행을 선택하고 `내부 노드 열기`.
- **XML 덤프(EXP-01)** — 이미지 안 노드를 고르면 `XML로 저장` → `<경로>.xml`(원본 `DumpAsXml` 태그).
- **애니메이션 캡처(EXP-03)** — `stand/0`,`stand/1`,… 처럼 프레임이 2장 이상인 노드에서만
  `GIF로 저장`·`APNG로 저장`이 성공한다(1장이면 상태 줄에 이유). 프레임은 `origin`·`delay`를 읽어
  공통 기준점에 합성한다.
- **이미지 오류 표시** — 깨진 이미지는 `이미지 오류: …`(빨강)로 그 항목만 알린다.

## How to get to it (user POV)

1. 문서를 열고 트리에서 이미지 행(`Mob.img`)을 펼친다.
2. `icon` 행을 누르면 가운데 `뷰어`에 `캔버스 8 × 8 · 표시 ×8`과 미리보기가, 오른쪽 `프로퍼티`에
   크기·포맷·배율·페이지가 나온다.
3. `PNG로 저장`을 누르면 상태 줄이 `PNG를 저장했다: …/Mob.img_icon.png (8×8, N바이트)`가 된다.
4. `toItem`(UOL)을 누르면 `대상: Item.img/dup`, `대상 값: 9`가 보인다.

## Driving it with egui_kittest

```bash
cargo test -p wcr-app --test ui_smoke canvas_selection_builds_texture_and_shows_dimensions -- --nocapture
cargo test -p wcr-app --test ui_smoke uol_node_shows_target_and_value_in_viewer -- --nocapture
cargo test -p wcr-app --test ui_smoke escaped_uol_is_reported_as_outside_tree -- --nocapture
cargo test -p wcr-app --test ui_smoke png_export_writes_a_valid_file_from_the_viewer -- --nocapture
cargo test -p wcr-app --test ui_smoke broken_image_shows_error_only_for_that_node -- --nocapture
cargo test -p wcr-app --test compare_export -- --nocapture
```

```rust
harness.state_mut().state_mut().export_dir = 임시폴더;
harness.get_by_label("icon").click();
harness.run();
let preview = harness.state().state().preview.as_ref().expect("미리보기");
assert_eq!((preview.width, preview.height), (8, 8));

harness.get_by_label("PNG로 저장").click();
harness.run();
let written = harness.state().state().last_export.clone().expect("파일");
let bytes = std::fs::read(&written).expect("읽기");
assert_eq!(&bytes[0..8], &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]);
assert_eq!(&bytes[12..16], b"IHDR");
```

증거: 내보낸 PNG를 증거 폴더로 복사하고 `sha256sum`과 IHDR 폭·높이를 적는다.

## Gotchas

- **`export_dir`를 임시 폴더로 바꾸지 않으면 사용자 `%TEMP%/wcr-export`에 쓴다.** 검증에서는 항상 바꾼다.
- **픽스처 아이콘은 8×8(`icon`), `Item.img` 쪽은 2×2(`itemIcon`)** 다. 다른 크기가 나오면 다른 노드를 누른 것이다.
- **한글 라벨을 찾을 때 `get_by_label`은 정확히 일치**한다. 치수 라벨은 `캔버스 8 × 8 · 표시 ×8` 전체다.
  부분 일치는 `query_by_label_contains`를 쓴다.
- **`Broken.img`는 이미지가 아니다.** 펼치면 그 행에만 오류 안내가 뜨고 다른 이미지는 정상으로 열린다.
  `select` 전에는 선택 노드가 루트이므로 `selection_info().image_error`는 비어 있다.
- **UOL을 이름 경로로 조회하면 중복 이름은 마지막 것을 고른다**(원본 규약). `대상 값: 9`는 `Item.img/dup`의
  두 번째가 아니라 그 이미지의 유일한 `dup` 값이다.
- PNG 인코더는 필터 0·zlib 저장 블록이다. 파일 크기 비교로 회귀를 잡지 말고 시그니처·IHDR·픽셀 왕복으로 본다.
