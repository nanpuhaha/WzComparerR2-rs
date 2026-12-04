# ADR 0015 — MapRender Slice 1: 맵 모델은 `wcr-core`, 합성은 `wcr-render`, 해석·조작은 `wcr-app` (`MAP-01~04`, 1차)

- 상태: 채택 (2026-12-04)
- 기능 ID: `MAP-01`(씬/레이어, 부분), `MAP-02`(맵 데이터 로딩, 부분), `MAP-03`(렌더 파이프라인, 부분), `MAP-04`(카메라/줌, 부분)
- 관련: `docs/maprender-arch.md`, `docs/feature-map.md` §5-D·§6.4, 선행 ADR 0005(폴더 레이아웃), 0009(PNG), 0012(트리·캐시)

## 맥락

원본 MapRender는 WinForms 호스트(`FrmMapRender2`, 1,961줄 + 씬 렌더링 1,865줄) + `MapData`(1,780줄)
+ XNA/MonoGame `SpriteBatch`에 직접 그린다. 맵 한 장은 배경 수십·타일 수천·오브젝트 수백이고,
그림은 **다른 패키지**에 있다(1×1 자리표식 + `_outlink`). 그대로 옮기면 `wcr-core`가 GPU에 묶이고,
3 OS CI에서 픽셀을 비교할 수 없다. 또 `MapData`는 모델·씬·리소스 로딩·몹 AI 준비를 한 클래스에
모아 두어 경계가 없다.

## 결정

### D1. 4단 분리: 모델(참조 키) → 카메라+합성기 → 해석 → UI

* `wcr-core::map` — `MapData::from_node`와 하위 모델. **그림은 읽지 않고 참조 키만** 만든다
  (`Back::sprite_key` 등). GPU·egui·경로 탐색을 모른다.
* `wcr-render::map` — `MapCamera` + `render_map(&MapData, &MapCamera, &mut impl SpriteSource, &MapViewOptions)
  -> (RasterImage, MapViewStats)`. 결정적 CPU 합성이라 골든·헤드리스가 된다.
* `wcr-app::maprender` — 참조 키 → 캔버스(`WzImage::decode_canvas`) 해석과 캐시, 텍스처 업로드, PNG.
* `wcr-app::tabs::maprender` — 클릭/끌기/휠, 토글, 통계 표시.

`SpriteSource` 트레이트가 경계다. 렌더는 "키를 주면 그림이 온다"만 알고, 해석 방식(패키지 배치·
`_outlink`)은 앱이 안다.

### D2. 참조 키는 모델이 만든다 (경로 규칙 한 곳)

```text
back  Map/Back/<bS>.img/<back|ani|spineN>/<no>
tile  Map/Tile/<tS>.img/<u>/<no>          (tS는 층의 info/tS — 없으면 타일을 읽지 않는다)
obj   Map/Obj/<oS>.img/<l0>/<l1>/<l2>
```

원본 `PreloadResource`가 문자열로 조립하던 것을 모델 메서드로 옮겼다. 세트 이름이 빈 문자열이면
`None`이다(실데이터 `000000000.img`의 `bS`가 빈 문자열 — 원본도 그림을 못 찾는다).

### D3. `origin`/`z`는 자리표식(원래 노드)에서, 픽셀은 링크 대상에서

원본 `LoadFrame`은 텍스처만 `GetLinkedSourceNode`로 따라가고 `origin`·`z`·`delay`는 원래 노드에서
읽는다. 실제 배포본의 자리표식은 1×1 투명 캔버스이므로, 링크를 **먼저** 따라가지 않으면 1×1을
그리게 된다(이 순서를 테스트로 고정했다).

링크 순서도 원본과 같다: `_outlink`(루트 기준) → `_inlink`(같은 이미지) → `0` 하위(프레임 목록).

### D4. 문서 배치에 따라 키 앞부분을 떼어 본다

맵 데이터의 키는 `DATA` 루트 기준(`Map/Back/…`)인데, 사용자는 `DATA/Map` 폴더를 열 수도
`DATA/Map/Map/Map1` 폴더를 열 수도 있다. 해석기는 ①키 그대로 ②앞 조각을 하나씩 떼어 본 것
③`Map/`을 붙인 것 순으로 시도한다. 문서 트리에서 찾은 **이미지 노드**만 인정한다.

### D5. 카메라는 월드 좌표 + 표시 배율

원본은 `Camera.Center`를 배율 적용 좌표로 들고 `ClipRect`만 스케일로 나눈다(`Scale = 1.1^ZoomLevel`).
배율 1이 아니면 시차 식(`Center * (100+rx)/100`)이 배율에 끌려간다. 우리는 중심·배율·뷰포트를
분리해 `screen = (world - center) * zoom + viewport/2`로 통일했다. 배율 1에서 원본과 같은 결과이고,
`fit_all`(지도 전체 보기, 최대 1배)을 추가했다.

### D6. 그리기 순서는 원본 컨테이너 순서를 그대로

`Back`(front=false) → 층 0..7(`obj` (z,index) → `tile` (frame z,index)) → `Front`. 원본이 층마다
`Obj`를 `Tile`보다 먼저 그리므로 **타일이 오브젝트를 덮는다**. 이상해 보이지만 충실도를 택했다
(테스트가 이 순서를 고정한다). 배경 시차·스크롤 식도 `GetMeshBack`을 그대로 옮겼다.

### D7. 합성 결과는 RGBA8 한 장 — 텍스처와 PNG가 같은 픽셀

`render_map`이 `RasterImage`(투명 배경)를 돌려주고, 앱이 `egui::TextureHandle`로 올려 `NEAREST`로
그린다. PNG는 같은 버퍼를 `wcr_core::encode_rgba8`(ADR 0009)로 인코드한다. 그래서 화면·저장·골든이
모두 같은 픽셀이다.

### D8. 맵 전용 스프라이트 캐시 (Document LRU와 분리)

`Document`의 이미지 LRU는 64개/256MiB(트리·검색용, ADR 0012)다. 맵 한 장은 그림 수천 개라 이 캐시를
돌려 쓰면 매 프레임 다시 푼다. 앱이 `키 → Arc<RasterImage>` 캐시(4,096개, 넘으면 통째로 비움)를
따로 두고 `Document::open_image_by_path`(LRU를 거치지 않는 열기)로 읽는다.

## 결과·검증

* 단위: `wcr-core` 13건(파싱·파생 값·키·빈 이름), `wcr-render` 10건(카메라·순서·타일·알파·통계).
* 골든: `golden/map/synthetic_report.txt`(파싱 요약 + 프레임 FNV-1a).
* UI: `egui_kittest` 5건 — 합성 `Map.wz`(`wcr_wz::testkit::sample_map_wz_bytes`)를 **실제 열기 경로**로
  열고, 탭에서 토글을 누르고, PNG를 저장한다.
* 실데이터(`wz-real/Map`, 27,480 이미지): 헤네시스 + Map0~Map9 각 1장을 그렸고(타일 1,439장,
  1:1 화면 104장), 미니맵 `_outlink`(364×73)를 해석했다. `Back/_Canvas`·`Obj` 세트가 로컬에 없어
  배경·오브젝트는 `missing`으로 집계된다.

## 남은 위험

1. 원본에 없는 `fit_all` 초기 배율 — 사용자가 `맞춤`을 누르면 같은 값이 된다.
2. `screenMode` 비트 2(1024×768 특례)는 원본도 TODO다.
3. 애니메이션·가산 혼합·몹/NPC는 Slice 2. `SpriteSource::frame(key, time_ms)`가 그 자리다.

## 교차 리뷰 뒤 정정 (2026-12-05, `/interrogate`)

Slice 1 머지 뒤 독립 적대적 교차 리뷰(`b0f8727` 기준)에서 **실행으로 재현된** 결함을 고쳤다.
수치는 실제 `/workspace/wz-real/Map`(샘플 425장)과 단위·통합 테스트에서 측정했다.

| 결함(재현) | 고친 것 | 회귀 테스트 |
|---|---|---|
| 배경을 **파일 순서**로 그렸다. 실제 데이터는 `back` 노드 이름(=`Index`)이 파일 순서와 다른 맵이 **211/425**다(예: `000150000.img` 0,1,…,26,25,…,13,…). 원본은 `Back`/`Front` 컨테이너를 `Z0 = Index`로 정렬하므로 겹치는 배경의 앞뒤가 뒤집혀 있었다 | `Back`/`Front`를 `index` 오름차순으로 그린다(같은 index는 파일 순서 유지) | `map::tests::backs_draw_in_index_order_not_file_order` |
| `flip`(=`f`)이 켜진 배경을 **뒤집지 않은 기준점**으로 배치했다(샘플에 38개). 원본 `MeshBatcher.DrawItem`은 `(Width - Origin.X, Origin.Y)`를 기준점으로 쓰므로, 폭 4·origin 1이면 2px(=W−2·ox) 밀리고 타일 범위도 어긋난다 | 배경도 `sprite_topleft`(뒤집힘 반영)으로 배치하고 타일 범위를 그 값으로 계산한다 | `flipped_back_uses_mirrored_origin`·`flipped_back_tiling_covers_screen_leftwards` |
| `fit_all`이 배율 하한 0.1에 걸려 **큰 맵이 좁은 패널에서 잘렸다** — 헤네시스(VR 5830×1764)를 400×240에 넣으려면 0.0686배가 필요하다 | 배율 하한을 0.02로 낮춘다(`MIN_ZOOM`) | `fit_all_keeps_whole_large_map_visible_in_narrow_viewport` |
| `info/link`를 **문서 루트가 맵 그룹 폴더**(`DATA/Map/Map/Map1`)일 때 못 따라갔다 — `100020501.img → 100020500.img`가 같은 루트에 있는데도 "링크를 찾지 못해 원본을 그린다"로 껍데기 맵(배경·타일 0)을 그렸다 | `MapData::linked_image_candidates`로 앞 조각을 하나씩 떼어 본다(원본 `FindMapByID`의 `Map/Map/Map{d}` 포함 4형태) | `link_map_is_followed_when_document_root_is_a_map_group`·`core::map::tests::linked_image_candidates_cover_every_document_root` |

검증: 워크스페이스 테스트 전건 PASS(clippy `-D warnings`, `cargo fmt --check`, 골든 불변),
실데이터 `real_wz_map` 재확인(헤네시스 타일 1,439·1:1 104).

**확인했지만 고치지 않은 것(남은 위험)**

- 원본 `GetMeshBack`은 `TileMode.BothTile`일 때만 `cx`/`cy`를 그림 크기로 채운다. 그래서 가로 전용
  (`type=1`)이고 `cx=0`인 배경 **1,236장**(샘플)에서 원본은 반복하지 않고 한 장만 그린다. 우리는 그림
  폭으로 반복한다(게임 클라이언트 동작). 원본 충실도와 어긋나는 지점이라 동작을 바꾸지 않고 적어 둔다.
- `screenMode` 비트 2(1024×768)는 원본이 해상도로 판정하는데 우리 앱은 `options.display_mode`
  (기본 0=800×600)만 본다 — 해상도 프리셋이 Slice 2다.
- 스크롤 배경의 모듈로 기준 거리는 원본이 `cx`(양방향이 아니면 0)를, 우리는 그림 폭을 쓴다. 실데이터
  flow 배경 105장 중 어느 쪽이 눈에 띄게 다른지는 자산(`Back/_Canvas`)이 없어 픽셀로 확인하지 못했다.
- 링크 해석 우선순위: 원본 `GetLinkedSourceNode`는 `source` → `_inlink` → `_outlink` 순인데 우리는
  `_outlink` → `_inlink`만 본다(둘이 함께 있는 노드는 실데이터에서 확인하지 않았다). `source`는 미지원.
- `light` 오브젝트는 원본도 스프라이트로 그리지 않는다(`GetMesh`가 `!obj.Light`를 요구). 실데이터 0건.
- VR이 없고 발판도 없는 맵에서 원본은 빈 사각형에도 위 250·아래 200 여유를 더한다(`CalcMapSize`).
  우리는 발판이 있을 때만 더한다 — 샘플에서 VR 없는 맵이 없어 재현하지 못했다.

