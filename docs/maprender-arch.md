# MapRender 아키텍처 (`/architect` 산출물 — 2026-12-04)

이 문서는 원본 `WzComparerR2`의 MapRender(맵 뷰어)를 Rust 워크스페이스의 단방향 크레이트
그래프(`wcr-wz` → `wcr-core` → `wcr-render` → `wcr-app`)에 배치하는 설계다. 근거는 모두 로컬
`upstream/`(`seotbeo_main`)의 실제 파일·심볼이고, 줄 번호는 2026-12-04 사본 기준이다.

관련 문서: ADR 0015(결정 요약), `docs/feature-map.md` §5-D(MAP-01~14)와 §6.4, `docs/progress.md`.

---

## 1. 원본 구조 (근거)

| 층 | 원본 파일·심볼 | 하는 일 |
|---|---|---|
| 맵 데이터 | `WzComparerR2.MapRender/MapData.cs` — `Load`(134), `LoadInfo`(212), `LoadMinimap`(258), `LoadBack`(299), `LoadLayer`(315), `LoadFoothold`(345), `LoadLife`(377), `LoadPortal`(447), `LoadReactor`(499), `LoadLadderRope`(514), `LoadParticle`(594), `LoadLight`(613), `CalcMapSize`(659) | `Map/Map{0..9}/<9자리>.img` 한 장 → 씬 구성 |
| 배치 항목 | `Patches2/{BackItem,TileItem,ObjItem,PortalItem,FootholdItem,LadderRopeItem,LifeItem,ReactorItem,ParticleItem,IlluminantClusterItem}.cs` — 각 `LoadFromNode` | 노드 → 배치 값(좌표·z·플래그·참조 키) |
| 씬 그래프 | `MapScene.cs`(11), `SceneNode.cs`(11) | `Back`·`Layers(0..7)`·`Fly`·`TopObj`·`Front`·`Effect`, `LayerNode{Obj,Reactor,Tile,Foothold}` |
| 그리기 | `FrmMapRender2.SceneRendering.cs` — `GetSceneContainers`(1120), `GetDrawableItems`(1191), `GetMeshBack`(1381), `GetMeshObj`(1527), `GetMeshTile`(1550), `IsBackVisible`(1508); `MeshItem.cs`(`CompareTo` = Z0→Z1) | 컨테이너 순회 + (Z0,Z1) 정렬, 배경 시차·타일 계산 |
| 카메라 | `Camera.cs` — `ClipRect`, `ScaledClipRect`, `Origin`, `Scale = 1.1^ZoomLevel`, `AdjustToWorldRect`, `MeasureDrawingRect`, `CameraToWorld` | 이동·확대·경계 고정 |
| 리소스 | `ResourceLoader.cs` — `LoadAnimationData`(82), `InnerLoadAnimationData`(501), `LoadFrame`(591), `PreloadResource`(MapData.cs 780~) | 참조 키 → 프레임(origin·z·delay·a0/a1), `_outlink`/`_inlink` 해석 |
| 링크 해석 | `WzComparerR2.Common/Wz_NodeExtension2.cs` — `GetLinkedSourceNode`(11): `source` → `_inlink`(같은 이미지) → `_outlink`(루트 기준) 순 | 1×1 자리표식 → 진짜 캔버스 |
| 표시 토글 | `PatchVisibility.cs` | 배경/오브젝트/타일/포탈/발판/몹/NPC/효과 표시 |
| 미니맵 | `MiniMap.cs`, `MapData.LoadMinimap`(`canvas`, `canvasN`, `width/height/centerX/centerY/mag`) | 맵 그림 + 축척 |
| 오디오 | `Music.cs` | BGM(**MAP-11 완료**, `wcr-render::audio`) |

### 확인된 사실(코드에서 직접)

* **그리기 순서**는 `MapScene` 생성자의 노드 순서 그대로다: `Back` → `Layers` → `Fly` → `TopObj`
  → `Front` → `Effect`. 층 안은 `Obj` → `Reactor` → `Tile` → `Foothold` 컨테이너 순서이고,
  각 컨테이너 안에서만 `(Z0, Z1)`로 정렬한다. 즉 **타일이 오브젝트보다 나중에** 그려진다.
  배경은 `Z0 = Index`, `Z1 = -1`이라 **`Index`(노드 이름 숫자) 순서**다 — 파일 순서와 다른 맵이
  실제 데이터에 많다(샘플 425장 중 211장).
* **뒤집힘 기준점**: 원본 `MeshBatcher.DrawItem`은 `FlipX`면 기준점을 `(Width - Origin.X, Origin.Y)`로
  바꾼다(배경·오브젝트 공통). 한쪽만 적용하면 `W - 2·origin.x`만큼 밀린다.
* **배경 시차**: `GetMeshBack`은 스크롤 모드가 아니면 `position += Camera.Center * (100 + rx) / 100`
  이다. `rx = 0`이면 화면 고정, `rx = -100`이면 월드 고정이다. 실제 데이터의 `rx`는 -1~-15가 흔하다.
  스크롤 모드(`TileMode.ScrollHorizontal/Vertical`)는
  `offset = rx * 기준거리 * time / 20000`, 기준거리는 `w && wx != 0`이면 `|wx|`, 아니면 100이다.
* **`screenMode`**: `0`이면 항상, 아니면 `screenMode == Camera.DisplayMode + 1`일 때만 그린다
  (비트 2는 1024×768 특례 — 원본 TODO).
* **캔버스 링크**: 실제 배포본은 `Map/Back/<세트>.img/back/<no>`가 **1×1 자리표식 + `_outlink`**이고
  진짜 그림은 `Map/Back/_Canvas/<세트>.img/back/<no>`에 있다. `origin`·`z`·`delay`는 **원본 노드**에서
  읽는다(`LoadFrame`이 `GetLinkedSourceNode`로 텍스처만 따라간다).
* **미니맵**도 같은 방식이다: `miniMap/canvas` → `Map/Map/MapN/_Canvas/<맵ID>.img/miniMap/canvas`
  (실데이터 헤네시스 364×73 확인).
* **`no` 타입 혼재**: `back/no`, `tile/no`가 정수인 맵과 문자열인 맵이 섞여 있다. 원본
  `GetValueEx<string>`은 `IConvertible`로 정수를 문자열로 바꾼다.
* **`life/id`는 문자열**이 흔하다(`"1300007"`). 원본 `GetValueEx<int>`가 `TryParse`한다.
* **`calcMapSize`**: VR 사각형이 비면 발판 합집합에 위로 250·아래로 200을 더한다.

---

## 2. 크레이트 배치

```text
wcr-wz      (변경 없음)        .img 노드·캔버스 픽셀·폴더 레이아웃
   ↓
wcr-core::map                  맵 데이터 모델·파서 (GPU 모름, 참조 키만 만든다)
   ↓
wcr-render::map                카메라 + CPU 합성기(RGBA8) + 스프라이트 트레이트
   ↓
wcr-app::{maprender, tabs::maprender}   참조 키 → 캔버스 해석(캐시)·텍스처·조작·PNG
```

| 모듈 | 넣는 것 | 넣지 않는 것 |
|---|---|---|
| `wcr-core::map` (`mod.rs`, `items.rs`, `field.rs`, `minimap.rs`) | `MapData::from_node`/`from_image`, `MapRect`, `Layer`, `Back`, `Tile`, `Obj`, `Foothold`, `FootholdGroup`, `Portal`, `LadderRope`, `Life`, `MiniMapInfo`, `SpriteRef` | 그림 픽셀, WZ 경로 탐색, 카메라 |
| `wcr-core::map` (`foothold.rs`, `life_ai.rs`) | `FootholdGraph`(투영·연결·충돌), `LadderRide`, `LifeController`/`LifeSimulation`(결정적 AI) | 그림, 쓰레드, 프레임 시간(호출자가 준다) |
| `wcr-render::map` | `MapCamera`, `MapViewOptions`(`life_poses`·`previews` 포함), `MapViewStats`, `SpriteFrame`, `SpriteSource` 트레이트, `render_map`, `PreviewPlacement` | WZ 접근, egui, 파일 I/O |
| `wcr-app::maprender` | `MapRenderState`, `SpriteCache`, `Resolver`(참조 키 → 캔버스, `_outlink`/`_inlink`), AI 시뮬레이션 상태, 미리보기 배치, PNG 저장(현재 화면·전체 맵) | 합성 알고리즘(렌더에 있음) |
| `wcr-app::tabs::maprender` | 레이어 토글, 끌기/휠, 맞춤/확대/축소, 상태 표시 | 상태 로직(위 모듈에 있음) |

경계는 `cargo xtask verify-arch`가 강제한다(새 의존성 없음). `wcr-render::map`은 `--no-default-features`
(GPU 없이)에서도 빌드된다.

### 2.1 `wcr-core::map` 타입 스케치

```rust
pub struct MapData {
    pub id: Option<i32>, pub name: String, pub link: Option<i32>,
    pub vrect: MapRect, pub bgm: Option<String>, pub map_mark: Option<String>,
    pub town: bool, pub can_fly: bool, pub can_swim: bool,
    pub return_map: Option<i32>, pub forced_return: Option<i32>,
    pub hide_minimap: bool, pub field_limit: i32, pub field_script: Option<String>,
    pub mini_map: Option<MiniMapInfo>, pub backs: Vec<Back>,
    pub layers: Vec<Layer>,            // 항상 8개
    pub footholds: Vec<FootholdGroup>, pub life: Vec<Life>,
    pub portals: Vec<Portal>, pub ladder_ropes: Vec<LadderRope>,
    pub reactors: Vec<Reactor>, pub particles: Vec<Particle>,
    pub light: Option<MapLight>, pub warnings: Vec<String>,
}
impl MapData {
    pub fn from_node(node: &WzNode) -> Self;      // 실패해도 기본값 + 경고
    pub fn from_image(image: &WzImage) -> Self;
    pub fn bounds(&self) -> MapRect;              // VR 없으면 발판·사다리
    pub fn linked_image_path(id: i32) -> String;  // Map/Map{d}/{id:09}.img
    pub fn summary_lines(&self) -> Vec<String>;   // 골든·진단
}
```

참조 키는 모델이 만든다 — 렌더/앱이 경로 규칙을 다시 알지 않게 한다.

```rust
Back::sprite_key()  -> "Map/Back/<bS>.img/<back|ani|spineN>/<no>"
Layer::tile_sprite_key(&tile) -> "Map/Tile/<tS>.img/<u>/<no>"
Obj::sprite_key()   -> "Map/Obj/<oS>.img/<l0>/<l1>/<l2>"
MiniMapInfo::canvas -> SpriteRef::{Outlink(path), Inlink(inner)}
```

### 2.2 `wcr-render::map` 타입 스케치

```rust
pub struct MapCamera { center, zoom, width, height, world, clamp }
impl MapCamera {
    pub fn fit(world, w, h) -> Self;      // 중심=월드 중심, 배율 1
    pub fn fit_all(world, w, h) -> Self;  // 지도 전체가 보이게(최대 1배)
    pub fn pan_screen(dx, dy); pub fn zoom_at(screen, factor); pub fn clamp_to_world();
    pub fn world_to_screen(..); pub fn screen_to_world(..); pub fn visible_world() -> MapRect;
}

pub struct SpriteFrame {
    pub image: Arc<RasterImage>, pub origin: (i32,i32), pub z: i32,
    pub alpha: u8, pub alpha_to: u8,       // 프레임 a0→a1
    pub blend: bool,                        // 가산 혼합
    pub motion: Option<Arc<ObjMotion>>,     // moveType 이동
}
pub struct SpriteSequence { frames: Vec<SpriteFrame>, ends: Vec<u32> }  // delay 누적 타임라인
impl SpriteSequence { pub fn pick(&self, time_ms: u32) -> Option<SpriteFrame>; }

pub trait SpriteSource { fn frame(&mut self, key: &str, time_ms: u32) -> Option<SpriteFrame>; }

pub fn render_map(data, camera, sprites, options) -> (RasterImage, MapViewStats);
pub fn render_minimap(mini, canvas, camera_rect, options) -> RasterImage;   // Slice 2
```

`render_map`은 결정적(같은 입력 → 같은 픽셀)이라 골든 체크섬과 3 OS CI가 같은 결과를 낸다.

### 2.3 앱의 참조 키 해석 (원본 `ResourceLoader` + `GetLinkedSourceNode`)

1. 키를 `(이미지 경로, 이미지 안 경로)`로 가른다(`*.img` 경계).
2. 문서 배치에 맞춰 앞 조각을 떼어 본다(`Map/Back/x.img/…` → `Back/x.img/…`), 없으면 `Map/`을 붙인다.
   `info/link` 대상도 같은 규칙이다(`MapData::linked_image_candidates`: 원본 `FindMapByID`의
   `Map/Map/Map{d}` → `Map/Map{d}` → `Map{d}` → 이미지 이름만).
3. 노드에 `_outlink`(루트 기준)나 `_inlink`(같은 이미지)가 있으면 따라간다(최대 6회).
4. 캔버스를 디코드한다. `origin`/`z`는 **처음 노드**의 값을 쓴다.
5. 결과를 `키 → 그림` 캐시(4,096개)에 둔다. `Document`의 LRU(64개)는 맵에 너무 작다.

---

## 3. 수직 슬라이스

| Slice | 범위 | 기능 ID | 완료 기준 |
|---|---|---|---|
| **1 (완료)** | 데이터 모델·파서, 배경/타일/오브젝트 합성, 카메라, 참조 키 해석(`_outlink`), 레이어·포탈·발판 토글, PNG, MapRender 탭 | MAP-01(부분), MAP-02(부분), MAP-03(부분), MAP-04(부분) | 합성 골든 + 실데이터 10개 그룹 타일 렌더 + `egui_kittest` 5건 |
| **2 (완료, 12-05)** | 몹/NPC·리액터·파티클·조명(물/빛 셰이더 제외), 애니메이션 프레임(back `ani`, obj `z`/`moveType`), 가산 혼합, `screenMode` 적응, 미니맵 오버레이, 포탈 툴팁·Graph 경로 | MAP-02(나머지), MAP-06, MAP-09, MAP-12(부분) | 몹/리액터·애니메이션 골든(`golden/map/slice2_report.txt`), 미니맵 축척 단위 테스트, `egui_kittest` 6건 |
| **3 (완료, 12-05)** | 발판 충돌·이동(`FootholdManager`, seotbeo `BehaviorController` 몹 AI), 사다리·줄 이동, 스킬 프리뷰·드래그, 캡처 | MAP-07, MAP-13, MAP-14 | 발판 그래프 단위 테스트 + AI 상태 머신 골든 |
| **4 (완료, 12-05)** | 물·빛 파라미터 모델·CPU 라이트맵·물, 파티클(고전·모듈·트랙), 스파인 v2 JSON/v4 JSON·바이너리, 월드맵·텔레포트, 인게임 UI(채팅·옵션·단축키) | MAP-05, MAP-06, MAP-08, MAP-10, MAP-12 | 셰이더 파라미터 표 + 스파인 타임라인 골든 |

Slice 1에서 **의도적으로 미룬 것**과 그 이유:

* **애니메이션**: Slice 1은 0프레임만 줬다. **Slice 2가 채웠다** — 앱 해석기가 키 하나를
  `SpriteSequence`(프레임 목록 + `delay`)로 풀고 `frame(key, time_ms)`가 그 시각 프레임을 주며,
  `a0`→`a1`을 프레임 진행도로 보간한다. 스파인(`ani == 2`)은 Slice 4다.
* **몹/NPC**: Slice 1은 파싱만 했다. **Slice 2가 `stand/0`(없으면 `move`→`fly`) 그림을 그린다** —
  움직임(`BehaviorController` 상태 머신, MAP-07/Slice 3)은 아직 없다.
* **물·빛**: 원본 클라이언트 셰이더(DXBC 23종)를 WGSL로 다시 써야 하므로 MAP-05 한 슬라이스다.
* **`zM` 정렬**: 원본 `TileItem`이 읽지 않으므로 충실도 기준으로도 쓰지 않는다(값만 보존).

---

## 4. 검증

| 종류 | 명령 | 보는 것 |
|---|---|---|
| 단위 | `cargo test -p wcr-core --lib map::` | 파싱 필드·파생 값(수직/기울기)·참조 키·빈 이름 |
| 단위 | `cargo test -p wcr-render --no-default-features --lib map::` | 카메라(맞춤/끌기/줌/경계), 그리기 순서, 타일 반복, 알파 합성, 통계 |
| 골든 | `cargo test -p wcr-app --test maprender_slice1 golden_synthetic_map_report` | 합성 맵 요약 + 프레임 FNV-1a 체크섬(`golden/map/synthetic_report.txt`) |
| UI | `cargo test -p wcr-app --test maprender_slice1` | 실제 열기 경로·탭 클릭·토글·PNG(접근성 라벨 포함) |
| 실데이터 | `WCR_REAL_WZ_DIR=/workspace/wz-real cargo test -p wcr-app --test real_wz_map -- --ignored --nocapture` | 헤네시스 + Map0~Map9 각 1장, 증거 PNG `.verify-evidence/map/` |
| 경계 | `cargo xtask verify-arch` | 새 의존성 없음 |

Slice 2 검증(12-05): 합성 픽스처 `sample_maprender_slice2_bytes`(애니메이션 배경·이동 오브젝트·
몹/NPC/리액터·파티클/조명·`screenMode`·미니맵·Graph/AreaCode/String)로 골든
`golden/map/slice2_report.txt`와 `maprender_slice2.rs` 6건을 돌린다. 실데이터에서는 헤네시스의
NPC 34·포탈 37·미니맵 364×73→320×64 합성·지역 이름 없는 포탈 안내(마을 귀환)를 확인했고, 로컬
자산에 `Npc`/`Mob`/`Reactor`/`Back/_Canvas`/`Graph.img`/`String/Map.img` 세트가 없어 그림·맵 이름은
합성 픽스처로만 증명한다.

2026-12-04 실측(로컬 `wz-real/Map`, 27,480 이미지/56 파일):
헤네시스 `100000000.img` 노드 14,811개, 타일 1,439장(1:1 화면 104장), 미니맵 `_outlink` 364×73 해석
성공. 배경 12·오브젝트 164는 `Back/_Canvas`·`Obj` 세트가 로컬에 없어 `missing`으로 집계된다.

### Slice 3 검증 (12-05)

* `wcr-core::map::foothold` 7건 — `prev`/`next` 해석(층 우선), 경사 높이·`try_get_y`, 수직 투영(아래
  우선), 최근접 발판(임계값·벽 제외), 선분 교차·막는 접촉(벽 방향), 사다리 탑승·끝 하차.
* `wcr-core::map::life_ai` 14건(2차 리뷰 뒤 6건 추가) — 시드 결정성, 900스텝 궤적(서기/걷기·좌우 이동·발판 유지), 이어진
  발판 건너가기, 끝에서 낙하·아래 발판 착지, NPC 고정, 움직임 없는 몹.
* `wcr-render::map` 2건 — 자세(`life_poses`)가 위치·애니메이션 그림을 바꾸고, 미리보기가 맨 위에
  그려지며 없는 키는 `missing`에만 남는다.
* `tests/maprender_slice3.rs` 11건(2차 리뷰 뒤 4건 추가) — 두 앱 상태의 90스텝 자세 동일, 재생/고정 스텝/사다리 통계,
  전체 맵 PNG(200×120 IHDR), 미리보기 배치·끌기·삭제, kittest 접근성(`unnamed_widgets` 0),
  골든 `golden/map/slice3_report.txt`(AI 자세·컨트롤러 상태·프레임/캡처 FNV-1a).
* 실데이터 헤네시스: 발판 그룹 20·발판 353·벽 58·next 연결 304·사다리 4, 사다리 탑승→`Bottom` 하차,
  AI 90스텝 경계 밖 0건, 전체 맵 5830×1764 PNG 41MB 생성.
* **교차 리뷰 뒤(12-05)**: 전체 맵 캡처가 블록마다 `camera.center()`를 시차 기준으로 써서 배경이
  블록마다 다시 놓이는 결함을 고쳤다(`MapViewOptions::parallax_center`). 미리보기 끌기 히트는
  실제 그린 사각형(`MapViewStats::preview_rects`)으로, 사다리 `climb`는 NaN/∞를 무시하고,
  `MapRect::intersects`는 XNA처럼 엄격한 부등호로 맞췄다.
* **2차 교차 리뷰 뒤(12-05)**: 축소 캡처(`zoom < 1.0`)의 블록 카메라 중심을 화면 픽셀이 아니라
  월드 좌표로 환산해(`(left + width/2) / zoom`) 16M 픽셀 초과 맵도 잘리지 않게 그린다. 몹 AI는
  `min_x > max_x`가 될 수 있는 데이터(`rx0 > rx1`, `rx1 < 가용 영역`)에서도 패닉하지 않고, 시작
  위치로 되돌릴 때 점프·낙하 보조 상태를 비운다. 발판 그래프는 맵당 `Arc<FootholdGraph>` 하나를
  모든 컨트롤러가 공유한다. 미리보기 삭제는 `clear_previews`로 끌기·화면 사각형까지 함께 비운다.

### Slice 4 검증 (12-05)

* `wcr-core::anim::spine` 9건 — JSON 2.x/4.x·애틀러스·포즈 보간·4.1 바이너리 왕복(합성).
* `wcr-core::map::particle` 5건 — 고전 결정성·duration 종료·`startHidden`·파라미터 모드.
* `wcr-core::map::worldmap` 2건 — BaseImg/스팟/링크·BaseImg 없음 건너뜀.
* `wcr-render::shader` 4건 — 23종 목록·부채꼴 감쇠·라이트 설정·물 10단.
* `tests/maprender_slice4.rs` 8건 — 파티클·스파인 로드/그리기, 라이트맵·물 결정성,
  월드맵 스팟 텔레포트, 채팅 명령, kittest 접근성, 골든 `golden/map/slice4_report.txt`.
* 실데이터(로컬): `Map9/993267100` 스파인 7개(4.1.24) 포즈 24사각형,
  `Map9/993301050` 파티클 10시스템 977개, 월드맵 166개·`402000000` 텔레포트·렌더.
  `Back/_Canvas`가 로컬에 없어 스파인 페이지 텍스처는 `missing`(MAP-01과 같은 자산 한계).

---

## 5. 위험과 남은 결정

1. **`Back/_Canvas`·`Obj` 세트 부재**(로컬 자산): Slice 1은 통계로만 알린다. 실제 사용자는 전체
   `DATA`를 열므로 문제없다. 검증 게이트에는 타일·미니맵으로 증명한다.
2. **좌표계**: 원본은 카메라 중심을 배율 적용 좌표로 들고 메시는 월드 좌표를 쓴다(`Scale`이 1이 아닐 때
   혼합된다). 우리는 월드 좌표 + 표시 단계 배율로 통일했다. 배율 1에서 원본과 같고, 배율이 다르면
   우리 쪽이 일관적이다(원본의 시차 식도 `center`가 스케일 좌표라 배율에 따라 흔들린다).
3. **`zM`·`screenMode` 비트 2**: 원본도 미완성(TODO)이라 그대로 둔다.
4. **미니맵 그리기**: Slice 2에서 오버레이까지 했다(본체 캔버스 + 카메라 사각형). `canvasN`
   추가 그림과 포탈/NPC 아이콘은 남았다.
5. **파티클·조명**: Slice 2는 배치 파싱과 위치 표식까지다. 실제 시스템·빛 계산(MAP-06/05)은 Slice 4.
6. **스파인 범위**: 리전 위주 최소 런타임이다. 2.x 바이너리, IK/Transform/Path 제약 적용,
   deform·sequence 타임라인, 메시 정점 변형은 남았다(ADR 0016 D3). 로컬 배경 스파인은 리전만 쓴다.
7. **파티클 compute**: `*_cs5_bin` GPU 연산은 모듈 파라미터로 표현되는 값만 재현했다(ADR 0016 D2).
8. **물/빛 GPU 경로**: 파라미터 표·WGSL 원문·CPU 폴백까지다. wgpu 파이프라인 연결은 후속이다.
9. **월드맵 조건**: `QuestLimit`·포탈 스크립트 조건과 미니맵 추가 아이콘은 남았다.
10. **애니메이션 배경의 타일 간격**: 원본은 애니메이션 전체 경계(`FrameAnimator.Data.GetBound`)를
   쓰고 우리는 지금 프레임 크기를 쓴다. 프레임마다 크기가 다른 배경에서 타일 간격이 달라질 수 있다.
