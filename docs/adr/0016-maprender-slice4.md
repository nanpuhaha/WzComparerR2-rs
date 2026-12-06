# ADR 0016 — MapRender Slice 4: 물·빛·파티클·스파인·월드맵·인게임 UI

- 상태: 채택(2026-12-05)
- 맥락: 이슈 #11 `[MapRender Slice 4]` — MAP-05, MAP-06, MAP-08, MAP-10, MAP-12.
- 관련: `docs/maprender-arch.md` §3·§4, `docs/shader-params.md`, ADR 0015.

## 결정

### D1. 물·빛은 “파라미터 모델 + 결정적 CPU 폴백 + WGSL 원문”으로 둔다

원본은 프리컴파일 DXBC 23종을 쓰고 소스가 없다. 슬라이스 목표는 “의미 재현”이므로:

1. `wcr-render::shader`에 23종 이름과 `light`/`waterBack`/`waterFront`의 **파라미터 표**를 둔다
   (`Effects/ShaderMaterials.cs`가 정본). 표는 데이터(구조체)이고 테스트가 이름을 고정한다.
2. 같은 파라미터로 `wgsl()`이 셰이더 원문을 돌려준다(빛 감쇠, 물 깊이 그라데이션, 갓레이).
3. 렌더 파이프라인에는 **CPU 폴백**만 연결한다: `MapLight`→라이트맵(곱셈 합성, `light` 오브젝트
   텍스처 포함)과 `WaterSettings` 오버레이. `--no-default-features`에서도 빌드되고 픽셀이 결정적이다.

버린 대안: (a) DXBC 디컴파일 — 도구·시간 대비 이득이 없고 라이선스 근거도 약하다.
(b) wgpu 파이프라인에 WGSL을 바로 연결 — 이 크레이트의 헤드리스 CPU 경로·골든과 충돌한다.
GPU 경로는 후속 슬라이스에서 CPU 결과를 기준으로 붙인다.

### D2. 파티클 시뮬레이션은 `wcr-core`, 그리기는 `wcr-render`, 상태는 `wcr-app`

- `wcr-core::map::particle` — data_type 0(고전)·1/2(모듈)·3(트랙 묶음) 판독, `ParticleParameter`
  표본(모드 0~7·3차 베지어), xorshift64\* 시드의 결정적 시뮬레이션. 그림은 [`SpriteRef`]만 만든다.
- `wcr-render::map` — `MapViewOptions::particles`(`ParticleDraw`)를 회전·배율·가산 혼합으로 그린다.
- `wcr-app::maprender` — 맵을 읽을 때 `path/name`으로 설명 노드를 찾고, 애니메이션 시각과 함께
  `step(dt)`를 돌린다. 시간 초기화는 설명·배치를 보관했다가 다시 만든다.
- 트리거: `advance_animation`이 파티클도 같은 `dt`로 진행한다(원본은 별도 `Update`지만 한 시계).

버린 대안: `MapViewOptions.time_ms`에서 매 프레임 처음부터 시뮬레이션 — 파티클이 많으면 비싸고,
앱의 재생/정지와 시간 초기화 동작을 맞추기 어렵다.

### D3. 스파인은 자체 최소 런타임(크레이트 추가 없음)

- 지원: JSON 2.x/4.x, 바이너리 4.1(빅엔디언·7비트 가변 정수. 4.0/4.2는 레이아웃이 달라 JSON으로 연다), 애틀러스.
- 포즈: rotate/translate/scale/shear(X/Y 단축 포함)·attachment·color·drawOrder 타임라인, 기본 스킨.
- 그리기: 리전 첨부는 사각형, 메시는 바운딩 사각형(로컬 배경 스파인은 리전만 쓴다).
- 제외: IK/Transform/Path 제약 적용, deform·sequence 타임라인(바이트는 읽고 건너뛴다),
  2.x 바이너리(`UnsupportedVersion`으로 알리고 JSON 경로를 쓴다).
- 이유: 공식 런타임은 C#/JS/Java이고 Rust 공식은 없다. 크레이트를 넣으면 의존성·라이선스
  검토가 필요하고 이 저장소의 `verify-arch` 경계도 넓어진다. 실데이터(`2024Winter` 7개)가
  4.1 이진이라 이 범위로 충분히 검증된다.

### D4. 월드맵/텔레포트는 “선택 이동”으로 구현한다

월드맵은 `wcr-core::map::worldmap`이 값·그림 참조만 읽고, 앱이 `WorldMapState`로 본체 그림·
스팟 클릭을 다룬다. 텔레포트는 앱이 문서에서 `MapData::linked_image_candidates`로 맵 이미지를
찾아 `selected`를 바꾼다(MapRender 탭이 선택을 따라 다시 읽는다). 새 라우터·탭 상태 기계를
만들지 않는다. 포탈 클릭도 같은 함수(`teleport_to_map`)를 쓴다.

### D5. 인게임 UI는 MapRender 탭 위 egui 창/행으로 둔다

채팅(명령 `/map`, `/minimap`, `/spine`, `/light`, `/water`, `/reset`, `/help`), 옵션 창,
단축키 안내를 `egui::Window`로 얹는다. 상태는 `MapRenderState`에 두어 `egui_kittest`가
클릭→상태 변화를 검사한다. 댄마쿠·EmptyKeys 스타일 재현은 범위 밖이다(원본도 채팅 명령 15종
중 일부만 맵 뷰어 동작이다).

## 결과

- `cargo xtask gate` 통과(단위·통합·`egui_kittest`·골든).
- 합성 픽스처: 파티클 7개 그림, 스파인 2개(배경·오브젝트), 라이트맵·물 적용, 월드맵 스팟 텔레포트.
- 실데이터(로컬 `wz-real/Map`): `2024Winter` 스파인 7개(4.1.24) 포즈 24사각형,
  `993301050` 파티클 10시스템 977개, 월드맵 166개·`402000000` 텔레포트. `Back/_Canvas` 부재로
  스파인 페이지 텍스처는 `missing`(자산 한계, MAP-01과 동일).
